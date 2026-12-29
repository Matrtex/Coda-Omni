// 原生文件选择、输入法编辑框、通知区域、快捷键和无标题栏窗口行为。
mod input;
mod qr_image;
mod tray;
pub use input::{keyboard, media_key, menu};
use super::*;
use crate::shell::{Cmd, Edit, Panel};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::Controls::EM_SETSEL;

pub const TRAY: u32 = WM_APP + 5;
pub const CLOSE: u32 = WM_APP + 6;
pub const MENU: u32 = WM_APP + 7;
pub const RESTORE_TRAY: u32 = WM_APP + 8;
pub const DIALOG_EDIT_ID: i32 = 101;
pub fn taskbar_created() -> u32 {
    static ID: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
    *ID.get_or_init(|| unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) })
}
thread_local! {
    pub static CUSTOM: std::cell::Cell<bool>=const{std::cell::Cell::new(false)};
}
pub mod cursor;
mod picker;
mod search;
use picker::pick;
use search::field_geometry;
#[cfg(test)]
use search::search_geometry;
thread_local! {pub static STAGE:std::cell::Cell<bool>=const{std::cell::Cell::new(false)};}
thread_local! { static FIELD_LIGHT:std::cell::Cell<bool>=const{std::cell::Cell::new(true)}; }
fn field_colors() -> (COLORREF, COLORREF) {
    let palette = crate::wall::hub::SearchHubPalette::for_theme(FIELD_LIGHT.get());
    let bgr = |rgb: u32| COLORREF(rgb.swap_bytes() >> 8);
    (bgr(palette.text_primary.0), bgr(palette.input_bg.0))
}
pub unsafe fn edit_brush(w: WPARAM) -> LRESULT {
    let dc = HDC(w.0 as *mut _);
    let (ink, bg) = field_colors();
    SetTextColor(dc, ink);
    SetBkColor(dc, bg);
    SetDCBrushColor(dc, bg);
    LRESULT(GetStockObject(DC_BRUSH).0 as isize)
}
unsafe fn margin(hwnd: HWND) -> i32 {
    if CUSTOM.get() && !IsZoomed(hwnd).as_bool() {
        (crate::window_rect::SHADOW_MARGIN * crate::ui_scale::current() as f32 / 96.).round()
            as i32
    } else {
        0
    }
}
pub(crate) unsafe fn composing(hwnd: HWND) -> bool {
    use windows::Win32::UI::Input::Ime::*;
    let imc = ImmGetContext(hwnd);
    if imc.is_invalid() {
        return false;
    }
    let active = ImmGetCompositionStringW(imc, GCS_COMPSTR, None, 0) > 0;
    let _ = ImmReleaseContext(hwnd, imc);
    active
}
struct Field {
    transparent: bool,
    dpi: i32,
    geometry: [i32; 4],
    hwnd: HWND,
    kind: Edit,
    font: HFONT,
}
impl Drop for Field {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyWindow(self.hwnd);
            let _ = DeleteObject(self.font.into());
        }
    }
}
pub struct Host {
    hwnd: HWND,
    field: Option<Field>,
    tray: tray::Tray,
    keys: bool,
    pinned: bool,
}
pub fn app_icon() -> Result<HICON> {
    unsafe {
        LoadIconW(
            Some(GetModuleHandleW(None)?.into()),
            windows::core::PCWSTR(101usize as *const u16),
        )
    }
}
pub fn small_app_icon() -> Result<HICON> {
    unsafe {
        let cx = GetSystemMetrics(SM_CXSMICON).max(16);
        let cy = GetSystemMetrics(SM_CYSMICON).max(16);
        LoadImageW(
            Some(GetModuleHandleW(None)?.into()),
            windows::core::PCWSTR(101usize as *const u16),
            IMAGE_ICON,
            cx,
            cy,
            LR_SHARED,
        )
        .map(|h| HICON(h.0))
        .or_else(|_| app_icon())
    }
}
pub unsafe fn tray_callback(hwnd: HWND, wp: WPARAM, lp: LPARAM) {
    tray::handle_callback(hwnd, wp, lp);
}
unsafe fn field_font(kind: Edit, scale: i32) -> HFONT {
    CreateFontW(
        if !kind.dialog() {
            -14 * scale / 96
        } else {
            -16 * scale / 96
        },
        0,
        0,
        0,
        400,
        0,
        0,
        0,
        DEFAULT_CHARSET,
        OUT_DEFAULT_PRECIS,
        CLIP_DEFAULT_PRECIS,
        CLEARTYPE_QUALITY,
        0,
        w!("Microsoft YaHei UI"),
    )
}
impl Host {
    pub fn new(hwnd: HWND) -> Self {
        Self {
            hwnd,
            field: None,
            tray: tray::Tray::default(),
            keys: false,
            pinned: false,
        }
    }
    unsafe fn field(&mut self, kind: Edit, m: &Model) -> Result<()> {
        self.field = None;
        let mut r = RECT::default();
        GetClientRect(self.hwnd, &mut r)?;
        let scale = crate::ui_scale::current() as i32;
        FIELD_LIGHT.set(search::field_light(kind, m));
        let [x, y, width, h] = search::active_geometry(kind, m, r, scale, margin(self.hwnd))
            .ok_or_else(|| windows::core::Error::from(windows::Win32::Foundation::E_INVALIDARG))?;
        let proxy;
        let initial = match kind {
            Edit::Search => &m.shell.query,
            Edit::Hub => &m.online.hub,
            Edit::Rename(i) => m.media.playlists.get(i).map_or("", |p| &p.name),
            Edit::Proxy => {
                proxy = m.online.proxy.address();
                &proxy
            }
            Edit::Comment(_) => &m.online.composer.draft,
            Edit::Create | Edit::LxUrl => "",
        };
        // 无重定向窗口中的系统编辑框用分层子窗口呈现，保留系统选区和输入法。
        let mut style = WINDOW_EX_STYLE::default();
        if CUSTOM.get() {
            style |= WS_EX_LAYERED;
        }
        let field = CreateWindowExW(
            style,
            w!("EDIT"),
            &HSTRING::from(initial),
            WS_VISIBLE | WS_CHILD | WS_TABSTOP | WINDOW_STYLE(ES_AUTOHSCROLL as u32),
            x,
            y,
            width,
            h,
            Some(self.hwnd),
            kind.dialog().then_some(HMENU(DIALOG_EDIT_ID as usize as *mut _)),
            None,
            None,
        )?;
        let transparent = kind == Edit::Search && initial.is_empty();
        if CUSTOM.get() {
            if let Err(error) = search::layer(field, transparent) {
                let _ = DestroyWindow(field);
                return Err(error);
            }
        }
        let font = field_font(kind, scale);
        SendMessageW(
            field,
            WM_SETFONT,
            Some(WPARAM(font.0 as usize)),
            Some(LPARAM(1)),
        );
        let start = if matches!(kind, Edit::Comment(_)) { initial.encode_utf16().count() } else { 0 };
        SendMessageW(field, EM_SETSEL, Some(WPARAM(start)), Some(LPARAM(-1)));
        self.field = Some(Field {
            transparent,
            dpi: scale,
            geometry: [x, y, width, h],
            hwnd: field,
            kind,
            font,
        });
        let _ = SetFocus(Some(field));
        Ok(())
    }
    pub unsafe fn editing(&mut self, msg: &MSG, m: &mut Model) -> bool {
        let Some(field) = &self.field else {
            m.mosaic.cancel_hot();
            return false;
        };
        let hwnd = self.hwnd;
        let point = || {
            let scale = 96. / crate::ui_scale::current() as f32;
            let inset = margin(hwnd) as f32;
            (
                (msg.lParam.0 as i16 as f32 - inset) * scale,
                ((msg.lParam.0 >> 16) as i16 as f32 - inset) * scale,
            )
        };
        if m.mosaic.holding_hot() {
            if field.kind != Edit::Search
                || msg.message == CAPTURE_LOST
                || msg.message == WM_KEYDOWN
            {
                m.mosaic.cancel_hot();
            } else if msg.hwnd == self.hwnd && matches!(msg.message, WM_MOUSEMOVE | WM_LBUTTONUP) {
                let (x, y) = point();
                if msg.message == WM_MOUSEMOVE {
                    m.mosaic.move_hot(x, y);
                } else {
                    if let Some(i) = m.mosaic.finish_hot(x, y) {
                        if m.apply_hot_word(i) {
                            self.field = None;
                            m.shell.edit = None;
                            let _ = SetFocus(Some(self.hwnd));
                        }
                    }
                    let mut rc = RECT::default();
                    let out = GetClientRect(self.hwnd, &mut rc).is_ok() && {
                        let s = 96. / crate::ui_scale::current() as f32;
                        let ins = margin(self.hwnd) as f32 * s;
                        x < 0. || y < 0. || x >= rc.right as f32 * s - ins * 2. || y >= rc.bottom as f32 * s - ins * 2.
                    };
                    if out { m.leave_pointer(false); cursor::reset(); }
                    else { window_loop::arm_mouse_leave(self.hwnd, &mut m.shell.scrolling.tracking); }
                }
                return true;
            }
        }
        if msg.hwnd == field.hwnd
            && msg.message == WM_KEYDOWN
            && msg.wParam.0 == VK_A.0 as usize
            && GetKeyState(VK_CONTROL.0 as i32) < 0
            && !composing(field.hwnd)
        {
            SendMessageW(field.hwnd, EM_SETSEL, Some(WPARAM(0)), Some(LPARAM(-1)));
            return true;
        }
        // Esc 收起后，只有再次点击、重新获焦或修改草稿才恢复联想。
        if field.kind == Edit::Search
            && msg.hwnd == field.hwnd
            && msg.message == WM_LBUTTONDOWN
            && m.mosaic.suggest.dismissed
        {
            m.mosaic.suggest.on_focus();
            let _ = InvalidateRect(Some(hwnd), None, false);
        }
        if let Some(handled) = self.handle_search_key(msg, m) {
            return handled;
        }
        let field = self.field.as_ref().unwrap();
        if let Edit::Comment(id) = field.kind {
            let key = msg.hwnd == field.hwnd && msg.message == WM_KEYDOWN
                && [VK_ESCAPE.0, VK_RETURN.0].contains(&(msg.wParam.0 as u16));
            let click = msg.hwnd == self.hwnd && msg.message == WM_LBUTTONDOWN;
            if !click && !key {
                return false;
            }
            if composing(field.hwnd) {
                return click;
            }
            let (x, y) = point();
            if click && m.hit(x, y) == Some(Action::Do(Cmd::Input(field.kind))) {
                let _ = SetFocus(Some(field.hwnd));
                return true;
            }
            if id == m.index() && m.online.composer.writable {
                let mut text = vec![0; GetWindowTextLengthW(field.hwnd) as usize + 1];
                let n = GetWindowTextW(field.hwnd, &mut text);
                m.online.composer.draft = String::from_utf16_lossy(&text[..n as usize]);
                if key && msg.wParam.0 == VK_RETURN.0 as usize {
                    m.command(Cmd::PostComment(id));
                }
            }
            self.field = None;
            m.shell.edit = None;
            m.shell.edit_focused = false;
            let _ = SetFocus(Some(self.hwnd));
            // 点击外部仍交给正常的按下与抬起事件处理，圆钮与回车共用一个提交命令。
            return key;
        }
        if msg.hwnd == field.hwnd
            && msg.message == WM_KEYDOWN
            && [VK_ESCAPE.0, VK_RETURN.0].contains(&(msg.wParam.0 as u16))
        {
            if composing(field.hwnd) {
                return false;
            }
            if msg.wParam.0 == VK_RETURN.0 as usize {
                let mut text = vec![0; 4097];
                let n = GetWindowTextW(field.hwnd, &mut text);
                m.submit(field.kind, &String::from_utf16_lossy(&text[..n as usize]));
            }
        } else if msg.hwnd != self.hwnd || msg.message != WM_LBUTTONDOWN {
            return false;
        } else if field.kind == Edit::Search {
            let (x, y) = point();
            return self.handle_search_click(x, y, m);
        } else {
            let (x, y) = point();
            if matches!(m.hit(x, y), Some(Action::Theme | Action::Do(Cmd::PickDraftCover | Cmd::ClearDraftCover))) {
                return false;
            }
            // 原生文字区之外的圆角和留白也属于输入框，点击只恢复焦点。
            let mut client = RECT::default();
            if GetClientRect(hwnd, &mut client).is_ok() {
                let dip = 96. / crate::ui_scale::current() as f32;
                let inset = 2 * margin(hwnd);
                let size = |px| (px - inset) as f32 * dip;
                let pill = crate::panel::input_pill(size(client.right), size(client.bottom));
                if crate::paint::inside(pill, x, y) {
                    let _ = SetFocus(Some(field.hwnd));
                    return true;
                }
            }
        }
        m.mosaic.set_draft_empty(None);
        m.mosaic.suggest.clear();
        self.field = None;
        m.shell.edit = None;
        m.shell.edit_focused = false;
        m.shell.draft_playlist_cover = None;
        let _ = SetFocus(Some(self.hwnd));
        true
    }
    unsafe fn hotkeys(&mut self, enable: bool, m: &mut Model) {
        for id in 0..3 {
            let _ = UnregisterHotKey(Some(self.hwnd), id + 81);
        }
        self.keys = false;
        if !enable {
            return;
        }
        for (i, k) in [VK_SPACE, VK_LEFT, VK_RIGHT].iter().enumerate() {
            if RegisterHotKey(
                Some(self.hwnd),
                81 + i as i32,
                MOD_CONTROL | MOD_ALT | MOD_NOREPEAT,
                k.0 as u32,
            )
            .is_err()
            {
                for n in 0..i {
                    let _ = UnregisterHotKey(Some(self.hwnd), n as i32 + 81);
                }
                m.shell.notice("快捷键已被占用");
                m.shell.prefs.hotkeys = false;
                return;
            }
        }
        self.keys = true;
    }
    pub unsafe fn sync(&mut self, m: &mut Model) {
        STAGE.set(m.stage.open || m.shell.panel.is_some());
        let open = |url: &str| {
            let target = HSTRING::from(url);
            ShellExecuteW(Some(self.hwnd), w!("open"), &target, None, None, SW_SHOWNORMAL).0 as isize > 32
        };
        match m.shell.pending.take() {
            Some(c @ (Cmd::Files | Cmd::Migrate | Cmd::Folder | Cmd::PluginFile | Cmd::LxFile)) => {
                match pick(self.hwnd, c) {
                    Ok(files) if c == Cmd::Migrate => {
                        if let Some(path) = files.into_iter().next() {
                            m.media.migrate_legacy(path);
                        }
                    }
                    Ok(files) if c == Cmd::LxFile && files.iter().any(|p| {
                        !p.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("js"))
                    }) => m.shell.notice("请选择 .js 格式的洛雪脚本"),
                    Ok(files) => m.import_paths(files),
                    Err(e) if e.code() != ERROR_CANCELLED.to_hresult() => {
                        m.shell.notice("无法读取所选路径")
                    }
                    _ => {}
                }
            }
            Some(c @ (Cmd::ImportPlaylists | Cmd::ExportAllPlaylists | Cmd::ExportPlaylist(_) | Cmd::PickDraftCover | Cmd::PickPlaylistCover(_))) => {
                picker::handle_playlist_cmd(self.hwnd, m, c);
            }
            Some(Cmd::Input(kind)) => {
                if self.field(kind, m).is_ok() {
                    m.shell.edit = Some(kind);
                    if kind == Edit::Search
                        && m.shell.query.trim().is_empty()
                        && !m.mosaic.library_only
                    {
                        m.online.load_hot_words();
                    }
                } else {
                    m.shell.notice("无法打开输入框");
                }
            }
            Some(Cmd::CopyQr(id)) => {
                if let Some((current, path)) = &m.online.qr {
                    if *current == id
                        && m.shell.panel == Some(Panel::Qr)
                        && !m.online.refreshing_qr()
                    {
                        m.shell
                            .notice(if qr_image::copy(self.hwnd, path).is_some() {
                                "已复制二维码，请勿发给他人"
                            } else {
                                "无法复制二维码，请稍后重试"
                            });
                    }
                }
            }
            Some(Cmd::OpenLoginSite) if m.shell.panel == Some(Panel::Qr) && !m.shell.leaving => {
                m.online.open_login_site(open);
            }
            Some(Cmd::OpenPlayer(i)) => {
                if !m.player_url(i).as_deref().is_some_and(open) {
                    m.shell.notice("无法打开官方播放器，请检查插件状态和默认浏览器");
                }
            }
            Some(Cmd::ReleaseNotes) => {
                if !open("https://github.com/Matrtex/Coda-Omni/releases") {
                    m.shell.notice("无法打开发行页面");
                }
            }
            Some(Cmd::Minimize) => {
                let _ = ShowWindow(self.hwnd, SW_MINIMIZE);
            }
            Some(Cmd::Maximize) => {
                let _ = ShowWindow(
                    self.hwnd,
                    if IsZoomed(self.hwnd).as_bool() {
                        SW_RESTORE
                    } else {
                        SW_MAXIMIZE
                    },
                );
            }
            Some(Cmd::Tray | Cmd::Close) if m.shell.prefs.tray || m.shell.force_tray => {
                m.shell.force_tray = false;
                if self.tray.ensure_attached(self.hwnd, m, true) {
                    let _ = ShowWindow(self.hwnd, SW_HIDE);
                } else {
                    m.shell.notice("系统托盘不可用");
                }
            }
            Some(Cmd::Close | Cmd::Exit) => {
                let _ = DestroyWindow(self.hwnd);
                return;
            }
            Some(Cmd::Desktop) => {
                m.shell.prefs.desktop = !m.shell.prefs.desktop;
                m.save();
            }
            Some(Cmd::Pin) => {
                m.shell.prefs.pinned = !m.shell.prefs.pinned;
                m.save();
            }
            _ => {}
        }
        if self.pinned != m.shell.prefs.pinned {
            self.pinned = m.shell.prefs.pinned;
            let _ = SetWindowPos(
                self.hwnd,
                Some(if self.pinned {
                    HWND_TOPMOST
                } else {
                    HWND_NOTOPMOST
                }),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            );
        }
        if self.keys != m.shell.prefs.hotkeys {
            self.hotkeys(m.shell.prefs.hotkeys, m);
        }
        if IsWindow(Some(self.hwnd)).as_bool() {
            self.tray.ensure_attached(self.hwnd, m, false);
        }
    }
    pub unsafe fn restore_tray(&mut self) {
        self.tray.restore(self.hwnd);
        crate::signin::active::raise_any(true);
    }
    pub unsafe fn tray_event(&mut self, kind: u32, m: &mut Model, desktop: &mut desktop::Desktop) {
        self.tray.handle_event(self.hwnd, kind, m, desktop);
    }
}
impl Drop for Host {
    fn drop(&mut self) {
        unsafe {
            self.tray.delete(self.hwnd);
            if self.keys {
                for id in 0..3 {
                    let _ = UnregisterHotKey(Some(self.hwnd), id + 81);
                }
            }
        }
    }
}
#[cfg(test)]
mod tests;
