// 离线插件只返回虚构试听回执，实际播放器仅打开本地自制静音采样。
use crate::{
    media::{audio_cache::cache_key, AudioCache, Track},
    model::{Action, Model},
    online::{
        engine,
        tests::{
            drain,
            platform_ui::{capture, model, run, tap},
            zip, TempDir,
        },
        Song,
    },
    shell::Cmd,
    view::Scene,
};
use serde_json::json;
use std::{
    fs,
    path::PathBuf,
    time::{Duration, Instant},
};
use windows::core::Result as WinResult;

fn silence(path: &std::path::Path) {
    let size = 30u32 * 16000;
    let mut wav = b"RIFF".to_vec();
    wav.extend((size + 36).to_le_bytes());
    wav.extend(b"WAVEfmt ");
    wav.extend(16u32.to_le_bytes());
    wav.extend([1, 0, 1, 0]);
    wav.extend(8000u32.to_le_bytes());
    wav.extend(16000u32.to_le_bytes());
    wav.extend([2, 0, 16, 0]);
    wav.extend(b"data");
    wav.extend(size.to_le_bytes());
    wav.resize(44 + size as usize, 0);
    fs::write(path, wav).unwrap();
}

fn setup() -> (TempDir, Model, Song, usize) {
    let (temp, mut m) = model();
    let file = temp.0.join("sample.codaplugin");
    let manifest = json!({"coda":1,"id":"sample","name":"离线平台","version":"1.0.0",
        "main":"main.js","sources":[{"id":"sample","name":"离线平台","profile":{
        "supportsQualitySwitch":true,"qualities":[
            {"id":"studio","label":"录音室","requiresVip":true},
            {"id":"higher","label":"标准"}]}}]})
    .to_string();
    let script = br#"
module.exports.activate = c => c.sources.register({
 id:'sample',capabilities:{
 'lyrics@1':{getLyrics:()=>({lrc:'[00:00]offline'})},
 'coda.comments@1':{getComments:()=>({comments:[]})},
 'playback.audio@1':{
  getAudioSource: (s,quality) => ({quality,isTrial:true,url:'https://example.invalid/unused'}),
  getTrackQualities: () => ({supportsQualitySwitch:true,qualities:[{id:'higher',label:'Standard'},{id:'studio',label:'Studio',requiresVip:true}]})
 }}});
"#;
    fs::write(
        &file,
        zip(&[("plugin.json", manifest.as_bytes()), ("main.js", script)]),
    )
    .unwrap();
    m.online.accept();
    m.online.import(file);
    drain(&mut m.online);
    let mut song = Song::default();
    song.source = "sample".into();
    song.id = "1".into();
    song.title = "安静的下午".into();
    song.artist = "离线测试".into();
    song.album = "静音采样".into();
    song.duration = 30.;
    m.online.songs = vec![song.clone()];
    let i = m.prepare_remote(0, false).unwrap();
    (temp, m, song, i)
}

fn start_preview(temp: &TempDir, m: &mut Model, song: &Song, i: usize) {
    m.online.play(song.clone(), "");
    drain(&mut m.online);
    let mut receipt = m.online.take_playback().expect("应取得模拟试听回执");
    assert!(receipt.is_preview);
    assert_eq!(receipt.quality, "higher");
    let wav = temp.0.join("sample.wav");
    silence(&wav);
    let track = Track {
        path: PathBuf::new(),
        title: song.title.clone(),
        artist: song.artist.clone(),
        album: song.album.clone(),
        duration: 30.,
    };
    assert_eq!(
        m.media
            .play_cached_stream("6:sample:1", track, &wav, "silent".into(), ""),
        Some(i)
    );
    m.shell.current = Some((i, song.clone()));
    m.online.activate_playback(&mut receipt);
    wait_started(m);
}

fn wait_started(m: &mut Model) {
    let start = Instant::now();
    while !m.media.is_playback_started() {
        m.media.poll();
        assert!(start.elapsed() < Duration::from_secs(5), "静音采样未就绪");
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
#[ignore = "需要配套 Bridge、Windows 音频设备、静音样本和隐藏窗口"]
fn preview_reselect_keeps_playback_identity() -> WinResult<()> {
    run(|hwnd| {
        let (temp, mut m, song, i) = setup();
        start_preview(&temp, &mut m, &song, i);
        assert_eq!(m.online.current_quality_id, "higher");
        assert!(m.online.current_preview && m.online.qualities.is_empty());
        assert_eq!(m.online.preview_message(), "试听 · 会员权益未确认");
        m.online.plugins[0].vip = true;
        assert_eq!(m.online.preview_message(), "试听 · 平台仅返回片段");
        m.online.plugins[0].vip = false;
        assert_eq!(m.preferred_quality(), "");
        m.click(Action::Toggle);
        assert!(!m.media.playing);
        assert!(m.online.current_preview);
        m.command(Cmd::QueuePlay(i));
        assert!(m.media.playing);
        assert_eq!(m.online.current_quality_id, "higher", "暂停重选丢失音质");
        m.command(Cmd::Remote(0, false));
        assert_eq!(
            m.online.current_quality_id, "higher",
            "同曲列表重选丢失音质"
        );
        assert!(crate::stage::quality_badge_text(&m, true)
            .unwrap()
            .contains("试听"));
        let mut scene = Scene::new(hwnd, 1300, 840, 96)?;
        capture(&mut scene, &mut m, "preview-bar")?;
        m.click(Action::Stage);
        drain(&mut m.online);
        m.tick(0.5);
        assert_eq!(m.online.qualities, ["higher", "studio"]);
        assert_eq!(m.online.quality_options[1].label, "录音室");
        capture(&mut scene, &mut m, "preview")?;
        tap(
            &mut m,
            Cmd::StageDroplet(crate::stage::droplet::StageDroplet::Quality),
        );
        m.tick(0.5);
        capture(&mut scene, &mut m, "preview-menu")?;
        m.command(Cmd::CloseDroplet);
        m.command(Cmd::Quality(1));
        drain(&mut m.online);
        m.update_online();
        assert!(m.online.current_preview && m.media.playing);
        assert!(m.shell.toast.contains("试听"), "{}", m.shell.toast);
        assert_eq!(m.online.current_quality_id, "higher");
        assert!((m.duration() - 30.).abs() < 0.1);
        m.command(Cmd::QueuePlay(i));
        assert_eq!(m.online.qualities, ["higher", "studio"]);
        Ok(())
    })
}

#[test]
#[ignore = "需要配套 Bridge、Windows 音频设备与自制静音缓存"]
fn cache_hit_binds_source_for_dynamic_menu() {
    let (temp, mut m, song, i) = setup();
    let dir = temp.0.join("audio");
    fs::create_dir(&dir).unwrap();
    let key = cache_key(&song.source, &song.id, "higher");
    silence(&dir.join(format!("{key}.wav")));
    let cache = AudioCache::start(dir, true, 256);
    cache.record_quality(&song.source, &song.id, "higher");
    let start = Instant::now();
    while cache.stats().1 == 0 {
        assert!(start.elapsed() < Duration::from_secs(4));
        std::thread::sleep(Duration::from_millis(10));
    }
    m.shell.prefs.audio_cache_enabled = true;
    m.shell.audio_cache = Some(cache);
    m.command(Cmd::Play(i));
    m.update_online();
    wait_started(&mut m);
    assert_eq!(m.online.current_quality_id, "higher");
    assert!(!m.online.current_preview);
    m.request_qualities();
    drain(&mut m.online);
    assert_eq!(
        m.online.qualities,
        ["higher", "studio"],
        "缓存起播后单曲音质被丢弃"
    );
}

#[test]
#[ignore = "需要配套 Bridge、Windows 音频设备、静音样本和真实取消队列"]
fn late_trial_and_menu_cannot_replace_new_song() {
    let (temp, mut m, song, i) = setup();
    start_preview(&temp, &mut m, &song, i);
    let mut next = song.clone();
    next.id = "2".into();
    m.online.songs.push(next);
    let j = m.prepare_remote(1, false).unwrap();
    m.media.enqueue(j);
    // 把旧请求的回调放入事件队列，切歌后才消费。
    let (tx, rx) = std::sync::mpsc::channel();
    assert!(m.online.submit(engine::Group::Qualities, move |task| {
        task.deliver(|o| o.qualities = vec!["stale".into()])?;
        tx.send(()).unwrap();
        Ok(())
    }));
    rx.recv_timeout(Duration::from_secs(3)).unwrap();
    m.click(Action::Step(1));
    assert_eq!(m.index(), j);
    assert!(m.online.current_quality_id.is_empty() && !m.online.current_preview);
    assert!(m.shell.current.is_none());
    drain(&mut m.online);
    assert!(m.online.qualities.is_empty());
    // 旧结果即使已完成，也不能改变显示字段或消费另一首的解析请求。
    m.online.play(song, "");
    drain(&mut m.online);
    let stale = m.online.take_playback().unwrap();
    assert!(stale.is_preview && !m.online.current_preview);
    m.shell.resolve = Some((j, None));
    assert!(m.matching_resolution(&stale).is_none());
    assert_eq!(m.shell.resolve, Some((j, None)));
    assert!(m.online.current_quality_id.is_empty());
}
