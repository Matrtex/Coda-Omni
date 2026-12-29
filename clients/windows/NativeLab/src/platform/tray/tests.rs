// 验证托盘静默标志、曲目悬停提示与菜单命令。
use super::*;
use crate::media::Track;
use crate::online::{Plugin, QualityOption, Song};
use std::path::PathBuf;

fn sample_model() -> Model {
    let mut m = Model::new();
    m.media.tracks.push(Track {
        path: PathBuf::from("demo.wav"),
        title: "海岸\n夜曲".into(),
        artist: "远岸".into(),
        album: "专辑".into(),
        duration: 180.,
    });
    m.media.queue.push(0);
    m.media.current = 0;
    m
}

fn subtitle(m: &Model) -> String {
    layout::MenuState::from_model(m, false).subtitle
}

#[test]
fn tray_subtitle_localizes_playback_quality_without_a_catalog() {
    let mut m = sample_model();
    m.online.current_quality_id = "jyeffect".into();
    assert_eq!(subtitle(&m), "远岸 · 本地播放");

    m.shell.streams.insert(0, Song::default());
    for (key, name) in [
        ("jyeffect", "音效"),
        ("standard", "标准"),
        ("higher", "较高"),
        ("exhigh", "极高"),
        ("HQ", "极高"),
        ("lossless", "无损"),
        ("hires", "Hi-Res"),
        ("sky", "全景声"),
        ("jymaster", "母带"),
        ("vendor_private", "未知音质"),
        ("", "自动音质"),
    ] {
        m.online.current_quality_id = key.into();
        assert_eq!(subtitle(&m), format!("远岸 · {name}"), "{key}");
    }
}

#[test]
fn tray_subtitle_prefers_track_then_source_labels_over_raw_keys() {
    let mut m = sample_model();
    let mut song = Song::default();
    song.source = "cloud".into();
    m.shell.streams.insert(0, song);
    m.shell
        .prefs
        .platform_qualities
        .insert("cloud".into(), "standard".into());
    assert_eq!(subtitle(&m), "远岸 · 标准");

    let mut plugin = Plugin::default();
    plugin.id = "cloud".into();
    plugin.levels.push(QualityOption {
        id: "custom-master".into(),
        label: "超清母带".into(),
        ..Default::default()
    });
    m.online.plugins.push(plugin);
    m.online.current_quality_id = "JYMASTER".into();
    m.online.quality_options.push(QualityOption {
        id: "jymaster".into(),
        label: "官方试听预览".into(),
        ..Default::default()
    });
    assert_eq!(subtitle(&m), "远岸 · 母带");

    m.online.current_quality_id = "custom-master".into();
    m.online.quality_options[0].id = "custom-master".into();
    m.online.quality_options[0].label = "custom-master".into();
    assert_eq!(subtitle(&m), "远岸 · 超清母带");
    m.online.quality_options[0].label = "臻品母带".into();
    assert_eq!(subtitle(&m), "远岸 · 臻品母带");

    m.online.current_quality_id = "jyeffect".into();
    m.online.quality_options[0].id = "jyeffect".into();
    m.online.quality_options[0].label = "jyeffect".into();
    assert_eq!(subtitle(&m), "远岸 · 音效");

    m.online.current_quality_id = "custom".into();
    m.online.quality_options[0].id = "custom".into();
    m.online.quality_options[0].label = " Studio Mix ".into();
    assert_eq!(subtitle(&m), "远岸 · Studio Mix");
}

#[test]
fn silent_tray_flags_never_send_balloon_notifications() {
    let add = add_data(HWND::default(), "Coda-Omni");
    assert_eq!(add.uFlags, NIF_MESSAGE | NIF_ICON | NIF_TIP);
    assert_eq!(add.uFlags & NIF_INFO, NOTIFY_ICON_DATA_FLAGS(0));
    assert!(add.szInfo.iter().all(|&c| c == 0));
    assert!(add.szInfoTitle.iter().all(|&c| c == 0));
    let tip = tip_data(HWND::default(), "Coda-Omni · 曲目");
    assert_eq!(tip.uFlags, NIF_TIP);
    assert!(tip.szInfo.iter().all(|&c| c == 0));
}

#[test]
fn tooltip_tracks_song_info_and_truncates_utf16_safely() {
    let idle = Model::new();
    assert_eq!(
        tooltip_text(&idle),
        format!("{} · 正在后台运行", env!("APP_PRODUCT"))
    );
    let m = sample_model();
    assert_eq!(
        tooltip_text(&m),
        format!("{} · 海岸 夜曲 - 远岸", env!("APP_PRODUCT"))
    );
    let long = format!("{}a", "🎵".repeat(70));
    let encoded = encode_tip(&long);
    assert_eq!(encoded[127], 0);
    let used = encoded.iter().position(|&c| c == 0).unwrap();
    assert!(used <= MAX_TIP_UTF16);
    assert!(String::from_utf16(&encoded[..used]).is_ok());
}

#[test]
fn tray_menu_dispatches_mode_volume_mute_lyrics_lock_and_settings() {
    let mut m = sample_model();
    let mut desktop = Desktop::default();

    assert_eq!(
        dispatch(CMD_MODE_BASE + 1, &mut m, &mut desktop),
        Outcome::None
    );
    assert_eq!(m.media.mode, PlayMode::Shuffle);
    assert_eq!(
        dispatch(CMD_MODE_BASE + 2, &mut m, &mut desktop),
        Outcome::None
    );
    assert_eq!(m.media.mode, PlayMode::RepeatOne);
    assert_eq!(
        dispatch(CMD_MODE_BASE + 3, &mut m, &mut desktop),
        Outcome::None
    );
    assert_eq!(m.media.mode, PlayMode::Sequence);
    assert_eq!(dispatch(CMD_MODE_BASE, &mut m, &mut desktop), Outcome::None);
    assert_eq!(m.media.mode, PlayMode::RepeatAll);

    dispatch(CMD_VOL_80, &mut m, &mut desktop);
    assert!((m.media.volume() - 0.80).abs() < 0.001);
    assert_eq!(volume_label(m.media.volume()), "80%");
    dispatch(CMD_VOL_UP, &mut m, &mut desktop);
    assert!((m.media.volume() - 0.85).abs() < 0.001);
    dispatch(CMD_VOL_DOWN, &mut m, &mut desktop);
    assert!((m.media.volume() - 0.80).abs() < 0.001);
    dispatch(CMD_MUTE, &mut m, &mut desktop);
    assert!(is_muted(m.media.volume()));
    assert_eq!(volume_label(m.media.volume()), "静音");
    dispatch(CMD_MUTE, &mut m, &mut desktop);
    assert!((m.media.volume() - 0.80).abs() < 0.001);
    assert_eq!(m.shell.micro.hud, 0.95);

    dispatch(CMD_FAVORITE, &mut m, &mut desktop);
    assert!(m.media.favorites.contains(&0));
    dispatch(CMD_FAVORITE, &mut m, &mut desktop);
    assert!(!m.media.favorites.contains(&0));

    assert!(!m.shell.prefs.desktop && !desktop.locked());
    dispatch(CMD_LYRICS_LOCK, &mut m, &mut desktop);
    assert!(m.shell.prefs.desktop && desktop.locked());
    assert!(m.shell.toast.contains("已锁定穿透"));
    dispatch(CMD_LYRICS_LOCK, &mut m, &mut desktop);
    assert!(m.shell.prefs.desktop && !desktop.locked());
    assert_eq!(m.shell.prefs.desktop_style, crate::shell::DesktopLyricsStyle::Classic);
    dispatch(CMD_LYRICS_STYLE, &mut m, &mut desktop);
    assert_eq!(m.shell.prefs.desktop_style, crate::shell::DesktopLyricsStyle::LeftFisheye);
    dispatch(CMD_LYRICS_STYLE, &mut m, &mut desktop);
    assert_eq!(m.shell.prefs.desktop_style, crate::shell::DesktopLyricsStyle::Classic);

    let was_light = m.light;
    let outcome = dispatch(CMD_THEME, &mut m, &mut desktop);
    assert_eq!(outcome, Outcome::Theme);
    switch_theme(&mut m, None);
    assert!(m.wave.is_none());
    assert_ne!(m.light, was_light);
    assert_eq!(
        dispatch(CMD_SETTINGS, &mut m, &mut desktop),
        Outcome::Settings
    );
    assert_eq!(m.page, Page::Settings);
    assert_eq!(
        dispatch(CMD_RESTORE, &mut m, &mut desktop),
        Outcome::Restore
    );
    assert_eq!(dispatch(CMD_EXIT, &mut m, &mut desktop), Outcome::Exit);
}

#[test]
fn tray_theme_returns_to_the_render_loop_before_starting_the_wave() {
    let mut m = Model::new();
    let mut desktop = Desktop::default();
    m.shell.edit = Some(crate::shell::Edit::Create);
    let cursor = m.cursor;
    for target in [false, true, false, true] {
        assert_eq!(input::activate(layout::Control::Theme, &mut m, &mut desktop), Some(Outcome::Theme));
        assert_ne!(m.light, target);
        switch_theme(&mut m, Some((1280., 820.)));
        assert_eq!(m.wave, Some((1280., 820., 0.)));
        assert_eq!(m.light, target);
        assert_eq!(m.cursor, cursor);
        assert!(m.tick(0.12));
        assert!((0.1..0.2).contains(&m.wave.unwrap().2));
    }
    for _ in 0..30 {
        m.tick(0.05);
    }
    assert!(m.wave.is_none() && !m.animated());
    assert_eq!(m.shell.edit, Some(crate::shell::Edit::Create));
}

#[test]
fn tray_callback_filters_noise_and_debounces_duplicate_context_menu() {
    assert!(!is_actionable_tray_message(WM_MOUSEMOVE));
    assert!(!is_actionable_tray_message(WM_LBUTTONDOWN));
    assert!(!is_actionable_tray_message(WM_RBUTTONDOWN));
    assert!(is_actionable_tray_message(WM_LBUTTONUP));
    assert!(is_actionable_tray_message(WM_LBUTTONDBLCLK));
    assert!(is_actionable_tray_message(WM_RBUTTONUP));
    assert!(is_actionable_tray_message(WM_CONTEXTMENU));
    // 高 16 位带托盘图标 ID 时仍按低 16 位消息码识别。
    assert!(is_actionable_tray_message((1 << 16) | WM_RBUTTONUP));

    assert_eq!(
        popup::classify_tray_message(WM_MOUSEMOVE, 500),
        popup::TrayAction::Ignore
    );
    assert_eq!(
        popup::classify_tray_message(WM_CONTEXTMENU, 40),
        popup::TrayAction::Ignore
    );
    assert_eq!(
        popup::classify_tray_message(WM_RBUTTONUP, 40),
        popup::TrayAction::Ignore
    );
    assert_eq!(
        popup::classify_tray_message(WM_RBUTTONUP, 300),
        popup::TrayAction::Dismiss
    );
    assert_eq!(
        popup::classify_tray_message(WM_CONTEXTMENU, 300),
        popup::TrayAction::Dismiss
    );
    assert_eq!(
        popup::classify_tray_message(WM_LBUTTONUP, 10),
        popup::TrayAction::Restore
    );
    assert_eq!(
        popup::classify_tray_message(WM_LBUTTONDBLCLK, 10),
        popup::TrayAction::Restore
    );

    let now = Instant::now();
    assert!(should_skip_duplicate_context(WM_CONTEXTMENU, Some(now)));
    assert!(!should_skip_duplicate_context(WM_RBUTTONUP, Some(now)));
    assert!(!should_skip_duplicate_context(WM_CONTEXTMENU, None));
}
