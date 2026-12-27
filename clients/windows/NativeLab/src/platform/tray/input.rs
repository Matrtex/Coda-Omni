// 托盘弹层的动作派发、音量步进、键盘事件处理与非阻塞封面同步。

use super::{
    layout::{
        drag_volume, next_focus, wheel_volume_delta, Control, Layout, MenuState, VOLUME_FINE_STEP,
        VOLUME_STEP,
    },
    render::Renderer,
    Outcome,
};
use crate::{
    covers::Covers,
    desktop::Desktop,
    model::{Action, Model, Page},
    shell::Cmd,
};
use std::path::PathBuf;
use windows::Win32::{
    Foundation::HWND,
    UI::Input::KeyboardAndMouse::{GetCapture, ReleaseCapture, SetCapture, VIRTUAL_KEY, *},
};

pub(super) enum InputResult {
    Continue(bool),
    Close(Outcome),
}

pub(super) fn resolve_cover_path(m: &mut Model, track_id: Option<usize>) -> Option<PathBuf> {
    let idx = track_id?;
    if m.demo() {
        return None;
    }
    if let Some(url) = m.shell.covers.get(&idx).cloned() {
        return m.online.cover(&url);
    }
    m.media
        .tracks
        .get(idx)
        .filter(|t| !t.path.as_os_str().is_empty())
        .map(|t| t.path.clone())
}

pub(super) fn refresh_cover(
    covers: &mut Covers,
    requested: &mut Option<usize>,
    renderer: &mut Renderer,
    m: &mut Model,
    track_id: Option<usize>,
) -> bool {
    let mut changed = false;
    if track_id != *requested {
        *requested = None;
    }
    if renderer.cover_id().is_some() && track_id != renderer.cover_id() {
        renderer.set_cover(None, None);
        changed = true;
    }
    if let Some(idx) = track_id {
        if renderer.cover_id() != Some(idx) && *requested != Some(idx) {
            if let Some(path) = resolve_cover_path(m, Some(idx)) {
                covers.begin();
                covers.request(idx, &path);
                *requested = Some(idx);
            }
        }
    }
    while let Some((id, decoded)) = covers.poll() {
        if Some(id) == track_id {
            renderer.set_cover(Some(id), Some(&decoded.pixels));
            changed = true;
        }
    }
    changed
}

pub(super) fn adjust_volume(m: &mut Model, state: &mut MenuState, delta: f32) {
    let next = (m.media.volume() + delta).clamp(0.0, 1.0);
    m.media.set_volume(next);
    m.shell.micro.hud = 0.95;
    state.volume = m.media.volume().clamp(0.0, 1.0);
}

pub(super) fn activate(control: Control, m: &mut Model, desktop: &mut Desktop) -> Option<Outcome> {
    match control {
        Control::Header | Control::Restore => Some(Outcome::Restore),
        Control::Favorite => {
            if let Some((idx, _, _)) = super::active_track(m) {
                if !m.demo() {
                    m.command(Cmd::Favorite(idx));
                }
            }
            None
        }
        Control::Prev => {
            m.click(Action::Step(-1));
            None
        }
        Control::PlayPause => {
            m.click(Action::Toggle);
            None
        }
        Control::Next => {
            m.click(Action::Step(1));
            None
        }
        Control::Mute => {
            m.command(Cmd::Mute);
            m.shell.micro.hud = 0.95;
            None
        }
        Control::VolumeSlider => None,
        Control::Mode => {
            m.command(Cmd::Mode);
            None
        }
        Control::Lyrics => {
            m.shell.prefs.desktop = !m.shell.prefs.desktop;
            m.save();
            let _ = desktop.sync(m);
            None
        }
        Control::LyricsLock => {
            if !m.shell.prefs.desktop {
                m.shell.prefs.desktop = true;
                m.save();
            }
            if desktop.toggle_lock() {
                m.shell.notice("桌面歌词已锁定穿透，可在右下角托盘菜单解锁");
            } else {
                m.shell.notice("桌面歌词已解锁");
            }
            let _ = desktop.sync(m);
            None
        }
        // 先退出托盘的嵌套循环，避免 TIMER_SYNC 在主窗口呈帧前耗尽主题波纹。
        Control::Theme => Some(Outcome::Theme),
        Control::Settings => {
            m.command(Cmd::Go(Page::Settings));
            Some(Outcome::Settings)
        }
        Control::Exit => Some(Outcome::Exit),
    }
}

pub(super) unsafe fn handle_down(
    hwnd: HWND,
    layout: &Layout,
    state: &mut MenuState,
    m: &mut Model,
    x: f32,
    y: f32,
) -> InputResult {
    if !layout.card.contains(x, y) {
        return InputResult::Close(Outcome::None);
    }
    state.focus_visible = false;
    let hit = layout.hit_test(x, y);
    state.pressed = hit;
    if hit == Some(Control::VolumeSlider) {
        state.dragging_volume = true;
        let _ = SetCapture(hwnd);
        let v = drag_volume(x, layout.volume_slider);
        m.media.set_volume(v);
        m.shell.micro.hud = 0.95;
        state.volume = v;
    }
    InputResult::Continue(true)
}

pub(super) unsafe fn handle_up(
    hwnd: HWND,
    layout: &Layout,
    state: &mut MenuState,
    m: &mut Model,
    desktop: &mut Desktop,
    x: f32,
    y: f32,
) -> InputResult {
    let was_dragging = state.dragging_volume;
    let pressed = state.pressed.take();
    if was_dragging {
        state.dragging_volume = false;
        if GetCapture() == hwnd {
            let _ = ReleaseCapture();
        }
        return InputResult::Continue(true);
    }
    if let Some(ctrl) = pressed {
        if layout.hit_test(x, y) == Some(ctrl) && (ctrl != Control::Favorite || state.can_fav) {
            if let Some(res) = activate(ctrl, m, desktop) {
                return InputResult::Close(res);
            }
        }
        return InputResult::Continue(true);
    }
    InputResult::Continue(false)
}

pub(super) fn handle_wheel(
    layout: &Layout,
    state: &mut MenuState,
    m: &mut Model,
    raw_delta: i16,
    x: f32,
    y: f32,
) -> bool {
    let in_vol = layout.volume_area.contains(x, y)
        || state.focus == Some(Control::VolumeSlider)
        || state.focus == Some(Control::Mute);
    if !in_vol {
        return false;
    }
    let dv = wheel_volume_delta(raw_delta as f32);
    if dv == 0.0 {
        return false;
    }
    adjust_volume(m, state, dv);
    true
}

pub(super) fn handle_key(
    vk: VIRTUAL_KEY,
    shift: bool,
    state: &mut MenuState,
    m: &mut Model,
    desktop: &mut Desktop,
) -> InputResult {
    match vk {
        VK_ESCAPE => return InputResult::Close(Outcome::None),
        VK_TAB => {
            state.focus = Some(next_focus(state.focus, !shift, state.can_fav));
            state.focus_visible = true;
        }
        VK_DOWN => {
            state.focus = Some(next_focus(state.focus, true, state.can_fav));
            state.focus_visible = true;
        }
        VK_UP => {
            state.focus = Some(next_focus(state.focus, false, state.can_fav));
            state.focus_visible = true;
        }
        VK_LEFT | VK_RIGHT => {
            if state.focus == Some(Control::VolumeSlider) {
                let step = if shift { VOLUME_FINE_STEP } else { VOLUME_STEP };
                adjust_volume(m, state, if vk == VK_RIGHT { step } else { -step });
            } else {
                state.focus = Some(next_focus(state.focus, vk == VK_RIGHT, state.can_fav));
                state.focus_visible = true;
            }
        }
        VK_HOME if state.focus == Some(Control::VolumeSlider) => {
            m.media.set_volume(0.0);
            m.shell.micro.hud = 0.95;
            state.volume = 0.0;
        }
        VK_END if state.focus == Some(Control::VolumeSlider) => {
            m.media.set_volume(1.0);
            m.shell.micro.hud = 0.95;
            state.volume = 1.0;
        }
        VK_PRIOR if state.focus == Some(Control::VolumeSlider) => adjust_volume(m, state, 0.10),
        VK_NEXT if state.focus == Some(Control::VolumeSlider) => adjust_volume(m, state, -0.10),
        VK_OEM_PLUS | VK_ADD => adjust_volume(m, state, VOLUME_STEP),
        VK_OEM_MINUS | VK_SUBTRACT => adjust_volume(m, state, -VOLUME_STEP),
        VK_RETURN | VK_SPACE => {
            let Some(ctrl) = state.focus else {
                return InputResult::Continue(false);
            };
            if let Some(res) = activate(ctrl, m, desktop) {
                return InputResult::Close(res);
            }
        }
        _ => return InputResult::Continue(false),
    }
    InputResult::Continue(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::media::Track;

    fn model_with_track() -> Model {
        let mut m = Model::new();
        m.media.tracks.push(Track {
            path: PathBuf::from("demo.wav"),
            title: "夜曲".into(),
            artist: "测试".into(),
            album: "专辑".into(),
            duration: 120.0,
        });
        m.media.queue.push(0);
        m.media.current = 0;
        m.media.set_volume(0.5);
        m
    }

    #[test]
    fn shuffle_tray_hotkey_and_media_key_share_the_main_navigation_path() {
        use windows::Win32::Foundation::WPARAM;
        use windows::Win32::UI::WindowsAndMessaging::{MSG, WM_HOTKEY, WM_KEYDOWN};
        let mut m = Model::new();
        let mut desktop = Desktop::default();
        for id in ["a", "b", "c"] {
            let mut song = crate::online::Song::default();
            song.source = "demo".into();
            song.id = id.into();
            m.prepare_catalog_song(song);
        }
        m.media.toggle_shuffle();
        m.media.play_list(&[1, 0, 2], 2);
        activate(Control::Prev, &mut m, &mut desktop);
        assert_eq!(m.index(), 0);
        let mut msg = MSG { message: WM_HOTKEY, wParam: WPARAM(82), ..Default::default() };
        assert!(crate::window_input::dispatch(HWND::default(), &msg, &mut m, 96, 0., 0., 0.));
        assert_eq!(m.index(), 1);
        msg.message = WM_KEYDOWN;
        msg.wParam = WPARAM(VK_MEDIA_NEXT_TRACK.0 as usize);
        assert!(crate::platform::media_key(&msg, &mut m));
        assert_eq!(m.index(), 0);
        m.click(Action::Step(1));
        assert_eq!(m.index(), 2);
        assert_eq!(m.media.take_pending_stream(), Some(2));
    }

    #[test]
    fn keyboard_navigation_and_volume_slider_accessibility() {
        let mut m = model_with_track();
        let mut desktop = Desktop::default();
        let mut state = MenuState::from_model(&m, false);

        assert!(matches!(
            handle_key(VK_TAB, false, &mut state, &mut m, &mut desktop),
            InputResult::Continue(true)
        ));
        assert_eq!(state.focus, Some(Control::Header));
        assert!(state.focus_visible);

        // Shift+Tab 应回到最后一个控件 Exit。
        assert!(matches!(
            handle_key(VK_TAB, true, &mut state, &mut m, &mut desktop),
            InputResult::Continue(true)
        ));
        assert_eq!(state.focus, Some(Control::Exit));

        // 聚焦音量滑杆后支持粗调/微调/Home/End。
        state.focus = Some(Control::VolumeSlider);
        handle_key(VK_RIGHT, false, &mut state, &mut m, &mut desktop);
        assert!((m.media.volume() - 0.55).abs() < 0.001);
        handle_key(VK_LEFT, true, &mut state, &mut m, &mut desktop);
        assert!((m.media.volume() - 0.54).abs() < 0.001);
        handle_key(VK_PRIOR, false, &mut state, &mut m, &mut desktop);
        assert!((m.media.volume() - 0.64).abs() < 0.001);
        handle_key(VK_HOME, false, &mut state, &mut m, &mut desktop);
        assert_eq!(m.media.volume(), 0.0);
        handle_key(VK_END, false, &mut state, &mut m, &mut desktop);
        assert_eq!(m.media.volume(), 1.0);

        // 聚焦歌词开关并按 Enter 即刻生效。
        state.focus = Some(Control::Lyrics);
        assert!(!m.shell.prefs.desktop);
        handle_key(VK_RETURN, false, &mut state, &mut m, &mut desktop);
        assert!(m.shell.prefs.desktop);

        // Escape 返回关闭且不退出应用。
        assert!(matches!(
            handle_key(VK_ESCAPE, false, &mut state, &mut m, &mut desktop),
            InputResult::Close(Outcome::None)
        ));
    }

    #[test]
    fn wheel_only_adjusts_volume_over_area_or_when_focused() {
        let layout = Layout::build();
        let mut m = model_with_track();
        let mut state = MenuState::from_model(&m, false);

        // 远离音量区且未聚焦时不改变音量。
        assert!(!handle_wheel(
            &layout,
            &mut state,
            &mut m,
            120,
            layout.restore.left + 10.0,
            layout.restore.top + 10.0
        ));
        assert!((m.media.volume() - 0.5).abs() < 0.001);

        // 高精度小增量在音量区内生效。
        let vx = (layout.volume_area.left + layout.volume_area.right) * 0.5;
        let vy = (layout.volume_area.top + layout.volume_area.bottom) * 0.5;
        assert!(handle_wheel(&layout, &mut state, &mut m, 24, vx, vy));
        assert!((m.media.volume() - 0.51).abs() < 0.001);

        // 聚焦音量滑杆时任意坐标均可滚轮调音量。
        state.focus = Some(Control::VolumeSlider);
        assert!(handle_wheel(
            &layout,
            &mut state,
            &mut m,
            -120,
            layout.restore.left + 10.0,
            layout.restore.top + 10.0
        ));
        assert!((m.media.volume() - 0.46).abs() < 0.001);
    }
}
