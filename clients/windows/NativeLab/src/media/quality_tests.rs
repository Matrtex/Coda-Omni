// 用回环 HTTP 和临时静音 WAV 验证双播放器交接，不连接插件、外部网络或真实曲库。

use super::restore_tests::online_item;
use super::*;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{atomic::AtomicBool, Arc};
use std::thread::{self, JoinHandle};
use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED};

const FULL: &str = "000102030405060708090a0b0c0d0e0f";
const RANGE: &str = "111102030405060708090a0b0c0d0e0f";
const BAD: &str = "222202030405060708090a0b0c0d0e0f";

pub(super) struct Server {
    pub full: String,
    range: String,
    bad: String,
    requests: Arc<AtomicUsize>,
    stop: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
}

impl Server {
    pub(super) fn new() -> Self {
        Self::start(false)
    }

    pub(super) fn missing_length() -> Self {
        Self::start(true)
    }

    fn start(omit_length: bool) -> Self {
        let dir = Fixture::new();
        let bytes = fs::read(dir.wav_seconds("静音", 16)).unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let address = listener.local_addr().unwrap();
        let url = |ticket| format!("http://{address}/api/proxy/audio?ticket={ticket}");
        let stop = Arc::new(AtomicBool::new(false));
        let done = stop.clone();
        let requests = Arc::new(AtomicUsize::new(0));
        let calls = requests.clone();
        let worker = thread::spawn(move || {
            while !done.load(Ordering::Acquire) {
                let Ok((client, _)) = listener.accept() else {
                    thread::sleep(Duration::from_millis(3));
                    continue;
                };
                calls.fetch_add(1, Ordering::Relaxed);
                let _ = serve(client, &bytes, omit_length);
            }
        });
        unsafe {
            CoInitializeEx(None, COINIT_MULTITHREADED).ok().unwrap();
        }
        Self {
            full: url(FULL),
            range: url(RANGE),
            bad: url(BAD),
            stop,
            requests,
            worker: Some(worker),
        }
    }

    pub(super) fn count(&self) -> usize {
        self.requests.load(Ordering::Relaxed)
    }

    fn playing(&self) -> Media {
        let mut m = Media::default();
        m.set_volume(0.);
        m.play_stream(
            "4:demo:123",
            online_item("静音"),
            &self.range,
            "[00:00]测试行",
        )
        .unwrap();
        wait(&mut m, |m| m.position > 0.1 && !m.lyrics.is_empty());
        assert!(m.started && m.playing && matches!(m.player, Some(Output::Native(..))));
        m
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        self.worker.take().unwrap().join().unwrap();
        unsafe { CoUninitialize() };
    }
}

fn serve(mut client: TcpStream, bytes: &[u8], omit_length: bool) -> std::io::Result<()> {
    client.set_nonblocking(false)?;
    client.set_read_timeout(Some(Duration::from_millis(400)))?;
    client.set_write_timeout(Some(Duration::from_millis(400)))?;
    let mut buf = [0u8; 4096];
    let n = client.read(&mut buf)?;
    let raw = String::from_utf8_lossy(&buf[..n]).to_ascii_lowercase();
    let Some(path) = raw.lines().next() else {
        return Ok(());
    };
    if !path.contains(FULL) && !path.contains(RANGE) {
        return client.write_all(
            b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
        );
    }
    if omit_length {
        // 不提供 Content-Length，以连接关闭标记结束，原生解码不能安全地全量读取。
        client.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: audio/wav\r\nConnection: close\r\n\r\n")?;
        return client.write_all(bytes);
    }
    let mut body = bytes;
    let span = raw
        .lines()
        .find_map(|s| s.strip_prefix("range: bytes="))
        .and_then(|s| s.split_once('-'));
    if let Some((a, b)) = span.filter(|_| path.contains(RANGE)) {
        let start = a.parse::<usize>().unwrap_or(0);
        let end = b
            .parse::<usize>()
            .unwrap_or(bytes.len() - 1)
            .min(bytes.len() - 1);
        let Some(slice) = bytes.get(start..=end) else {
            return client
                .write_all(b"HTTP/1.1 416 Range Not Satisfiable\r\nConnection: close\r\n\r\n");
        };
        body = slice;
        write!(client,"HTTP/1.1 206 Partial Content\r\nContent-Range: bytes {start}-{end}/{}\r\nAccept-Ranges: bytes\r\n",bytes.len())?;
    } else {
        client.write_all(b"HTTP/1.1 200 OK\r\n")?;
    }
    write!(
        client,
        "Content-Type: audio/wav\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    )?;
    if !path.starts_with("head ") {
        client.write_all(body)?;
    }
    Ok(())
}

#[test]
#[ignore = "需要配套 Bridge 和 Windows 音频设备，使用临时代理与静音 WAV"]
fn lx_import_to_native_playback() {
    use crate::online::tests::{drain, lx};
    let server = Server::new();
    let port = server.range.split('/').nth(2).unwrap().split(':').nth(1).unwrap().parse().unwrap();
    let (_temp, mut online) = lx::setup(Some(port));
    online.search("离线测试");
    drain(&mut online);
    let mut m = crate::model::Model::new();
    m.online = online;
    m.media.set_volume(0.);
    let i = m.prepare_catalog_song(m.online.songs[0].clone());
    m.media.play(i);
    m.dispatch_pending_stream();
    drain(&mut m.online);
    let playback = m.online.take_playback().expect("LX 解析应成功");
    assert!(playback.lx && playback.quality == "lossless");
    m.accept_resolution(playback);
    wait(&mut m.media, |m| m.is_playback_started() && m.position > 0.25);
    assert!(matches!(m.media.player,Some(Output::Native(..))));
    assert!(server.count() > 0 && m.shell.pending_cache.is_none());
    eprintln!("LX 静音 WAV 实播进度 {} ms，代理请求 {} 次", m.media.position * 1000.,server.count());
}

#[test]
fn no_active_player_or_local_stream_cannot_queue_a_switch() {
    let mut m = Media::default();
    m.switch_quality(
        "http://127.0.0.1:1/api/proxy/audio?ticket=000102030405060708090a0b0c0d0e0f",
        "无损".into(),
    );
    assert!(m.quality_switch.is_none() && m.take_quality().is_none());
    let i = m.prepare_stream("4:demo:123", online_item("待播放"));
    m.play(i);
    m.switch_quality("file:///invalid", "未选择".into());
    assert!(m.quality_switch.is_none() && m.take_quality().is_none());
    assert_eq!(m.take_pending_stream(), Some(i));
}

#[test]
fn quality_reseek_handles_remote_drift_without_looping_and_resyncs_user_seek() {
    // 首次 READY 必须触发定位；普通远端 Range 耗时漂移（如 350ms）直接交接不死循环。
    assert!(quality::should_reseek_candidate(None, 0, 30_000, 0));
    assert!(!quality::should_reseek_candidate(Some(30_000), 30_050, 30_400, 0));
    // 预解码期间用户大幅拖动进度条（>800ms）允许重定位一次，之后收敛交接。
    assert!(quality::should_reseek_candidate(Some(30_000), 30_050, 45_000, 0));
    assert!(!quality::should_reseek_candidate(Some(45_000), 45_050, 46_200, 1));
}

#[test]
#[ignore = "使用回环票据与临时全零 WAV 验证过渡期暂停、恢复和实际输出时钟"]
fn resumed_ticket_opens_only_the_last_track_and_obeys_pause_before_ready() {
    use crate::model::{Action, Model};
    use crate::online::{Playback, Song};
    let server = Server::new();
    let mut m = Model::new();
    m.media.set_volume(0.);
    for id in ["first", "second"] {
        let mut song = Song::default();
        song.source = "demo".into();
        song.id = id.into();
        let i = m.prepare_catalog_song(song);
        m.media.enqueue(i);
    }
    let ticket = |song| Playback {
        song,
        url: server.range.clone(),
        lrc: String::new(),
        quality: String::new(),
        quality_label: String::new(),
        actual_quality: String::new(),
        is_preview: false,
        lx: false,
        switching: false,
        options: Vec::new(),
    };
    m.click(Action::Step(1));
    m.dispatch_pending_stream();
    m.click(Action::Toggle);
    m.accept_resolution(ticket(m.shell.streams[&1].clone()));
    assert!(!m.playing() && m.media.player.is_none() && server.count() == 0);
    m.click(Action::Toggle);
    m.dispatch_pending_stream();
    m.accept_resolution(ticket(m.shell.streams[&1].clone()));
    assert!(m.playing() && m.media.player.is_some());
    m.click(Action::Toggle);
    wait(&mut m.media, |media| media.position_synced_at.is_some());
    assert!(!m.playing() && m.media.history.is_empty());
    let paused = m.media.position;
    thread::sleep(Duration::from_millis(120));
    m.media.poll();
    assert_eq!(m.media.position, paused);
    m.click(Action::Toggle);
    wait(&mut m.media, |media| media.position > paused + 0.1);
    assert!(m.playing() && m.media.is_playback_started());
    assert_eq!(m.media.history, [1]);
}

#[test]
#[ignore = "回环 HTTP 与本机静音设备，验证 206 和 200 的音质切换"]
fn switch_waits_for_pcm_keeps_latest_seek_pause_and_records() {
    let server = Server::new();
    let mut m = server.playing();
    m.listened = Duration::from_secs(6);
    m.switch_quality(&server.range, "无损".into());
    assert!(m.quality_switch.is_some() && m.take_quality().is_none());
    assert!(m.playing && m.player.is_some());
    // 已就绪、正在核对首段音频帧，此时暂停并拖动也应以最后一次请求为准。
    wait(&mut m, |m| {
        m.quality_switch
            .as_ref()
            .is_some_and(|s| s.target.is_some())
    });
    assert!(m.take_quality().is_none());
    m.toggle();
    m.seek(2.3);
    wait(&mut m, |m| m.quality_switch.is_none());
    assert_eq!(m.take_quality().as_deref(), Some("无损"), "{}", m.status);
    assert!(m.take_quality().is_none());
    assert!(!m.playing && (m.position - 2.3).abs() < 0.05);
    thread::sleep(Duration::from_millis(85));
    m.poll();
    assert!((m.position - 2.3).abs() < 0.05);
    assert!(m.records.is_empty() && m.listened >= Duration::from_secs(6));
    assert_eq!(m.history, [0]);
    assert_eq!(m.lyrics[0].1, "测试行");
    m.switch_quality(&server.full, "普通".into());
    m.toggle();
    m.seek(3.2);
    wait(&mut m, |m| m.quality_switch.is_none());
    assert_eq!(m.take_quality().as_deref(), Some("普通"), "{}", m.status);
    // 这段静音 WAV 有明确长度且小于全量读取上限，HTTP 200 仍应走原生解码。
    assert!(matches!(m.player, Some(Output::Native(..))));
    assert!(m.playing && m.position >= 3.19 && m.records.is_empty());
    let position = m.position;
    wait(&mut m, |m| m.position > position + 0.08);
    assert_eq!(m.history, [0]);
    assert_eq!(m.volume(), 0.);
}

#[test]
#[ignore = "回环 HTTP 与本机静音设备，验证失败、取消与过期保护"]
fn failures_and_cancellation_cannot_restart_or_discard_original_output() {
    let server = Server::new();
    let mut m = server.playing();
    let t = m.position;
    m.switch_quality("file:///invalid", "非法地址".into());
    assert!(m.quality_switch.is_none() && m.take_quality().is_none());
    m.switch_quality(&server.bad, "坏流".into());
    wait(&mut m, |m| m.quality_switch.is_none());
    assert!(m.take_quality().is_none() && m.playing);
    assert!(m.status.contains("切换失败"));
    wait(&mut m, |m| m.position > t + 0.1);
    assert!(matches!(m.player, Some(Output::Native(..))));
    m.switch_quality(&server.full, "过期".into());
    m.switch_quality(&server.range, "最新".into());
    wait(&mut m, |m| m.quality_switch.is_none());
    assert_eq!(m.take_quality().as_deref(), Some("最新"));
    m.switch_quality(&server.range, "取消".into());
    m.cancel_quality();
    assert!(m.quality_switch.is_none() && m.playing);
    m.switch_quality(&server.range, "睡眠".into());
    m.set_sleep(1);
    m.sleep = Some(Instant::now());
    m.poll();
    assert!(m.quality_switch.is_none() && !m.playing && m.take_quality().is_none());
    m.switch_quality(&server.range, "暂停来源".into());
    m.suspend_streams(&[0]);
    assert!(m.player.is_none() && m.quality_switch.is_none());
    assert!(!m.playing && m.take_quality().is_none());
    m.toggle();
    assert_eq!(m.take_pending_stream(), Some(0));
}

#[test]
#[ignore = "回环 HTTP 与本机静音设备，验证切歌会终止已经就绪的换流"]
fn stepping_after_candidate_ready_never_restores_previous_track() {
    let server = Server::new();
    let mut m = server.playing();
    let new_track = m.prepare_stream("4:demo:456", online_item("下一首"));
    m.enqueue(new_track);
    m.switch_quality(&server.range, "旧曲音质".into());
    wait(&mut m, |m| {
        m.quality_switch
            .as_ref()
            .is_some_and(|s| s.target.is_some())
    });
    m.step(1);
    assert!(m.quality_switch.is_none() && m.take_quality().is_none());
    assert_eq!(m.take_pending_stream(), Some(new_track));
    thread::sleep(Duration::from_millis(80));
    m.poll();
    assert_eq!(m.current, new_track);
    assert!(m.waiting_for_stream() && m.take_quality().is_none());
    assert_eq!(m.history, [0]);
}
