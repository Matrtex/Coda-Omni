// 只向同一登录会话、路径和已登记摘要均匹配的原生主窗口请求保存退出。
use crate::paths::same;
use std::{
    collections::HashSet,
    mem::size_of,
    os::windows::io::{FromRawHandle, OwnedHandle},
    path::Path,
};
use windows::{
    core::{Result, BOOL, PWSTR},
    Win32::{
        Foundation::{HANDLE, HWND, LPARAM, LUID, WPARAM},
        Security::{GetTokenInformation, TokenStatistics, TOKEN_QUERY, TOKEN_STATISTICS},
        System::Threading::{
            GetCurrentProcess, OpenProcess, OpenProcessToken, QueryFullProcessImageNameW,
            PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
        },
        UI::WindowsAndMessaging::{
            EnumWindows, GetClassNameW, GetWindowThreadProcessId, PostThreadMessageW, WM_QUIT,
        },
    },
};

fn login(process: HANDLE) -> Result<LUID> {
    unsafe {
        let mut raw = HANDLE::default();
        OpenProcessToken(process, TOKEN_QUERY, &mut raw)?;
        let _token = OwnedHandle::from_raw_handle(raw.0);
        let mut info = TOKEN_STATISTICS::default();
        GetTokenInformation(
            raw,
            TokenStatistics,
            Some((&mut info as *mut TOKEN_STATISTICS).cast()),
            size_of::<TOKEN_STATISTICS>() as u32,
            &mut 0,
        )?;
        Ok(info.AuthenticationId)
    }
}

unsafe extern "system" fn collect(window: HWND, param: LPARAM) -> BOOL {
    let mut name = [0u16; 64];
    let n = GetClassNameW(window, &mut name);
    let class = if cfg!(feature = "native-lab") {
        "CodaNativeLab.Window"
    } else {
        "CodaOmni.Window"
    };
    if name[..n as usize].iter().copied().eq(class.encode_utf16()) {
        (*(param.0 as *mut Vec<HWND>)).push(window);
    }
    BOOL(1)
}

struct Client {
    window: HWND,
    thread: u32,
    pid: u32,
    _process: OwnedHandle,
}

fn identify(window: HWND, app: &Path, owner: LUID) -> Option<Client> {
    unsafe {
        let mut pid = 0;
        let thread = GetWindowThreadProcessId(window, Some(&mut pid));
        if thread == 0 || pid == std::process::id() {
            return None;
        }
        let raw = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let process = OwnedHandle::from_raw_handle(raw.0);
        let mut buf = vec![0u16; 32768];
        let mut n = buf.len() as u32;
        QueryFullProcessImageNameW(raw, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut n)
            .ok()?;
        let path = String::from_utf16(&buf[..n as usize]).ok()?;
        if !same(Path::new(&path), app) || login(raw).ok()? != owner {
            return None;
        }
        Some(Client {
            window,
            thread,
            pid,
            _process: process,
        })
    }
}

fn clients(app: &Path) -> Vec<Client> {
    let mut windows = Vec::<HWND>::new();
    unsafe {
        let Ok(owner) = login(GetCurrentProcess()) else {
            return Vec::new();
        };
        if EnumWindows(
            Some(collect),
            LPARAM(std::ptr::addr_of_mut!(windows) as isize),
        )
        .is_err()
        {
            return Vec::new();
        }
        windows
            .into_iter()
            .filter_map(|w| identify(w, app, owner))
            .collect()
    }
}

pub fn running(app: &Path) -> bool {
    !clients(app).is_empty()
}

#[derive(Default)]
pub struct ExitRequests(HashSet<(u32, u32)>);

impl ExitRequests {
    pub fn request(&mut self, app: &Path, expected: &str) {
        let clients = clients(app);
        if clients.is_empty() || clients.iter().all(|v| self.0.contains(&(v.pid, v.thread))) {
            return;
        }
        // 验证期间锁定原文件，不跟随符号链接。无法确认归属时只等锁，绝不操作桥或其他进程。
        let Ok(file) = crate::paths::Directories::default().required(app) else {
            return;
        };
        if crate::manifest::hash(&file).as_deref().ok() != Some(expected) {
            return;
        }
        for client in clients {
            let mut pid = 0;
            unsafe {
                if GetWindowThreadProcessId(client.window, Some(&mut pid)) != client.thread
                    || pid != client.pid
                    || self.0.contains(&(pid, client.thread))
                {
                    continue;
                }
                // WM_CLOSE 可能仅隐藏到托盘。主循环和托盘菜单都处理 WM_QUIT 并走正常存盘路径。
                if PostThreadMessageW(client.thread, WM_QUIT, WPARAM(0), LPARAM(0)).is_ok() {
                    self.0.insert((pid, client.thread));
                }
            }
        }
    }
}
