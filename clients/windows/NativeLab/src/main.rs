// Windows 原生实验窗口，渲染与输入只在拥有窗口的线程执行。
#![windows_subsystem = "windows"]

mod album;
mod art;
mod covers;
mod depth;
mod desktop;
mod flow;
mod frost;
mod glass;
mod glyphs;
mod gpu;
mod interactions;
mod media;
mod model;
mod motion;
mod network;
mod online;
mod pages;
mod paint;
mod panel;
mod platform;
mod probe;
#[cfg(test)]
mod progress_tests;
mod proxy;
mod report;
mod shell;
mod sidebar;
mod signin;
mod slider;
mod stage;
mod view;
mod wall;
mod widgets;
mod window_rect;

use model::{Action, Model};
use std::{ffi::OsString, os::windows::ffi::OsStringExt, path::PathBuf, time::Instant};
use view::Scene;
use windows::{
    core::{w, Error, Result, HSTRING},
    Win32::{
        Foundation::*,
        Graphics::Gdi::{BeginPaint, EndPaint, ScreenToClient, PAINTSTRUCT},
        System::{Com::*, LibraryLoader::GetModuleHandleW},
        UI::{HiDpi::*, Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*},
    },
};

const CAPTURE_LOST: u32 = WM_APP + 1;
thread_local! {
    static RELEASING:std::cell::Cell<bool>=const{std::cell::Cell::new(false)};
}
#[cfg(test)]
mod event_tests;

unsafe extern "system" fn procedure(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_NCHITTEST if platform::CUSTOM.get() => return platform::hit(hwnd, lp),
        WM_NCCALCSIZE if platform::CUSTOM.get() => return LRESULT(0),
        WM_CLOSE if platform::CUSTOM.get() => {
            let _ = PostMessageW(Some(hwnd), platform::CLOSE, WPARAM(0), LPARAM(0));
        }
        platform::TRAY => {
            let _ = PostMessageW(Some(hwnd), platform::MENU, wp, lp);
        }
        WM_GETMINMAXINFO => {
            window_rect::limits(hwnd, &mut *(lp.0 as *mut MINMAXINFO));
        }
        WM_DPICHANGED => {
            let r = &*(lp.0 as *const RECT);
            let _ = SetWindowPos(
                hwnd,
                None,
                r.left,
                r.top,
                r.right - r.left,
                r.bottom - r.top,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
        }
        WM_ERASEBKGND => return LRESULT(1),
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let _ = BeginPaint(hwnd, &mut ps);
            let _ = EndPaint(hwnd, &ps);
        }
        WM_CAPTURECHANGED | WM_CANCELMODE => {
            if !RELEASING.get() {
                let _ = PostMessageW(Some(hwnd), CAPTURE_LOST, WPARAM(0), LPARAM(0));
            }
        }
        WM_DESTROY => PostQuitMessage(0),
        _ if msg >= 0xc000 && msg == platform::taskbar_created() => {
            let _ = PostMessageW(Some(hwnd), platform::RESTORE_TRAY, WPARAM(0), LPARAM(0));
        }
        _ => return DefWindowProcW(hwnd, msg, wp, lp),
    }
    LRESULT(0)
}

impl Scene {
    fn new(hwnd: HWND, width: u32, height: u32, dpi: u32) -> Result<Self> {
        let gpu = gpu::Gpu::new(hwnd, width, height, dpi)?;
        let p = paint::Paint::new(gpu.context())?;
        let scale = 96. / dpi as f32;
        Ok(Self {
            p,
            gpu,
            w: width as f32 * scale,
            h: height as f32 * scale,
        })
    }
}

fn dropped(wp: WPARAM) -> Vec<PathBuf> {
    unsafe {
        let drop = HDROP(wp.0 as *mut _);
        let mut paths = Vec::new();
        for i in 0..DragQueryFileW(drop, u32::MAX, None) {
            let len = DragQueryFileW(drop, i, None);
            if len == 0 {
                continue;
            }
            let mut wide = vec![0; len as usize + 1];
            let count = DragQueryFileW(drop, i, Some(&mut wide));
            if count > 0 {
                paths.push(OsString::from_wide(&wide[..count as usize]).into());
            }
        }
        DragFinish(drop);
        paths
    }
}
fn input(hwnd: HWND, msg: &MSG, m: &mut Model, dpi: u32, h: f32) -> bool {
    let scale = 96. / dpi as f32;
    let x = msg.lParam.0 as i16 as f32 * scale;
    let y = (msg.lParam.0 >> 16) as i16 as f32 * scale;
    match msg.message {
        platform::CLOSE => m.command(shell::Cmd::Close),
        WM_HOTKEY => match msg.wParam.0 {
            81 => m.click(Action::Toggle),
            82 => m.click(Action::Step(-1)),
            83 => m.click(Action::Step(1)),
            _ => return false,
        },
        WM_RBUTTONUP => platform::menu(m, x, y),
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
            m.shell.focus = None;
            m.down(x, y);
            if m.captured() {
                unsafe {
                    let _ = SetCapture(hwnd);
                }
            }
        }
        WM_MOUSEMOVE => return m.pointer(x, y),
        WM_LBUTTONUP => {
            m.up(x, y, false);
        }
        CAPTURE_LOST => m.up(0., 0., true),
        WM_MOUSEWHEEL => {
            let mut pt = POINT {
                x: msg.lParam.0 as i16 as i32,
                y: (msg.lParam.0 >> 16) as i16 as i32,
            };
            if !unsafe { ScreenToClient(hwnd, &mut pt) }.as_bool() {
                return false;
            }
            m.cursor = (pt.x as f32 * scale, pt.y as f32 * scale);
            let area = m.hit(m.cursor.0, m.cursor.1);
            if matches!(
                area,
                Some(Action::Volume | Action::Do(shell::Cmd::Pop(shell::Panel::Volume)))
            ) {
                let sign = ((msg.wParam.0 >> 16) as i16).signum() as f32;
                m.media.set_volume(m.media.volume() + sign * 0.05);
                m.shell.micro.hud = 0.95;
                return true;
            }
            if m.shell.panel.is_none()
                && ((m.stage.open && !matches!(area, Some(Action::Lyric(_))))
                    || (!m.stage.open && m.wave.is_some()))
            {
                return false;
            }
            m.wheel(-((msg.wParam.0 >> 16) as i16 as f32) / 120., h)
        }
        WM_DROPFILES => m.import_paths(dropped(msg.wParam)),
        WM_KEYDOWN if msg.lParam.0 & (1 << 30) == 0 => match VIRTUAL_KEY(msg.wParam.0 as u16) {
            key if platform::keyboard(m, key) => {}
            VK_ESCAPE => {
                m.up(0., 0., true);
                m.escape();
            }
            VK_RETURN => m.click(Action::Stage),
            VK_SPACE | VK_MEDIA_PLAY_PAUSE => m.click(Action::Toggle),
            VK_RIGHT | VK_MEDIA_NEXT_TRACK => m.click(Action::Step(1)),
            VK_LEFT | VK_MEDIA_PREV_TRACK => m.click(Action::Step(-1)),
            VK_T if !m.stage.open => m.click(Action::Theme),
            VK_HOME if !m.stage.open => m.click(Action::Home),
            _ => return false,
        },
        WM_PAINT | WM_DISPLAYCHANGE => {}
        _ => return false,
    }
    true
}

fn release_idle_capture(hwnd: HWND, m: &Model) {
    unsafe {
        if !m.captured() && GetCapture() == hwnd {
            RELEASING.set(true);
            let _ = ReleaseCapture();
            RELEASING.set(false);
        }
    }
}

fn interactive(
    hwnd: HWND,
    paths: Vec<PathBuf>,
    visible: bool,
    mut observe: impl FnMut(&Model),
) -> Result<()> {
    let mut m = if visible {
        Model::new()
    } else {
        Model::fixture()
    };
    if visible {
        m.restore();
    }
    let mut host = platform::Host::new(hwnd);
    let mut desktop = desktop::Desktop::default();
    m.import_paths(paths);
    unsafe {
        DragAcceptFiles(hwnd, true);
        if visible {
            let _ = ShowWindow(hwnd, SW_SHOWNORMAL);
        }
        // 暂停且没有动画时只轮询后台导入，不提交空帧。
        SetTimer(Some(hwnd), 1, 85, None);
    }
    let mut msg = MSG::default();
    let mut last = Instant::now();
    let mut size = (0, 0, 96);
    let mut scene: Option<Scene> = None;
    let mut redraw = true;
    let mut failed = false;
    loop {
        let mut dirty = redraw;
        let mut client = RECT::default();
        unsafe {
            if !redraw
                && (!m.animated()
                    || IsIconic(hwnd).as_bool()
                    || (visible && !IsWindowVisible(hwnd).as_bool()))
            {
                WaitMessage()?;
            }
            // 按消息到达前的状态结算时间，避免空闲计时器的等待被算进新动画首帧。
            // 最小化期间继续消化曲库批次与播放状态，避免后台有界队列停摆。
            dirty |= m.tick(last.elapsed().as_secs_f32().min(0.1));
            last = Instant::now();
            release_idle_capture(hwnd, &m);
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                if msg.message == WM_QUIT {
                    if visible {
                        m.save();
                    }
                    return Ok(());
                }
                if host.editing(&msg, &mut m) {
                    dirty = true;
                    continue;
                }
                if msg.hwnd == hwnd && msg.message == platform::RESTORE_TRAY {
                    host.restore_tray();
                    dirty = true;
                    continue;
                }
                if msg.hwnd == hwnd && msg.message == platform::MENU {
                    host.tray_event(msg.lParam.0 as u32, &mut m, &mut desktop);
                    dirty = true;
                    continue;
                }
                if msg.hwnd == hwnd {
                    dirty |= input(
                        hwnd,
                        &msg,
                        &mut m,
                        size.2,
                        scene.as_ref().map_or(840., |s| s.h),
                    );
                }
                release_idle_capture(hwnd, &m);
                if msg.message == WM_KEYDOWN
                    && matches!(
                        VIRTUAL_KEY(msg.wParam.0 as u16),
                        VK_MEDIA_NEXT_TRACK | VK_MEDIA_PREV_TRACK | VK_MEDIA_PLAY_PAUSE
                    )
                {
                    continue;
                }
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            if dirty {
                // 先置入新输入的动画目标，避免空闲等待计时器吞掉悬浮与弹层的开头。
                m.update_surface_animation(0.);
            }
            if visible {
                host.sync(&mut m);
                dirty |= desktop.sync(&mut m);
                if !IsWindow(Some(hwnd)).as_bool() {
                    m.save();
                    return Ok(());
                }
            }
            redraw = false;
            if IsIconic(hwnd).as_bool() || (visible && !IsWindowVisible(hwnd).as_bool()) {
                m.wave = None;
                last = Instant::now();
                continue;
            }
            GetClientRect(hwnd, &mut client)?;
        }
        let now = (
            client.right as u32,
            client.bottom as u32,
            unsafe { GetDpiForWindow(hwnd) }.max(96),
        );
        if now.0 == 0 || now.1 == 0 {
            continue;
        }
        if size != now || scene.is_none() {
            drop(scene.take());
            m.wave = None;
            m.up(0., 0., true);
            size = now;
            scene = Some(Scene::new(hwnd, size.0, size.1, size.2)?);
            dirty = true;
        }
        let Some(s) = &mut scene else { continue };
        let result = s.p.poll_covers(&m).and_then(|changed| {
            if dirty || changed {
                s.frame(&mut m, None)?;
                Ok(true)
            } else {
                Ok(false)
            }
        });
        match result {
            Ok(false) => continue,
            Ok(true) => {
                failed = false;
                observe(&m);
            }
            Err(e) if failed => return Err(e),
            Err(_) => {
                drop(scene.take());
                failed = true;
                redraw = true;
            }
        }
    }
}

fn run(args: Vec<OsString>, probe: bool) -> Result<()> {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let instance: HINSTANCE = GetModuleHandleW(None)?.into();
        let class = w!("CodaNativeLab.Window");
        let wc = WNDCLASSW {
            style: CS_DBLCLKS,
            hInstance: instance,
            lpszClassName: class,
            lpfnWndProc: Some(procedure),
            hIcon: platform::app_icon()?,
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            ..Default::default()
        };
        if RegisterClassW(&wc) == 0 {
            return Err(Error::from_thread());
        }
        let dpi = GetDpiForSystem().max(96) as i32;
        platform::CUSTOM.set(!probe);
        let bounds = window_rect::initial(dpi);
        let hwnd = CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            class,
            w!("Coda-Omni  ·  Windows 原生实验版"),
            WS_POPUP
                | WS_SYSMENU
                | WS_MINIMIZEBOX
                | WS_MAXIMIZEBOX
                | WS_CLIPCHILDREN
                | WS_THICKFRAME,
            bounds.left,
            bounds.top,
            bounds.right - bounds.left,
            bounds.bottom - bounds.top,
            None,
            None,
            Some(instance),
            None,
        )?;
        if probe {
            let path = args
                .get(1)
                .ok_or_else(|| Error::new(E_INVALIDARG, "请指定新的验证目录"))?;
            let result = probe::capture(hwnd, &PathBuf::from(path));
            let _ = DestroyWindow(hwnd);
            result
        } else {
            interactive(
                hwnd,
                args.into_iter().map(PathBuf::from).collect(),
                true,
                |_| {},
            )
        }
    }
}

fn main() -> std::process::ExitCode {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let probe = args.first().is_some_and(|s| s == "--probe");
    let result = unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED)
            .ok()
            .and_then(|_| {
                let result = run(args, probe);
                CoUninitialize();
                result
            })
    };
    if let Err(e) = result {
        if probe {
            eprintln!("{e:?}");
        } else {
            unsafe {
                MessageBoxW(
                    None,
                    &HSTRING::from(e.to_string()),
                    w!("原生实验版初始化失败"),
                    MB_ICONERROR,
                );
            }
        }
        return std::process::ExitCode::FAILURE;
    }
    std::process::ExitCode::SUCCESS
}
