// 只读取单音轨 fMP4 的盒头和采样表，不解码数据；完整验证后才能替换对应下标的估时。
use std::{
    io::{Read, Seek, SeekFrom},
    path::Path,
};

fn word(b: &[u8], i: usize) -> Option<u32> {
    Some(u32::from_be_bytes(b.get(i..i + 4)?.try_into().ok()?))
}

fn one<'a>(mut bytes: &'a [u8], kind: &[u8; 4]) -> Option<&'a [u8]> {
    let mut found = None;
    while !bytes.is_empty() {
        let n = word(bytes, 0)? as usize;
        let body = bytes.get(8..n)?;
        if bytes.get(4..8)? == kind && found.replace(body).is_some() {
            return None;
        }
        bytes = &bytes[n..];
    }
    found
}

fn boxes(path: &Path, kind: &[u8; 4]) -> Option<(Vec<u8>, u64)> {
    let mut file = crate::runtime::owned_dir::open_plain(path, false, false)?;
    let len = file.metadata().ok()?.len();
    let (mut pos, mut data, mut body) = (0, None, None);
    for _ in 0..128 {
        if pos == len {
            return Some((body?, data.unwrap_or(0)));
        }
        let mut h = [0; 8];
        file.seek(SeekFrom::Start(pos)).ok()?;
        file.read_exact(&mut h).ok()?;
        let size = word(&h, 0)? as u64;
        if size < 8 || size > len - pos {
            return None;
        }
        if &h[4..] == kind {
            if size > 2 * 1024 * 1024 || body.is_some() {
                return None;
            }
            let mut payload = vec![0; size as usize - 8];
            file.read_exact(&mut payload).ok()?;
            body = Some(payload);
        } else if &h[4..] == b"mdat" && data.replace(size - 8).is_some() {
            return None;
        }
        pos += size;
    }
    None
}

#[derive(Clone, Copy)]
pub(super) struct Clock {
    track: u32,
    scale: u32,
    ticks: u32,
    size: u32,
}

impl Clock {
    pub(super) fn read(path: &Path) -> Option<Self> {
        let (moov, _) = boxes(path, b"moov")?;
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

    pub(super) fn measure(&self, path: &Path, estimate: f64) -> Option<f64> {
        let (moof, bytes) = boxes(path, b"moof")?;
        let traf = one(&moof, b"traf")?;
        let h = one(traf, b"tfhd")?;
        let flags = word(h, 0)?;
        if word(h, 4)? != self.track || flags & !0x02003b != 0 {
            return None;
        }
        let mut pos = 8 + 8 * (flags & 1) as usize + 4 * ((flags >> 1) & 1) as usize;
        let mut get = |mask, default| {
            if flags & mask == 0 {
                return Some(default);
            }
            pos += 4;
            word(h, pos - 4)
        };
        let duration = get(8, self.ticks)?;
        let size = get(16, self.size)?;
        get(32, 0)?;
        if pos != h.len() {
            return None;
        }
        let run = one(traf, b"trun")?;
        let f = word(run, 0)?;
        let count = word(run, 4)? as usize;
        if f & !0x01000f05 != 0 || !(1..=131072).contains(&count) {
            return None;
        }
        let mut p = 8 + 4 * (f & 5).count_ones() as usize;
        let step = 4 * (f & 0xf00).count_ones() as usize;
        if p + step * count != run.len() {
            return None;
        }
        let (mut ticks, mut total) = (0u64, 0u64);
        for _ in 0..count {
            let dt = if f & 256 != 0 {
                word(run, p)?
            } else {
                duration
            };
            let n = if f & 512 != 0 {
                word(run, p + 4 * ((f >> 8) & 1) as usize)?
            } else {
                size
            };
            if dt == 0 || n == 0 {
                return None;
            }
            ticks += dt as u64;
            total += n as u64;
            p += step;
        }
        let t = ticks as f64 / self.scale as f64;
        (total == bytes && t <= 600. && (t - estimate).abs() <= 0.005 + 0.5 / self.scale as f64)
            .then_some(t)
    }
}

pub(super) struct Timeline {
    pub clock: Option<Clock>,
    pub durations: Vec<f64>,
}

impl Timeline {
    pub fn playlist(&self) -> String {
        let longest = self.durations.iter().copied().fold(0., f64::max).ceil();
        let mut text = format!("#EXTM3U\n#EXT-X-VERSION:7\n#EXT-X-PLAYLIST-TYPE:VOD\n#EXT-X-TARGETDURATION:{longest}\n#EXT-X-MEDIA-SEQUENCE:0\n#EXT-X-MAP:URI=\"init.mp4\"\n");
        if self.clock.is_some() {
            text.push_str("#CODA-REMEASURE:1\n");
        }
        for (i, t) in self.durations.iter().enumerate() {
            text.push_str(&format!("#EXTINF:{t:.9},\nseg/{i}.m4s\n"));
        }
        text.push_str("#EXT-X-ENDLIST\n");
        text
    }
}
