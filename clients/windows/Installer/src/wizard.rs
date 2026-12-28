// Win32 原生安装与维护向导，通过消息循环接收后台文件事务的进度和结果。
mod appearance;
#[cfg(test)]
mod tests;

use crate::{
    engine::{self, Request},
    health::{InstallHealth, RepairReason},
    registration::Entry,
    shell, PRODUCT,
};
use anyhow::{ensure, Result};
use appearance::Appearance;
use std::{
    cell::Cell,
    mem::size_of,
    path::PathBuf,
    sync::mpsc::{self, Receiver, Sender},
};
use windows::{
    core::{HRESULT, HSTRING, PCWSTR},
    Win32::{
        Foundation::{ERROR_CANCELLED, HINSTANCE, HWND, LPARAM, WPARAM},
        System::{
            Com::{CoCreateInstance, CLSCTX_INPROC_SERVER},
            LibraryLoader::GetModuleHandleW,
        },
        UI::{
            Controls::*,
            Input::KeyboardAndMouse::{EnableWindow, SetFocus},
            Shell::{
                FileOpenDialog, IFileOpenDialog, FOS_FORCEFILESYSTEM, FOS_PICKFOLDERS,
                SIGDN_FILESYSPATH,
            },
            WindowsAndMessaging::*,
        },
    },
};

const HEADING: i32 = 1000;
const SUBTITLE: i32 = 1001;
const LOCATION: i32 = 1003;
const BROWSE: i32 = 1004;
const MENU: i32 = 1005;
const DESKTOP: i32 = 1006;
const START: i32 = 1007;
const PROGRESS: i32 = 1008;
const STATUS: i32 = 1009;
const REMOVE: i32 = 1010;
const LOGO: i32 = 1011;

enum Update {
    Progress(usize, String),
    Finished(Result<()>, Option<&'static str>, bool),
}

struct Wizard {
    request: Request,
    version: Option<String>,
    health: InstallHealth,
    removable: bool,
    appearance: Appearance,
    busy: Cell<bool>,
    sender: Sender<Update>,
    receiver: Receiver<Update>,
}

pub fn alert(message: &str) {
    unsafe {
        MessageBoxW(
            None,
            &HSTRING::from(message),
            &HSTRING::from(PRODUCT),
            MB_ICONERROR | MB_OK,
        );
    }
}

pub fn show(request: Request, current: Option<&Entry>, health: InstallHealth) -> Result<bool> {
    let state = Wizard::new(request, current, health);
    unsafe {
        InitCommonControlsEx(&INITCOMMONCONTROLSEX {
            dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32,
            dwICC: ICC_PROGRESS_CLASS,
        })
        .ok()?;
        let module: HINSTANCE = GetModuleHandleW(None)?.into();
        let result = DialogBoxParamW(
            Some(module),
            PCWSTR(101 as _),
            None,
            Some(dialog),
            LPARAM(&state as *const _ as isize),
        );
        ensure!(result != -1, "无法打开安装向导。");
        Ok(result == 1)
    }
}

unsafe fn text(win: HWND, id: i32, value: &str) {
    let _ = SetDlgItemTextW(win, id, &HSTRING::from(value));
}

unsafe fn visible(win: HWND, id: i32, value: bool) {
    if let Ok(item) = GetDlgItem(Some(win), id) {
        let _ = ShowWindow(item, if value { SW_SHOW } else { SW_HIDE });
    }
}

unsafe fn browse(win: HWND) -> Result<()> {
    let picker: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
    picker.SetTitle(&HSTRING::from(format!("选择 {PRODUCT} 安装位置")))?;
    picker.SetOptions(picker.GetOptions()? | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM)?;
    match picker.Show(Some(win)) {
        Err(e) if e.code() == HRESULT::from_win32(ERROR_CANCELLED.0) => return Ok(()),
        result => result?,
    }
    let mut path = shell::take_path(picker.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?)?;
    if !path.ends_with(PRODUCT) {
        path.push(PRODUCT);
    }
    text(win, LOCATION, &path.to_string_lossy());
    Ok(())
}

impl Wizard {
    fn new(request: Request, current: Option<&Entry>, health: InstallHealth) -> Self {
        let (sender, receiver) = mpsc::channel();
        Self {
            request,
            version: current.map(|entry| entry.version.clone()),
            health,
            removable: health == InstallHealth::Healthy,
            appearance: Appearance::default(),
            busy: Cell::new(false),
            sender,
            receiver,
        }
    }

    fn lock_location(&self) -> bool {
        self.request.uninstall || !crate::health::allows_relocation(self.health)
    }

    unsafe fn caption(&self, win: HWND, uninstall: bool) {
        let version = env!("SETUP_VERSION");
        let (action, key, detail) = if uninstall {
            let installed = self.version.as_deref().unwrap_or(version);
            (
                "卸载",
                "U",
                format!("当前版本 {installed}   ·   将退出播放器，保留个人数据"),
            )
        } else {
            match self.health {
                InstallHealth::Fresh => (
                    "安装",
                    "I",
                    format!("版本 {version}   ·   离线完整版   ·   仅为当前用户安装"),
                ),
                InstallHealth::StaleRegistration => (
                    "重新安装",
                    "I",
                    format!(
                        "版本 {version}   ·   原安装目录已失效或不含本程序，将重新安装并保留个人数据"
                    ),
                ),
                InstallHealth::RelocateRequired(issue) => (
                    "重新安装",
                    "I",
                    format!(
                        "版本 {version}   ·   {}",
                        crate::health::location_prompt(issue)
                    ),
                ),
                InstallHealth::Legacy => {
                    let old = self.version.as_deref().unwrap_or("旧版");
                    (
                        "更新",
                        "I",
                        format!(
                            "从 {old} 升级到 {version}，旧文件将备份到安装目录下的 .coda-legacy-*。"
                        ),
                    )
                }
                InstallHealth::NeedsRepair(reason) => {
                    let hint = match reason {
                        RepairReason::MissingManifest => "原目录缺少安装清单",
                        RepairReason::MissingUninstaller => "原目录缺少卸载程序",
                        RepairReason::ManifestMismatch => "安装清单与登记记录不一致",
                        RepairReason::IncompleteRegistration => "安装登记记录不完整",
                        RepairReason::MissingLegacyFiles => "原安装目录程序文件不完整",
                    };
                    (
                        "修复并重装",
                        "I",
                        format!("检测到{hint}   ·   将修复为 {version} 并保留个人数据"),
                    )
                }
                InstallHealth::Healthy => {
                    let old = self.version.as_deref().unwrap_or(version);
                    if old == version {
                        (
                            "重新安装",
                            "I",
                            format!(
                                "版本 {version}   ·   如需替换程序，将保存并退出播放器，保留个人数据"
                            ),
                        )
                    } else {
                        (
                            "更新",
                            "I",
                            format!(
                                "从 {old} 更新到 {version}   ·   如需替换程序，将保存并退出播放器，保留个人数据"
                            ),
                        )
                    }
                }
            }
        };
        text(win, HEADING, &format!("{action} {PRODUCT}"));
        text(win, SUBTITLE, &detail);
        text(win, IDOK.0, &format!("{action}(&{key})"));
        visible(win, REMOVE, self.removable && !uninstall);
    }

    unsafe fn init(&self, win: HWND) {
        self.appearance.refresh(win);
        let uninstall = self.request.uninstall;
        text(win, LOCATION, &self.request.target.to_string_lossy());
        if self.lock_location() {
            SendDlgItemMessageW(win, LOCATION, EM_SETREADONLY, WPARAM(1), LPARAM(0));
            visible(win, BROWSE, false);
            appearance::expand_location(win);
        }
        if uninstall {
            let _ = SetWindowTextW(win, &HSTRING::from(format!("{PRODUCT} 卸载程序")));
            SendMessageW(win, DM_SETDEFID, Some(WPARAM(IDCANCEL.0 as _)), None);
        }
        for (id, enabled) in [
            (MENU, self.request.links.menu),
            (DESKTOP, self.request.links.desktop),
            (START, self.request.restart),
        ] {
            if enabled {
                let _ = CheckDlgButton(win, id, BST_CHECKED);
            }
        }
        self.set_busy(win, false);
    }

    unsafe fn set_busy(&self, win: HWND, value: bool) {
        self.busy.set(value);
        if !value {
            self.caption(win, self.request.uninstall);
        }
        for id in [MENU, DESKTOP, START] {
            visible(win, id, !value && !self.request.uninstall);
        }
        if value {
            SendDlgItemMessageW(win, PROGRESS, PBM_SETPOS, WPARAM(0), LPARAM(0));
            text(win, STATUS, "正在准备…");
        } else if self.request.uninstall {
            text(
                win,
                STATUS,
                "将移除校验通过的程序文件和快捷方式。\r\n歌单、插件、个人设置及已修改的文件将保留。",
            );
        }
        visible(win, STATUS, value || self.request.uninstall);
        visible(win, PROGRESS, value);
        for id in [
            IDOK.0, IDCANCEL.0, LOCATION, BROWSE, MENU, DESKTOP, START, REMOVE,
        ] {
            if let Ok(item) = GetDlgItem(Some(win), id) {
                let _ = EnableWindow(item, !value);
            }
        }
        if !value {
            let focus = if self.request.uninstall {
                IDCANCEL
            } else {
                IDOK
            };
            if let Ok(button) = GetDlgItem(Some(win), focus.0) {
                let _ = SetFocus(Some(button));
            }
        }
    }

    unsafe fn start(&self, win: HWND, uninstall: bool) -> Result<()> {
        let mut request = self.request.clone();
        if uninstall
            && MessageBoxW(
                Some(win),
                &HSTRING::from(format!("确定退出并卸载 {PRODUCT} 吗？个人数据将保留。")),
                &HSTRING::from(format!("卸载 {PRODUCT}")),
                MB_ICONQUESTION | MB_YESNO | MB_DEFBUTTON2,
            ) != IDYES
        {
            return Ok(());
        }
        let mut location = vec![0; 32768];
        let n = GetDlgItemTextW(win, LOCATION, &mut location) as usize;
        request.target = PathBuf::from(String::from_utf16(&location[..n])?);
        request.uninstall = uninstall;
        request.restart = !uninstall && IsDlgButtonChecked(win, START) == BST_CHECKED.0;
        request.links.menu = IsDlgButtonChecked(win, MENU) == BST_CHECKED.0;
        request.links.desktop = IsDlgButtonChecked(win, DESKTOP) == BST_CHECKED.0;
        let sender = self.sender.clone();
        ensure!(
            SetTimer(Some(win), 1, 75, None) != 0,
            "无法创建进度计时器。"
        );
        self.set_busy(win, true);
        if uninstall && !self.request.uninstall {
            self.caption(win, true);
        }
        if let Err(e) = std::thread::Builder::new().spawn(move || {
            let completion = if request.uninstall {
                Some("卸载已完成。个人数据已保留。")
            } else if !request.restart {
                Some(concat!(
                    "安装已完成。现在可以启动 ",
                    env!("SETUP_PRODUCT"),
                    "。"
                ))
            } else {
                None
            };
            let removing = request.uninstall;
            let result = engine::execute(request, &|percent, message| {
                let _ = sender.send(Update::Progress(percent, message.to_owned()));
            });
            let _ = sender.send(Update::Finished(result, completion, removing));
        }) {
            self.set_busy(win, false);
            let _ = KillTimer(Some(win), 1);
            return Err(e.into());
        }
        Ok(())
    }

    unsafe fn poll(&self, win: HWND) {
        while let Ok(update) = self.receiver.try_recv() {
            match update {
                Update::Progress(percent, message) => {
                    text(win, STATUS, &format!("{message}   {percent}%"));
                    SendDlgItemMessageW(win, PROGRESS, PBM_SETPOS, WPARAM(percent), LPARAM(0));
                }
                Update::Finished(result, completion, removing) => {
                    let _ = KillTimer(Some(win), 1);
                    if let Err(error) = result {
                        self.set_busy(win, false);
                        if crate::transaction::is_locked(&error) {
                            let detail = format!(
                                "文件仍在使用中。请从通知区域菜单选择“退出”，关闭占用文件的程序后点“重试”。安装结束前请勿重新启动播放器。\r\n\r\n{error:#}"
                            );
                            if MessageBoxW(
                                Some(win),
                                &HSTRING::from(detail),
                                &HSTRING::from(PRODUCT),
                                MB_RETRYCANCEL | MB_ICONWARNING,
                            ) == IDRETRY
                            {
                                if let Err(e) = self.start(win, removing) {
                                    alert(&format!("{e:#}"));
                                }
                            }
                        } else {
                            MessageBoxW(
                                Some(win),
                                &HSTRING::from(format!("{error:#}")),
                                &HSTRING::from(PRODUCT),
                                MB_ICONERROR,
                            );
                        }
                    } else {
                        if let Some(message) = completion {
                            MessageBoxW(
                                Some(win),
                                &HSTRING::from(message),
                                &HSTRING::from(PRODUCT),
                                MB_ICONINFORMATION,
                            );
                        }
                        let _ = EndDialog(win, 1);
                    }
                    break;
                }
            }
        }
    }
}

unsafe extern "system" fn dialog(win: HWND, message: u32, wp: WPARAM, lp: LPARAM) -> isize {
    // 状态由同步 DialogBoxParamW 调用方持有；工作线程只持有消息发送端。
    if message == WM_INITDIALOG {
        SetWindowLongPtrW(win, GWLP_USERDATA, lp.0);
        (*(lp.0 as *const Wizard)).init(win);
        return 0;
    }
    let Some(state) = (GetWindowLongPtrW(win, GWLP_USERDATA) as *const Wizard).as_ref() else {
        return 0;
    };
    match message {
        WM_ERASEBKGND => appearance::background(win, wp),
        WM_CTLCOLORSTATIC | WM_CTLCOLORBTN => return appearance::control_brush(wp, lp),
        WM_DPICHANGED => {
            // 先让系统按新屏幕的 DPI 重排原生对话框，再重建标题字体和图标。
            let _ = PostMessageW(Some(win), WM_APP, WPARAM(0), LPARAM(0));
            return 0;
        }
        WM_APP => {
            state.appearance.refresh(win);
            if state.lock_location() {
                appearance::expand_location(win);
            }
        }
        WM_TIMER if wp.0 == 1 => state.poll(win),
        WM_COMMAND
            if wp.0 as u16 == LOCATION as u16
                && matches!((wp.0 >> 16) as u32, EN_SETFOCUS | EN_KILLFOCUS) =>
        {
            appearance::invalidate_location(win);
        }
        WM_CLOSE => {
            if !state.busy.get() {
                let _ = EndDialog(win, 0);
            }
        }
        WM_COMMAND if !state.busy.get() && wp.0 >> 16 == 0 => {
            let id = wp.0 as i32;
            let result = if id == BROWSE {
                browse(win)
            } else if id == IDOK.0 || (id == REMOVE && state.removable) {
                state.start(win, state.request.uninstall || id == REMOVE)
            } else if id == IDCANCEL.0 {
                let _ = EndDialog(win, 0);
                Ok(())
            } else {
                return 0;
            };
            if let Err(error) = result {
                MessageBoxW(
                    Some(win),
                    &HSTRING::from(format!("{error:#}")),
                    &HSTRING::from(PRODUCT),
                    MB_ICONERROR,
                );
            }
        }
        _ => return 0,
    }
    1
}
