// 桌面歌词（经典与左侧鱼眼共用）自动背景明暗判定、三套配色预设与背景杂乱度自适应柔影。
use super::render::{Canvas, Frame};
use crate::shell::DesktopLyricsPreset;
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
    pub inactive: u32,
    pub sub: u32,
    pub glow: u32,
    pub tip: u32,
    pub edge: u32,
    pub pending_alpha: u8,
    pub sub_alpha: u8,
    pub shadow_boost: u8,
}

/// 预设一「暖金护眼」（默认）：高明度香槟暖金已唱 + 琥珀扫光 + 纯净亮白未唱 + 柔光暖杏译文。
pub(super) const WARM_GOLD: Ink = Ink {
    sung: 0xffffe48f,
    pending: 0xfff7f9fc,
    inactive: 0xffeef2f8,
    sub: 0xffffebb8,
    glow: 0xfffff7d6,
    tip: 0xffffb84d,
    edge: 0xff000000,
    pending_alpha: 235,
    sub_alpha: 242,
    shadow_boost: 0,
};

/// 预设二「纯净月白」：极纯高亮白 + 鲜明薄荷青扫光 + 清亮银白未唱 + 浅冰青白译文。
pub(super) const PURE_MOON: Ink = Ink {
    sung: 0xffffffff,
    pending: 0xffedf2f8,
    inactive: 0xfff2f5fa,
    sub: 0xffcbefff,
    glow: 0xffb8fff3,
    tip: 0xff62ffe6,
    edge: 0xff000000,
    pending_alpha: 224,
    sub_alpha: 240,
    shadow_boost: 0,
};

/// 预设三「清透青金」：高亮冰薄荷青已唱 + 清透青金扫光 + 纯白未唱 + 淡香槟金译文。
pub(super) const CLEAR_CYAN: Ink = Ink {
    sung: 0xff7cffee,
    pending: 0xffffffff,
    inactive: 0xffeef4f8,
    sub: 0xffffe8b3,
    glow: 0xffe8fff9,
    tip: 0xff35e6d0,
    edge: 0xff000000,
    pending_alpha: 235,
    sub_alpha: 242,
    shadow_boost: 0,
};

/// 默认亮字体系别名，指向默认预设「暖金护眼」。
#[cfg(test)]
pub(super) const LIGHT: Ink = WARM_GOLD;

/// 仅在确认是真正高亮度均匀背景时启用的柔和深炭灰配色（无生硬白边）。
pub(super) const DARK: Ink = Ink {
    sung: 0xff181e28,
    pending: 0xff434c5c,
    inactive: 0xff4b5566,
    sub: 0xff465060,
    glow: 0xff1e5fae,
    tip: 0xff2d7ad4,
    edge: 0xffffffff,
    pending_alpha: 235,
    sub_alpha: 242,
    shadow_boost: 0,
};

impl Default for Ink {
    fn default() -> Self {
        WARM_GOLD
    }
}

const SHADOW_SPREAD_MIN: f32 = 0.06;
const SHADOW_SPREAD_SPAN: f32 = 0.24;
const SHADOW_STEPS: f32 = 8.0;
const SHADOW_HYSTERESIS: f32 = 0.01;

fn shadow_step_to_u8(step: i32) -> u8 {
    let clamped = step.clamp(0, SHADOW_STEPS as i32) as f32;
    ((clamped / SHADOW_STEPS) * 255.0).round().clamp(0.0, 255.0) as u8
}

/// 将背景亮度标准差 `spread` 量化映射为 8 档（0..=255）紧凑柔影增强系数，无迟滞初值入口。
#[cfg(test)]
pub(super) fn spread_to_shadow_boost(spread: f32) -> u8 {
    spread_to_shadow_boost_hysteresis(spread, None)
}

/// 带约 0.01 迟滞死区的 8 档柔影量化，防止 `spread` 在档位临界徘徊时触发约 1Hz 抖动跳档。
pub(super) fn spread_to_shadow_boost_hysteresis(spread: f32, previous_boost: Option<u8>) -> u8 {
    if !spread.is_finite() {
        return 0;
    }
    let step_w = SHADOW_SPREAD_SPAN / SHADOW_STEPS;
    if let Some(prev_u8) = previous_boost {
        let prev = ((prev_u8 as f32 / 255.0) * SHADOW_STEPS)
            .round()
            .clamp(0.0, SHADOW_STEPS) as i32;
        let low = if prev > 0 {
            SHADOW_SPREAD_MIN + (prev as f32 - 0.5) * step_w - SHADOW_HYSTERESIS
        } else {
            f32::NEG_INFINITY
        };
        let high = if prev < SHADOW_STEPS as i32 {
            SHADOW_SPREAD_MIN + (prev as f32 + 0.5) * step_w + SHADOW_HYSTERESIS
        } else {
            f32::INFINITY
        };
        if spread >= low && spread <= high {
            return shadow_step_to_u8(prev);
        }
    }
    let norm = ((spread - SHADOW_SPREAD_MIN) / SHADOW_SPREAD_SPAN).clamp(0.0, 1.0);
    shadow_step_to_u8((norm * SHADOW_STEPS).round() as i32)
}

impl Ink {
    pub fn for_preset(preset: DesktopLyricsPreset) -> Self {
        match preset {
            DesktopLyricsPreset::WarmGold => WARM_GOLD,
            DesktopLyricsPreset::PureMoon => PURE_MOON,
            DesktopLyricsPreset::ClearCyan => CLEAR_CYAN,
        }
    }

    pub fn with_shadow_boost(mut self, shadow_boost: u8) -> Self {
        self.shadow_boost = shadow_boost;
        self
    }

    pub fn pending_opacity(self) -> f32 {
        self.pending_alpha as f32 / 255.0
    }

    pub fn sub_opacity(self) -> f32 {
        self.sub_alpha as f32 / 255.0
    }

    pub fn shadow_boost_norm(self) -> f32 {
        self.shadow_boost as f32 / 255.0
    }

    /// 当前是否处于暗底亮字体系（用于选择柔和深影或亮底极轻提亮柔影）。
    pub fn is_on_dark_bg(self) -> bool {
        let r = (self.sung >> 16) & 0xff;
        let g = (self.sung >> 8) & 0xff;
        let b = self.sung & 0xff;
        r.max(g).max(b) >= 0x80
    }

    fn blend(self, to: Self, t: f32) -> Self {
        let mix_u8 = |a: u8, b: u8| -> u8 {
            (a as f32 + (b as f32 - a as f32) * t)
                .round()
                .clamp(0.0, 255.0) as u8
        };
        let mix = |a: u32, b: u32| {
            let channel = |s: u32| {
                let (x, y) = (((a >> s) & 255) as f32, ((b >> s) & 255) as f32);
                ((x + (y - x) * t).round() as u32) << s
            };
            0xff000000 | channel(16) | channel(8) | channel(0)
        };
        let sung = mix(self.sung, to.sung);
        let probe = Self { sung, ..self };
        let edge = if probe.is_on_dark_bg() {
            WARM_GOLD.edge
        } else {
            DARK.edge
        };
        Self {
            sung,
            edge,
            pending: mix(self.pending, to.pending),
            inactive: mix(self.inactive, to.inactive),
            sub: mix(self.sub, to.sub),
            glow: mix(self.glow, to.glow),
            tip: mix(self.tip, to.tip),
            pending_alpha: mix_u8(self.pending_alpha, to.pending_alpha),
            sub_alpha: mix_u8(self.sub_alpha, to.sub_alpha),
            shadow_boost: mix_u8(self.shadow_boost, to.shadow_boost),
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
    /// 统一明暗配色判定：暗色/中灰/明暗混杂背景按所选预设输出高可读亮色并按背景杂乱度驱动紧凑柔影，仅确认均匀亮底输出柔和深炭灰 `DARK`。
    pub(super) fn ink_for_preset(
        self,
        hover: f32,
        light: bool,
        preset: DesktopLyricsPreset,
        previous: Ink,
    ) -> Ink {
        let plate = plate(light);
        let a = hover * (plate >> 24) as f32 / 255.;
        let y = crate::paint::perceived_luma((plate >> 16) as u8, (plate >> 8) as u8, plate as u8);
        let lum = self.mean * (1. - a) + a * y as f32 / 255.;
        let spread = self.spread * (1. - a);
        let was_bright = !previous.is_on_dark_bg();
        let is_bright = if was_bright {
            lum >= BRIGHT_EXIT_MEAN && spread <= BRIGHT_EXIT_SPREAD
        } else {
            lum >= BRIGHT_ENTER_MEAN && spread <= BRIGHT_ENTER_SPREAD
        };
        if is_bright {
            DARK
        } else {
            let prev_boost = previous.is_on_dark_bg().then_some(previous.shadow_boost);
            Ink::for_preset(preset)
                .with_shadow_boost(spread_to_shadow_boost_hysteresis(spread, prev_boost))
        }
    }

    #[cfg(test)]
    pub(super) fn ink(self, hover: f32, light: bool, previous: Ink) -> Ink {
        self.ink_for_preset(hover, light, DesktopLyricsPreset::default(), previous)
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
            from: [WARM_GOLD; 2],
            target: [WARM_GOLD; 2],
            shown: [WARM_GOLD; 2],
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

    #[allow(clippy::too_many_arguments)]
    pub fn update<S: ContrastSurface>(
        &mut self,
        canvas: &mut S,
        bounds: RECT,
        pos: POINT,
        frame: &Frame,
        preset: DesktopLyricsPreset,
        moved: bool,
        interval: u32,
    ) -> (bool, u32) {
        self.update_with_sampling(canvas, bounds, pos, frame, preset, moved, interval, true)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn update_with_sampling<S: ContrastSurface>(
        &mut self,
        canvas: &mut S,
        bounds: RECT,
        pos: POINT,
        frame: &Frame,
        preset: DesktopLyricsPreset,
        moved: bool,
        interval: u32,
        allow_sample: bool,
    ) -> (bool, u32) {
        let now = Instant::now();
        let foreground = unsafe { GetForegroundWindow() };
        let event = SWITCHED.replace(false) || foreground != self.foreground || moved;
        self.foreground = foreground;
        // 背板覆盖时不把它再当作桌面。离开后等上一帧背板完全消失再读字间空隙；动画期间暂缓同步桌屏取样以免掉帧。
        if frame.hover > 0. {
            self.covered = true;
        } else if std::mem::take(&mut self.covered) {
            self.schedule.pending = true;
        } else if allow_sample && self.schedule.due(now, event) {
            self.animate = animations();
            if let Some(sample) = canvas.sample_surface(bounds, pos) {
                // 同步取样不排队。读回期间前台又改变则丢弃，下一次只读取最新位置。
                if unsafe { GetForegroundWindow() } == foreground {
                    self.surface = sample;
                } else {
                    self.schedule.pending = true;
                }
            }
        } else if !allow_sample && event {
            self.schedule.pending = true;
        }
        let target = std::array::from_fn(|i| {
            self.surface[i].ink_for_preset(frame.hover, frame.light, preset, self.fade.target[i])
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
