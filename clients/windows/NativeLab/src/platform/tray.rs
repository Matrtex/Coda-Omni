// 系统托盘静默注册、曲目悬浮提示与原生液态玻璃右键弹层（失败回退系统菜单，无通知弹窗）。

mod canvas;
mod input;
mod layout;
mod popup;
mod render;
mod tooltip;

use crate::{
    desktop::Desktop,
    media::PlayMode,
    model::{Action, Model, Page},
    shell::Cmd,
};
use std::time::Instant;
use windows::{
    core::HSTRING,
    Win32::{Foundation::*, UI::Shell::*, UI::WindowsAndMessaging::*},
};

const TRAY_ID: u32 = 1;
const MAX_TIP_UTF16: usize = 127;
const MAX_HEADER_CHARS: usize = 64;
const CONTEXT_DEDUP_MS: u128 = 250;

const CMD_RESTORE: usize = 1;
const CMD_TOGGLE: usize = 2;
const CMD_PREV: usize = 3;
const CMD_NEXT: usize = 4;
const CMD_FAVORITE: usize = 5;
const CMD_MODE_BASE: usize = 10;
const CMD_MUTE: usize = 20;
const CMD_VOL_UP: usize = 21;
const CMD_VOL_DOWN: usize = 22;
const CMD_VOL_100: usize = 23;
const CMD_VOL_80: usize = 24;
const CMD_VOL_50: usize = 25;
const CMD_VOL_25: usize = 26;
const CMD_VOL_0: usize = 27;
const CMD_LYRICS: usize = 30;
const CMD_LYRICS_LOCK: usize = 31;
const CMD_LYRICS_STYLE: usize = 32;
const CMD_THEME: usize = 40;
const CMD_SETTINGS: usize = 41;
const CMD_EXIT: usize = 50;

const MODES: [PlayMode; 4] = [
    PlayMode::RepeatAll,
    PlayMode::Shuffle,
    PlayMode::RepeatOne,
    PlayMode::Sequence,
];
const VOLUME_PRESETS: [(usize, u32, &str); 5] = [
    (CMD_VOL_100, 100, "100%"),
    (CMD_VOL_80, 80, "80%"),
    (CMD_VOL_50, 50, "50%"),
    (CMD_VOL_25, 25, "25%"),
    (CMD_VOL_0, 0, "0%"),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    None,
    Restore,
    Theme,
    Settings,
    Exit,
}

fn clean_text(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn truncate_chars(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        return text.to_owned();
    }
    let mut out: String = text.chars().take(max_chars.saturating_sub(1)).collect();
    out.push('…');
    out
}

fn encode_tip(text: &str) -> [u16; 128] {
    let mut buf = [0u16; 128];
    let mut len = 0usize;
    for ch in text.chars() {
        let ch = if ch.is_control() { ' ' } else { ch };
        let needed = ch.len_utf16();
        if len + needed > MAX_TIP_UTF16 {
            break;
        }
        len += ch.encode_utf16(&mut buf[len..]).len();
    }
    buf
}

fn active_track(m: &Model) -> Option<(usize, String, String)> {
    let idx = m.display_index();
    if idx >= m.count() {
        return None;
    }
    let (title, artist) = m.info(idx);
    let title = clean_text(title);
    if title.is_empty() {
        return None;
    }
    Some((idx, title, clean_text(artist)))
}

pub fn tooltip_text(m: &Model) -> String {
    let product = env!("APP_PRODUCT");
    match active_track(m) {
        Some((_, title, artist)) if !artist.is_empty() => {
            format!("{product} · {title} - {artist}")
        }
        Some((_, title, _)) => format!("{product} · {title}"),
        None => format!("{product} · 正在后台运行"),
    }
}

fn volume_percent(volume: f32) -> u32 {
    if !volume.is_finite() {
        return 0;
    }
    (volume.clamp(0., 1.) * 100.).round() as u32
}

fn volume_label(volume: f32) -> String {
    if volume <= 0.001 {
        "静音".to_owned()
    } else {
        format!("{}%", volume_percent(volume))
    }
}

fn is_muted(volume: f32) -> bool {
    volume <= 0.01
}

fn set_volume_with_hud(m: &mut Model, level: f32) {
    m.media.set_volume(level);
    m.shell.micro.hud = 0.95;
}

fn base_data(hwnd: HWND) -> NOTIFYICONDATAW {
    NOTIFYICONDATAW {
        cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: TRAY_ID,
        ..Default::default()
    }
}

pub fn is_actionable_tray_message(kind: u32) -> bool {
    matches!(
        kind & 0xFFFF,
        WM_LBUTTONUP | WM_LBUTTONDBLCLK | WM_RBUTTONUP | WM_CONTEXTMENU
    )
}

pub unsafe fn handle_callback(hwnd: HWND, wp: WPARAM, lp: LPARAM) {
    if is_actionable_tray_message(lp.0 as u32) {
        let _ = PostMessageW(Some(hwnd), super::MENU, wp, lp);
    }
}

fn should_skip_duplicate_context(kind: u32, last_open: Option<Instant>) -> bool {
    (kind & 0xFFFF) == WM_CONTEXTMENU
        && last_open.is_some_and(|t| t.elapsed().as_millis() < CONTEXT_DEDUP_MS)
}

fn add_data(hwnd: HWND, tip: &str) -> NOTIFYICONDATAW {
    let mut data = base_data(hwnd);
    // 静默入托盘：仅注册回调消息、图标与悬浮文本，不发送系统通知。
    data.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
    data.uCallbackMessage = super::TRAY;
    data.hIcon = super::small_app_icon().unwrap_or_default();
    data.szTip = encode_tip(tip);
    data
}

fn tip_data(hwnd: HWND, tip: &str) -> NOTIFYICONDATAW {
    let mut data = base_data(hwnd);
    data.uFlags = NIF_TIP;
    data.szTip = encode_tip(tip);
    data
}

fn header_label(m: &Model) -> String {
    match active_track(m) {
        Some((_, title, artist)) if !artist.is_empty() => {
            truncate_chars(&format!("{title} - {artist}"), MAX_HEADER_CHARS)
        }
        Some((_, title, _)) => truncate_chars(&title, MAX_HEADER_CHARS),
        None => format!("{} · 选一首音乐开始聆听", env!("APP_PRODUCT")),
    }
}

fn apply_mode(m: &mut Model, target: PlayMode) {
    for _ in 0..MODES.len() {
        if m.media.mode == target {
            break;
        }
        m.command(Cmd::Mode);
    }
}

pub fn dispatch(cmd: usize, m: &mut Model, desktop: &mut Desktop) -> Outcome {
    match cmd {
        CMD_RESTORE => return Outcome::Restore,
        CMD_TOGGLE => m.click(Action::Toggle),
        CMD_PREV => m.click(Action::Step(-1)),
        CMD_NEXT => m.click(Action::Step(1)),
        CMD_FAVORITE => {
            if let Some((idx, _, _)) = active_track(m) {
                if !m.demo() {
                    m.command(Cmd::Favorite(idx));
                }
            }
        }
        c if (CMD_MODE_BASE..CMD_MODE_BASE + MODES.len()).contains(&c) => {
            apply_mode(m, MODES[c - CMD_MODE_BASE]);
        }
        CMD_MUTE => {
            m.command(Cmd::Mute);
            m.shell.micro.hud = 0.95;
        }
        CMD_VOL_UP => set_volume_with_hud(m, m.media.volume() + 0.05),
        CMD_VOL_DOWN => set_volume_with_hud(m, m.media.volume() - 0.05),
        CMD_VOL_100 => set_volume_with_hud(m, 1.0),
        CMD_VOL_80 => set_volume_with_hud(m, 0.8),
        CMD_VOL_50 => set_volume_with_hud(m, 0.5),
        CMD_VOL_25 => set_volume_with_hud(m, 0.25),
        CMD_VOL_0 => set_volume_with_hud(m, 0.0),
        CMD_LYRICS => {
            m.shell.prefs.desktop = !m.shell.prefs.desktop;
            m.save();
        }
        CMD_LYRICS_LOCK => {
            if !m.shell.prefs.desktop {
                m.shell.prefs.desktop = true;
                m.save();
            }
            if desktop.toggle_lock() {
                m.shell.notice("桌面歌词已锁定穿透，可在右下角托盘菜单解锁");
            } else {
                m.shell.notice("桌面歌词已解锁");
            }
        }
        CMD_LYRICS_STYLE => {
            let next = m.shell.prefs.desktop_style.toggle();
            m.command(Cmd::DesktopStyle(next));
        }
        CMD_THEME => return Outcome::Theme,
        CMD_SETTINGS => {
            m.command(Cmd::Go(Page::Settings));
            return Outcome::Settings;
        }
        CMD_EXIT => return Outcome::Exit,
        _ => {}
    }
    Outcome::None
}

unsafe fn append_item(menu: HMENU, flags: MENU_ITEM_FLAGS, id: usize, label: &str) {
    let _ = AppendMenuW(menu, flags, id, &HSTRING::from(label));
}

unsafe fn build_menu(m: &Model, desktop_locked: bool) -> windows::core::Result<HMENU> {
    let menu = CreatePopupMenu()?;
    append_item(menu, MF_STRING | MF_GRAYED, 0, &header_label(m));
    let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
    let restore_label = format!("显示 {} 主窗口", env!("APP_PRODUCT"));
    append_item(menu, MF_STRING, CMD_RESTORE, &restore_label);
    let _ = SetMenuDefaultItem(menu, CMD_RESTORE as u32, 0);
    append_item(
        menu,
        MF_STRING,
        CMD_TOGGLE,
        if m.playing() {
            "暂停播放"
        } else {
            "继续播放"
        },
    );
    append_item(menu, MF_STRING, CMD_PREV, "上一首");
    append_item(menu, MF_STRING, CMD_NEXT, "下一首");

    let track = active_track(m);
    let can_fav = track.is_some() && !m.demo();
    let liked = track.is_some_and(|(idx, _, _)| m.favorite_checked(idx));
    let mut fav_flags = MF_STRING;
    if !can_fav {
        fav_flags |= MF_GRAYED;
    } else if liked {
        fav_flags |= MF_CHECKED;
    }
    append_item(
        menu,
        fav_flags,
        CMD_FAVORITE,
        if liked { "取消喜欢" } else { "我喜欢" },
    );

    let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
    let mode_menu = CreatePopupMenu()?;
    let active_mode = MODES
        .iter()
        .position(|&mode| mode == m.media.mode)
        .unwrap_or(0);
    for (i, mode) in MODES.iter().enumerate() {
        append_item(mode_menu, MF_STRING, CMD_MODE_BASE + i, mode.label());
    }
    let _ = CheckMenuRadioItem(
        mode_menu,
        CMD_MODE_BASE as u32,
        (CMD_MODE_BASE + MODES.len() - 1) as u32,
        (CMD_MODE_BASE + active_mode) as u32,
        MF_BYCOMMAND.0,
    );
    let _ = AppendMenuW(
        menu,
        MF_POPUP,
        mode_menu.0 as usize,
        &HSTRING::from(format!("播放模式 · {}", m.media.mode.label())),
    );

    let volume = m.media.volume();
    let vol_menu = CreatePopupMenu()?;
    let muted = is_muted(volume);
    append_item(
        vol_menu,
        if muted {
            MF_STRING | MF_CHECKED
        } else {
            MF_STRING
        },
        CMD_MUTE,
        if muted { "恢复音量" } else { "静音" },
    );
    let _ = AppendMenuW(vol_menu, MF_SEPARATOR, 0, None);
    append_item(vol_menu, MF_STRING, CMD_VOL_UP, "增大音量 (+5%)");
    append_item(vol_menu, MF_STRING, CMD_VOL_DOWN, "减小音量 (-5%)");
    let _ = AppendMenuW(vol_menu, MF_SEPARATOR, 0, None);
    let pct = volume_percent(volume);
    for (id, value, label) in VOLUME_PRESETS {
        let flags = if pct == value {
            MF_STRING | MF_CHECKED
        } else {
            MF_STRING
        };
        append_item(vol_menu, flags, id, label);
    }
    let _ = AppendMenuW(
        menu,
        MF_POPUP,
        vol_menu.0 as usize,
        &HSTRING::from(format!("音量 · {}", volume_label(volume))),
    );

    let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
    append_item(
        menu,
        if m.shell.prefs.desktop {
            MF_STRING | MF_CHECKED
        } else {
            MF_STRING
        },
        CMD_LYRICS,
        "桌面歌词",
    );
    append_item(
        menu,
        if desktop_locked {
            MF_STRING | MF_CHECKED
        } else {
            MF_STRING
        },
        CMD_LYRICS_LOCK,
        if desktop_locked {
            "解锁桌面歌词"
        } else {
            "锁定桌面歌词"
        },
    );
    append_item(
        menu,
        MF_STRING,
        CMD_LYRICS_STYLE,
        &format!("桌面歌词样式 · {}", m.shell.prefs.desktop_style.label()),
    );

    let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
    append_item(
        menu,
        MF_STRING,
        CMD_THEME,
        if m.light {
            "切换深色外观"
        } else {
            "切换浅色外观"
        },
    );
    append_item(menu, MF_STRING, CMD_SETTINGS, "设置与检查更新");
    let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
    let exit_label = format!("退出 {}", env!("APP_PRODUCT"));
    append_item(menu, MF_STRING, CMD_EXIT, &exit_label);
    Ok(menu)
}

#[derive(Default)]
pub struct Tray {
    attempted: bool,
    tooltip: String,
    last_track: Option<(usize, u64, usize)>,
    last_context_open: Option<Instant>,
    tip_worker: tooltip::TooltipWorker,
}

impl Tray {
    pub fn ensure_attached(&mut self, hwnd: HWND, m: &Model, force_retry: bool) -> bool {
        if self.tip_worker.is_attached() {
            self.sync_tooltip(hwnd, m);
            return true;
        }
        if self.attempted && !force_retry {
            return false;
        }
        self.attempted = true;
        let tip = tooltip_text(m);
        self.tooltip = tip.clone();
        self.tip_worker.request_attach(hwnd, tip, false, force_retry)
    }

    pub fn sync_tooltip(&mut self, hwnd: HWND, m: &Model) {
        if !self.tip_worker.is_attached() {
            return;
        }
        let key = (m.display_index(), m.media.revision, m.count());
        let track_changed = self.last_track != Some(key);
        if !track_changed && !self.tip_worker.retry_due(&self.tooltip) {
            return;
        }
        self.last_track = Some(key);
        let tip = tooltip_text(m);
        if !track_changed && tip == self.tooltip && !self.tip_worker.retry_due(&tip) {
            return;
        }
        self.tooltip = tip.clone();
        self.tip_worker.schedule(hwnd, tip);
    }

    pub unsafe fn restore(&mut self, hwnd: HWND) {
        if !self.attempted && !self.tip_worker.is_attached() {
            return;
        }
        let tip = if self.tooltip.is_empty() {
            env!("APP_PRODUCT").to_owned()
        } else {
            self.tooltip.clone()
        };
        let _ = self.tip_worker.request_attach(hwnd, tip, true, false);
    }

    pub unsafe fn handle_event(
        &mut self,
        hwnd: HWND,
        kind: u32,
        m: &mut Model,
        desktop: &mut Desktop,
    ) {
        let cmd = match kind & 0xFFFF {
            WM_LBUTTONUP | WM_LBUTTONDBLCLK => CMD_RESTORE,
            WM_RBUTTONUP | WM_CONTEXTMENU => {
                if should_skip_duplicate_context(kind, self.last_context_open) {
                    return;
                }
                self.last_context_open = Some(Instant::now());
                let mut pt = POINT::default();
                let _ = GetCursorPos(&mut pt);
                if let Ok(outcome) = popup::show(hwnd, pt, m, desktop) {
                    apply_outcome(hwnd, outcome, m);
                    self.sync_tooltip(hwnd, m);
                    return;
                }
                let Ok(menu) = build_menu(m, desktop.locked()) else {
                    return;
                };
                let _ = SetForegroundWindow(hwnd);
                let item = crate::watchdog::with_modal_pump(hwnd, || {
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
                item.0 as usize
            }
            _ => 0,
        };
        apply_outcome(hwnd, dispatch(cmd, m, desktop), m);
        self.sync_tooltip(hwnd, m);
    }

    pub unsafe fn delete(&mut self, hwnd: HWND) {
        self.tip_worker.request_delete(hwnd);
        self.attempted = false;
        self.tooltip.clear();
    }
}

fn switch_theme(m: &mut Model, origin: Option<(f32, f32)>) {
    m.command(Cmd::Theme);
    // 沿用主窗口动效决策与帧率，仅替换触发位置。隐藏时只更新主题。
    m.wave = m.wave.zip(origin).map(|((_, _, k), (x, y))| (x, y, k));
}

unsafe fn apply_outcome(hwnd: HWND, outcome: Outcome, m: &mut Model) {
    match outcome {
        Outcome::Theme => {
            // 托盘位置在窗口外，采用内容区右下角作为波纹原点，不改动鼠标状态。
            let mut r = RECT::default();
            let visible = IsWindowVisible(hwnd).as_bool() && !IsIconic(hwnd).as_bool()
                && GetClientRect(hwnd, &mut r).is_ok();
            let origin = visible.then(|| {
                let dip = 96. / super::GetDpiForWindow(hwnd).max(96) as f32;
                let inset = super::margin(hwnd) * 2;
                ((r.right - inset) as f32 * dip, (r.bottom - inset) as f32 * dip)
            });
            switch_theme(m, origin);
        }
        Outcome::Restore | Outcome::Settings => {
            let mode = if IsIconic(hwnd).as_bool() {
                SW_RESTORE
            } else {
                SW_SHOW
            };
            let _ = ShowWindow(hwnd, mode);
            let _ = BringWindowToTop(hwnd);
            let _ = SetForegroundWindow(hwnd);
        }
        Outcome::Exit => {
            let _ = DestroyWindow(hwnd);
        }
        Outcome::None => {}
    }
}

#[cfg(test)]
mod tests;
