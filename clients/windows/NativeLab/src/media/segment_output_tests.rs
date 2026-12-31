// 静音运行真实设备回调，验证分片接续、跨片定位与原生句柄销毁后的票据撤销。
use super::*;
use std::{
    io::{BufRead, BufReader, Write},
    net::TcpListener,
    sync::mpsc,
};

const AUDIO: &[u8] = include_bytes!("../../../../../core/test/fixtures/segments.mp4");
const CUTS: [usize; 7] = [0, 729, 6932, 13242, 19565, 25970, 26257];

#[test]
#[ignore = "需要默认音频输出设备，测试播放器始终静音"]
fn muted_segmented_device_playback() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!(
        "http://{}/api/proxy/stream/0123456789abcdef0123456789abcdef/index.m3u8",
        listener.local_addr().unwrap()
    );
    let (tx, rx) = mpsc::channel();
    let peer = thread::spawn(move || {
        let mut requests = Vec::new();
        for stream in listener.incoming() {
            let mut socket = stream.unwrap();
            let mut request = String::new();
            BufReader::new(&socket).read_line(&mut request).unwrap();
            if request.starts_with("DELETE ") {
                let _ = socket.write_all(b"HTTP/1.1 204 No Content\r\nConnection: close\r\n\r\n");
                tx.send(requests).unwrap();
                break;
            }
            let name = request
                .split_whitespace()
                .nth(1)
                .unwrap()
                .rsplit('/')
                .next()
                .unwrap();
            let playlist = format!(
                "#EXTM3U\n{}#EXTINF:0.010666667,\n#EXT-X-ENDLIST\n",
                "#EXTINF:1.002666667,\n".repeat(4)
            );
            let bytes = match name {
                "index.m3u8" => playlist.as_bytes(),
                "init.mp4" => &AUDIO[..CUTS[1]],
                part => {
                    let i: usize = part.trim_end_matches(".m4s").parse().unwrap();
                    requests.push(i);
                    &AUDIO[CUTS[i + 1]..CUTS[i + 2]]
                }
            };
            write!(
                socket,
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                bytes.len()
            )
            .unwrap();
            socket.write_all(bytes).unwrap();
        }
    });
    // 模拟控制面与首片到达前 150 毫秒的真实解析窗口，独立记录收到票据后的延迟。
    #[cfg(debug_assertions)]
    coda_native::segments::timing::begin();
    Player::prime_output();
    thread::sleep(Duration::from_millis(150));
    let start = Instant::now();
    let mut output = Output::open(&url).unwrap();
    let wait = |out: &mut Output, target: u64| {
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let s = out.snapshot().unwrap();
            assert!(s.state != FAILED && Instant::now() < deadline, "{s:?}");
            if s.state == READY && s.position_ms >= target {
                assert_eq!(s.duration_ms, 4021);
                break;
            }
            thread::sleep(Duration::from_millis(1));
        }
    };
    wait(&mut output, 1);
    eprintln!("首个设备回调已消费音频 {:?}", start.elapsed());
    wait(&mut output, 1100);
    output.set_paused(true);
    output.seek(3300);
    wait(&mut output, 3300);
    assert_eq!(output.snapshot().unwrap().position_ms, 3300);
    output.set_paused(false);
    wait(&mut output, 3450);
    drop(output);
    let requests = rx.recv_timeout(Duration::from_secs(3)).unwrap();
    assert!(
        requests.starts_with(&[0, 1]) && requests.contains(&3),
        "{requests:?}"
    );
    peer.join().unwrap();
}
