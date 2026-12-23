// 音频输入只接受本地文件或本机 Bridge 的限时票据，网络读取仅在解码线程发生。

use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use rodio::Decoder;
use ureq::Agent;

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

struct TicketReader {
    agent: Agent,
    url: String,
    offset: u64,
    len: u64,
    body: Option<ureq::BodyReader<'static>>,
    remaining: u64,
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
        let config = Agent::config_builder()
            .proxy(None)
            .max_redirects(0)
            .timeout_connect(Some(Duration::from_secs(3)))
            .timeout_recv_response(Some(Duration::from_secs(5)))
            .timeout_per_read(Some(Duration::from_secs(5)))
            .build();
        let mut input = Self {
            agent: Agent::new_with_config(config),
            url: url.to_owned(),
            offset: 0,
            len: 0,
            body: None,
            remaining: 0,
            failed,
            stopped,
        };
        input.fill(64 * 1024)?;
        Ok(input)
    }

    // 首块偏小以缩短首播等待，随后分段拉取以便长时间暂停后仍能继续播放。
    fn fill(&mut self, size: u64) -> io::Result<()> {
        if self.stopped.load(Ordering::Acquire) {
            return Err(io::Error::new(io::ErrorKind::Interrupted, "stopped"));
        }
        let last = self.offset.saturating_add(size - 1);
        let response = self
            .agent
            .get(&self.url)
            .header("Range", format!("bytes={}-{last}", self.offset))
            .call()
            .map_err(io::Error::other)?;
        let invalid = io::ErrorKind::InvalidData;
        if response.status() != 206 {
            return Err(invalid.into());
        }
        let (start, end, len) = response
            .headers()
            .get("content-range")
            .and_then(|v| v.to_str().ok())
            .and_then(|s| s.strip_prefix("bytes "))
            .and_then(|s| {
                let (range, len) = s.split_once('/')?;
                let (start, end) = range.split_once('-')?;
                Some((
                    start.parse::<u64>().ok()?,
                    end.parse::<u64>().ok()?,
                    len.parse::<u64>().ok()?,
                ))
            })
            .ok_or(invalid)?;
        if start != self.offset
            || end < start
            || end > last
            || end >= len
            || (self.len != 0 && self.len != len)
        {
            return Err(invalid.into());
        }
        self.body = Some(response.into_body().into_reader());
        self.remaining = end - start + 1;
        self.len = len;
        Ok(())
    }

    fn read_range(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.stopped.load(Ordering::Acquire) {
            self.body = None;
            self.remaining = 0;
            return Err(io::Error::new(io::ErrorKind::Interrupted, "stopped"));
        }
        if buf.is_empty() || self.offset >= self.len {
            return Ok(0);
        }
        if self.remaining == 0 {
            self.fill(1024 * 1024)?;
        }
        let limit = buf.len().min(self.remaining as usize);
        let body = self.body.as_mut().ok_or(io::ErrorKind::UnexpectedEof)?;
        let count = body.read(&mut buf[..limit])?;
        if count == 0 {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        self.remaining -= count as u64;
        self.offset += count as u64;
        Ok(count)
    }
}

impl Read for TicketReader {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let result = self.read_range(buf);
        if result.is_err() {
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
        if target != self.offset {
            self.body = None;
            self.remaining = 0;
            self.offset = target;
        }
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
}
