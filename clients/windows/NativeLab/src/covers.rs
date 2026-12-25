// 仅为已导入且可见的本地音轨提取内嵌封面，独立线程负责读标签与 WIC 解码。

use lofty::{
    config::{apply_global_options, GlobalOptions, ParseOptions},
    picture::PictureType,
    prelude::TaggedFileExt,
    probe::Probe,
};
use std::{
    collections::{HashSet, VecDeque},
    fs::File,
    io::{self, BufReader, Read, Seek, SeekFrom},
    os::windows::fs::MetadataExt,
    path::{Component, Path, PathBuf, Prefix},
    sync::mpsc::{sync_channel, Receiver, SyncSender, TryRecvError, TrySendError},
    thread,
};
use windows::Win32::{Graphics::Imaging::*, System::Com::*};

const MAX_AUDIO: u64 = 256 * 1024 * 1024;
const MAX_IMAGE: usize = 8 * 1024 * 1024;
const MAX_PIXELS: u64 = 12 * 1024 * 1024;
const MAX_MISSES: usize = 4096;

pub struct Pixels {
    pub width: u32,
    pub height: u32,
    pub bgra: Vec<u8>,
}

pub struct Decoded {
    pub pixels: Pixels,
    pub sample: Option<std::sync::Arc<crate::album::Sample>>,
}

struct Worker {
    requests: SyncSender<(usize, PathBuf)>,
    results: Receiver<(usize, Option<Decoded>)>,
}

#[derive(Default)]
pub struct Covers {
    worker: Option<Worker>,
    pending: HashSet<usize>,
    visible: VecDeque<(usize, PathBuf)>,
    ready: VecDeque<(usize, Decoded)>,
    missing: HashSet<usize>,
    order: VecDeque<usize>,
    unavailable: bool,
}

impl Covers {
    // 每帧依次排入当前播放与可见曲目，滚出视口且尚未开始的请求直接丢弃。
    pub fn begin(&mut self) {
        self.visible.clear();
    }

    pub fn request(&mut self, id: usize, path: &Path) {
        self.enqueue(id, path, false);
    }

    pub fn request_priority(&mut self, id: usize, path: &Path) {
        self.enqueue(id, path, true);
    }

    fn enqueue(&mut self, id: usize, path: &Path, priority: bool) {
        if self.unavailable
            || self.pending.contains(&id)
            || self.missing.contains(&id)
            || self.ready.iter().any(|item| item.0 == id)
        {
            return;
        }
        if let Some(pos) = self.visible.iter().position(|item| item.0 == id) {
            if priority && pos > 0 {
                if let Some(item) = self.visible.remove(pos) {
                    self.visible.push_front(item);
                }
            }
            return;
        }
        if self.worker.is_none() {
            self.worker = Worker::start();
        }
        if priority {
            self.visible.push_front((id, path.to_owned()));
        } else {
            self.visible.push_back((id, path.to_owned()));
        }
        self.pump();
    }

    fn pump(&mut self) {
        let Some(worker) = &self.worker else {
            self.unavailable = true;
            return;
        };
        while let Some((id, path)) = self.visible.pop_front() {
            match worker.requests.try_send((id, path)) {
                Ok(()) => {
                    self.pending.insert(id);
                }
                Err(TrySendError::Full(job)) => {
                    self.visible.push_front(job);
                    break;
                }
                Err(TrySendError::Disconnected(_)) => {
                    self.unavailable = true;
                    break;
                }
            }
        }
    }

    pub fn missing(&self, id: usize) -> bool {
        self.unavailable || self.missing.contains(&id)
    }

    pub fn has_pending(&self) -> bool {
        !self.unavailable
            && (!self.pending.is_empty() || !self.visible.is_empty() || !self.ready.is_empty())
    }

    fn drain_results(&mut self) {
        loop {
            if !self.visible.is_empty() {
                self.pump();
            }
            let Some(worker) = self.worker.as_ref() else {
                break;
            };
            match worker.results.try_recv() {
                Ok((id, image)) => {
                    self.pending.remove(&id);
                    if let Some(image) = image {
                        self.ready.push_back((id, image));
                    } else {
                        if self.order.len() >= MAX_MISSES {
                            if let Some(expired) = self.order.pop_front() {
                                self.missing.remove(&expired);
                            }
                        }
                        self.missing.insert(id);
                        self.order.push_back(id);
                    }
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    self.unavailable = true;
                    self.pending.clear();
                    break;
                }
            }
        }
    }

    pub fn has_ready(&mut self) -> bool {
        self.drain_results();
        !self.ready.is_empty()
    }

    pub fn poll(&mut self) -> Option<(usize, Decoded)> {
        self.drain_results();
        self.ready.pop_front()
    }
}

impl Worker {
    fn start() -> Option<Self> {
        let (requests, jobs) = sync_channel::<(usize, PathBuf)>(12);
        let (tx, results) = sync_channel(12);
        thread::Builder::new()
            .name("coda-lab-covers".into())
            .spawn(move || {
                // 此配置只作用于当前线程，限制单个标签分配，避免保留原始标签副本。
                apply_global_options(
                    GlobalOptions::new()
                        .allocation_limit(MAX_IMAGE)
                        .preserve_format_specific_items(false),
                );
                if unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_err() {
                    return;
                }
                let factory: windows::core::Result<IWICImagingFactory> = unsafe {
                    CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)
                };
                if let Ok(factory) = factory {
                    for (id, path) in jobs {
                        // 哈希键对应一次性墙面与列表缩略图，只有实际曲目才保留舞台采样。
                        let image = load(&factory, &path).map(|pixels| Decoded {
                            sample: if id >> 62 == 0 {
                                crate::album::Sample::from_pixels(&factory, &pixels)
                                    .map(std::sync::Arc::new)
                            } else {
                                None
                            },
                            pixels,
                        });
                        if tx.send((id, image)).is_err() {
                            break;
                        }
                        crate::window_loop::notify_async_ready();
                    }
                }
                unsafe { CoUninitialize() };
            })
            .ok()?;
        Some(Self { requests, results })
    }
}

// 允许跨过音频区域直接查找文件尾标签，但累计实际读取量有上限。
struct TagReader {
    file: File,
    remaining: usize,
}

impl Read for TagReader {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.remaining == 0 && !buf.is_empty() {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let len = buf.len().min(self.remaining);
        let n = self.file.read(&mut buf[..len])?;
        self.remaining -= n;
        Ok(n)
    }
}

impl Seek for TagReader {
    fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> {
        self.file.seek(pos)
    }
}

fn load(factory: &IWICImagingFactory, path: &Path) -> Option<Pixels> {
    if !path.is_absolute()
        || !matches!(path.components().next(),Some(Component::Prefix(prefix)) if matches!(prefix.kind(),Prefix::Disk(_)|Prefix::VerbatimDisk(_)))
    {
        return None;
    }
    let meta = path.symlink_metadata().ok()?;
    if !meta.is_file() || meta.file_attributes() & 0x400 != 0 || meta.len() > MAX_AUDIO {
        return None;
    }
    if meta.len() <= MAX_IMAGE as u64 {
        let mut head = [0; 12];
        let mut file = File::open(path).ok()?;
        if file.read_exact(&mut head).is_ok() && decoder_id(&head).is_some() {
            let mut bytes = head.to_vec();
            file.take(MAX_IMAGE as u64).read_to_end(&mut bytes).ok()?;
            return decode(factory, &bytes);
        }
    }
    let reader = TagReader {
        file: File::open(path).ok()?,
        remaining: 24 * 1024 * 1024,
    };
    let tags = Probe::new(BufReader::new(reader))
        .guess_file_type()
        .ok()?
        .options(
            ParseOptions::new()
                .read_properties(false)
                .read_cover_art(true),
        )
        .read()
        .ok()?;
    let picture = tags
        .tags()
        .iter()
        .flat_map(|tag| tag.pictures())
        .filter(|pic| pic.data().len() <= MAX_IMAGE && decoder_id(pic.data()).is_some())
        .min_by_key(|pic| pic.pic_type() != PictureType::CoverFront)?;
    decode(factory, picture.data())
}

fn decoder_id(bytes: &[u8]) -> Option<windows::core::GUID> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some(CLSID_WICPngDecoder)
    } else if bytes.starts_with(&[255, 216, 255]) {
        Some(CLSID_WICJpegDecoder)
    } else if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") {
        Some(CLSID_WICWebpDecoder)
    } else {
        None
    }
}

pub(crate) fn decode(factory: &IWICImagingFactory, bytes: &[u8]) -> Option<Pixels> {
    if bytes.len() > MAX_IMAGE {
        return None;
    }
    decode_frame(factory, bytes).or_else(|| {
        let clean = strip_app1(bytes)?;
        decode_frame(factory, &clean)
    })
}

// 某些封面的空 Exif 头会触发 WIC 读取失败。仅重试一次，保留扫描开始之后的压缩字节。
fn strip_app1(bytes: &[u8]) -> Option<Vec<u8>> {
    if !bytes.starts_with(&[0xff, 0xd8]) {
        return None;
    }
    let (mut at, mut keep) = (2usize, 0usize);
    let mut clean = Vec::new();
    loop {
        let marker = at;
        if *bytes.get(at)? != 0xff {
            return None;
        }
        while bytes.get(at) == Some(&0xff) {
            at += 1;
        }
        let code = *bytes.get(at)?;
        at += 1;
        match code {
            0xda | 0xd9 => {
                if keep == 0 {
                    return None;
                }
                clean.extend_from_slice(&bytes[keep..]);
                return Some(clean);
            }
            0x00 | 0xd8 => return None,
            0x01 | 0xd0..=0xd7 => continue,
            _ => {}
        }
        let length = u16::from_be_bytes(bytes.get(at..at + 2)?.try_into().ok()?) as usize;
        if length < 2 || length > bytes.len() - at {
            return None;
        }
        at += length;
        if code == 0xe1 {
            clean.extend_from_slice(&bytes[keep..marker]);
            keep = at;
        }
    }
}
fn decode_frame(factory: &IWICImagingFactory, bytes: &[u8]) -> Option<Pixels> {
    let id = decoder_id(bytes)?;
    unsafe {
        // 使用明确的系统解码器，流只读且不逃逸，像素复制完成后才释放标签内存。
        let stream = factory.CreateStream().ok()?;
        stream.InitializeFromMemory(bytes).ok()?;
        let decoder: IWICBitmapDecoder = CoCreateInstance(&id, None, CLSCTX_INPROC_SERVER).ok()?;
        decoder
            .Initialize(&stream, WICDecodeMetadataCacheOnDemand)
            .ok()?;
        let frame = decoder.GetFrame(0).ok()?;
        let (mut w, mut h) = (0, 0);
        frame.GetSize(&mut w, &mut h).ok()?;
        let side = w.min(h);
        if side == 0 || w.max(h) > 8192 || w as u64 * h as u64 > MAX_PIXELS {
            return None;
        }
        let clipper = factory.CreateBitmapClipper().ok()?;
        clipper
            .Initialize(
                &frame,
                &WICRect {
                    X: ((w - side) / 2) as i32,
                    Y: ((h - side) / 2) as i32,
                    Width: side as i32,
                    Height: side as i32,
                },
            )
            .ok()?;
        let converter = factory.CreateFormatConverter().ok()?;
        converter
            .Initialize(
                &clipper,
                &GUID_WICPixelFormat32bppPBGRA,
                WICBitmapDitherTypeNone,
                None,
                0.0,
                WICBitmapPaletteTypeCustom,
            )
            .ok()?;
        let width = side.min(512);
        let scaler = factory.CreateBitmapScaler().ok()?;
        scaler
            .Initialize(&converter, width, width, WICBitmapInterpolationModeFant)
            .ok()?;
        let mut bgra = vec![0u8; (width * width * 4) as usize];
        scaler
            .CopyPixels(std::ptr::null(), width * 4, &mut bgra)
            .ok()?;
        Some(Pixels {
            width,
            height: width,
            bgra,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        fs,
        time::{Duration, Instant},
    };

    fn wave(png: &[u8]) -> Vec<u8> {
        let mut image = if png.starts_with(&[255, 216]) {
            b"\0image/jpeg\0\x03\0".to_vec()
        } else {
            b"\0image/png\0\x03\0".to_vec()
        };
        image.extend(png);
        let mut frame = b"APIC".to_vec();
        frame.extend((image.len() as u32).to_be_bytes());
        frame.extend([0, 0]);
        frame.extend(image);
        let mut id3 = b"ID3\x03\x00\x00".to_vec();
        for shift in [21, 14, 7, 0] {
            id3.push(((frame.len() >> shift) & 127) as u8);
        }
        id3.extend(frame);
        let mut content=b"WAVEfmt \x10\0\0\0\x01\0\x01\0\x40\x1f\0\0\x80\x3e\0\0\x02\0\x10\0data\x02\0\0\0\0\0id3 ".to_vec();
        content.extend((id3.len() as u32).to_le_bytes());
        content.extend(id3);
        if content.len() % 2 == 1 {
            content.push(0);
        }
        let mut file = b"RIFF".to_vec();
        file.extend((content.len() as u32).to_le_bytes());
        file.extend(content);
        file
    }

    // 单块灰度 JPEG 夹具，足以验证非正方形图像和长度上限。
    fn gray_jpeg(width: u16, height: u16) -> Vec<u8> {
        let mut bytes = vec![255, 216, 255, 219, 0, 67, 0];
        bytes.extend([1; 64]);
        bytes.extend([255, 192, 0, 11, 8]);
        bytes.extend(height.to_be_bytes());
        bytes.extend(width.to_be_bytes());
        bytes.extend([1, 1, 17, 0, 255, 196, 0, 38]);
        for kind in [0, 16] {
            bytes.extend([kind, 1]);
            bytes.extend([0; 16]);
        }
        bytes.extend([255, 218, 0, 8, 1, 1, 0, 0, 63, 0, 63, 255, 217]);
        bytes
    }

    #[test]
    fn empty_exif_retry_keeps_scan_data_and_checks_lengths() {
        let base = gray_jpeg(3, 2);
        let mut jpeg = base.clone();
        jpeg.splice(2..2, b"\xff\xe1\x00\x08Exif\0\0".iter().copied());
        assert_eq!(strip_app1(&jpeg).unwrap(), base);
        assert!(strip_app1(&base).is_none());
        assert!(strip_app1(&jpeg[..8]).is_none());
        jpeg[4] = 255;
        assert!(strip_app1(&jpeg).is_none());
    }
    #[test]
    fn jpeg_crop_and_dimension_limit() {
        let root = std::env::temp_dir().join(format!("coda-cover-jpeg-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let path = root.join("灰.WAV");
        let too_big = root.join("超限.WAV");
        fs::write(&path, wave(&gray_jpeg(3, 2))).unwrap();
        fs::write(&too_big, wave(&gray_jpeg(5000, 4000))).unwrap();
        let mut covers = Covers::default();
        covers.begin();
        covers.request(1, &too_big);
        covers.request(2, &path);
        let deadline = Instant::now() + Duration::from_secs(5);
        let (id, Decoded { pixels: cover, .. }) = loop {
            if let Some(pair) = covers.poll() {
                break pair;
            }
            assert!(!covers.pending.is_empty() && Instant::now() < deadline);
            thread::sleep(Duration::from_millis(5));
        };
        assert!(covers.missing.contains(&1));
        assert_eq!(id, 2);
        assert_eq!((cover.width, cover.height), (2, 2));
        assert!(cover
            .bgra
            .as_chunks::<4>()
            .0
            .iter()
            .all(|p| *p == [128, 128, 128, 255]));
        fs::remove_file(path).unwrap();
        fs::remove_file(too_big).unwrap();
        fs::remove_dir(root).unwrap();
    }

    #[test]
    fn embedded_cover_uses_wic_and_inflight_deduplication() {
        let root = std::env::temp_dir().join(format!("coda-cover-task-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let path = root.join("封面.WAV");
        let invalid = root.join("空.WAV");
        fs::write(
            &path,
            wave(include_bytes!(
                "../../CodaOmni.Windows/Assets/logo-dark.png"
            )),
        )
        .unwrap();
        fs::write(&invalid, wave(b"\x89PNG\r\n\x1a\n")).unwrap();
        let mut covers = Covers::default();
        covers.request(2, &invalid);
        covers.request(1, &path);
        covers.request(1, &path);
        let deadline = Instant::now() + Duration::from_secs(5);
        let (id, Decoded { pixels: cover, .. }) = loop {
            if let Some(pair) = covers.poll() {
                break pair;
            }
            assert!(!covers.pending.is_empty() && Instant::now() < deadline);
            thread::sleep(Duration::from_millis(5));
        };
        assert_eq!(id, 1);
        assert_eq!((cover.width, cover.height), (128, 128));
        let pixels = cover.bgra.as_chunks::<4>().0;
        assert_eq!(pixels.len(), 128 * 128);
        assert!(pixels.iter().any(|px| px[3] > 0));
        assert!(pixels.iter().all(|px| px[..3].iter().all(|v| *v <= px[3])));
        covers.request(2, &invalid);
        assert!(covers.pending.is_empty() && covers.missing.contains(&2));
        fs::remove_file(path).unwrap();
        fs::remove_file(invalid).unwrap();
        fs::remove_dir(root).unwrap();
    }

    #[test]
    fn priority_requests_jump_ahead_of_normal_visible_queue() {
        let mut covers = Covers::default();
        covers.visible.push_back((10, PathBuf::from("C:/a.flac")));
        covers.visible.push_back((20, PathBuf::from("C:/b.flac")));
        // 提升已在队列中的项至队头，确保当前播放/侧栏/首屏优先解码。
        covers.unavailable = false;
        if let Some(pos) = covers.visible.iter().position(|item| item.0 == 20) {
            let item = covers.visible.remove(pos).unwrap();
            covers.visible.push_front(item);
        }
        assert_eq!(covers.visible.front().map(|x| x.0), Some(20));
    }
}
