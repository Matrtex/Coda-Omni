// 音频输入只接受本地文件或本机 Bridge 的限时票据，后台预读与短重试消除分段拉取卡顿。

use std::collections::VecDeque;
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::Duration;

use rodio::Decoder;
use ureq::Agent;

const FIRST_CHUNK_SIZE: u64 = 64 * 1024;
const PREFETCH_CHUNK_SIZE: u64 = 2 * 1024 * 1024;
const PREFETCH_LOOKAHEAD: usize = 2;
const PREFETCH_MIN_BYTES: usize = 16 * 1024;
const MAX_FULL_200_BYTES: u64 = 64 * 1024 * 1024;
const MAX_FETCH_RETRIES: usize = 2;

pub(crate) trait AudioReader: Read + Seek + Send + Sync {}
impl<T: Read + Seek + Send + Sync> AudioReader for T {}
type Reader = Box<dyn AudioReader>;

pub(crate) fn local_file(path: &Path) -> bool {
    #[cfg(windows)]
    {
        use std::path::{Component, Prefix};
        path.is_absolute()
            && matches!(path.components().next(), Some(Component::Prefix(prefix))
            if matches!(prefix.kind(), Prefix::Disk(_) | Prefix::VerbatimDisk(_)))
    }
    #[cfg(not(windows))]
    {
        path.is_absolute()
    }
}

pub(crate) fn decoder(
    source: &str,
    failed: Arc<AtomicBool>,
    stopped: Arc<AtomicBool>,
) -> Result<Decoder<Reader>, ()> {
    if stopped.load(Ordering::Acquire) {
        return Err(());
    }
    let path = Path::new(source);
    let mut content_type: Option<String> = None;
    let (input, length): (Reader, u64) = if local_file(path) {
        let file = File::open(path).map_err(|_| ())?;
        let info = file.metadata().map_err(|_| ())?;
        if !info.is_file() || info.len() == 0 {
            return Err(());
        }
        (Box::new(file), info.len())
    } else {
        let remote = TicketReader::open(source, failed, stopped).map_err(|_| ())?;
        let len = remote.len;
        content_type = remote.content_type.clone();
        (Box::new(remote), len)
    };
    let mut decoder = Decoder::builder().with_data(input).with_byte_len(length);
    if let Some(ext) = path.extension().and_then(|s| s.to_str()) {
        decoder = decoder.with_hint(ext);
    } else if let Some((mime, ext)) = content_type
        .as_deref()
        .and_then(mime_hint_for_content_type)
    {
        decoder = decoder.with_mime_type(mime).with_hint(ext);
    }
    decoder.build().map_err(|_| ())
}

fn mime_hint_for_content_type(raw: &str) -> Option<(&'static str, &'static str)> {
    let clean = raw.split(';').next().unwrap_or("").trim().to_ascii_lowercase();
    match clean.as_str() {
        "audio/mp4" | "audio/x-m4a" | "audio/m4a" | "audio/x-m4p" | "video/mp4" => {
            Some(("audio/mp4", "m4a"))
        }
        "audio/mpeg" | "audio/mp3" => Some(("audio/mpeg", "mp3")),
        "audio/flac" | "audio/x-flac" => Some(("audio/flac", "flac")),
        "audio/ogg" | "application/ogg" => Some(("audio/ogg", "ogg")),
        "audio/wav" | "audio/x-wav" | "audio/wave" => Some(("audio/wav", "wav")),
        "audio/aac" | "audio/aacp" => Some(("audio/aac", "aac")),
        _ => None,
    }
}

pub(crate) fn valid_ticket(url: &str) -> bool {
    let Some((port, ticket)) = url
        .strip_prefix("http://127.0.0.1:")
        .and_then(|s| s.split_once("/api/proxy/audio?ticket="))
    else {
        return false;
    };
    port.bytes().all(|c| c.is_ascii_digit())
        && port.parse::<u16>().is_ok_and(|p| p > 0)
        && ticket.len() == 32
        && ticket.bytes().all(|c| c.is_ascii_hexdigit())
}

pub(crate) fn build_agent() -> Agent {
    let config = Agent::config_builder()
        .proxy(None)
        .max_redirects(0)
        .timeout_connect(Some(Duration::from_secs(5)))
        .timeout_recv_response(Some(Duration::from_secs(60)))
        .timeout_per_read(Some(Duration::from_secs(30)))
        .build();
    Agent::new_with_config(config)
}

fn sleep_interruptible(ms: u64, stopped: &AtomicBool) -> bool {
    let mut waited = 0u64;
    while waited < ms {
        if stopped.load(Ordering::Acquire) {
            return false;
        }
        let step = (ms - waited).min(25);
        thread::sleep(Duration::from_millis(step));
        waited += step;
    }
    !stopped.load(Ordering::Acquire)
}

fn read_exact_interruptible(
    reader: &mut dyn Read,
    expected: usize,
    stopped: &AtomicBool,
) -> io::Result<Vec<u8>> {
    let mut out = Vec::with_capacity(expected.min(PREFETCH_CHUNK_SIZE as usize));
    let mut scratch = [0u8; 32 * 1024];
    while out.len() < expected {
        if stopped.load(Ordering::Acquire) {
            return Err(io::Error::new(io::ErrorKind::Interrupted, "stopped"));
        }
        let want = (expected - out.len()).min(scratch.len());
        let n = reader.read(&mut scratch[..want])?;
        if n == 0 {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        out.extend_from_slice(&scratch[..n]);
    }
    Ok(out)
}

fn fetch_chunk_once(
    agent: &Agent,
    url: &str,
    start: u64,
    size: u64,
    known_len: u64,
    stopped: &AtomicBool,
) -> io::Result<(Vec<u8>, u64, Option<String>)> {
    if stopped.load(Ordering::Acquire) {
        return Err(io::Error::new(io::ErrorKind::Interrupted, "stopped"));
    }
    let last = if known_len > 0 {
        start.saturating_add(size - 1).min(known_len - 1)
    } else {
        start.saturating_add(size - 1)
    };
    let response = agent
        .get(url)
        .header("Range", format!("bytes={start}-{last}"))
        .call()
        .map_err(io::Error::other)?;
    let invalid = io::ErrorKind::InvalidData;
    let status = response.status();
    let content_type = response
        .headers()
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .map(str::to_owned);
    if status == 200 && start == 0 && known_len == 0 {
        // 兼容忽略 Range 的上游：在体积受控时一次性读入内存，避免触发 SystemPlayer 重启卡顿。
        let len = response
            .headers()
            .get("content-length")
            .and_then(|v| v.to_str().ok())
            .and_then(|s| s.parse::<u64>().ok())
            .filter(|&n| n > 0 && n <= MAX_FULL_200_BYTES)
            .ok_or(invalid)?;
        let mut reader = response.into_body().into_reader();
        let data = read_exact_interruptible(&mut reader, len as usize, stopped)?;
        return Ok((data, len, content_type));
    }
    if status != 206 {
        return Err(invalid.into());
    }
    let (r_start, r_end, len) = response
        .headers()
        .get("content-range")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.strip_prefix("bytes "))
        .and_then(|s| {
            let (range, len) = s.split_once('/')?;
            let (s0, s1) = range.split_once('-')?;
            Some((
                s0.parse::<u64>().ok()?,
                s1.parse::<u64>().ok()?,
                len.parse::<u64>().ok()?,
            ))
        })
        .ok_or(invalid)?;
    if r_start != start
        || r_end < r_start
        || r_end > last
        || r_end >= len
        || (known_len != 0 && known_len != len)
    {
        return Err(invalid.into());
    }
    let expected = (r_end - r_start + 1) as usize;
    let mut reader = response.into_body().into_reader();
    let data = read_exact_interruptible(&mut reader, expected, stopped)?;
    Ok((data, len, content_type))
}

fn fetch_chunk_with_retry(
    agent: &Agent,
    url: &str,
    start: u64,
    size: u64,
    known_len: u64,
    stopped: &AtomicBool,
) -> io::Result<(Vec<u8>, u64, Option<String>)> {
    let mut last_err = None;
    for attempt in 0..=MAX_FETCH_RETRIES {
        match fetch_chunk_once(agent, url, start, size, known_len, stopped) {
            Ok(res) => return Ok(res),
            Err(err) => {
                if err.kind() == io::ErrorKind::Interrupted || stopped.load(Ordering::Acquire) {
                    return Err(err);
                }
                last_err = Some(err);
                if attempt < MAX_FETCH_RETRIES {
                    let delay_ms = if attempt == 0 { 150 } else { 350 };
                    if !sleep_interruptible(delay_ms, stopped) {
                        return Err(io::Error::new(io::ErrorKind::Interrupted, "stopped"));
                    }
                }
            }
        }
    }
    Err(last_err.unwrap_or_else(|| io::Error::other("fetch failed")))
}

struct PrefetchState {
    desired: VecDeque<(u64, u64)>,
    in_flight: Option<u64>,
    ready: VecDeque<(u64, io::Result<Vec<u8>>)>,
    shutdown: bool,
}

struct Prefetcher {
    shared: Arc<(Mutex<PrefetchState>, Condvar)>,
}

impl Prefetcher {
    fn spawn(url: String, total_len: u64, stopped: Arc<AtomicBool>) -> Self {
        let shared = Arc::new((
            Mutex::new(PrefetchState {
                desired: VecDeque::with_capacity(PREFETCH_LOOKAHEAD),
                in_flight: None,
                ready: VecDeque::with_capacity(PREFETCH_LOOKAHEAD),
                shutdown: false,
            }),
            Condvar::new(),
        ));
        let worker_shared = shared.clone();
        let _ = thread::Builder::new()
            .name("coda-prefetch".into())
            .spawn(move || {
                crate::rt::promote_prefetch_thread();
                let agent = build_agent();
                let (lock, cvar) = &*worker_shared;
                loop {
                    let job = {
                        let Ok(mut st) = lock.lock() else { return };
                        while st.desired.is_empty()
                            && !st.shutdown
                            && !stopped.load(Ordering::Acquire)
                        {
                            let Ok(guard) = cvar.wait(st) else { return };
                            st = guard;
                        }
                        if st.shutdown || stopped.load(Ordering::Acquire) {
                            return;
                        }
                        let Some(req) = st.desired.pop_front() else { continue };
                        st.in_flight = Some(req.0);
                        req
                    };
                    let res = fetch_chunk_with_retry(
                        &agent,
                        &url,
                        job.0,
                        job.1,
                        total_len,
                        &stopped,
                    )
                    .map(|(data, _, _)| data);
                    let Ok(mut st) = lock.lock() else { return };
                    st.in_flight = None;
                    if !st.shutdown && !stopped.load(Ordering::Acquire) {
                        if let Some(pos) = st.ready.iter().position(|(s, _)| *s == job.0) {
                            st.ready.remove(pos);
                        }
                        while st.ready.len() >= PREFETCH_LOOKAHEAD {
                            st.ready.pop_front();
                        }
                        st.ready.push_back((job.0, res));
                    }
                    cvar.notify_all();
                }
            });
        Self { shared }
    }

    /// 维持最多 2 块向前预读窗口，及时淘汰已播放过的旧预读块并避免重复拉取。
    fn request_ahead(&self, first_start: u64, chunk_size: u64, total_len: u64) {
        let (lock, cvar) = &*self.shared;
        let Ok(mut st) = lock.lock() else { return };
        let window_end = first_start.saturating_add(chunk_size.saturating_mul(PREFETCH_LOOKAHEAD as u64));
        st.ready.retain(|(s, _)| *s >= first_start && *s < window_end);
        st.desired.retain(|(s, _)| *s >= first_start && *s < window_end);
        let mut added = false;
        for step in 0..PREFETCH_LOOKAHEAD {
            let start = first_start.saturating_add(chunk_size.saturating_mul(step as u64));
            if start >= total_len {
                break;
            }
            let already = st.ready.iter().any(|(s, _)| *s == start)
                || st.in_flight == Some(start)
                || st.desired.iter().any(|(s, _)| *s == start);
            if !already {
                st.desired.push_back((start, chunk_size));
                added = true;
            }
        }
        if added {
            cvar.notify_one();
        }
    }

    fn take_or_wait(&self, start: u64, stopped: &AtomicBool) -> Option<io::Result<Vec<u8>>> {
        let (lock, cvar) = &*self.shared;
        let Ok(mut st) = lock.lock() else { return None };
        loop {
            if stopped.load(Ordering::Acquire) {
                return Some(Err(io::Error::new(io::ErrorKind::Interrupted, "stopped")));
            }
            if let Some(pos) = st.ready.iter().position(|(s, _)| *s == start) {
                return st.ready.remove(pos).map(|(_, res)| res);
            }
            let pending = st.in_flight == Some(start)
                || st.desired.iter().any(|(s, _)| *s == start);
            if !pending {
                return None;
            }
            let Ok((guard, _)) = cvar.wait_timeout(st, Duration::from_millis(50)) else {
                return None;
            };
            st = guard;
        }
    }

    fn shutdown(&self) {
        let (lock, cvar) = &*self.shared;
        if let Ok(mut st) = lock.lock() {
            st.shutdown = true;
            st.desired.clear();
            cvar.notify_all();
        }
    }
}

struct TicketReader {
    agent: Agent,
    url: String,
    content_type: Option<String>,
    offset: u64,
    len: u64,
    head_chunk: Vec<u8>,
    chunk_start: u64,
    chunk: Vec<u8>,
    prefetch_chunk_size: u64,
    prefetcher: Option<Prefetcher>,
    failed: Arc<AtomicBool>,
    stopped: Arc<AtomicBool>,
}

impl TicketReader {
    fn open(url: &str, failed: Arc<AtomicBool>, stopped: Arc<AtomicBool>) -> io::Result<Self> {
        Self::open_with_sizes(url, FIRST_CHUNK_SIZE, PREFETCH_CHUNK_SIZE, failed, stopped)
    }

    fn open_with_sizes(
        url: &str,
        first_chunk_size: u64,
        prefetch_chunk_size: u64,
        failed: Arc<AtomicBool>,
        stopped: Arc<AtomicBool>,
    ) -> io::Result<Self> {
        if stopped.load(Ordering::Acquire) {
            return Err(io::Error::new(io::ErrorKind::Interrupted, "stopped"));
        }
        if !valid_ticket(url) {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let agent = build_agent();
        let (chunk, len, content_type) =
            fetch_chunk_with_retry(&agent, url, 0, first_chunk_size, 0, &stopped)?;
        // 仅在流大于首块时常驻 64KB 头部缓存，避免 MP4/M4A 扫描完尾部元数据后 seek(0) 再次触发网络回源。
        let head_chunk = if (chunk.len() as u64) < len && chunk.len() <= first_chunk_size as usize {
            chunk.clone()
        } else {
            Vec::new()
        };
        let prefetcher = if (chunk.len() as u64) < len && chunk.len() >= PREFETCH_MIN_BYTES {
            let pf = Prefetcher::spawn(url.to_owned(), len, stopped.clone());
            pf.request_ahead(chunk.len() as u64, prefetch_chunk_size, len);
            Some(pf)
        } else {
            None
        };
        Ok(Self {
            agent,
            url: url.to_owned(),
            content_type,
            offset: 0,
            len,
            head_chunk,
            chunk_start: 0,
            chunk,
            prefetch_chunk_size,
            prefetcher,
            failed,
            stopped,
        })
    }

    fn schedule_next_prefetch(&mut self) {
        let next_start = self.chunk_start.saturating_add(self.chunk.len() as u64);
        if next_start >= self.len || self.chunk.len() < PREFETCH_MIN_BYTES {
            return;
        }
        let pf = self
            .prefetcher
            .get_or_insert_with(|| Prefetcher::spawn(self.url.clone(), self.len, self.stopped.clone()));
        pf.request_ahead(next_start, self.prefetch_chunk_size, self.len);
    }

    fn ensure_chunk(&mut self) -> io::Result<()> {
        let chunk_end = self.chunk_start.saturating_add(self.chunk.len() as u64);
        if self.offset >= self.chunk_start && self.offset < chunk_end {
            return Ok(());
        }
        if self.offset < self.head_chunk.len() as u64 {
            return Ok(());
        }
        if let Some(pf) = self.prefetcher.as_ref() {
            if let Some(res) = pf.take_or_wait(self.offset, &self.stopped) {
                self.chunk = res?;
                self.chunk_start = self.offset;
                self.schedule_next_prefetch();
                return Ok(());
            }
        }
        let (data, _, _) = fetch_chunk_with_retry(
            &self.agent,
            &self.url,
            self.offset,
            self.prefetch_chunk_size,
            self.len,
            &self.stopped,
        )?;
        self.chunk = data;
        self.chunk_start = self.offset;
        self.schedule_next_prefetch();
        Ok(())
    }

    fn read_range(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.stopped.load(Ordering::Acquire) {
            return Err(io::Error::new(io::ErrorKind::Interrupted, "stopped"));
        }
        if buf.is_empty() || self.offset >= self.len {
            return Ok(0);
        }
        if self.offset < self.head_chunk.len() as u64 {
            let pos = self.offset as usize;
            let count = buf.len().min(self.head_chunk.len() - pos);
            buf[..count].copy_from_slice(&self.head_chunk[pos..pos + count]);
            self.offset += count as u64;
            return Ok(count);
        }
        self.ensure_chunk()?;
        let pos = (self.offset - self.chunk_start) as usize;
        let avail = self.chunk.len().saturating_sub(pos);
        if avail == 0 {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        let count = buf.len().min(avail);
        buf[..count].copy_from_slice(&self.chunk[pos..pos + count]);
        self.offset += count as u64;
        // 消费过半时提前补齐 2 块向前预读窗口，确保音频解码线程永不因网络切换块而同步阻塞。
        if self.offset.saturating_sub(self.chunk_start).saturating_mul(2) >= self.chunk.len() as u64 {
            self.schedule_next_prefetch();
        }
        Ok(count)
    }
}

impl Drop for TicketReader {
    fn drop(&mut self) {
        if let Some(pf) = self.prefetcher.take() {
            pf.shutdown();
        }
    }
}

impl Read for TicketReader {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let result = self.read_range(buf);
        if result.is_err() && !self.stopped.load(Ordering::Acquire) {
            self.failed.store(true, Ordering::Release);
        }
        result
    }
}

impl Seek for TicketReader {
    fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> {
        let target = match pos {
            SeekFrom::Start(v) => Some(v),
            SeekFrom::Current(delta) => self.offset.checked_add_signed(delta),
            SeekFrom::End(delta) => self.len.checked_add_signed(delta),
        }
        .ok_or(io::ErrorKind::InvalidInput)?;
        self.offset = target;
        Ok(self.offset)
    }
}

#[cfg(test)]
#[path = "input_tests.rs"]
mod tests;
