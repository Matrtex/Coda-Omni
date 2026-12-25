// 验证托盘静默标志、曲目悬停提示与菜单命令。
use super::*;
use crate::media::Track;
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

    let was_light = m.light;
    dispatch(CMD_THEME, &mut m, &mut desktop);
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
