// 正在播放舞台解析态、实际降档、切档交接、缓存命中、试听冲突与失败态回归测试。
use super::{
    dock::quality_trigger_width,
    headless_paint,
    Model,
    Track,
};
use crate::{
    media::AudioCache,
    online::{Plugin, QualityOption, Song},
    view::stage_idle_key,
    window_loop::{timer_for_loop, MainTimer},
};
use std::time::Duration;

#[test]
fn stage_resolving_label_never_flashes_official_player_and_matches_hub_quality_names() {
    let mut m = Model::new();
    let mut pl = Plugin::default();
    pl.id = "demo-apple".into();
    pl.name = "演示音频源".into();
    pl.installed = true;
    pl.enabled = true;
    pl.logged_in = true;
    pl.player_origin = Some("https://player.example.test".into());
    m.online.plugins.push(pl);
    let mut song = Song::default();
    song.source = "demo-apple".into();
    song.id = "100".into();
    song.title = "测试曲目".into();
    song.artist = "测试歌手".into();
    let id = m.media.prepare_stream(
        "10:demo-apple:100",
        Track {
            path: Default::default(),
            title: song.title.clone(),
            artist: song.artist.clone(),
            album: String::new(),
            duration: 200.,
        },
    );
    m.shell.streams.insert(id, song.clone());
    m.media.queue.push(id);
    m.media.current = id;
    m.shell.prefs.platform_qualities.insert("demo-apple".into(), "lossless".into());

    // 1. 解析进行中（shell.resolve 为 Some）：只显示「<来源> · 正在解析…」，绝不提前闪成「官方播放器 ↗」或偏好音质。
    m.shell.resolve = Some((id, None));
    let (resolving_label, _, can_pick, _) = quality_trigger_width(&m, id, true, true);
    assert_eq!(resolving_label, "演示音频源 · 正在解析…");
    assert!(!can_pick);
    assert!(!resolving_label.contains("官方播放器"));

    // 2. 切档解析中同样显示等待态，不闪变旧音质。
    m.online.current_quality_id = "lossless".into();
    m.shell.resolve = Some((id, Some("higher".into())));
    let (switching_label, _, can_pick, _) = quality_trigger_width(&m, id, true, true);
    assert_eq!(switching_label, "演示音频源 · 正在解析…");
    assert!(!can_pick);

    // 3. 解析完成为无损整曲（quality=lossless, actualQuality=alac）：展示「无损」，绝不误标官方播放器。
    m.shell.resolve = None;
    m.online.current_quality_id = "lossless".into();
    m.online.current_actual_quality_id = "alac".into();
    m.online.current_preview = false;
    let (lossless_label, _, _, _) = quality_trigger_width(&m, id, true, true);
    assert_eq!(lossless_label, "演示音频源 · 无损");
    assert!(!lossless_label.contains("官方播放器"));

    // 4. 解析回退为高质量整曲（quality=lossless, actualQuality=aac-256）：展示「高质量」。
    m.online.current_actual_quality_id = "aac-256".into();
    let (hq_label, _, _, _) = quality_trigger_width(&m, id, true, true);
    assert_eq!(hq_label, "演示音频源 · 高质量");
    assert!(!hq_label.contains("官方播放器"));

    // 5. 确认为试听回退且无官方播放器路径时显示试听文案；有官方播放器路径且不可选档时才切换「试听 · 官方播放器 ↗」。
    m.online.current_actual_quality_id.clear();
    m.online.current_quality_id = "higher".into();
    m.online.current_preview = true;
    let (trial_label, _, _, _) = quality_trigger_width(&m, id, true, true);
    assert!(trial_label.contains("试听"), "{trial_label}");
}

#[test]
fn stage_handles_downgrade_trial_conflict_unknown_actual_single_failure_cache_and_redraw_stop() {
    let mut m = Model::new();
    let mut pl = Plugin::default();
    pl.id = "demo-apple".into();
    pl.name = "演示音频源".into();
    pl.installed = true;
    pl.enabled = true;
    pl.logged_in = true;
    pl.player_origin = Some("https://player.example.test".into());
    m.online.plugins.push(pl);

    let mut song = Song::default();
    song.source = "demo-apple".into();
    song.id = "200".into();
    song.title = "测试曲目2".into();
    song.artist = "测试歌手".into();
    song.data = serde_json::json!({ "webPlayerPath": "/song/200" });

    let make_track = || Track {
        path: Default::default(),
        title: song.title.clone(),
        artist: song.artist.clone(),
        album: String::new(),
        duration: 210.,
    };
    let id = m.media.prepare_stream("10:demo-apple:200", make_track());
    m.shell.streams.insert(id, song.clone());
    m.media.queue.push(id);
    m.media.current = id;
    m.shell.current = Some((id, song.clone()));
    m.shell.prefs.platform_qualities.insert("demo-apple".into(), "alac".into());
    m.online.quality_options = vec![
        QualityOption {
            id: "alac".into(),
            label: "无损".into(),
            detail: String::new(),
            badge: String::new(),
            reason: String::new(),
            available: true,
            selectable: true,
            requires_vip: false,
        },
        QualityOption {
            id: "higher".into(),
            label: "官方试听预览".into(),
            detail: String::new(),
            badge: String::new(),
            reason: String::new(),
            available: true,
            selectable: true,
            requires_vip: false,
        },
        QualityOption {
            id: "custom-studio".into(),
            label: "录音室母带".into(),
            detail: String::new(),
            badge: String::new(),
            reason: String::new(),
            available: true,
            selectable: true,
            requires_vip: false,
        },
    ];
    m.online.qualities = vec!["alac".into()];
    m.online.supports_quality_switch = true;

    // 1. 实际降档：逻辑档 alac，实际档 aac-256 -> 显示「高质量」而非「无损」。
    m.online.current_quality_id = "alac".into();
    m.online.current_actual_quality_id = "aac-256".into();
    m.online.current_preview = false;
    let (label, _, can_pick, _) = quality_trigger_width(&m, id, true, true);
    assert_eq!(label, "演示音频源 · 高质量");
    assert!(can_pick);

    // 2. higher 单独显示「较高」（不被目录「官方试听预览」覆盖）；带试听标志优先显示「试听」。
    m.online.current_quality_id = "higher".into();
    m.online.current_actual_quality_id.clear();
    m.online.current_preview = false;
    assert_eq!(quality_trigger_width(&m, id, true, true).0, "演示音频源 · 较高");

    m.online.current_actual_quality_id = "alac".into();
    m.online.current_preview = true;
    m.online.supports_quality_switch = false;
    let (trial_label, _, can_pick, _) = quality_trigger_width(&m, id, true, true);
    assert_eq!(trial_label, "试听 · 官方播放器 ↗ · 演示音频源");
    assert!(!can_pick);

    // 3. 未知实际档先尝试已知回执档或有效目录标签，最终才显示「未知音质」。
    m.online.current_preview = false;
    m.online.current_quality_id = "unknown-logical".into();
    m.online.current_actual_quality_id = "custom-studio".into();
    assert_eq!(quality_trigger_width(&m, id, true, true).0, "演示音频源 · 录音室母带");

    m.online.current_quality_id = "alac".into();
    m.online.current_actual_quality_id = "unknown-raw-tier".into();
    assert_eq!(quality_trigger_width(&m, id, true, true).0, "演示音频源 · 无损");

    m.online.current_quality_id = "unknown-logical".into();
    assert_eq!(quality_trigger_width(&m, id, true, true).0, "演示音频源 · 未知音质");

    // 4. 切档交接：预解码待交接时（即使 shell.resolve 已被取走）仍显示解析态、参与界面缓存键并维持重绘；
    //    交接成功消费后更新实际档、同步写回磁盘缓存，并在连续两帧静息后停止重绘。
    let mut wav_bytes = Vec::with_capacity(44 + 8000);
    let data_len: u32 = 8000;
    wav_bytes.extend_from_slice(b"RIFF");
    wav_bytes.extend_from_slice(&(36 + data_len).to_le_bytes());
    wav_bytes.extend_from_slice(b"WAVEfmt ");
    wav_bytes.extend_from_slice(&16u32.to_le_bytes());
    wav_bytes.extend_from_slice(&1u16.to_le_bytes());
    wav_bytes.extend_from_slice(&1u16.to_le_bytes());
    wav_bytes.extend_from_slice(&8000u32.to_le_bytes());
    wav_bytes.extend_from_slice(&8000u32.to_le_bytes());
    wav_bytes.extend_from_slice(&1u16.to_le_bytes());
    wav_bytes.extend_from_slice(&8u16.to_le_bytes());
    wav_bytes.extend_from_slice(b"data");
    wav_bytes.extend_from_slice(&data_len.to_le_bytes());
    wav_bytes.resize(44 + data_len as usize, 128);
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let srv_bytes = wav_bytes.clone();
    let _srv = std::thread::spawn(move || {
        for _ in 0..3 {
            if let Ok((mut sock, _)) = listener.accept() {
                let mut req = [0u8; 512];
                let _ = std::io::Read::read(&mut sock, &mut req);
                let head = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: audio/wav\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    srv_bytes.len()
                );
                let _ = std::io::Write::write_all(&mut sock, head.as_bytes());
                let _ = std::io::Write::write_all(&mut sock, &srv_bytes);
            }
        }
    });
    let ticket = format!(
        "http://127.0.0.1:{port}/api/proxy/audio?ticket=0123456789abcdef0123456789abcdef"
    );
    let cache_dir = std::env::temp_dir().join(format!("coda-stage-cache-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&cache_dir);
    let cache = AudioCache::start(cache_dir.clone(), true, 256);
    m.shell.prefs.audio_cache_enabled = true;
    m.shell.audio_cache = Some(cache.clone());
    let _ = m.media.play_stream("10:demo-apple:200", make_track(), &ticket, "");
    m.online.current_quality_id = "alac".into();
    m.online.current_actual_quality_id = "alac".into();
    m.online.current_preview = false;
    m.shell.resolve = None;
    let (paint, _dc) = unsafe { headless_paint(1280, 800).unwrap() };
    let key_before = stage_idle_key(&m, &paint, 1280., 800., 96, 1.0);

    m.media.switch_quality_with_actual(&ticket, "alac".into(), "aac-256".into(), false, false);
    if m.media.has_pending_quality_switch() {
        assert!(m.media.switching_quality(id));
        assert_eq!(quality_trigger_width(&m, id, true, true).0, "演示音频源 · 正在解析…");
        assert_ne!(stage_idle_key(&m, &paint, 1280., 800., 96, 1.0), key_before);
        m.stage.open = true;
        m.stage.frame.opacity = 1.;
        m.media.playing = false;
        assert_eq!(timer_for_loop(false, None, &m), MainTimer::Loading50);
    }
    // 模拟切档预解码完成并经 update_online 正式消费，验证音质切换、缓存原子落盘与连续静息帧停绘。
    m.online.plugins[0].logged_in = false;
    let scope = m.online.cache_source("demo-apple").unwrap();
    m.online.bind_cache_scope(&ticket, Some(scope.clone()));
    m.media.inject_switched_quality_for_test("alac", "aac-256", false, &ticket, false);
    assert!(m.update_online());
    assert!(!m.media.has_pending_quality_switch());
    assert_eq!(m.online.current_quality_id, "alac");
    assert_eq!(m.online.current_actual_quality_id, "aac-256");
    assert_eq!(quality_trigger_width(&m, id, true, true).0, "演示音频源 · 高质量");
    let deadline = std::time::Instant::now() + Duration::from_secs(3);
    while std::time::Instant::now() < deadline && cache.lookup(&scope, "200", "").is_none() {
        std::thread::sleep(Duration::from_millis(15));
    }
    let (hit_key, hit_q, _) = cache.lookup(&scope, "200", "").expect("切档成功应同步写入磁盘缓存");
    assert!(cache.lookup("demo-apple", "200", "").is_none());
    m.online.plugins[0].logged_in = true;
    assert_eq!(hit_q, "alac");
    assert_eq!(cache.lookup_actual_quality(&hit_key), "aac-256");

    // 交接完成后待提示淡出、无挂起状态且未播放，连续两帧静息保持停止重绘。
    m.stage.open = true;
    m.stage.frame.opacity = 1.;
    m.media.playing = false;
    m.media.importing = false;
    m.shell.busy = false;
    m.shell.resolve = None;
    for _ in 0..4 {
        m.tick(1.0);
    }
    for _ in 0..2 {
        m.tick(0.016);
        assert!(!m.animated());
        assert!(matches!(
            timer_for_loop(false, None, &m),
            MainTimer::Off | MainTimer::Background500
        ));
    }

    // 5. 缓存命中恢复实际档：缓存中逻辑档为 alac、实际档为 aac-256，命中后显示「高质量」。
    m.online.bind_cached_song(&song, "alac".into(), cache.lookup_actual_quality(&hit_key));
    assert_eq!(m.online.current_quality_id, "alac");
    assert_eq!(m.online.current_actual_quality_id, "aac-256");
    assert_eq!(quality_trigger_width(&m, id, true, true).0, "演示音频源 · 高质量");
    m.shell.audio_cache = None;
    drop(cache);
    std::thread::sleep(Duration::from_millis(20));
    let _ = std::fs::remove_dir_all(&cache_dir);

    // 6. 单曲失败：只展示来源与可用官方入口，绝不回显偏好音质或试听前缀。
    m.online.current_quality_id.clear();
    m.online.current_actual_quality_id.clear();
    m.online.current_preview = true;
    m.shell.current = None;
    m.shell.auto_skip.failed_track = Some(id);
    let (failed_with_url, _, can_pick, _) = quality_trigger_width(&m, id, true, true);
    assert_eq!(failed_with_url, "官方播放器 ↗ · 演示音频源");
    assert!(!can_pick);
    assert!(!failed_with_url.contains("无损"));
    assert!(!failed_with_url.contains("试听"));

    // 无可用官方播放器入口时，单曲失败只展示来源名称。
    m.online.plugins[0].player_origin = None;
    let (failed_no_url, _, can_pick, _) = quality_trigger_width(&m, id, true, true);
    assert_eq!(failed_no_url, "演示音频源");
    assert!(!can_pick);
    assert!(!failed_no_url.contains("官方播放器"));
    assert!(!failed_no_url.contains("无损"));
}

#[test]
fn sync_open_failure_and_allocation_timeout_record_failed_state_without_echoing_preference() {
    use crate::online::Playback;
    let mut m = Model::new();
    let mut pl = Plugin::default();
    pl.id = "demo-src".into();
    pl.name = "演示源".into();
    pl.installed = true;
    pl.enabled = true;
    pl.logged_in = true;
    m.online.plugins.push(pl);

    let mut song = Song::default();
    song.source = "demo-src".into();
    song.id = "300".into();
    song.title = "失败态曲目".into();
    song.artist = "歌手".into();
    let id = m.media.prepare_stream(
        "8:demo-src:300",
        Track {
            path: Default::default(),
            title: song.title.clone(),
            artist: song.artist.clone(),
            album: String::new(),
            duration: 180.,
        },
    );
    m.shell.streams.insert(id, song.clone());
    m.media.queue.push(id);
    m.media.current = id;
    m.shell.prefs.platform_qualities.insert("demo-src".into(), "lossless".into());

    // 1. 同步打开失败（非回环无效 URL）：accept_resolution 必须记录 failed_track，绝不回显偏好「无损」。
    m.media.play_list(&[id], id);
    let _ = m.media.take_pending_stream();
    m.shell.resolve = Some((id, None));
    m.accept_resolution(Playback {
        song: song.clone(),
        url: "https://invalid.example.test/not-loopback.flac".into(),
        lrc: String::new(),
        quality: "lossless".into(),
        quality_label: String::new(),
        actual_quality: "alac".into(),
        is_preview: false,
        switching: false,
        lx: false,
        options: Vec::new(),
    });
    assert_eq!(m.shell.auto_skip.failed_track, Some(id));
    assert_eq!(quality_trigger_width(&m, id, true, true).0, "演示源");

    // 2. 音频输出分配超时（snapshot() 返回 None）：poll + tick 统一纳入失败态，不回显旧音质标签。
    m.shell.auto_skip.cancel();
    m.online.current_quality_id = "lossless".into();
    m.online.current_actual_quality_id = "alac".into();
    m.shell.current = Some((id, song));
    m.media.inject_timed_out_output_for_test();
    assert!(m.tick(0.016));
    assert_eq!(m.shell.auto_skip.failed_track, Some(id));
    assert_eq!(quality_trigger_width(&m, id, true, true).0, "演示源");
}

#[test]
fn quality_menu_and_badge_share_one_current_row_after_catalog_changes() {
    let mut m = Model::new();
    m.online.current_quality_id = " MIX ".into();
    m.online.current_quality_label = "回执混音".into();
    m.online.qualities = vec!["hires".into(), "Mix".into()];
    m.online.quality_options = vec![
        QualityOption { id: "hires".into(), label: "录音室原版".into(), available: true, selectable: true, ..Default::default() },
        QualityOption { id: "Mix".into(), label: "动态混音".into(), available: true, selectable: true, ..Default::default() },
    ];
    let check = |m: &Model, label: &str, index| {
        let rows = crate::panel::build_quality_rows(m);
        let selected: Vec<_> = rows.iter().filter(|r| r.selected).collect();
        assert_eq!(selected.len(), 1);
        assert_eq!(selected[0].label, label);
        assert_eq!(selected[0].cmd_index, index);
        assert_eq!(crate::stage::quality_badge_text(m, true).as_deref(), Some(label));
        assert_eq!(rows.iter().filter_map(|r| r.cmd_index).collect::<Vec<_>>(), [0, 1]);
    };
    check(&m, "动态混音", Some(1));
    m.online.current_quality_id = "HiRes".into();
    check(&m, "录音室原版", Some(0));
    m.online.current_quality_id = "extra".into();
    check(&m, "回执混音", None);
    m.online.current_quality_label.clear();
    m.online.current_quality_id = "higher".into();
    check(&m, "较高", None);
    m.online.current_actual_quality_id = "mix".into();
    check(&m, "动态混音", Some(1));
}
