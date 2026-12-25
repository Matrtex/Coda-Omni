// 音频输入只接受本地文件或本机 Bridge 的限时票据，后台预读与短重试消除分段拉取卡顿。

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
const PREFETCH_CHUNK_SIZE: u64 = 1024 * 1024;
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
        (Box::new(remote), len)
    };
    let mut decoder = Decoder::builder().with_data(input).with_byte_len(length);
    if let Some(ext) = path.extension().and_then(|s| s.to_str()) {
        decoder = decoder.with_hint(ext);
    }
    decoder.build().map_err(|_| ())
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

fn build_agent() -> Agent {
    let config = Agent::config_builder()
        .proxy(None)
        .max_redirects(0)
        .timeout_connect(Some(Duration::from_secs(3)))
        .timeout_recv_response(Some(Duration::from_secs(8)))
        .timeout_per_read(Some(Duration::from_secs(8)))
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
) -> io::Result<(Vec<u8>, u64)> {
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
        return Ok((data, len));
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
    Ok((data, len))
}

fn fetch_chunk_with_retry(
    agent: &Agent,
    url: &str,
    start: u64,
    size: u64,
    known_len: u64,
    stopped: &AtomicBool,
) -> io::Result<(Vec<u8>, u64)> {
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
    desired: Option<(u64, u64)>,
    in_flight: Option<u64>,
    ready: Option<(u64, io::Result<Vec<u8>>)>,
    shutdown: bool,
}

struct Prefetcher {
    shared: Arc<(Mutex<PrefetchState>, Condvar)>,
}

impl Prefetcher {
    fn spawn(url: String, total_len: u64, stopped: Arc<AtomicBool>) -> Self {
        let shared = Arc::new((
            Mutex::new(PrefetchState {
                desired: None,
                in_flight: None,
                ready: None,
                shutdown: false,
            }),
            Condvar::new(),
        ));
        let worker_shared = shared.clone();
        let _ = thread::Builder::new()
            .name("coda-prefetch".into())
            .spawn(move || {
                let agent = build_agent();
                let (lock, cvar) = &*worker_shared;
                loop {
                    let job = {
                        let Ok(mut st) = lock.lock() else { return };
                        while st.desired.is_none() && !st.shutdown && !stopped.load(Ordering::Acquire) {
                            let Ok(guard) = cvar.wait(st) else { return };
                            st = guard;
                        }
                        if st.shutdown || stopped.load(Ordering::Acquire) {
                            return;
                        }
                        let req = st.desired.take().unwrap();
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
                    .map(|(data, _)| data);
                    let Ok(mut st) = lock.lock() else { return };
                    st.in_flight = None;
                    if !st.shutdown && !stopped.load(Ordering::Acquire) {
                        st.ready = Some((job.0, res));
                    }
                    cvar.notify_all();
                }
            });
        Self { shared }
    }

    fn request(&self, start: u64, size: u64) {
        let (lock, cvar) = &*self.shared;
        let Ok(mut st) = lock.lock() else { return };
        if st.ready.as_ref().is_some_and(|(s, _)| *s == start)
            || st.in_flight == Some(start)
            || st.desired.is_some_and(|(s, _)| s == start)
        {
            return;
        }
        st.desired = Some((start, size));
        cvar.notify_one();
    }

    fn take_or_wait(&self, start: u64, stopped: &AtomicBool) -> Option<io::Result<Vec<u8>>> {
        let (lock, cvar) = &*self.shared;
        let Ok(mut st) = lock.lock() else { return None };
        loop {
            if stopped.load(Ordering::Acquire) {
                return Some(Err(io::Error::new(io::ErrorKind::Interrupted, "stopped")));
            }
            if st.ready.as_ref().is_some_and(|(s, _)| *s == start) {
                return st.ready.take().map(|(_, res)| res);
            }
            if st.in_flight != Some(start) && st.desired.map(|(s, _)| s) != Some(start) {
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
            st.desired = None;
            cvar.notify_all();
        }
    }
}

struct TicketReader {
    agent: Agent,
    url: String,
    offset: u64,
    len: u64,
    chunk_start: u64,
    chunk: Vec<u8>,
    prefetcher: Option<Prefetcher>,
    failed: Arc<AtomicBool>,
    stopped: Arc<AtomicBool>,
}

impl TicketReader {
    fn open(url: &str, failed: Arc<AtomicBool>, stopped: Arc<AtomicBool>) -> io::Result<Self> {
        if stopped.load(Ordering::Acquire) {
            return Err(io::Error::new(io::ErrorKind::Interrupted, "stopped"));
        }
        if !valid_ticket(url) {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let agent = build_agent();
        let (chunk, len) = fetch_chunk_with_retry(&agent, url, 0, FIRST_CHUNK_SIZE, 0, &stopped)?;
        let prefetcher = if (chunk.len() as u64) < len && chunk.len() >= PREFETCH_MIN_BYTES {
            let pf = Prefetcher::spawn(url.to_owned(), len, stopped.clone());
            pf.request(chunk.len() as u64, PREFETCH_CHUNK_SIZE);
            Some(pf)
        } else {
            None
        };
        Ok(Self {
            agent,
            url: url.to_owned(),
            offset: 0,
            len,
            chunk_start: 0,
            chunk,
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
        pf.request(next_start, PREFETCH_CHUNK_SIZE);
    }

    fn ensure_chunk(&mut self) -> io::Result<()> {
        let chunk_end = self.chunk_start.saturating_add(self.chunk.len() as u64);
        if self.offset >= self.chunk_start && self.offset < chunk_end {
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
        let (data, _) = fetch_chunk_with_retry(
            &self.agent,
            &self.url,
            self.offset,
            PREFETCH_CHUNK_SIZE,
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
        self.ensure_chunk()?;
        let pos = (self.offset - self.chunk_start) as usize;
        let avail = self.chunk.len().saturating_sub(pos);
        if avail == 0 {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        let count = buf.len().min(avail);
        buf[..count].copy_from_slice(&self.chunk[pos..pos + count]);
        self.offset += count as u64;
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
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Write};
    use std::net::TcpListener;

    const TICKET: &str = "0123456789abcdef0123456789abcdef";

    #[test]
    fn rejects_external_urls_and_malformed_tickets() {
        let url = format!("http://127.0.0.1:4318/api/proxy/audio?ticket={TICKET}");
        assert!(valid_ticket(&url));
        for bad in ["127.0.0.2", "127.0.0.1@other", "localhost", "example.org"] {
            assert!(!valid_ticket(&url.replace("127.0.0.1", bad)));
        }
        assert!(!valid_ticket(&format!("{url}&url=other")));
        assert!(!valid_ticket(&url.replace(":4318", ":0")));
        assert!(!valid_ticket(&url.replace("ticket=", "url=")));
    }

    #[test]
    fn reads_and_seeks_using_validated_partial_content() {
        let server = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!(
            "http://{}/api/proxy/audio?ticket={TICKET}",
            server.local_addr().unwrap()
        );
        let peer = std::thread::spawn(move || {
            for start in [0usize, 6] {
                let (mut stream, _) = server.accept().unwrap();
                let lines: Vec<_> = BufReader::new(&stream)
                    .lines()
                    .map_while(Result::ok)
                    .take_while(|line| !line.is_empty())
                    .collect();
                assert!(lines.iter().any(|line| line
                    .to_lowercase()
                    .starts_with(&format!("range: bytes={start}-"))));
                let end = start + 3;
                let data = &"0123456789"[start..=end];
                write!(stream, "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes {start}-{end}/10\r\nContent-Length: 4\r\nConnection: close\r\n\r\n{data}").unwrap();
            }
        });
        let mut reader = TicketReader::open(&url, Arc::default(), Arc::default()).unwrap();
        let mut buf = [0u8; 4];
        reader.read_exact(&mut buf).unwrap();
        assert_eq!(&buf, b"0123");
        assert!(reader.seek(SeekFrom::Current(-5)).is_err());
        reader.seek(SeekFrom::End(-4)).unwrap();
        reader.read_exact(&mut buf).unwrap();
        assert_eq!(&buf, b"6789");
        assert_eq!(reader.read(&mut buf).unwrap(), 0);
        peer.join().unwrap();
    }

    #[test]
    fn prefetches_next_chunk_and_retries_transient_errors() {
        let server = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!(
            "http://{}/api/proxy/audio?ticket={TICKET}",
            server.local_addr().unwrap()
        );
        let payload: Vec<u8> = (0..(96 * 1024)).map(|i| (i % 251) as u8).collect();
        let expected = payload.clone();
        let peer = std::thread::spawn(move || {
            let mut second_failed_once = false;
            loop {
                let (mut stream, _) = server.accept().unwrap();
                let lines: Vec<_> = BufReader::new(&stream)
                    .lines()
                    .map_while(Result::ok)
                    .take_while(|line| !line.is_empty())
                    .collect();
                let range_line = lines
                    .iter()
                    .find(|l| l.to_ascii_lowercase().starts_with("range: bytes="))
                    .cloned()
                    .unwrap();
                let span = range_line.split('=').nth(1).unwrap().trim();
                let (s0, s1) = span.split_once('-').unwrap();
                let start: usize = s0.parse().unwrap();
                let req_end: usize = s1.parse().unwrap();
                if start >= 64 * 1024 && !second_failed_once {
                    second_failed_once = true;
                    let _ = write!(stream, "HTTP/1.1 502 Bad Gateway\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
                    continue;
                }
                let end = req_end.min(payload.len() - 1);
                let slice = &payload[start..=end];
                write!(
                    stream,
                    "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes {start}-{end}/{}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    payload.len(),
                    slice.len()
                )
                .unwrap();
                stream.write_all(slice).unwrap();
                if end + 1 >= payload.len() {
                    break;
                }
            }
        });
        let failed = Arc::new(AtomicBool::new(false));
        let mut reader = TicketReader::open(&url, failed.clone(), Arc::default()).unwrap();
        let mut got = Vec::new();
        reader.read_to_end(&mut got).unwrap();
        assert_eq!(got, expected);
        assert!(!failed.load(Ordering::Acquire));
        peer.join().unwrap();
    }
}
