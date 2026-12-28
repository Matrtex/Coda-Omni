// 桌面歌词（经典与左侧鱼眼共用）自动背景明暗判定与柔和配色：暗/中/混合底纯净白字，仅确认真正亮底切柔和深炭灰，绝无黑字白边。
use super::render::{Canvas, Frame};
use std::{
    cell::Cell,
    time::{Duration, Instant},
};
use windows::Win32::{
    Foundation::*,
    UI::{Accessibility::*, WindowsAndMessaging::*},
};

pub(super) trait ContrastSurface {
    fn sample_surface(&self, bounds: RECT, pos: POINT) -> Option<[Surface; 2]>;
    fn apply_ink(&mut self, ink: [Ink; 2]) -> bool;
}

impl ContrastSurface for Canvas {
    fn sample_surface(&self, bounds: RECT, pos: POINT) -> Option<[Surface; 2]> {
        self.sample(bounds, pos)
    }

    fn apply_ink(&mut self, ink: [Ink; 2]) -> bool {
        self.set_ink(ink)
    }
}

#[cfg(test)]
mod tests;

pub(super) const IDLE_MS: u32 = 1000;
const GAP: Duration = Duration::from_millis(96);
const TAIL: Duration = Duration::from_millis(144);
const FADE: Duration = Duration::from_millis(144);

// 带迟滞防抖的真亮背景阈值：仅在背景确认为均匀高亮度时切换深炭灰，暗底、中灰与混杂底一律保持纯净白字。
const BRIGHT_ENTER_MEAN: f32 = 0.72;
const BRIGHT_ENTER_SPREAD: f32 = 0.22;
const BRIGHT_EXIT_MEAN: f32 = 0.62;
const BRIGHT_EXIT_SPREAD: f32 = 0.28;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Ink {
    pub sung: u32,
    pub pending: u32,
    pub sub: u32,
    pub glow: u32,
    pub tip: u32,
    pub edge: u32,
}

/// 深色/中性/混合背景共用配色：当前行纯净白色 + 柔和微光主色高亮，非当前行/未唱柔和浅灰，搭配极轻深色柔影。
pub(super) const LIGHT: Ink = Ink {
    sung: 0xffffffff,
    pending: 0xffcfd6df,
    sub: 0xffdce4ee,
    glow: 0xffc8f4ff,
    tip: 0xff82e4ff,
    edge: 0xff000000,
};

/// 仅在确认是真正高亮度背景时启用的柔和深炭灰配色（无生硬白边）。
pub(super) const DARK: Ink = Ink {
    sung: 0xff181e28,
    pending: 0xff434c5c,
    sub: 0xff465060,
    glow: 0xff1e5fae,
    tip: 0xff2d7ad4,
    edge: 0xffffffff,
};

impl Default for Ink {
    fn default() -> Self {
        LIGHT
    }
}

impl Ink {
    /// 当前是否处于暗底白字体系（用于选择柔和深影或亮底极轻提亮柔影）。
    pub fn is_on_dark_bg(self) -> bool {
        ((self.sung >> 16) & 0xff) >= 0x80
    }

    fn blend(self, to: Self, t: f32) -> Self {
        let mix = |a: u32, b: u32| {
            let channel = |s: u32| {
                let (x, y) = (((a >> s) & 255) as f32, ((b >> s) & 255) as f32);
                ((x + (y - x) * t).round() as u32) << s
            };
            0xff000000 | channel(16) | channel(8) | channel(0)
        };
        let sung = mix(self.sung, to.sung);
        let edge = if ((sung >> 16) & 0xff) >= 0x80 {
            LIGHT.edge
        } else {
            DARK.edge
        };
        Self {
            sung,
            edge,
            pending: mix(self.pending, to.pending),
            sub: mix(self.sub, to.sub),
            glow: mix(self.glow, to.glow),
            tip: mix(self.tip, to.tip),
        }
    }
}

#[derive(Clone, Copy, Default)]
pub(super) struct Surface {
    pub mean: f32,
    pub spread: f32,
}

pub(super) fn plate(light: bool) -> u32 {
    if light {
        0xb4151822
    } else {
        0xb410131c
    }
}

impl Surface {
    /// 统一明暗配色判定：暗色/中灰/明暗混杂背景一律输出纯净白字 `LIGHT`，仅确认均匀亮底输出柔和深炭灰 `DARK`。
    pub(super) fn ink(self, hover: f32, light: bool, previous: Ink) -> Ink {
        let plate = plate(light);
        let a = hover * (plate >> 24) as f32 / 255.;
        let y = crate::paint::perceived_luma((plate >> 16) as u8, (plate >> 8) as u8, plate as u8);
        let lum = self.mean * (1. - a) + a * y as f32 / 255.;
        let spread = self.spread * (1. - a);
        let was_bright = previous == DARK;
        let is_bright = if was_bright {
            lum >= BRIGHT_EXIT_MEAN && spread <= BRIGHT_EXIT_SPREAD
        } else {
            lum >= BRIGHT_ENTER_MEAN && spread <= BRIGHT_ENTER_SPREAD
        };
        if is_bright {
            DARK
        } else {
            LIGHT
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct Fade {
    start: Instant,
    from: [Ink; 2],
    target: [Ink; 2],
    pub shown: [Ink; 2],
}

impl Default for Fade {
    fn default() -> Self {
        Self {
            start: Instant::now(),
            from: [LIGHT; 2],
            target: [LIGHT; 2],
            shown: [LIGHT; 2],
        }
    }
}

impl Fade {
    pub(super) fn step(&mut self, now: Instant, target: [Ink; 2], animate: bool) -> bool {
        if self.target != target {
            self.start = now;
            self.from = self.shown;
            self.target = target;
        }
        if self.shown == target {
            return false;
        }
        let elapsed = now.duration_since(self.start).as_millis();
        let t = (elapsed / 16 * 16) as f32 / FADE.as_millis() as f32;
        self.shown = if !animate || t >= 1. {
            target
        } else {
            std::array::from_fn(|i| self.from[i].blend(target[i], t * t * (3. - 2. * t)))
        };
        self.shown != target
    }
}

#[derive(Default)]
struct Schedule {
    last: Option<Instant>,
    pending: bool,
    tail: Option<Instant>,
}

impl Schedule {
    fn due(&mut self, now: Instant, event: bool) -> bool {
        let leading = event && self.tail.is_none();
        if event {
            self.pending = true;
            self.tail = Some(now + TAIL);
        }
        let elapsed = self
            .last
            .map_or(Duration::MAX, |last| now.duration_since(last));
        let tail = self.tail.is_some_and(|deadline| now >= deadline);
        if (!leading && elapsed < GAP)
            || (!self.pending && !tail && elapsed.as_millis() < IDLE_MS as u128)
        {
            return false;
        }
        self.last = Some(now);
        self.pending = false;
        if tail {
            self.tail = None;
        }
        true
    }
}

thread_local! {
    static SWITCHED: Cell<bool> = const { Cell::new(false) };
}

// 仅监听前台切换。进程外回调在注册线程投递，唤醒主循环，不在回调里访问画布。
unsafe extern "system" fn switched(
    _: HWINEVENTHOOK,
    _: u32,
    _: HWND,
    _: i32,
    _: i32,
    _: u32,
    _: u32,
) {
    if !SWITCHED.replace(true) {
        let _ = PostMessageW(None, WM_NULL, WPARAM(0), LPARAM(0));
    }
}

fn animations() -> bool {
    let mut enabled = 0i32;
    unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some(std::ptr::addr_of_mut!(enabled).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
        .is_ok()
            && enabled != 0
    }
}

#[derive(Default)]
pub(super) struct Adaptive {
    hook: HWINEVENTHOOK,
    schedule: Schedule,
    surface: [Surface; 2],
    fade: Fade,
    animate: bool,
    initialized: bool,
    covered: bool,
    foreground: HWND,
}

impl Adaptive {
    pub fn new() -> Self {
        let mut state = Self::default();
        // 首次取样前及取样失败默认按深色底处理，始终呈现纯净白字，绝不闪现黑字白边。
        state.surface = [Surface {
            mean: 0.12,
            spread: 0.0,
        }; 2];
        if cfg!(test) {
            return state;
        }
        state.hook = unsafe {
            SetWinEventHook(
                EVENT_SYSTEM_FOREGROUND,
                EVENT_SYSTEM_FOREGROUND,
                None,
                Some(switched),
                0,
                0,
                WINEVENT_OUTOFCONTEXT,
            )
        };
        state
    }

    pub fn defer(&mut self) {
        self.covered = true;
    }

    pub fn reset_surface(&mut self) {
        self.surface = [Surface {
            mean: 0.12,
            spread: 0.0,
        }; 2];
        self.initialized = false;
        self.covered = true;
    }

    pub fn update<S: ContrastSurface>(
        &mut self,
        canvas: &mut S,
        bounds: RECT,
        pos: POINT,
        frame: &Frame,
        moved: bool,
        interval: u32,
    ) -> (bool, u32) {
        let now = Instant::now();
        let foreground = unsafe { GetForegroundWindow() };
        let event = SWITCHED.replace(false) || foreground != self.foreground || moved;
        self.foreground = foreground;
        // 背板覆盖时不把它再当作桌面。离开后等上一帧背板完全消失再读字间空隙。
        if frame.hover > 0. {
            self.covered = true;
        } else if std::mem::take(&mut self.covered) {
            self.schedule.pending = true;
        } else if self.schedule.due(now, event) {
            self.animate = animations();
            if let Some(sample) = canvas.sample_surface(bounds, pos) {
                // 同步取样不排队。读回期间前台又改变则丢弃，下一次只读取最新位置。
                if unsafe { GetForegroundWindow() } == foreground {
                    self.surface = sample;
                } else {
                    self.schedule.pending = true;
                }
            }
        }
        let target = std::array::from_fn(|i| {
            self.surface[i].ink(frame.hover, frame.light, self.fade.target[i])
        });
        let moving = self
            .fade
            .step(now, target, self.initialized && self.animate);
        self.initialized = true;
        let wake = if moving {
            16
        } else if self.covered {
            IDLE_MS
        } else if self.schedule.pending || self.schedule.tail.is_some() {
            if (1..=120).contains(&interval) {
                interval
            } else {
                32
            }
        } else if self.hook.is_invalid() && !cfg!(test) {
            150
        } else {
            IDLE_MS
        };
        (
            canvas.apply_ink(self.fade.shown),
            if interval == 0 {
                wake
            } else {
                interval.min(wake)
            },
        )
    }
}

impl Drop for Adaptive {
    fn drop(&mut self) {
        if !self.hook.is_invalid() {
            unsafe {
                let _ = UnhookWinEvent(self.hook);
            }
        }
    }
}
