// 原生文件选择、输入法编辑框、通知区域、快捷键和无标题栏窗口行为。
use super::*;
use crate::shell::{Cmd, Edit, Panel};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::Controls::EM_SETSEL;

pub const TRAY: u32 = WM_APP + 5;
pub const CLOSE: u32 = WM_APP + 6;
pub const MENU: u32 = WM_APP + 7;
pub const RESTORE_TRAY: u32 = WM_APP + 8;
pub fn taskbar_created() -> u32 {
    static ID: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
    *ID.get_or_init(|| unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) })
}
thread_local! {
    pub static CUSTOM: std::cell::Cell<bool>=const{std::cell::Cell::new(false)};
}
unsafe fn pick(hwnd: HWND, c: Cmd) -> Result<Vec<PathBuf>> {
    let picker: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
    let mut options =
        picker.GetOptions()? | FOS_FORCEFILESYSTEM | FOS_ALLOWMULTISELECT | FOS_DONTADDTORECENT;
    if matches!(c, Cmd::Folder | Cmd::Migrate) {
        options |= FOS_PICKFOLDERS;
    } else {
        let spec = if c == Cmd::PluginFile {
            Common::COMDLG_FILTERSPEC {
                pszName: w!("音乐插件"),
                pszSpec: w!("*.codaplugin;*.qplug;*.js"),
            }
        } else {
            Common::COMDLG_FILTERSPEC {
                pszName: w!("音乐文件"),
                pszSpec: w!("*.wav;*.mp3;*.flac;*.ogg;*.m4a;*.aac;*.wma"),
            }
        };
        picker.SetFileTypes(&[spec])?;
    }
    picker.SetOptions(options)?;
    picker.Show(Some(hwnd))?;
    let files = picker.GetResults()?;
    let mut all = vec![];
    for i in 0..files.GetCount()? {
        let path = files.GetItemAt(i)?.GetDisplayName(SIGDN_FILESYSPATH)?;
        let name = OsString::from_wide(path.as_wide());
        CoTaskMemFree(Some(path.as_ptr().cast()));
        all.push(name.into());
    }
    Ok(all)
}
pub unsafe fn hit(hwnd: HWND, l: LPARAM) -> LRESULT {
    let mut pt = POINT {
        x: l.0 as i16 as i32,
        y: (l.0 >> 16) as i16 as i32,
    };
    let _ = ScreenToClient(hwnd, &mut pt);
    let mut r = RECT::default();
    let _ = GetClientRect(hwnd, &mut r);
    let k = GetDpiForWindow(hwnd) as i32;
    let edge = if IsZoomed(hwnd).as_bool() {
        0
    } else {
        6 * k / 96
    };
    let left = pt.x < edge;
    let right = pt.x >= r.right - edge;
    let top = pt.y < edge;
    let bottom = pt.y >= r.bottom - edge;
    let kind = match (left, right, top, bottom) {
        (true, _, true, _) => HTTOPLEFT,
        (_, true, true, _) => HTTOPRIGHT,
        (true, _, _, true) => HTBOTTOMLEFT,
        (_, true, _, true) => HTBOTTOMRIGHT,
        (true, _, _, _) => HTLEFT,
        (_, true, _, _) => HTRIGHT,
        (_, _, true, _) => HTTOP,
        (_, _, _, true) => HTBOTTOM,
        _ if pt.y < 36 * k / 96
            && pt.x > 240 * k / 96
            && pt.x < r.right - 198 * k / 96
            && !STAGE.get() =>
        {
            HTCAPTION
        }
        _ => HTCLIENT,
    };
    LRESULT(kind as isize)
}
thread_local! {pub static STAGE:std::cell::Cell<bool>=const{std::cell::Cell::new(false)};}
struct Field {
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
    tray: bool,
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
fn tray_data(hwnd: HWND) -> NOTIFYICONDATAW {
    let mut v = NOTIFYICONDATAW {
        cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: 1,
        uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
        uCallbackMessage: TRAY,
        hIcon: app_icon().unwrap_or_default(),
        ..Default::default()
    };
    for (d, c) in v
        .szTip
        .iter_mut()
        .zip("Coda-Omni  ·  原生测试版".encode_utf16())
    {
        *d = c;
    }
    v
}
impl Host {
    pub fn new(hwnd: HWND) -> Self {
        Self {
            hwnd,
            field: None,
            tray: false,
            keys: false,
            pinned: false,
        }
    }
    unsafe fn field(&mut self, kind: Edit, m: &Model) -> Result<()> {
        self.field = None;
        let mut r = RECT::default();
        GetClientRect(self.hwnd, &mut r)?;
        let scale = GetDpiForWindow(self.hwnd) as i32;
        let width = 442 * scale / 96;
        let h = 35 * scale / 96;
        let initial = match kind {
            Edit::Search => &m.shell.query,
            Edit::Hub => &m.online.hub,
            Edit::Rename(i) => m.media.playlists.get(i).map_or("", |p| &p.name),
            Edit::Create | Edit::Proxy => "",
        };
        let field = CreateWindowExW(
            WS_EX_CLIENTEDGE,
            w!("EDIT"),
            &HSTRING::from(initial),
            WS_VISIBLE | WS_CHILD | WS_TABSTOP | WINDOW_STYLE(ES_AUTOHSCROLL as u32),
            (r.right - width) / 2,
            (r.bottom - h) / 2,
            width,
            h,
            Some(self.hwnd),
            None,
            None,
            None,
        )?;
        let font = CreateFontW(
            -16 * scale / 96,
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
        );
        SendMessageW(
            field,
            WM_SETFONT,
            Some(WPARAM(font.0 as usize)),
            Some(LPARAM(1)),
        );
        SendMessageW(field, EM_SETSEL, Some(WPARAM(0)), Some(LPARAM(-1)));
        self.field = Some(Field {
            hwnd: field,
            kind,
            font,
        });
        let _ = SetFocus(Some(field));
        Ok(())
    }
    pub unsafe fn editing(&mut self, msg: &MSG, m: &mut Model) -> bool {
        let Some(field) = &self.field else {
            return false;
        };
        if msg.hwnd == field.hwnd
            && msg.message == WM_KEYDOWN
            && [VK_ESCAPE.0, VK_RETURN.0].contains(&(msg.wParam.0 as u16))
        {
            if msg.wParam.0 == VK_RETURN.0 as usize {
                let mut text = vec![0; 4097];
                let n = GetWindowTextW(field.hwnd, &mut text);
                m.submit(field.kind, &String::from_utf16_lossy(&text[..n as usize]));
            }
        } else if msg.hwnd != self.hwnd || msg.message != WM_LBUTTONDOWN {
            return false;
        }
        self.field = None;
        m.shell.edit = None;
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
        match m.shell.pending.take() {
            Some(c @ (Cmd::Files | Cmd::Migrate | Cmd::Folder | Cmd::PluginFile)) => {
                match pick(self.hwnd, c) {
                    Ok(files) if c == Cmd::Migrate => {
                        if let Some(path) = files.into_iter().next() {
                            m.media.migrate_legacy(path);
                        }
                    }
                    Ok(files) => m.import_paths(files),
                    Err(e) if e.code() != ERROR_CANCELLED.to_hresult() => {
                        m.shell.notice("无法读取所选路径")
                    }
                    _ => {}
                }
            }
            Some(Cmd::Input(kind)) => {
                if self.field(kind, m).is_ok() {
                    m.shell.edit = Some(kind);
                } else {
                    m.shell.notice("无法打开输入框");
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
                if !self.tray {
                    self.tray = Shell_NotifyIconW(NIM_ADD, &tray_data(self.hwnd)).as_bool();
                }
                if self.tray {
                    let _ = ShowWindow(self.hwnd, SW_HIDE);
                } else {
                    m.shell.notice("系统托盘不可用");
                }
            }
            Some(Cmd::Close | Cmd::Exit) => {
                let _ = DestroyWindow(self.hwnd);
            }
            Some(Cmd::Desktop) => m.shell.prefs.desktop = !m.shell.prefs.desktop,
            Some(Cmd::Pin) => m.shell.prefs.pinned = !m.shell.prefs.pinned,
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
    }
    pub unsafe fn restore_tray(&mut self) {
        if self.tray && !Shell_NotifyIconW(NIM_ADD, &tray_data(self.hwnd)).as_bool() {
            self.tray = false;
            let _ = ShowWindow(self.hwnd, SW_RESTORE);
        }
    }
    pub unsafe fn tray_event(&mut self, kind: u32, m: &mut Model, desktop: &mut desktop::Desktop) {
        let id = if kind == WM_RBUTTONUP {
            let Ok(menu) = CreatePopupMenu() else { return };
            let mut pt = POINT::default();
            let _ = GetCursorPos(&mut pt);
            for (i, label) in [
                "显示主窗口",
                "播放 / 暂停",
                "上一首",
                "下一首",
                "桌面歌词",
                "退出",
                if desktop.locked() {
                    "解锁歌词"
                } else {
                    "锁定歌词"
                },
            ]
            .iter()
            .enumerate()
            {
                let _ = AppendMenuW(menu, MF_STRING, i + 1, &HSTRING::from(*label));
            }
            let _ = SetForegroundWindow(self.hwnd);
            let item = TrackPopupMenu(
                menu,
                TPM_RETURNCMD | TPM_RIGHTBUTTON,
                pt.x,
                pt.y,
                None,
                self.hwnd,
                None,
            );
            let _ = DestroyMenu(menu);
            item.0
        } else if kind == WM_LBUTTONUP {
            1
        } else {
            0
        };
        match id {
            1 => {
                let _ = ShowWindow(self.hwnd, SW_SHOW);
                let _ = SetForegroundWindow(self.hwnd);
                let _ = Shell_NotifyIconW(NIM_DELETE, &tray_data(self.hwnd));
                self.tray = false;
            }
            2 => m.click(Action::Toggle),
            3 => m.click(Action::Step(-1)),
            4 => m.click(Action::Step(1)),
            5 => m.command(Cmd::Desktop),
            7 => desktop.toggle_lock(),
            6 => {
                let _ = DestroyWindow(self.hwnd);
            }
            _ => {}
        }
    }
}
impl Drop for Host {
    fn drop(&mut self) {
        unsafe {
            if self.tray {
                let _ = Shell_NotifyIconW(NIM_DELETE, &tray_data(self.hwnd));
            }
            if self.keys {
                for id in 0..3 {
                    let _ = UnregisterHotKey(Some(self.hwnd), id + 81);
                }
            }
        }
    }
}
pub fn keyboard(m: &mut Model, key: VIRTUAL_KEY) -> bool {
    let ctrl = unsafe { GetKeyState(VK_CONTROL.0 as i32) } < 0;
    match key {
        VK_O if ctrl => m.command(Cmd::Files),
        VK_F if ctrl => m.command(Cmd::Input(Edit::Search)),
        VK_Q if ctrl => m.command(Cmd::Pop(Panel::Queue)),
        VK_L if ctrl => m.command(Cmd::Desktop),
        VK_TAB if !m.hotspots.is_empty() => {
            let n = m.hotspots.len();
            let prev = m
                .hotspots
                .iter()
                .position(|(_, a)| Some(*a) == m.shell.focus)
                .unwrap_or(n - 1);
            let inverse = unsafe { GetKeyState(VK_SHIFT.0 as i32) } < 0;
            let step = if inverse { n - 1 } else { 1 };
            m.shell.focus = Some(m.hotspots[(prev + step) % n].1);
        }
        VK_RETURN
            if m.shell
                .focus
                .is_some_and(|a| m.hotspots.iter().any(|(_, b)| a == *b)) =>
        {
            m.click(m.shell.focus.unwrap())
        }
        VK_LEFT | VK_RIGHT if !m.stage.open && m.page == model::Page::Flow => {
            m.command(Cmd::Flow(if key == VK_LEFT { -1 } else { 1 }))
        }
        VK_UP | VK_DOWN => m
            .media
            .set_volume(m.media.volume() + if key == VK_UP { 0.05 } else { -0.05 }),
        _ => return false,
    }
    true
}
pub fn menu(m: &mut Model, x: f32, y: f32) {
    if let Some(Action::Do(Cmd::Play(i) | Cmd::QueuePlay(i)) | Action::Select(i)) = m.hit(x, y) {
        m.show_panel(Panel::Track(i));
    }
}
