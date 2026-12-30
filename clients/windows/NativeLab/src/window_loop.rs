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
        Graphics::Gdi::{MonitorFromWindow, MONITOR_DEFAULTTONEAREST},
        UI::{
            HiDpi::GetDpiForSystem,
            Input::KeyboardAndMouse::{TrackMouseEvent, TME_LEAVE, TME_NONCLIENT, TRACKMOUSEEVENT},
            Shell::{DragFinish, DragQueryFileW, HDROP},
            WindowsAndMessaging::*,
        },
    },
};

pub const CAPTURE_LOST: u32 = WM_APP + 1;
pub const ASYNC_WAKE: u32 = WM_APP + 2;
pub const POINTER_LEAVE: u32 = WM_APP + 3;
pub const NC_HOVER_MOVE: u32 = WM_APP + 4;
pub const NC_MAXIMIZE: u32 = WM_APP + 9;

thread_local! {
    static PENDING_CAPTURE_LOST: Cell<bool> = const { Cell::new(false) };
    static NC_MAX_PRESSED: Cell<bool> = const { Cell::new(false) };
    static FOREGROUND: Cell<bool> = const { Cell::new(true) };
    static DISPLAY_REFRESH_DIRTY: Cell<bool> = const { Cell::new(true) };
    static LAST_MONITOR: Cell<isize> = const { Cell::new(0) };
}

/// 更新主窗口前台聚焦状态（由 WM_ACTIVATE 与主循环前景校验驱动）。
pub fn set_foreground(active: bool) {
    FOREGROUND.set(active);
}

/// 读取当前窗口是否处于前台激活态；在消息间隙同步校验 GetForegroundWindow 防止遗漏焦点切换。
pub unsafe fn is_foreground(hwnd: HWND) -> bool {
    let actual = GetForegroundWindow() == hwnd;
    FOREGROUND.set(actual);
    actual
}

/// 标记显示器刷新率需重新查询（仅在启动、WM_DISPLAYCHANGE、WM_DPICHANGED 或跨屏移动时触发，彻底消除 1Hz 轮询）。
pub fn mark_display_refresh_dirty() {
    DISPLAY_REFRESH_DIRTY.set(true);
}

pub fn take_display_refresh_dirty() -> bool {
    DISPLAY_REFRESH_DIRTY.replace(false)
}

/// 在 WM_WINDOWPOSCHANGED 中用低开销 MonitorFromWindow 检测跨屏迁移，仅切换显示器时标记刷新率失效。
pub unsafe fn check_monitor_changed(hwnd: HWND) {
    let mon = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST).0 as isize;
    if mon != 0 && LAST_MONITOR.replace(mon) != mon {
        DISPLAY_REFRESH_DIRTY.set(true);
    }
}

/// 记录非客户区最大化按钮（HTMAXBUTTON）按下态，确保 WS_POPUP 无标题栏窗口松手时可靠触发最大化/还原。
pub fn set_nc_max_pressed(pressed: bool) {
    NC_MAX_PRESSED.set(pressed);
}

pub fn take_nc_max_pressed() -> bool {
    NC_MAX_PRESSED.replace(false)
}

/// 记录捕获/焦点丢失待取消状态，防止模态尺寸循环嵌套泵吞掉 PostMessage 的 CAPTURE_LOST。
pub fn mark_capture_lost() {
    PENDING_CAPTURE_LOST.set(true);
}

pub fn take_capture_lost() -> bool {
    PENDING_CAPTURE_LOST.replace(false)
}

/// 统一处理垂直/水平滚轮：同步关闭右键菜单并并入 dirty，且在舞台歌词过滤前放行 B3 音质水珠滚动。
pub fn handle_wheel(
    m: &mut Model,
    rows: f32,
    h: f32,
    horizontal: bool,
    shift: bool,
) -> bool {
    use crate::{
        model::{Action, Page},
        shell::{Cmd, Edit, Panel},
        stage::droplet::StageDroplet,
    };
    let dismissed =
        m.shell.panel.is_some_and(Panel::is_context_menu) && m.dismiss_track_menu_now();
    if m.shell.edit == Some(Edit::Search) && m.mosaic.suggest.contains(m.cursor.0, m.cursor.1) {
        return dismissed;
    }
    if m.shell.edit == Some(Edit::Search)
        && m.mosaic.hot_strip_contains(m.cursor.0, m.cursor.1)
    {
        m.mosaic.scroll_hot_words(rows * 140.);
        return true;
    }
    if m.carousel_wheel(rows, h, horizontal || shift) {
        return true;
    }
    if horizontal && m.shell.panel.is_none() && !m.stage.open {
        if m.page == Page::Wall && m.wave.is_none() {
            m.horizontal_wheel(rows);
            return true;
        }
        if m.page != Page::Flow {
            return dismissed;
        }
    }
    let area = m.hit(m.cursor.0, m.cursor.1);
    let stage_vol = m.stage.open
        && m.shell.droplet.active == Some(StageDroplet::Volume)
        && !m.shell.droplet.leaving;
    if (stage_vol && area == Some(Action::Do(Cmd::Block)))
        || matches!(
            area,
            Some(
                Action::Volume
                    | Action::Do(
                        Cmd::Pop(Panel::Volume)
                            | Cmd::StageDroplet(StageDroplet::Volume)
                    )
            )
        )
    {
        m.media.set_volume(m.media.volume() - rows * 0.05);
        m.shell.micro.hud = 0.95;
        return true;
    }
    let stage_quality = !horizontal
        && m.stage.open
        && m.shell.droplet.active == Some(StageDroplet::Quality)
        && !m.shell.droplet.leaving
        && matches!(area, Some(Action::Do(Cmd::Block | Cmd::Quality(_))));
    if stage_quality {
        m.wheel(rows, h);
        return true;
    }
    if m.shell.panel.is_none()
        && ((m.stage.open
            && !matches!(
                area,
                Some(Action::Lyric(_) | Action::Do(Cmd::LyricArea))
            ))
            || (!m.stage.open && m.wave.is_some()))
    {
        return dismissed;
    }
    m.wheel(rows, h);
    true
}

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

/// 返回当前存活的主窗口句柄，供独立登录窗按父窗口物理矩形严格居中。
pub fn main_hwnd() -> Option<HWND> {
    let raw = WAKE_HWND.load(Ordering::Acquire);
    if raw == 0 {
        return None;
    }
    let hwnd = HWND(raw as *mut _);
    unsafe { IsWindow(Some(hwnd)).as_bool().then_some(hwnd) }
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
        || m.media.has_pending_quality_switch()
        || m.online.busy()
        || m.online.has_deferred_covers()
        || m.online.has_pending_likes_pages()
        || scene.is_some_and(|s| s.p.albums.has_pending_for_view(m));
    let base = desired_timer(
        hidden,
        scene.is_some(),
        m.animated(),
        m.playing() || m.media.sleep_left() > 0,
        loading,
        m.media.has_unsaved(),
    );
    let skip_rem = m.shell.auto_skip.remaining();
    if hidden {
        if let Some(rem) = skip_rem {
            let ms = (rem.as_millis() as u32).clamp(50, 500);
            if matches!(base, MainTimer::Off) || ms < base.millis() {
                return MainTimer::WakeMs(ms);
            }
        }
        return base;
    }
    if !matches!(base, MainTimer::Off) {
        let wake = [
            m.shell.micro.marquee.dwell_remaining(),
            m.shell.scrolling.hold_remaining(),
            m.mosaic.suggest.debounce_pending(),
            m.next_lyric_wake(),
            m.online.force_update_banner_remaining(),
            skip_rem,
        ]
        .into_iter()
        .flatten()
        .min();
        if let Some(rem) = wake {
            let ms = (rem.as_millis() as u32).clamp(16, 500);
            if ms < base.millis() {
                return MainTimer::WakeMs(ms);
            }
        }
    }
    base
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
    WakeMs(u32),
    Loading50,
    Steady150,
    Background500,
    DropScene1000,
}

impl MainTimer {
    fn millis(self) -> u32 {
        match self {
            Self::Off => 0,
            Self::WakeMs(ms) => ms.max(16),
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
    pub m: &'a mut Model,
    pub size: &'a mut (u32, u32, u32, bool),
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

/// 缩放重建失败时销毁已损坏的 Scene，重置尺寸与重绘标志以触发主循环软渲染兜底。
#[cfg(test)]
fn reset_after_resize_failure<T>(
    scene: &mut Option<T>,
    size: &mut (u32, u32, u32, bool),
    redraw: &mut bool,
) {
    drop(scene.take());
    *size = (0, 0, 96, false);
    *redraw = true;
}

/// 在 DispatchMessageW 期间暴露单线程缩放上下文，仅记录目标尺寸变化并标记重绘，避免在 WndProc 栈内阻塞 Present。
pub fn with_resize_context<R>(ctx: &mut ResizeContext<'_>, f: impl FnOnce() -> R) -> R {
    let raw = std::ptr::from_mut(ctx).cast::<ResizeContext<'static>>();
    let prev = RESIZE_CTX.replace(raw);
    let _guard = ResizeGuard(prev);
    f()
}

/// 在 WM_SIZE 仅更新最大化状态与脏标志，将 ResizeBuffers/Present 合并交由主循环单帧节拍调度。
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
                    crate::ui_scale::current(),
                    IsZoomed(hwnd).as_bool(),
                );
                if *ctx.size != now {
                    ctx.m.wave = None;
                    ctx.m.shell.maximized = now.3;
                    *ctx.redraw = true;
                }
            }
        }
    }
}

#[cfg(test)]
#[path = "window_loop_tests.rs"]
mod tests;
