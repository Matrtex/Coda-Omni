// 窗口消息循环辅助：同步 WM_SIZE 零闪烁缩放重绘与最小化/托盘自适应定时器管理。
use crate::{model::Model, platform, view::Scene, window_rect};
use std::{
    cell::Cell,
    ffi::OsString,
    os::windows::ffi::OsStringExt,
    path::PathBuf,
    sync::atomic::{AtomicBool, AtomicIsize, Ordering},
};
use windows::{
    core::{w, Error, Result, HSTRING, PCWSTR},
    Win32::{
        Foundation::{HINSTANCE, HWND, LPARAM, RECT, WPARAM},
        UI::{
            HiDpi::{GetDpiForSystem, GetDpiForWindow},
            Input::KeyboardAndMouse::{TrackMouseEvent, TME_LEAVE, TME_NONCLIENT, TRACKMOUSEEVENT},
            Shell::{DragFinish, DragQueryFileW, HDROP},
            WindowsAndMessaging::*,
        },
    },
};

pub const CAPTURE_LOST: u32 = WM_APP + 1;
pub const ASYNC_WAKE: u32 = WM_APP + 2;
pub const POINTER_LEAVE: u32 = WM_APP + 3;

/// 确保已注册客户区离开追踪，避免快速移出窗口后遗漏 WM_MOUSELEAVE。
pub unsafe fn arm_mouse_leave(hwnd: HWND, tracking: &mut bool) {
    if *tracking {
        return;
    }
    let mut event = TRACKMOUSEEVENT {
        cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
        dwFlags: TME_LEAVE,
        hwndTrack: hwnd,
        dwHoverTime: 0,
    };
    *tracking = TrackMouseEvent(&mut event).is_ok();
}

/// 在非客户区（如最大化 Snap Layout 按钮）注册离开通知，防止移出窗口后按钮卡在悬停态。
pub unsafe fn arm_nc_mouse_leave(hwnd: HWND) {
    let mut event = TRACKMOUSEEVENT {
        cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
        dwFlags: TME_LEAVE | TME_NONCLIENT,
        hwndTrack: hwnd,
        dwHoverTime: 0,
    };
    let _ = TrackMouseEvent(&mut event);
}

/// 判断 WM_KILLFOCUS 的新焦点是否落在外部窗口（排除本窗口子 EDIT 搜索框）。
pub unsafe fn is_external_focus(hwnd: HWND, next_focus: WPARAM) -> bool {
    if next_focus.0 == 0 {
        return true;
    }
    let other = HWND(next_focus.0 as *mut _);
    other != hwnd && !IsChild(hwnd, other).as_bool()
}

static WAKE_HWND: AtomicIsize = AtomicIsize::new(0);
static WAKE_PENDING: AtomicBool = AtomicBool::new(false);

pub struct WakeGuard(isize);

impl WakeGuard {
    pub fn new(hwnd: HWND) -> Self {
        let raw = hwnd.0 as isize;
        WAKE_HWND.store(raw, Ordering::Release);
        WAKE_PENDING.store(false, Ordering::Release);
        Self(raw)
    }
}

impl Drop for WakeGuard {
    fn drop(&mut self) {
        let _ = WAKE_HWND.compare_exchange(self.0, 0, Ordering::AcqRel, Ordering::Relaxed);
        WAKE_PENDING.store(false, Ordering::Release);
    }
}

pub fn ack_async_wake() {
    WAKE_PENDING.store(false, Ordering::Release);
}

/// 后台网络/封面解码完成时合并唤醒主窗口消息循环，消除 WaitMessage 空等延迟且空闲零开销。
pub fn notify_async_ready() {
    let raw = WAKE_HWND.load(Ordering::Acquire);
    if raw == 0 {
        return;
    }
    if !WAKE_PENDING.swap(true, Ordering::AcqRel) {
        unsafe {
            let _ = PostMessageW(
                Some(HWND(raw as *mut _)),
                ASYNC_WAKE,
                WPARAM(0),
                LPARAM(0),
            );
        }
    }
}

pub fn timer_for_loop(hidden: bool, scene: Option<&Scene>, m: &Model) -> MainTimer {
    let loading = m.media.importing
        || m.shell.busy
        || m.shell.resolve.is_some()
        || m.online.busy()
        || m.online.has_pending_likes_pages()
        || scene.is_some_and(|s| s.p.albums.has_pending());
    desired_timer(
        hidden,
        scene.is_some(),
        m.animated(),
        m.playing() || m.media.sleep_left() > 0,
        loading,
        m.media.has_unsaved(),
    )
}

pub fn window_class(probe: bool) -> PCWSTR {
    if probe {
        w!("CodaOmni.FrameProbe")
    } else if cfg!(feature = "native-lab") {
        w!("CodaNativeLab.Window")
    } else {
        w!("CodaOmni.Window")
    }
}

pub unsafe fn focus_existing(class: PCWSTR) -> bool {
    let Ok(existing) = FindWindowW(class, &HSTRING::from(env!("APP_PRODUCT"))) else {
        return false;
    };
    let cmd = if IsIconic(existing).as_bool() {
        SW_RESTORE
    } else {
        SW_SHOW
    };
    let _ = ShowWindowAsync(existing, cmd);
    let _ = SetForegroundWindow(existing);
    true
}

pub unsafe fn create_window(
    instance: HINSTANCE,
    class: PCWSTR,
    proc: WNDPROC,
    probe: bool,
) -> Result<HWND> {
    let wc = WNDCLASSW {
        style: CS_DBLCLKS,
        hInstance: instance,
        lpszClassName: class,
        lpfnWndProc: proc,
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
    CreateWindowExW(
        if probe {
            WINDOW_EX_STYLE::default()
        } else {
            WS_EX_NOREDIRECTIONBITMAP
        },
        class,
        &HSTRING::from(env!("APP_PRODUCT")),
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
    )
}

pub fn dropped_files(wp: WPARAM) -> Vec<PathBuf> {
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

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MainTimer {
    Off,
    Loading50,
    Steady150,
    Background500,
    DropScene1000,
}

impl MainTimer {
    fn millis(self) -> u32 {
        match self {
            Self::Off => 0,
            Self::Loading50 => 50,
            Self::Steady150 => 150,
            Self::Background500 => 500,
            Self::DropScene1000 => 1000,
        }
    }
}

/// 根据窗口可见性与播放/加载活动计算主定时器档位：有异步加载时高频兜底，静止彻底降档/停表。
pub fn desired_timer(
    hidden: bool,
    scene_alive: bool,
    animated: bool,
    playing: bool,
    loading_active: bool,
    unsaved: bool,
) -> MainTimer {
    if hidden {
        if playing || loading_active {
            MainTimer::Background500
        } else if scene_alive {
            MainTimer::DropScene1000
        } else if unsaved {
            MainTimer::Background500
        } else {
            MainTimer::Off
        }
    } else if animated {
        MainTimer::Off
    } else if loading_active {
        MainTimer::Loading50
    } else if playing {
        MainTimer::Steady150
    } else {
        MainTimer::Background500
    }
}

pub struct TimerDriver {
    current: MainTimer,
}

impl TimerDriver {
    pub fn new() -> Self {
        Self {
            current: MainTimer::Off,
        }
    }

    pub unsafe fn sync(&mut self, hwnd: HWND, next: MainTimer) {
        if self.current == next {
            return;
        }
        let ms = next.millis();
        if ms > 0 {
            let _ = SetTimer(Some(hwnd), 1, ms, None);
        } else {
            let _ = KillTimer(Some(hwnd), 1);
        }
        self.current = next;
    }
}

pub struct ResizeContext<'a> {
    pub hwnd: HWND,
    pub visible: bool,
    pub framed: bool,
    pub m: &'a mut Model,
    pub scene: &'a mut Option<Scene>,
    pub size: &'a mut (u32, u32, u32, bool),
    pub host: &'a mut platform::Host,
    pub redraw: &'a mut bool,
}

thread_local! {
    static RESIZE_CTX: Cell<*mut ResizeContext<'static>> = const { Cell::new(std::ptr::null_mut()) };
    static IN_RESIZE: Cell<bool> = const { Cell::new(false) };
}

struct ResizeGuard(*mut ResizeContext<'static>);

impl Drop for ResizeGuard {
    fn drop(&mut self) {
        RESIZE_CTX.set(self.0);
    }
}

struct InResizeGuard;

impl InResizeGuard {
    fn enter() -> Option<Self> {
        if IN_RESIZE.replace(true) {
            None
        } else {
            Some(Self)
        }
    }
}

impl Drop for InResizeGuard {
    fn drop(&mut self) {
        IN_RESIZE.set(false);
    }
}

/// 缩放重建或同步呈帧失败时销毁已损坏的 Scene，重置尺寸与重绘标志以触发主循环软渲染兜底。
fn reset_after_resize_failure<T>(
    scene: &mut Option<T>,
    size: &mut (u32, u32, u32, bool),
    redraw: &mut bool,
) {
    drop(scene.take());
    *size = (0, 0, 96, false);
    *redraw = true;
}

/// 在 DispatchMessageW 期间暴露单线程缩放上下文，确保模态拖拽边框触发的 WM_SIZE 立即同步重绘。
pub fn with_resize_context<R>(ctx: &mut ResizeContext<'_>, f: impl FnOnce() -> R) -> R {
    let raw = std::ptr::from_mut(ctx).cast::<ResizeContext<'static>>();
    let prev = RESIZE_CTX.replace(raw);
    let _guard = ResizeGuard(prev);
    f()
}

/// 在 WM_SIZE 同步原地缩放交换链并立即绘制一帧，随后才 Commit DirectComposition，消除闪烁/黑帧。
pub fn handle_wm_size(hwnd: HWND) {
    let Some(_in_resize) = InResizeGuard::enter() else {
        return;
    };
    let ptr = RESIZE_CTX.get();
    if ptr.is_null() {
        return;
    }
    unsafe {
        let ctx = &mut *ptr;
        if ctx.hwnd == hwnd
            && !IsIconic(hwnd).as_bool()
            && (!ctx.visible || IsWindowVisible(hwnd).as_bool())
        {
            let mut client = RECT::default();
            if GetClientRect(hwnd, &mut client).is_ok() && client.right > 0 && client.bottom > 0 {
                let now = (
                    client.right as u32,
                    client.bottom as u32,
                    GetDpiForWindow(hwnd).max(96),
                    IsZoomed(hwnd).as_bool(),
                );
                if *ctx.size != now || ctx.scene.is_none() {
                    ctx.m.wave = None;
                    ctx.m.shell.maximized = now.3;
                    let layout =
                        window_rect::FrameLayout::new(now.0, now.1, now.2, ctx.framed, now.3);
                    let ready = if let Some(s) = ctx.scene.as_mut() {
                        s.resize(layout).is_ok()
                    } else if let Ok(s) = Scene::new_for_layout(hwnd, layout) {
                        *ctx.scene = Some(s);
                        true
                    } else {
                        false
                    };
                    if !ready {
                        reset_after_resize_failure(ctx.scene, ctx.size, ctx.redraw);
                        return;
                    }
                    *ctx.size = now;
                    let presented = ctx.scene.as_mut().is_some_and(|s| s.frame_sync(ctx.m).is_ok());
                    if presented {
                        window_rect::remember_controls(ctx.m);
                        let _ = ctx.host.sync_search(ctx.m);
                        *ctx.redraw = false;
                    } else {
                        reset_after_resize_failure(ctx.scene, ctx.size, ctx.redraw);
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hidden_window_stops_render_timers_and_keeps_audio_polling() {
        // 最小化/隐藏托盘且播放中：500ms 后台切歌轮询（零渲染）。
        assert_eq!(
            desired_timer(true, true, false, true, false, false),
            MainTimer::Background500
        );
        // 隐藏且暂停但 Scene 尚未释放：1000ms 后释放 GPU 显存。
        assert_eq!(
            desired_timer(true, true, false, false, false, false),
            MainTimer::DropScene1000
        );
        // 隐藏、暂停、Scene 已释放、无未保存数据：彻底停表（0 Hz）。
        assert_eq!(
            desired_timer(true, false, false, false, false, false),
            MainTimer::Off
        );
        // 可见且播放中非动画态：150ms 稳态节流轮询。
        assert_eq!(
            desired_timer(false, true, false, true, false, false),
            MainTimer::Steady150
        );
        // 可见且存在封面/接口后台加载：50ms 敏捷兜底，加载完成后自动回落。
        assert_eq!(
            desired_timer(false, true, false, false, true, false),
            MainTimer::Loading50
        );
        // 可见且空闲暂停：500ms 轻度轮询（平时休眠在 WaitMessage）。
        assert_eq!(
            desired_timer(false, true, false, false, false, false),
            MainTimer::Background500
        );
        // 可见且主动动画态：交由原生刷新率 VSync 帧循环控制，关闭定时器。
        assert_eq!(
            desired_timer(false, true, true, true, false, false),
            MainTimer::Off
        );
    }

    #[test]
    fn in_resize_guard_unwinds_and_failure_reset_clears_scene_and_size() {
        assert!(!IN_RESIZE.get());
        let panicked = std::panic::catch_unwind(|| {
            let _g = InResizeGuard::enter().expect("should acquire guard");
            assert!(IN_RESIZE.get());
            assert!(InResizeGuard::enter().is_none());
            panic!("simulated resize panic");
        });
        assert!(panicked.is_err());
        assert!(!IN_RESIZE.get());

        let mut scene = Some(42u32);
        let mut size = (1280, 840, 144, true);
        let mut redraw = false;
        reset_after_resize_failure(&mut scene, &mut size, &mut redraw);
        assert!(scene.is_none());
        assert_eq!(size, (0, 0, 96, false));
        assert!(redraw);
    }
}
