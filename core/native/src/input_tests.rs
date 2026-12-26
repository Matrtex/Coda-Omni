// 音频票据读取器、2 块向前预读窗口与瞬时网络重试单元测试。

use super::*;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::sync::atomic::AtomicUsize;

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

#[test]
fn prefetcher_buffers_two_chunks_ahead_before_crossing_boundary() {
    let server = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!(
        "http://{}/api/proxy/audio?ticket={TICKET}",
        server.local_addr().unwrap()
    );
    let chunk_size = 32 * 1024usize;
    let payload: Vec<u8> = (0..(chunk_size * 4)).map(|i| (i % 199) as u8).collect();
    let expected = payload.clone();
    let fetched_chunks = Arc::new(AtomicUsize::new(0));
    let fetched_bg = fetched_chunks.clone();
    let peer = std::thread::spawn(move || {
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
            fetched_bg.fetch_add(1, Ordering::AcqRel);
            if end + 1 >= payload.len() {
                break;
            }
        }
    });
    let mut reader = TicketReader::open_with_sizes(
        &url,
        chunk_size as u64,
        chunk_size as u64,
        Arc::default(),
        Arc::default(),
    )
    .unwrap();
    // 刚打开并读取首块前一半之前，后台 2 块向前预读即应把第 2 块与第 3 块都预热完毕（总计 >= 3 块）。
    let deadline = std::time::Instant::now() + Duration::from_secs(2);
    while fetched_chunks.load(Ordering::Acquire) < 3 && std::time::Instant::now() < deadline {
        thread::sleep(Duration::from_millis(10));
    }
    assert!(
        fetched_chunks.load(Ordering::Acquire) >= 3,
        "2 块向前预读应在跨块前完成预热，实际={}",
        fetched_chunks.load(Ordering::Acquire)
    );
    let mut got = Vec::new();
    reader.read_to_end(&mut got).unwrap();
    assert_eq!(got, expected);
    peer.join().unwrap();
}
