// 仅为已导入且可见的本地/在线音轨提取与解码封面，有界多线程 WIC 池负责读标签与位图解码。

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
    sync::{
        mpsc::{sync_channel, Receiver, SyncSender, TryRecvError, TrySendError},
        Arc, Mutex, Once,
    },
    thread::{self, JoinHandle},
};
use windows::Win32::{Graphics::Imaging::*, System::Com::*};

const MAX_AUDIO: u64 = 256 * 1024 * 1024;
const MAX_IMAGE: usize = 8 * 1024 * 1024;
const MAX_EDGE: u32 = 12_288;
// 兼容高像素原图歌手肖像（如 4843×3934≈19MP、全画幅 24~60MP 摄影原图），同时阻断解压炸弹。
const MAX_PIXELS: u64 = 64 * 1024 * 1024;
const MAX_MISSES: usize = 4096;
const DECODE_WORKERS: usize = 3;
const CHANNEL_CAPACITY: usize = 24;

static LOFTY_INIT: Once = Once::new();

pub struct Pixels {
    pub width: u32,
    pub height: u32,
    pub bgra: Vec<u8>,
}

pub struct Decoded {
    pub pixels: Pixels,
    pub sample: Option<Arc<crate::album::Sample>>,
    pub mood_grid: Option<Arc<crate::poster::CoverGrid>>,
}

enum LoadError {
    NotFound,
    Invalid,
}

type JobResult = (usize, PathBuf, Result<Decoded, LoadError>);

/// 每条解码工作线程独立的 COM 生命周期守卫，确保在 WIC 工厂释放后再调用 CoUninitialize。
struct ComGuard;

impl ComGuard {
    fn init() -> Option<Self> {
        unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }
            .is_ok()
            .then_some(Self)
    }
}

impl Drop for ComGuard {
    fn drop(&mut self) {
        unsafe { CoUninitialize() };
    }
}

struct Worker {
    requests: Option<SyncSender<(usize, PathBuf, bool)>>,
    results: Option<Receiver<JobResult>>,
    handles: Vec<JoinHandle<()>>,
}

impl Drop for Worker {
    fn drop(&mut self) {
        // 先关闭双向通道，使所有工作线程立即从 recv/send 唤醒并执行 COM 清理退出，不阻塞 UI 线程。
        self.requests.take();
        self.results.take();
    }
}

#[derive(Default)]
pub struct Covers {
    worker: Option<Worker>,
    pending: HashSet<usize>,
    visible: VecDeque<(usize, PathBuf, bool)>,
    ready: VecDeque<(usize, Decoded)>,
    not_found: VecDeque<(usize, PathBuf)>,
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
        self.enqueue(id, path, false, false);
    }

    pub fn request_priority(&mut self, id: usize, path: &Path) {
        self.enqueue(id, path, true, false);
    }

    /// 请求高清宽幅 Hero 解码（保留原图比例、长边最高 1024px，不裁成方图）。
    pub fn request_hero(&mut self, id: usize, path: &Path) {
        self.enqueue(id, path, true, true);
    }

    /// 供缩略图向高清原图无缝升级时重新派发解码任务（清理旧失败记录，不打断已在途任务）。
    pub fn request_upgrade(&mut self, id: usize, path: &Path, priority: bool) {
        self.request_upgrade_mode(id, path, priority, false);
    }

    pub fn request_upgrade_mode(&mut self, id: usize, path: &Path, priority: bool, hero: bool) {
        self.missing.remove(&id);
        self.ready.retain(|item| item.0 != id);
        self.visible.retain(|item| item.0 != id);
        self.enqueue(id, path, priority, hero);
    }

    fn enqueue(&mut self, id: usize, path: &Path, priority: bool, hero: bool) {
        if self.unavailable
            || self.pending.contains(&id)
            || self.missing.contains(&id)
            || self.ready.iter().any(|item| item.0 == id)
        {
            return;
        }
        if let Some(pos) = self.visible.iter().position(|item| item.0 == id) {
            if priority && pos > 0 {
                if let Some(mut item) = self.visible.remove(pos) {
                    item.2 |= hero;
                    self.visible.push_front(item);
                }
            }
            return;
        }
        if self.worker.is_none() {
            self.worker = Worker::start();
        }
        if priority {
            self.visible.push_front((id, path.to_owned(), hero));
        } else {
            self.visible.push_back((id, path.to_owned(), hero));
        }
        self.pump();
    }

    fn pump(&mut self) {
        let Some(requests) = self.worker.as_ref().and_then(|w| w.requests.as_ref()) else {
            self.unavailable = true;
            return;
        };
        while let Some((id, path, hero)) = self.visible.pop_front() {
            match requests.try_send((id, path, hero)) {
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

    pub fn mark_missing(&mut self, id: usize) {
        if self.missing.contains(&id) {
            return;
        }
        if self.order.len() >= MAX_MISSES {
            if let Some(expired) = self.order.pop_front() {
                self.missing.remove(&expired);
            }
        }
        self.missing.insert(id);
        self.order.push_back(id);
    }

    pub fn take_not_found(&mut self) -> Option<(usize, PathBuf)> {
        self.drain_results();
        self.not_found.pop_front()
    }

    fn drain_results(&mut self) {
        loop {
            if !self.visible.is_empty() {
                self.pump();
            }
            let Some(results) = self.worker.as_ref().and_then(|w| w.results.as_ref()) else {
                break;
            };
            match results.try_recv() {
                Ok((id, path, outcome)) => {
                    self.pending.remove(&id);
                    match outcome {
                        Ok(image) => self.ready.push_back((id, image)),
                        // 文件不存在（如磁盘缓存被淘汰）不得永久污染 missing，交由上层清理陈旧索引并重下。
                        Err(LoadError::NotFound) => self.not_found.push_back((id, path)),
                        Err(LoadError::Invalid) => self.mark_missing(id),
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

    #[cfg(test)]
    pub(crate) fn shutdown_and_join(mut self) -> usize {
        let Some(mut worker) = self.worker.take() else {
            return 0;
        };
        worker.requests.take();
        worker.results.take();
        let handles = std::mem::take(&mut worker.handles);
        let count = handles.len();
        for handle in handles {
            handle.join().expect("WIC 解码工作线程应正常退出");
        }
        count
    }
}

impl Worker {
    fn start() -> Option<Self> {
        LOFTY_INIT.call_once(|| {
            apply_global_options(
                GlobalOptions::new()
                    .allocation_limit(MAX_IMAGE)
                    .preserve_format_specific_items(false),
            );
        });
        let (requests, jobs) = sync_channel::<(usize, PathBuf, bool)>(CHANNEL_CAPACITY);
        let (tx, results) = sync_channel::<JobResult>(CHANNEL_CAPACITY);
        let shared_jobs = Arc::new(Mutex::new(jobs));
        let mut handles = Vec::with_capacity(DECODE_WORKERS);
        for index in 0..DECODE_WORKERS {
            let jobs_rx = Arc::clone(&shared_jobs);
            let out_tx = tx.clone();
            let handle = thread::Builder::new()
                .name(format!("coda-lab-covers-{index}"))
                .spawn(move || {
                    // _com 声明在 factory 之前，确保释放顺序严格为 factory -> CoUninitialize。
                    let Some(_com) = ComGuard::init() else {
                        return;
                    };
                    let Ok(factory): windows::core::Result<IWICImagingFactory> = (unsafe {
                        CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)
                    }) else {
                        return;
                    };
                    loop {
                        let job = {
                            let guard = jobs_rx.lock().unwrap_or_else(|e| e.into_inner());
                            guard.recv()
                        };
                        let Ok((id, path, hero)) = job else {
                            break;
                        };
                        // 哈希键对应一次性墙面与列表缩略图，只有实际曲目才保留舞台采样；24×24 情绪色格仅 ~1.7 KB，统一顺手提取。
                        let outcome = load(&factory, &path, hero).map(|pixels| Decoded {
                            sample: if id >> 62 == 0 {
                                crate::album::Sample::from_pixels(&factory, &pixels).map(Arc::new)
                            } else {
                                None
                            },
                            mood_grid: crate::poster::CoverGrid::from_pixels(&pixels).map(Arc::new),
                            pixels,
                        });
                        if out_tx.send((id, path, outcome)).is_err() {
                            break;
                        }
                        crate::window_loop::notify_async_ready();
                    }
                })
                .ok()?;
            handles.push(handle);
        }
        Some(Self {
            requests: Some(requests),
            results: Some(results),
            handles,
        })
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

fn load(factory: &IWICImagingFactory, path: &Path, hero: bool) -> Result<Pixels, LoadError> {
    if !path.is_absolute()
        || !matches!(path.components().next(), Some(Component::Prefix(prefix)) if matches!(prefix.kind(), Prefix::Disk(_) | Prefix::VerbatimDisk(_)))
    {
        return Err(LoadError::Invalid);
    }
    let meta = match path.symlink_metadata() {
        Ok(m) => m,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Err(LoadError::NotFound),
        Err(_) => return Err(LoadError::Invalid),
    };
    if !meta.is_file() || meta.file_attributes() & 0x400 != 0 || meta.len() > MAX_AUDIO {
        return Err(LoadError::Invalid);
    }
    if meta.len() <= MAX_IMAGE as u64 {
        let mut head = [0; 12];
        let mut file = match File::open(path) {
            Ok(f) => f,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Err(LoadError::NotFound),
            Err(_) => return Err(LoadError::Invalid),
        };
        if file.read_exact(&mut head).is_ok() && decoder_id(&head).is_some() {
            let mut bytes = head.to_vec();
            file.take(MAX_IMAGE as u64)
                .read_to_end(&mut bytes)
                .map_err(|_| LoadError::Invalid)?;
            return decode_mode(factory, &bytes, hero).ok_or(LoadError::Invalid);
        }
    }
    let file = match File::open(path) {
        Ok(f) => f,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Err(LoadError::NotFound),
        Err(_) => return Err(LoadError::Invalid),
    };
    let reader = TagReader {
        file,
        remaining: 24 * 1024 * 1024,
    };
    let tags = Probe::new(BufReader::new(reader))
        .guess_file_type()
        .map_err(|_| LoadError::Invalid)?
        .options(
            ParseOptions::new()
                .read_properties(false)
                .read_cover_art(true),
        )
        .read()
        .map_err(|_| LoadError::Invalid)?;
    let picture = tags
        .tags()
        .iter()
        .flat_map(|tag| tag.pictures())
        .filter(|pic| pic.data().len() <= MAX_IMAGE && decoder_id(pic.data()).is_some())
        .min_by_key(|pic| pic.pic_type() != PictureType::CoverFront)
        .ok_or(LoadError::Invalid)?;
    decode_mode(factory, picture.data(), hero).ok_or(LoadError::Invalid)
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
    decode_mode(factory, bytes, false)
}

fn decode_mode(factory: &IWICImagingFactory, bytes: &[u8], hero: bool) -> Option<Pixels> {
    if bytes.len() > MAX_IMAGE {
        return None;
    }
    decode_frame(factory, bytes, hero).or_else(|| {
        let clean = strip_app1(bytes)?;
        decode_frame(factory, &clean, hero)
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

fn decode_frame(factory: &IWICImagingFactory, bytes: &[u8], hero: bool) -> Option<Pixels> {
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
        if side == 0 || w.max(h) > MAX_EDGE || w as u64 * h as u64 > MAX_PIXELS {
            return None;
        }
        let converter = factory.CreateFormatConverter().ok()?;
        let (out_w, out_h) = if hero {
            // 歌手 Hero 保留原始横竖比例，长边最高 1024px，杜绝小图或方图拉伸糊图。
            converter
                .Initialize(
                    &frame,
                    &GUID_WICPixelFormat32bppPBGRA,
                    WICBitmapDitherTypeNone,
                    None,
                    0.0,
                    WICBitmapPaletteTypeCustom,
                )
                .ok()?;
            let max_edge = w.max(h);
            if max_edge <= 1024 {
                (w, h)
            } else if w >= h {
                (1024, ((h as u64 * 1024 + w as u64 / 2) / w as u64).max(1) as u32)
            } else {
                (((w as u64 * 1024 + h as u64 / 2) / h as u64).max(1) as u32, 1024)
            }
        } else {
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
            let s = side.min(512);
            (s, s)
        };
        let scaler = factory.CreateBitmapScaler().ok()?;
        scaler
            .Initialize(&converter, out_w, out_h, WICBitmapInterpolationModeFant)
            .ok()?;
        let mut bgra = vec![0u8; (out_w * out_h * 4) as usize];
        scaler
            .CopyPixels(std::ptr::null(), out_w * 4, &mut bgra)
            .ok()?;
        Some(Pixels {
            width: out_w,
            height: out_h,
            bgra,
        })
    }
}

#[cfg(test)]
#[path = "covers_tests.rs"]
mod tests;
