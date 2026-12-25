// Win32 原生安装与维护向导，通过消息循环接收后台文件事务的进度和结果。
use crate::{
    engine::{self, Request},
    registration::Entry,
    shell, PRODUCT,
};
use anyhow::{ensure, Result};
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
        Graphics::Gdi::{
            CreateFontIndirectW, DeleteObject, GetObjectW, FW_SEMIBOLD, HFONT, HGDIOBJ, LOGFONTW,
        },
        System::{
            Com::{CoCreateInstance, CLSCTX_INPROC_SERVER},
            LibraryLoader::GetModuleHandleW,
        },
        UI::{
            Controls::*,
            Input::KeyboardAndMouse::EnableWindow,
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

enum Update {
    Progress(usize, String),
    Finished(Result<()>, Option<&'static str>),
}

struct Wizard {
    request: Request,
    version: Option<String>,
    removable: bool,
    font: Cell<HFONT>,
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

pub fn show(request: Request, current: Option<&Entry>) -> Result<bool> {
    let (sender, receiver) = mpsc::channel();
    let state = Wizard {
        request,
        version: current.map(|entry| entry.version.clone()),
        removable: current.is_some_and(|entry| entry.digests.is_some()),
        font: Cell::default(),
        busy: Cell::new(false),
        sender,
        receiver,
    };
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
        if !state.font.get().is_invalid() {
            let _ = DeleteObject(state.font.get().into());
        }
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
    unsafe fn heading(&self, win: HWND) {
        let base = SendMessageW(win, WM_GETFONT, None, None);
        let mut info = LOGFONTW::default();
        if GetObjectW(
            HGDIOBJ(base.0 as _),
            size_of::<LOGFONTW>() as i32,
            Some((&mut info as *mut LOGFONTW).cast()),
        ) != 0
        {
            info.lfWeight = FW_SEMIBOLD.0 as i32;
            info.lfHeight = info.lfHeight * 5 / 4;
            let font = CreateFontIndirectW(&info);
            self.font.set(font);
            SendDlgItemMessageW(win, HEADING, WM_SETFONT, WPARAM(font.0 as _), LPARAM(1));
        }
        if let Ok(module) = GetModuleHandleW(None) {
            if let Ok(icon) = LoadIconW(Some(module.into()), PCWSTR(1 as _)) {
                SendMessageW(win, WM_SETICON, Some(WPARAM(1)), Some(LPARAM(icon.0 as _)));
            }
        }
    }

    unsafe fn init(&self, win: HWND) {
        self.heading(win);
        let uninstall = self.request.uninstall;
        let version = env!("SETUP_VERSION");
        let suffix = if uninstall {
            "卸载"
        } else if self.version.is_some() {
            "更新"
        } else {
            "安装"
        };
        text(win, HEADING, &format!("{suffix} {PRODUCT}  ·  v{version}"));
        text(win, IDOK.0, suffix);
        text(win, LOCATION, &self.request.target.to_string_lossy());
        visible(win, REMOVE, self.removable && !uninstall);
        visible(win, PROGRESS, false);
        if let Some(old) = &self.version {
            text(
                win,
                SUBTITLE,
                &format!("当前版本 v{old}  ·  保留歌单、插件和个人设置"),
            );
            if !uninstall && !self.removable {
                text(
                    win,
                    STATUS,
                    "迁移旧版时，被替换的原文件将保留在安装位置下的 .coda-legacy-* 目录。",
                );
            }
        }
        if uninstall || self.version.is_some() {
            SendDlgItemMessageW(win, LOCATION, EM_SETREADONLY, WPARAM(1), LPARAM(0));
            visible(win, BROWSE, false);
        }
        if uninstall {
            let _ = SetWindowTextW(win, &HSTRING::from(format!("{PRODUCT}  ·  卸载")));
            text(
                win,
                STATUS,
                "仅移除校验通过的程序文件和本安装的快捷方式。已修改的文件及个人数据将保留。",
            );
        }
        for (id, enabled) in [
            (MENU, self.request.links.menu),
            (DESKTOP, self.request.links.desktop),
            (START, self.request.restart),
        ] {
            visible(win, id, !uninstall);
            if enabled {
                let _ = CheckDlgButton(win, id, BST_CHECKED);
            }
        }
    }

    unsafe fn set_busy(&self, win: HWND, value: bool) {
        self.busy.set(value);
        visible(win, PROGRESS, value);
        for id in [
            IDOK.0, IDCANCEL.0, LOCATION, BROWSE, MENU, DESKTOP, START, REMOVE,
        ] {
            if let Ok(item) = GetDlgItem(Some(win), id) {
                let _ = EnableWindow(item, !value);
            }
        }
    }

    unsafe fn start(&self, win: HWND, uninstall: bool) -> Result<()> {
        let mut request = self.request.clone();
        if uninstall
            && MessageBoxW(
                Some(win),
                &HSTRING::from(format!("确定要卸载 {PRODUCT} 吗？个人数据将保留。")),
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
            let result = engine::execute(request, &|percent, message| {
                let _ = sender.send(Update::Progress(percent, message.to_owned()));
            });
            let _ = sender.send(Update::Finished(result, completion));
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
                    text(win, STATUS, &message);
                    SendDlgItemMessageW(win, PROGRESS, PBM_SETPOS, WPARAM(percent), LPARAM(0));
                }
                Update::Finished(result, completion) => {
                    let _ = KillTimer(Some(win), 1);
                    if let Err(error) = result {
                        self.set_busy(win, false);
                        text(win, STATUS, "操作未完成，请检查提示后重试。");
                        MessageBoxW(
                            Some(win),
                            &HSTRING::from(format!("{error:#}")),
                            &HSTRING::from(PRODUCT),
                            MB_ICONERROR,
                        );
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
        return 1;
    }
    let Some(state) = (GetWindowLongPtrW(win, GWLP_USERDATA) as *const Wizard).as_ref() else {
        return 0;
    };
    match message {
        WM_TIMER if wp.0 == 1 => state.poll(win),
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
