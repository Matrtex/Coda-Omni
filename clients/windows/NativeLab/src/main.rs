// Windows 原生窗口，渲染与输入只在拥有窗口的线程执行。
#![windows_subsystem = "windows"]

mod album;
mod art;
mod async_save;
mod covers;
mod depth;
mod desktop;
mod flow;
mod frost;
mod glass;
mod glyphs;
mod gpu;
mod instance;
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
mod product;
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
mod window_loop;
mod window_rect;

use model::{Action, Model};
use std::{
    ffi::OsString,
    path::PathBuf,
    time::{Duration, Instant},
};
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

use window_loop::{CAPTURE_LOST, NC_HOVER_MOVE, POINTER_LEAVE};
thread_local! {
    static RELEASING:std::cell::Cell<bool>=const{std::cell::Cell::new(false)};
}
#[cfg(test)]
mod event_tests;

unsafe extern "system" fn procedure(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_SETCURSOR if (lp.0 as u16 as u32) == HTCLIENT && wp.0 == hwnd.0 as usize => {
            platform::cursor::apply();
            return LRESULT(1);
        }
        WM_ACTIVATE if (wp.0 & 0xffff) == WA_CLICKACTIVE as usize => {
            signin::active::raise_any(true);
        }
        WM_ACTIVATE if (wp.0 & 0xffff) == WA_INACTIVE as usize => {
            window_loop::mark_capture_lost();
            let _ = PostMessageW(Some(hwnd), CAPTURE_LOST, WPARAM(0), LPARAM(0));
        }
        WM_KILLFOCUS if window_loop::is_external_focus(hwnd, wp) => {
            window_loop::mark_capture_lost();
            let _ = PostMessageW(Some(hwnd), CAPTURE_LOST, WPARAM(0), LPARAM(0));
        }
        WM_ENTERSIZEMOVE | WM_EXITSIZEMOVE => {
            window_loop::mark_capture_lost();
            let _ = PostMessageW(Some(hwnd), CAPTURE_LOST, WPARAM(0), LPARAM(0));
        }
        WM_CTLCOLOREDIT => return platform::edit_brush(wp),
        WM_APPCOMMAND => {
            let command = (lp.0 >> 16) & 0xfff;
            let key = match command {
                11 => VK_MEDIA_NEXT_TRACK,
                12 => VK_MEDIA_PREV_TRACK,
                13 => VK_MEDIA_STOP,
                14 => VK_MEDIA_PLAY_PAUSE,
                _ => return DefWindowProcW(hwnd, msg, wp, lp),
            };
            let _ = PostMessageW(Some(hwnd), WM_KEYDOWN, WPARAM(key.0 as usize), LPARAM(0));
            return LRESULT(1);
        }
        WM_NCHITTEST if platform::CUSTOM.get() => {
            return window_rect::hit(hwnd, lp, platform::STAGE.get());
        }
        WM_NCMOUSEMOVE if platform::CUSTOM.get() => {
            if wp.0 == HTMAXBUTTON as usize {
                window_loop::arm_nc_mouse_leave(hwnd);
                let mut pt = POINT {
                    x: lp.0 as i16 as i32,
                    y: (lp.0 >> 16) as i16 as i32,
                };
                if ScreenToClient(hwnd, &mut pt).as_bool() {
                    let xy = (pt.x as u16 as u32) | ((pt.y as u16 as u32) << 16);
                    let _ = PostMessageW(Some(hwnd), NC_HOVER_MOVE, WPARAM(0), LPARAM(xy as isize));
                }
            } else {
                let _ = PostMessageW(Some(hwnd), POINTER_LEAVE, WPARAM(0), LPARAM(0));
            }
            return DefWindowProcW(hwnd, msg, wp, lp);
        }
        WM_NCLBUTTONDOWN if platform::CUSTOM.get() && wp.0 == HTMAXBUTTON as usize => {
            window_loop::set_nc_max_pressed(true);
            return LRESULT(0);
        }
        WM_NCLBUTTONUP if platform::CUSTOM.get() && wp.0 == HTMAXBUTTON as usize => {
            if window_loop::take_nc_max_pressed() {
                let _ = PostMessageW(Some(hwnd), window_loop::NC_MAXIMIZE, WPARAM(0), LPARAM(0));
            }
            return LRESULT(0);
        }
        windows::Win32::UI::Controls::WM_MOUSELEAVE | WM_NCMOUSELEAVE => {
            window_loop::set_nc_max_pressed(false);
            let _ = PostMessageW(Some(hwnd), POINTER_LEAVE, WPARAM(0), LPARAM(0));
        }
        WM_NCCALCSIZE if platform::CUSTOM.get() => return window_rect::nc_calc_size(hwnd, wp, lp),
        WM_WINDOWPOSCHANGING if platform::CUSTOM.get() => {
            window_rect::clamp_window_pos(hwnd, &mut *(lp.0 as *mut WINDOWPOS));
            return DefWindowProcW(hwnd, msg, wp, lp);
        }
        WM_QUERYENDSESSION if platform::CUSTOM.get() => return LRESULT(1),
        WM_ENDSESSION if wp.0 != 0 && platform::CUSTOM.get() => PostQuitMessage(0),
        WM_CLOSE if platform::CUSTOM.get() => {
            let _ = PostMessageW(Some(hwnd), platform::CLOSE, WPARAM(0), LPARAM(0));
        }
        platform::TRAY => platform::tray_callback(hwnd, wp, lp),
        WM_GETMINMAXINFO => window_rect::limits(hwnd, &mut *(lp.0 as *mut MINMAXINFO)),
        WM_DPICHANGED => {
            let r = &*(lp.0 as *const RECT);
            let _ = SetWindowPos(hwnd, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
        }
        WM_ERASEBKGND => return LRESULT(1),
        WM_SIZE if wp.0 != SIZE_MINIMIZED as usize => {
            window_loop::handle_wm_size(hwnd);
        }
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let _ = BeginPaint(hwnd, &mut ps);
            let _ = EndPaint(hwnd, &ps);
        }
        WM_CAPTURECHANGED | WM_CANCELMODE if !RELEASING.get() => {
            window_loop::mark_capture_lost();
            let _ = PostMessageW(Some(hwnd), CAPTURE_LOST, WPARAM(0), LPARAM(0));
        }
        WM_DESTROY => PostQuitMessage(0),
        _ if msg >= 0xc000 && msg == platform::taskbar_created() => {
            let _ = PostMessageW(Some(hwnd), platform::RESTORE_TRAY, WPARAM(0), LPARAM(0));
        }
        _ => return DefWindowProcW(hwnd, msg, wp, lp),
    }
    LRESULT(0)
}

fn input(hwnd: HWND, msg: &MSG, m: &mut Model, dpi: u32, w: f32, h: f32, inset: f32) -> bool {
    let scale = 96. / dpi as f32;
    let x = msg.lParam.0 as i16 as f32 * scale - inset;
    let y = (msg.lParam.0 >> 16) as i16 as f32 * scale - inset;
    match msg.message {
        platform::CLOSE => m.command(shell::Cmd::Close),
        window_loop::NC_MAXIMIZE => m.command(shell::Cmd::Maximize),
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
            unsafe {
                if m.captured() {
                    let _ = SetCapture(hwnd);
                } else {
                    window_loop::arm_mouse_leave(hwnd, &mut m.shell.scrolling.tracking);
                }
            }
        }
        WM_MOUSEMOVE | NC_HOVER_MOVE => {
            if msg.message == WM_MOUSEMOVE
                && (!m.captured() || (x >= 0. && y >= 0. && x < w && y < h))
            {
                unsafe { window_loop::arm_mouse_leave(hwnd, &mut m.shell.scrolling.tracking) };
            }
            let changed = m.pointer(x, y);
            platform::cursor::update(m);
            return changed;
        }
        windows::Win32::UI::Controls::WM_MOUSELEAVE | POINTER_LEAVE => {
            m.leave_pointer(false);
            if !m.captured() {
                platform::cursor::reset();
            }
        }
        WM_LBUTTONUP => {
            if m.finish_pointer_up(x, y, w, h) {
                platform::cursor::reset();
            } else {
                unsafe { window_loop::arm_mouse_leave(hwnd, &mut m.shell.scrolling.tracking) };
                platform::cursor::update(m);
            }
        }
        CAPTURE_LOST => {
            let _ = window_loop::take_capture_lost();
            m.leave_pointer(true);
            platform::cursor::reset();
        }
        WM_MOUSEWHEEL | WM_MOUSEHWHEEL => {
            let horizontal = msg.message == WM_MOUSEHWHEEL;
            let delta = (msg.wParam.0 >> 16) as i16 as f32;
            let rows = if horizontal { delta / 120. } else { -delta / 120. };
            let mut pt = POINT {
                x: msg.lParam.0 as i16 as i32,
                y: (msg.lParam.0 >> 16) as i16 as i32,
            };
            if !unsafe { ScreenToClient(hwnd, &mut pt) }.as_bool() {
                return false;
            }
            m.cursor = (pt.x as f32 * scale - inset, pt.y as f32 * scale - inset);
            return window_loop::handle_wheel(m, rows, h, horizontal, msg.wParam.0 & 4 != 0);
        }
        WM_DROPFILES => m.import_paths(window_loop::dropped_files(msg.wParam)),
        WM_KEYDOWN if msg.lParam.0 & (1 << 30) == 0 => match VIRTUAL_KEY(msg.wParam.0 as u16) {
            key if platform::keyboard(m, key) => {}
            VK_ESCAPE => {
                m.up(0., 0., true);
                m.escape();
            }
            VK_RETURN => m.click(Action::Stage),
            VK_SPACE => m.click(Action::Toggle),
            VK_RIGHT => m.click(Action::Step(1)),
            VK_LEFT => m.click(Action::Step(-1)),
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
    }
    let _wake = window_loop::WakeGuard::new(hwnd);
    let mut timer = window_loop::TimerDriver::new();
    let mut msg = MSG::default();
    let mut last = Instant::now();
    let mut pacer = gpu::FramePacer::new();
    let mut zero_paced = Instant::now() - Duration::from_millis(16);
    let mut size = (0u32, 0u32, 96u32, false);
    let mut display_hz = (0u32, Instant::now() - Duration::from_secs(2));
    let mut applied_fps: Option<gpu::AnimationFps> = None;
    let mut dwm_light: Option<bool> = None;
    let mut scene: Option<Scene> = None;
    let mut redraw = true;
    let mut failed = false;
    let mut hidden_since: Option<Instant> = None;
    let framed = platform::CUSTOM.get();
    loop {
        let mut dirty = redraw;
        let mut async_woke = false;
        let mut client = RECT::default();
        unsafe {
            let hidden = IsIconic(hwnd).as_bool() || (visible && !IsWindowVisible(hwnd).as_bool());
            timer.sync(hwnd, window_loop::timer_for_loop(hidden, scene.as_ref(), &m));
            if !redraw && (hidden || !m.animated()) {
                pacer.reset_idle();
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
                        async_save::flush_bounded(Duration::from_millis(500));
                    }
                    return Ok(());
                }
                if msg.hwnd == hwnd && msg.message == window_loop::ASYNC_WAKE {
                    window_loop::ack_async_wake();
                    async_woke = true;
                    continue;
                }
                if platform::media_key(&msg, &mut m) || host.editing(&msg, &mut m) {
                    release_idle_capture(hwnd, &m);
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
                    let input_dpi = GetDpiForWindow(hwnd).max(96);
                    let input_inset = if framed && !IsZoomed(hwnd).as_bool() {
                        (window_rect::SHADOW_MARGIN * input_dpi as f32 / 96.).round() * 96.
                            / input_dpi as f32
                    } else {
                        0.
                    };
                    let (sw, sh) = scene.as_ref().map_or((1300., 840.), |s| (s.w, s.h));
                    if input(hwnd, &msg, &mut m, input_dpi, sw, sh, input_inset) {
                        dirty = true;
                    }
                    if msg.message == windows::Win32::UI::Controls::WM_MOUSELEAVE {
                        continue;
                    }
                }
                release_idle_capture(hwnd, &m);
                let _ = TranslateMessage(&msg);
                let mut resize_ctx = window_loop::ResizeContext {
                    hwnd, visible, m: &mut m, size: &mut size, redraw: &mut redraw,
                };
                window_loop::with_resize_context(&mut resize_ctx, || {
                    DispatchMessageW(&msg);
                });
            }
            if window_loop::take_capture_lost() {
                m.leave_pointer(true);
                platform::cursor::reset();
                release_idle_capture(hwnd, &m);
                dirty = true;
            }
            if async_woke {
                dirty |= m.update_online()
                    | m.media.poll()
                    | m.online.has_deferred_covers()
                    | scene.as_ref().is_some_and(|s| s.p.albums.needs_hydration_frame());
            }
            if dirty {
                // 先置入新输入的动画目标，避免空闲等待计时器吞掉悬浮与弹层的开头。
                m.update_surface_animation(0.);
            }
            if visible {
                let shown = IsWindowVisible(hwnd).as_bool() && !IsIconic(hwnd).as_bool();
                m.online.check_updates_if_due(shown);
                host.sync(&mut m);
                dirty |= host.sync_search(&mut m);
                dirty |= desktop.sync(&mut m);
                if !IsWindow(Some(hwnd)).as_bool() {
                    m.save();
                    async_save::flush_bounded(Duration::from_millis(500));
                    return Ok(());
                }
            }
            redraw = false;
            if IsIconic(hwnd).as_bool() || (visible && !IsWindowVisible(hwnd).as_bool()) {
                m.wave = None;
                if hidden_since
                    .get_or_insert_with(Instant::now)
                    .elapsed()
                    .as_millis()
                    >= 1000
                {
                    drop(scene.take());
                }
                last = Instant::now();
                pacer.reset_idle();
                continue;
            }
            if hidden_since.take().is_some() {
                dirty = true;
            }
            GetClientRect(hwnd, &mut client)?;
        }
        if dwm_light != Some(m.light) {
            unsafe {
                window_rect::apply_dwm_chrome(hwnd, !m.light, framed);
            }
            dwm_light = Some(m.light);
        }
        let now = (
            client.right as u32,
            client.bottom as u32,
            unsafe { GetDpiForWindow(hwnd) }.max(96),
            unsafe { IsZoomed(hwnd).as_bool() },
        );
        if now.0 == 0 || now.1 == 0 {
            gpu::pace_frame(zero_paced, 16);
            zero_paced = Instant::now();
            continue;
        }
        if size != now || scene.is_none() {
            m.wave = None;
            m.up(0., 0., true);
            size = now;
            m.shell.maximized = now.3;
            let layout = window_rect::FrameLayout::new(size.0, size.1, size.2, framed, size.3);
            let resized = if let Some(s) = scene.as_mut() {
                s.resize(layout)
            } else {
                Err(Error::empty())
            };
            if resized.is_err() {
                drop(scene.take());
                match Scene::new_for_layout(hwnd, layout) {
                    Ok(next) => {
                        scene = Some(next);
                        display_hz.0 = 0;
                        applied_fps = None;
                    }
                    Err(e) if failed => return Err(e),
                    Err(_) => {
                        size = (0, 0, 96, false);
                        gpu::recover_on_software();
                        failed = true;
                        redraw = true;
                        continue;
                    }
                }
            }
            dirty = true;
        }
        let Some(s) = &mut scene else { continue };
        let wanted_fps = m.shell.prefs.animation_fps;
        if display_hz.0 == 0 || display_hz.1.elapsed() >= Duration::from_secs(1) {
            let hz = window_rect::monitor_refresh_hz(hwnd);
            display_hz.1 = Instant::now();
            if hz != display_hz.0 {
                display_hz.0 = hz;
                applied_fps = None;
            }
        }
        if applied_fps != Some(wanted_fps) {
            s.gpu.set_sync_interval(pacer.set_pacing(display_hz.0, wanted_fps));
            applied_fps = Some(wanted_fps);
        }
        if m.high_refresh_animated() {
            pacer.promote_high_refresh();
        }
        if m.animated() && !m.wave.is_some_and(|w| w.2 == 0.) {
            if let Some(rem) = pacer.pending_wait(Instant::now()) {
                gpu::wait_pacing(rem);
                redraw = dirty;
                continue;
            }
        }
        let frame_start = Instant::now();
        let result = s.p.poll_covers(&m).and_then(|changed| {
            if dirty || changed {
                let presented = s.frame_interactive(&mut m, visible)?;
                if presented {
                    window_rect::remember_controls(&m);
                }
                Ok(presented)
            } else {
                Ok(false)
            }
        });
        match result {
            Ok(false) => {
                if m.animated() {
                    let hi = m.high_refresh_animated();
                    if let Some(rem) = pacer.record_frame_tiered(frame_start, Instant::now(), false, gpu::WaitOutcome::Skipped, hi) {
                        gpu::wait_pacing(rem);
                    }
                }
            }
            Ok(true) => {
                let (wait, now) = (s.gpu.last_wait(), Instant::now());
                failed = false;
                observe(&m);
                if m.animated() {
                    let hi = m.high_refresh_animated();
                    if let Some(rem) = pacer.record_frame_tiered(frame_start, now, true, wait, hi) {
                        gpu::wait_pacing(rem);
                    }
                } else {
                    pacer.record_idle_present(now);
                }
            }
            Err(e) if failed => return Err(e),
            Err(_) => {
                drop(scene.take());
                gpu::recover_on_software();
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
        let class = window_loop::window_class(probe);
        // 只串行化查找和创建窗口，探针使用单独的窗口类，不会被误唤醒。
        let startup = (!probe).then(instance::Startup::enter).transpose()?;
        if !probe && args.is_empty() && window_loop::focus_existing(class) {
            return Ok(());
        }
        let hwnd = window_loop::create_window(instance, class, Some(procedure), probe)?;
        drop(startup);
        window_rect::apply_dwm_chrome(hwnd, true, !probe);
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
                MessageBoxW(None, &HSTRING::from(e.to_string()), w!("Coda-Omni 初始化失败"), MB_ICONERROR);
            }
        }
        return std::process::ExitCode::FAILURE;
    }
    std::process::ExitCode::SUCCESS
}
