// 无平台依赖的单音轨 fMP4 片时钟解析器，只读盒头与采样表，严格校对时长和载荷长度。
use std::io::{Read, Seek, SeekFrom};

const MAX_BOXES: usize = 128;
const MAX_TABLE_BYTES: u64 = 2 * 1024 * 1024;
const MAX_SAMPLES: usize = 131_072;
const MAX_PART_SECONDS: f64 = 600.0;

fn word(bytes: &[u8], offset: usize) -> Option<u32> {
    Some(u32::from_be_bytes(
        bytes.get(offset..offset + 4)?.try_into().ok()?,
    ))
}

fn one<'a>(mut bytes: &'a [u8], kind: &[u8; 4]) -> Option<&'a [u8]> {
    let mut found = None;
    while !bytes.is_empty() {
        let size = word(bytes, 0)? as usize;
        let body = bytes.get(8..size)?;
        if bytes.get(4..8)? == kind && found.replace(body).is_some() {
            return None;
        }
        bytes = &bytes[size..];
    }
    found
}

fn read_boxes<R: Read + Seek>(reader: &mut R, len: u64, kind: &[u8; 4]) -> Option<(Vec<u8>, u64)> {
    let (mut pos, mut data, mut body) = (0u64, None, None);
    for _ in 0..MAX_BOXES {
        if pos == len {
            return Some((body?, data.unwrap_or(0)));
        }
        let mut head = [0u8; 8];
        reader.seek(SeekFrom::Start(pos)).ok()?;
        reader.read_exact(&mut head).ok()?;
        let size = word(&head, 0)? as u64;
        if size < 8 || size > len - pos {
            return None;
        }
        if &head[4..] == kind {
            if size > MAX_TABLE_BYTES || body.is_some() {
                return None;
            }
            let mut payload = vec![0u8; size as usize - 8];
            reader.read_exact(&mut payload).ok()?;
            body = Some(payload);
        } else if &head[4..] == b"mdat" && data.replace(size - 8).is_some() {
            return None;
        }
        pos += size;
    }
    None
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FragmentClock {
    track: u32,
    scale: u32,
    ticks: u32,
    size: u32,
}

impl FragmentClock {
    pub const fn scale(self) -> u32 {
        self.scale
    }

    pub fn tolerance_sec(scale: u32) -> f64 {
        0.005 + 0.5 / scale as f64
    }

    pub fn read<R: Read + Seek>(reader: &mut R, len: u64) -> Option<Self> {
        let (moov, _) = read_boxes(reader, len, b"moov")?;
        let trak = one(&moov, b"trak")?;
        let mdia = one(trak, b"mdia")?;
        if one(mdia, b"hdlr")?.get(8..12)? != b"soun" {
            return None;
        }
        let header = |b: &[u8]| {
            word(
                b,
                match *b.first()? {
                    0 => 12,
                    1 => 20,
                    _ => return None,
                },
            )
        };
        let scale = header(one(mdia, b"mdhd")?)?;
        let track = header(one(trak, b"tkhd")?)?;
        let trex = one(one(&moov, b"mvex")?, b"trex")?;
        if scale == 0 || track == 0 || word(trex, 4)? != track {
            return None;
        }
        Some(Self {
            track,
            scale,
            ticks: word(trex, 12)?,
            size: word(trex, 16)?,
        })
    }

    pub fn measure<R: Read + Seek>(&self, reader: &mut R, len: u64, estimate: f64) -> Option<f64> {
        if !estimate.is_finite() || estimate <= 0.0 {
            return None;
        }
        let (moof, bytes) = read_boxes(reader, len, b"moof")?;
        let traf = one(&moof, b"traf")?;
        let header = one(traf, b"tfhd")?;
        let flags = word(header, 0)?;
        if word(header, 4)? != self.track || flags & !0x02003b != 0 {
            return None;
        }
        let mut pos = 8 + 8 * (flags & 1) as usize + 4 * ((flags >> 1) & 1) as usize;
        let mut get = |mask, default| {
            if flags & mask == 0 {
                return Some(default);
            }
            pos += 4;
            word(header, pos - 4)
        };
        let duration = get(8, self.ticks)?;
        let size = get(16, self.size)?;
        get(32, 0)?;
        if pos != header.len() {
            return None;
        }
        let run = one(traf, b"trun")?;
        let run_flags = word(run, 0)?;
        let count = word(run, 4)? as usize;
        if run_flags & !0x01000f05 != 0 || !(1..=MAX_SAMPLES).contains(&count) {
            return None;
        }
        let mut p = 8 + 4 * (run_flags & 5).count_ones() as usize;
        let step = 4 * (run_flags & 0xf00).count_ones() as usize;
        if p + step.checked_mul(count)? != run.len() {
            return None;
        }
        let (mut ticks, mut total) = (0u64, 0u64);
        for _ in 0..count {
            let dt = if run_flags & 256 != 0 {
                word(run, p)?
            } else {
                duration
            };
            let sample_bytes = if run_flags & 512 != 0 {
                word(run, p + 4 * ((run_flags >> 8) & 1) as usize)?
            } else {
                size
            };
            if dt == 0 || sample_bytes == 0 {
                return None;
            }
            ticks = ticks.checked_add(dt as u64)?;
            total = total.checked_add(sample_bytes as u64)?;
            p += step;
        }
        let seconds = ticks as f64 / self.scale as f64;
        (total == bytes
            && seconds > 0.0
            && seconds <= MAX_PART_SECONDS
            && (seconds - estimate).abs() <= Self::tolerance_sec(self.scale))
        .then_some(seconds)
    }
}
