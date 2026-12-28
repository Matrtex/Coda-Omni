// 依据原译文各自背后的亮度选墨色，合并前台切换事件并从当前颜色平滑转向最新目标。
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Ink {
    pub sung: u32,
    pub pending: u32,
    pub sub: u32,
    pub glow: u32,
    pub tip: u32,
    pub edge: u32,
    pub extra_opacity: u8,
}

// 透明歌词没有舞台的柔光罩。中灰区另外提高字面反差，避免小号译文只靠描边辨认。
const LIGHT: Ink = Ink {
    sung: 0xffffffff,
    pending: 0xffacbdd3,
    sub: 0xffedf4ff,
    glow: 0xff8ceaff,
    tip: 0xff48d9ff,
    edge: 0xff202936,
    extra_opacity: 0,
};
const DARK: Ink = Ink {
    sung: 0xff0b111d,
    pending: 0xff3d4b62,
    sub: 0xff1d283b,
    glow: 0xff003887,
    tip: 0xff004868,
    edge: 0xfff1f6ff,
    extra_opacity: 0,
};
const WHITE: Ink = Ink {
    pending: 0xffd0e2ff,
    sub: 0xffffffff,
    glow: 0xffb2ffff,
    tip: 0xff5bf5ff,
    edge: 0xff080f18,
    ..LIGHT
};
const BLACK: Ink = Ink {
    sung: 0xff02060d,
    pending: 0xff132e4b,
    sub: 0xff050a11,
    glow: 0xff08094a,
    tip: 0xff002654,
    edge: 0xffffffff,
    extra_opacity: 0,
};
const MIXED: Ink = Ink {
    extra_opacity: 22,
    ..BLACK
};

impl Default for Ink {
    fn default() -> Self {
        LIGHT
    }
}

impl Ink {
    pub fn outline(self, opacity: f32) -> f32 {
        opacity + self.extra_opacity as f32 / 100.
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
        // 墨色过中灰时仍保留反色细边，防止字面和轮廓同时融入背景。
        let edge = if t <= 0. {
            self.edge
        } else if self.edge == to.edge || t >= 1. {
            to.edge
        } else if sung & 0xff00 >= 0x8000 {
            WHITE.edge
        } else {
            BLACK.edge
        };
        Self {
            sung,
            edge,
            pending: mix(self.pending, to.pending),
            sub: mix(self.sub, to.sub),
            glow: mix(self.glow, to.glow),
            tip: mix(self.tip, to.tip),
            extra_opacity: ((1. - t) * self.extra_opacity as f32 + t * to.extra_opacity as f32)
                .round() as u8,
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
    pub(super) fn ink(self, hover: f32, light: bool, previous: Ink) -> Ink {
        let plate = plate(light);
        let a = hover * (plate >> 24) as f32 / 255.;
        let y = crate::paint::perceived_luma((plate >> 16) as u8, (plate >> 8) as u8, plate as u8);
        let lum = self.mean * (1. - a) + a * y as f32 / 255.;
        // 明暗混杂时优先深墨配亮轮廓，避免在黑白交界处来回翻色。
        if self.spread * (1. - a) > if previous == MIXED { 0.20 } else { 0.25 } {
            return MIXED;
        }
        let biased = |was_bright| lum + if was_bright { 0.024 } else { -0.024 };
        if crate::stage::bright_surface(biased(previous == DARK)) {
            DARK
        } else if biased(previous == DARK || previous == BLACK) >= 0.465 {
            BLACK
        } else if biased(previous != LIGHT) >= 0.31 {
            WHITE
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
        // 首次取样失败按混合底处理，此后失败只保留上次有效统计。
        state.surface = [Surface {
            mean: 0.5,
            spread: 0.35,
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
