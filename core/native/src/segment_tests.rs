// 合成的 48 kHz 单声道测试信号，分五片按需返回并与整文件逐样本比较。
use super::*;
use std::{
    io::{BufRead, BufReader, Write},
    net::TcpListener,
    time::Instant,
};

const AUDIO: &[u8] = include_bytes!("../../test/fixtures/segments.mp4");
const CUTS: [usize; 7] = [0, 729, 6932, 13242, 19565, 25970, 26257];

#[test]
fn continuous_decode_and_random_seek() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!(
        "http://{}/api/proxy/stream/0123456789abcdef0123456789abcdef/index.m3u8",
        listener.local_addr().unwrap()
    );
    assert!(base(&url).is_some());
    assert!(base(&format!("{url}?x")).is_none());
    let log = Arc::new(Mutex::new(Vec::new()));
    let requests = log.clone();
    let peer = std::thread::spawn(move || {
        for conn in listener.incoming() {
            let mut socket = conn.unwrap();
            let req = BufReader::new(&socket)
                .lines()
                .map_while(Result::ok)
                .take_while(|l| !l.is_empty())
                .next()
                .unwrap();
            if req.starts_with("DELETE") {
                let _ = socket.write_all(b"HTTP/1.1 204 No Content\r\nConnection: close\r\n\r\n");
                break;
            }
            let name = req
                .split_whitespace()
                .nth(1)
                .unwrap()
                .rsplit('/')
                .next()
                .unwrap();
            let data = match name {
                "index.m3u8" if requests.lock().unwrap().is_empty() => format!(
                    "#EXTM3U\n#CODA-REMEASURE:1\n#EXTINF:1.002666667,\n{}#EXTINF:0.01,\n#EXT-X-ENDLIST\n",
                    "#EXTINF:1.00,\n".repeat(3)
                ).into_bytes(),
                "index.m3u8" => format!(
                    "#EXTM3U\n#CODA-REMEASURE:1\n{}#EXTINF:0.010666667,\n#EXT-X-ENDLIST\n",
                    "#EXTINF:1.002666667,\n".repeat(4)
                )
                .into_bytes(),
                "init.mp4" => AUDIO[..CUTS[1]].to_vec(),
                _ => {
                    let i = name.trim_end_matches(".m4s").parse::<usize>().unwrap();
                    requests.lock().unwrap().push(i);
                    AUDIO[CUTS[i + 1]..CUTS[i + 2]].to_vec()
                }
            };
            write!(
                socket,
                "HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Length: {}\r\n\r\n",
                data.len()
            )
            .unwrap();
            socket.write_all(&data).unwrap();
        }
    });
    let expected: Vec<_> = Decoder::builder()
        .with_data(Cursor::new(AUDIO))
        .with_byte_len(AUDIO.len() as u64)
        .with_hint("m4a")
        .build()
        .unwrap()
        .collect();
    let begin = Instant::now();
    let mut source = Segmented::open(&url, Arc::default()).unwrap();
    assert_eq!(source.total_duration().unwrap().as_millis(), 4012);
    let mut pcm: Vec<_> = source.by_ref().take(1024).collect();
    eprintln!("首包解码 {:?}", begin.elapsed());
    assert_eq!(*log.lock().unwrap(), [0]);
    pcm.extend(source.by_ref());
    assert_eq!(source.plan.state.failure.get(), None);
    assert!(source.plan.state.measured_end.load(Ordering::Acquire));
    assert_eq!(pcm.len(), 193024 + 512);
    assert!(pcm.len() > 190000);
    assert_eq!(pcm.len(), expected.len());
    assert!(pcm.iter().zip(&expected).all(|(a, b)| a == b));
    source.try_seek(Duration::from_millis(3004)).unwrap();
    assert_eq!(source.total_duration().unwrap().as_millis(), 4021);
    assert_eq!(log.lock().unwrap()[5], 2);
    let before = log.lock().unwrap().len();
    source.try_seek(Duration::from_millis(3300)).unwrap();
    let after: Vec<_> = source.by_ref().take(2048).collect();
    assert_eq!(log.lock().unwrap()[before..], [3]);
    assert_eq!(after.len(), 2048);
    let err = after
        .iter()
        .zip(&expected[158400..])
        .map(|(a, b)| (a - b).abs())
        .sum::<f32>()
        / 2048.;
    assert!(err < 0.005, "定位偏差 {err}");
    let player = crate::audio::Player::prepare(&url, 1.).unwrap();
    drop(player);
    peer.join().unwrap();
}

#[test]
fn wrapped_read_timeout_is_distinct_from_truncation() {
    let timeout = ureq::Error::Timeout(ureq::Timeout::PerRead).into_io();
    assert_eq!(body_reason(timeout), Reason::Timeout);
    assert_eq!(body_reason(io::ErrorKind::TimedOut.into()), Reason::Timeout);
    assert_eq!(body_reason(io::ErrorKind::UnexpectedEof.into()), Reason::ShortRead);
}
