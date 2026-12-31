// 桌面歌词窗口原生右键快捷菜单：一键切换样式、配色主题、贴左全高、锁定与关闭。

use super::Desktop;
use crate::{
    model::Model,
    shell::{Cmd, DesktopLyricsPreset, DesktopLyricsStyle},
};
use windows::{
    core::HSTRING,
    Win32::{Foundation::*, UI::WindowsAndMessaging::*},
};

const ID_STYLE_CLASSIC: u32 = 101;
const ID_STYLE_FISHEYE: u32 = 102;
const ID_PRESET: u32 = 201;
const ID_FIT_LEFT: u32 = 301;
const ID_LOCK: u32 = 302;
const ID_CLOSE: u32 = 303;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum MenuAction {
    None,
    Style(DesktopLyricsStyle),
    Preset(DesktopLyricsPreset),
    Orb(DesktopLyricsPreset, bool),
    FitLeft,
    Lock,
    Close,
}

pub(super) fn action_for_id(id: u32) -> MenuAction {
    match id {
        ID_STYLE_CLASSIC => MenuAction::Style(DesktopLyricsStyle::Classic),
        ID_STYLE_FISHEYE => MenuAction::Style(DesktopLyricsStyle::LeftFisheye),
        ID_FIT_LEFT => MenuAction::FitLeft,
        ID_LOCK => MenuAction::Lock,
        ID_CLOSE => MenuAction::Close,
        401..=406 | 411..=416 => {
            MenuAction::Orb(DesktopLyricsPreset::ALL[(id % 10 - 1) as usize], id >= 411)
        }
        _ => id
            .checked_sub(ID_PRESET)
            .and_then(|i| DesktopLyricsPreset::ALL.get(i as usize))
            .map_or(MenuAction::None, |&p| MenuAction::Preset(p)),
    }
}

unsafe fn append(menu: HMENU, checked: bool, id: u32, label: &str) {
    let flags = if checked {
        MF_STRING | MF_CHECKED
    } else {
        MF_STRING
    };
    let _ = AppendMenuW(menu, flags, id as usize, &HSTRING::from(label));
}

pub(super) fn show_context_menu(hwnd: HWND, m: &Model) -> MenuAction {
    unsafe {
        let Ok(menu) = CreatePopupMenu() else {
            return MenuAction::None;
        };
        let style = m.shell.prefs.desktop_style;
        let pair = m.shell.prefs.lyric_pair();
        append(
            menu,
            style == DesktopLyricsStyle::Classic,
            ID_STYLE_CLASSIC,
            "经典居中",
        );
        append(
            menu,
            style == DesktopLyricsStyle::LeftFisheye,
            ID_STYLE_FISHEYE,
            "左侧鱼眼",
        );
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
        for (i, choice) in DesktopLyricsPreset::ALL.into_iter().enumerate() {
            append(
                menu,
                pair == [choice; 2],
                ID_PRESET + i as u32,
                &format!("配色 · {}", choice.label()),
            );
        }
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
        for (side, name) in ["深底亮字", "浅底深字"].into_iter().enumerate() {
            if let Ok(sub) = CreatePopupMenu() {
                for (i, choice) in DesktopLyricsPreset::ALL[..6].iter().enumerate() {
                    append(
                        sub,
                        pair[side] == *choice,
                        401 + side as u32 * 10 + i as u32,
                        choice.label(),
                    );
                }
                if AppendMenuW(menu, MF_POPUP, sub.0 as usize, &HSTRING::from(name)).is_err() {
                    let _ = DestroyMenu(sub);
                }
            }
        }
        if style == DesktopLyricsStyle::LeftFisheye {
            append(menu, false, ID_FIT_LEFT, "贴左占满屏幕高度");
        }
        append(menu, false, ID_LOCK, "锁定桌面歌词（鼠标穿透）");
        append(menu, false, ID_CLOSE, "关闭桌面歌词");

        let mut pt = POINT::default();
        let _ = GetCursorPos(&mut pt);
        let _ = SetForegroundWindow(hwnd);
        let picked = crate::watchdog::with_modal_pump(hwnd, || {
            TrackPopupMenu(
                menu,
                TPM_RETURNCMD | TPM_RIGHTBUTTON,
                pt.x,
                pt.y,
                None,
                hwnd,
                None,
            )
        });
        let _ = PostMessageW(Some(hwnd), WM_NULL, WPARAM(0), LPARAM(0));
        let _ = DestroyMenu(menu);
        action_for_id(picked.0 as u32)
    }
}

impl Desktop {
    pub(super) fn handle_context_menu(&mut self, m: &mut Model) -> bool {
        let Some(hwnd) = self.window.as_ref().map(|w| w.hwnd) else {
            return false;
        };
        match show_context_menu(hwnd, m) {
            MenuAction::Style(s) => m.command(Cmd::DesktopStyle(s)),
            MenuAction::Orb(p, side) => m.command(Cmd::DesktopOrb(p, side)),
            MenuAction::Preset(p) => m.command(Cmd::DesktopColorPreset(p)),
            MenuAction::FitLeft => {
                if let Some(w) = self.window.as_mut() {
                    w.fit_fisheye_left_half(m);
                }
            }
            MenuAction::Lock => {
                self.set_locked(true);
                m.shell
                    .notice("桌面歌词已锁定穿透，悬停片刻可点击锁形图标解锁");
            }
            MenuAction::Close => {
                m.shell.prefs.desktop = false;
                self.window = None;
                self.locked = false;
                m.save();
                return true;
            }
            MenuAction::None => {}
        }
        false
    }
}
