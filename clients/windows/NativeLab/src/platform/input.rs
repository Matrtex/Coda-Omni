// 物理媒体键、窗口导航快捷键与右键上下文菜单分派。
use super::{Action, Model, MSG, WM_KEYDOWN};
use crate::shell::{Cmd, Edit, Panel};
use windows::Win32::UI::Input::KeyboardAndMouse::*;

// 先处理物理媒体键，不改变输入框选区或提交正在组合的文字。按住时忽略重复触发。
pub fn media_key(msg: &MSG, m: &mut Model) -> bool {
    if msg.message != WM_KEYDOWN {
        return false;
    }
    let action = match VIRTUAL_KEY(msg.wParam.0 as u16) {
        VK_MEDIA_PLAY_PAUSE => Action::Toggle,
        VK_MEDIA_NEXT_TRACK => Action::Step(1),
        VK_MEDIA_PREV_TRACK => Action::Step(-1),
        VK_MEDIA_STOP if m.playing() => Action::Toggle,
        VK_MEDIA_STOP => return true,
        _ => return false,
    };
    if msg.lParam.0 & (1 << 30) == 0 {
        m.click(action);
    }
    true
}

pub fn keyboard(m: &mut Model, key: VIRTUAL_KEY) -> bool {
    let ctrl = unsafe { GetKeyState(VK_CONTROL.0 as i32) } < 0;
    let shift = unsafe { GetKeyState(VK_SHIFT.0 as i32) } < 0;
    if crate::pages::index::keyboard(m, key, shift) {
        return true;
    }
    if matches!(
        m.shell.panel,
        Some(Panel::ScaleMenu | Panel::PlatformQuality | Panel::PlatformActions | Panel::Qr)
    ) {
        match key {
            VK_TAB | VK_UP | VK_DOWN | VK_LEFT | VK_RIGHT => {
                m.move_menu_focus(matches!(key, VK_UP | VK_LEFT) || (key == VK_TAB && shift));
                return true;
            }
            VK_RETURN | VK_SPACE => {
                if let Some(action) = m
                    .shell
                    .focus
                    .filter(|a| m.hotspots.iter().any(|(_, b)| a == b))
                {
                    m.click(action);
                }
                return true;
            }
            _ => {}
        }
    }
    match key {
        VK_O if ctrl => m.command(Cmd::Files),
        VK_F | VK_K if ctrl => m.command(Cmd::Input(Edit::Search)),
        VK_Q if ctrl => m.command(Cmd::Pop(Panel::Queue)),
        VK_L if ctrl => m.command(Cmd::Desktop),
        VK_TAB if !m.hotspots.is_empty() => {
            let n = m.hotspots.len();
            let prev = m
                .hotspots
                .iter()
                .position(|(_, a)| Some(*a) == m.shell.focus)
                .unwrap_or(n - 1);
            let step = if shift { n - 1 } else { 1 };
            m.shell.focus = Some(m.hotspots[(prev + step) % n].1);
        }
        VK_RETURN
            if m.shell
                .focus
                .is_some_and(|a| m.hotspots.iter().any(|(_, b)| a == *b)) =>
        {
            m.click(m.shell.focus.unwrap())
        }
        VK_LEFT | VK_RIGHT if !m.stage.open && m.page == crate::model::Page::Flow => {
            m.command(Cmd::Flow(if key == VK_LEFT { -1 } else { 1 }))
        }
        VK_UP | VK_DOWN => {
            m.media
                .set_volume(m.media.volume() + if key == VK_UP { 0.05 } else { -0.05 });
            m.shell.micro.hud = 0.95;
        }
        _ => return false,
    }
    true
}

pub fn menu(m: &mut Model, x: f32, y: f32) {
    if m.shell.panel.is_some_and(Panel::is_context_menu) {
        if m.track_menu_contains(x, y) {
            return;
        }
        m.dismiss_track_menu_now();
    }
    let hit = m.hit(x, y);
    if hit == Some(Action::Do(Cmd::Desktop)) {
        m.show_desktop_lyrics_menu(Some((x, y)));
        return;
    }
    if matches!(
        hit,
        Some(
            Action::Volume
                | Action::Do(
                    Cmd::Pop(Panel::Volume)
                        | Cmd::StageDroplet(crate::stage::droplet::StageDroplet::Volume)
                )
        )
    ) {
        m.command(Cmd::Mute);
        m.shell.micro.hud = 0.95;
        return;
    }
    if hit == Some(Action::Do(Cmd::Dismiss)) {
        m.hide_panel();
        return;
    }
    if let Some(Action::Do(
        Cmd::Remote(i, rec) | Cmd::SongDetail(i, rec, _) | Cmd::RemoteFavorite(i, rec),
    )) = hit
    {
        if let Some(id) = m.prepare_remote(i, rec) {
            m.show_track_menu(id, Some((x, y)));
        }
        return;
    }
    if let Some(Action::Do(Cmd::Play(i) | Cmd::QueuePlay(i)) | Action::Select(i)) = hit {
        m.show_track_menu(i, Some((x, y)));
    }
}
