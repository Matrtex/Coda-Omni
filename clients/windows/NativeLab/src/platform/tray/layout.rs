// 托盘液态玻璃弹层的无状态几何布局、多屏边界定位、音量计算与键盘焦点导航。

use crate::{media::PlayMode, model::Model};
use windows::Win32::Foundation::{POINT, RECT, SIZE};

pub(super) fn mode_icon(mode: PlayMode) -> &'static str {
    match mode {
        PlayMode::RepeatAll => "repeatAll",
        PlayMode::Shuffle => "shuffle",
        PlayMode::RepeatOne => "repeatOne",
        PlayMode::Sequence => "sequence",
    }
}

pub const SHADOW_PAD: f32 = 14.0;
pub const CARD_WIDTH: f32 = 284.0;
pub const WIN_WIDTH: f32 = CARD_WIDTH + SHADOW_PAD * 2.0;
pub const CARD_RADIUS: f32 = 18.0;
pub const WORK_MARGIN_DIP: f32 = 6.0;
pub const ROW_HEIGHT: f32 = 35.0;
pub const VOLUME_STEP: f32 = 0.05;
pub const VOLUME_FINE_STEP: f32 = 0.01;
pub const ENTRANCE_MS: f32 = 220.0;
pub const FADE_MS: f32 = 150.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Control {
    Header,
    Favorite,
    Prev,
    PlayPause,
    Next,
    Mute,
    VolumeSlider,
    Mode,
    Lyrics,
    LyricsLock,
    Restore,
    Theme,
    Settings,
    Exit,
}

pub const FOCUS_ORDER: [Control; 14] = [
    Control::Header,
    Control::Favorite,
    Control::Prev,
    Control::PlayPause,
    Control::Next,
    Control::Mute,
    Control::VolumeSlider,
    Control::Mode,
    Control::Lyrics,
    Control::LyricsLock,
    Control::Restore,
    Control::Theme,
    Control::Settings,
    Control::Exit,
];

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct BoxF {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
}

impl BoxF {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self {
            left: x,
            top: y,
            right: x + w,
            bottom: y + h,
        }
    }

    pub const fn width(&self) -> f32 {
        self.right - self.left
    }

    pub const fn height(&self) -> f32 {
        self.bottom - self.top
    }

    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.left && y >= self.top && x < self.right && y < self.bottom
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Layout {
    pub card: BoxF,
    pub header: BoxF,
    pub cover: BoxF,
    pub favorite: BoxF,
    pub transport_strip: BoxF,
    pub prev: BoxF,
    pub play_pause: BoxF,
    pub next: BoxF,
    pub transport_divider_x: f32,
    pub volume_area: BoxF,
    pub mute: BoxF,
    pub volume_slider: BoxF,
    pub dividers: [f32; 3],
    pub mode: BoxF,
    pub lyrics: BoxF,
    pub lyrics_lock: BoxF,
    pub restore: BoxF,
    pub theme: BoxF,
    pub settings: BoxF,
    pub exit: BoxF,
    pub win_height: f32,
}

impl Layout {
    pub fn build() -> Self {
        let card_x = SHADOW_PAD;
        let card_y = SHADOW_PAD;
        let inner_x = card_x + 6.0;
        let inner_w = CARD_WIDTH - 12.0;
        let mut y = card_y + 8.0;

        // 1. 正在播放迷你曲目卡片（封面 + 标题歌手音质 + 红心）。
        let header = BoxF::new(inner_x, y, inner_w, 52.0);
        let cover = BoxF::new(header.left + 8.0, header.top + 7.0, 38.0, 38.0);
        let favorite = BoxF::new(header.right - 8.0 - 30.0, header.top + 11.0, 30.0, 30.0);
        y += header.height();

        // 2. 迷你播控与行内液态音量条。
        let transport_strip = BoxF::new(inner_x + 6.0, y + 2.0, inner_w - 12.0, 44.0);
        let cy = transport_strip.top + transport_strip.height() * 0.5;
        let prev = BoxF::new(transport_strip.left + 8.0, cy - 14.0, 28.0, 28.0);
        let play_pause = BoxF::new(prev.right + 4.0, cy - 16.0, 32.0, 32.0);
        let next = BoxF::new(play_pause.right + 4.0, cy - 14.0, 28.0, 28.0);
        let transport_divider_x = next.right + 7.0;
        let vol_left = transport_divider_x + 6.0;
        let vol_right = transport_strip.right - 8.0;
        let volume_area = BoxF::new(vol_left, transport_strip.top, vol_right - vol_left, 44.0);
        let mute = BoxF::new(vol_left, cy - 13.0, 26.0, 26.0);
        let volume_slider = BoxF::new(
            mute.right + 6.0,
            cy - 11.0,
            vol_right - mute.right - 10.0,
            22.0,
        );
        y = transport_strip.bottom + 6.0;

        let div0 = y + 2.0;
        y += 6.0;

        // 3. 播放模式与桌面歌词控制。
        let mode = BoxF::new(inner_x, y, inner_w, ROW_HEIGHT);
        y += ROW_HEIGHT;
        let lyrics = BoxF::new(inner_x, y, inner_w, ROW_HEIGHT);
        y += ROW_HEIGHT;
        let lyrics_lock = BoxF::new(inner_x, y, inner_w, ROW_HEIGHT);
        y += ROW_HEIGHT;

        let div1 = y + 4.0;
        y += 8.0;

        // 4. 主窗口、外观与设置。
        let restore = BoxF::new(inner_x, y, inner_w, ROW_HEIGHT);
        y += ROW_HEIGHT;
        let theme = BoxF::new(inner_x, y, inner_w, ROW_HEIGHT);
        y += ROW_HEIGHT;
        let settings = BoxF::new(inner_x, y, inner_w, ROW_HEIGHT);
        y += ROW_HEIGHT;

        let div2 = y + 4.0;
        y += 8.0;

        // 5. 退出应用。
        let exit = BoxF::new(inner_x, y, inner_w, ROW_HEIGHT);
        y += ROW_HEIGHT + 8.0;

        let card = BoxF::new(card_x, card_y, CARD_WIDTH, y - card_y);
        Self {
            card,
            header,
            cover,
            favorite,
            transport_strip,
            prev,
            play_pause,
            next,
            transport_divider_x,
            volume_area,
            mute,
            volume_slider,
            dividers: [div0, div1, div2],
            mode,
            lyrics,
            lyrics_lock,
            restore,
            theme,
            settings,
            exit,
            win_height: card.bottom + SHADOW_PAD,
        }
    }

    pub fn rect_of(&self, control: Control) -> BoxF {
        match control {
            Control::Header => self.header,
            Control::Favorite => self.favorite,
            Control::Prev => self.prev,
            Control::PlayPause => self.play_pause,
            Control::Next => self.next,
            Control::Mute => self.mute,
            Control::VolumeSlider => self.volume_slider,
            Control::Mode => self.mode,
            Control::Lyrics => self.lyrics,
            Control::LyricsLock => self.lyrics_lock,
            Control::Restore => self.restore,
            Control::Theme => self.theme,
            Control::Settings => self.settings,
            Control::Exit => self.exit,
        }
    }

    pub fn hit_test(&self, x: f32, y: f32) -> Option<Control> {
        // 红心嵌在标题卡片内，须优先命中。
        let order = [
            Control::Favorite,
            Control::Header,
            Control::Prev,
            Control::PlayPause,
            Control::Next,
            Control::Mute,
            Control::VolumeSlider,
            Control::Mode,
            Control::Lyrics,
            Control::LyricsLock,
            Control::Restore,
            Control::Theme,
            Control::Settings,
            Control::Exit,
        ];
        order.into_iter().find(|&c| self.rect_of(c).contains(x, y))
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct MenuState {
    pub title: String,
    pub subtitle: String,
    pub track_id: Option<usize>,
    pub playing: bool,
    pub can_fav: bool,
    pub liked: bool,
    pub mode: PlayMode,
    pub volume: f32,
    pub lyrics_on: bool,
    pub lyrics_locked: bool,
    pub light: bool,
    pub hover: Option<Control>,
    pub pressed: Option<Control>,
    pub focus: Option<Control>,
    pub focus_visible: bool,
    pub dragging_volume: bool,
    pub anim_opacity: f32,
    pub anim_scale: f32,
    pub anim_offset_y: f32,
}

impl MenuState {
    pub fn from_model(m: &Model, desktop_locked: bool) -> Self {
        let track = super::active_track(m);
        let (title, subtitle, track_id, can_fav, liked) = match track {
            Some((idx, title, artist)) => {
                let quality = quality_label(m, idx);
                let subtitle = if artist.is_empty() {
                    quality
                } else {
                    format!("{artist} · {quality}")
                };
                let can_fav = !m.demo();
                let liked = can_fav && m.media.favorites.contains(&idx);
                (title, subtitle, Some(idx), can_fav, liked)
            }
            None => (
                env!("APP_PRODUCT").to_owned(),
                "选一首音乐开始聆听".to_owned(),
                None,
                false,
                false,
            ),
        };
        Self {
            title,
            subtitle,
            track_id,
            playing: m.playing(),
            can_fav,
            liked,
            mode: m.media.mode,
            volume: m.media.volume().clamp(0.0, 1.0),
            lyrics_on: m.shell.prefs.desktop,
            lyrics_locked: desktop_locked,
            light: m.light,
            hover: None,
            pressed: None,
            focus: None,
            focus_visible: false,
            dragging_volume: false,
            anim_opacity: 1.0,
            anim_scale: 1.0,
            anim_offset_y: 0.0,
        }
    }

    pub fn visual_eq(&self, other: &Self) -> bool {
        self.title == other.title
            && self.subtitle == other.subtitle
            && self.track_id == other.track_id
            && self.playing == other.playing
            && self.can_fav == other.can_fav
            && self.liked == other.liked
            && self.mode == other.mode
            && (self.volume - other.volume).abs() < 0.0005
            && self.lyrics_on == other.lyrics_on
            && self.lyrics_locked == other.lyrics_locked
            && self.light == other.light
    }
}

pub fn quality_label(m: &Model, idx: usize) -> String {
    if !m.shell.streams.contains_key(&idx) {
        return "本地播放".to_owned();
    }
    let current_id = if !m.online.current_quality_id.is_empty() {
        m.online.current_quality_id.as_str()
    } else {
        m.shell.prefs.quality.as_str()
    };
    if !current_id.is_empty() {
        if let Some(opt) = m
            .online
            .quality_options
            .iter()
            .find(|o| o.id == current_id && !o.label.is_empty())
        {
            return opt.label.clone();
        }
        return current_id.to_owned();
    }
    "自动音质".to_owned()
}

pub fn drag_volume(x: f32, track: BoxF) -> f32 {
    let w = track.width().max(1.0);
    let half = 7.0_f32.min(w * 0.4);
    ((x - track.left - half) / (w - 2.0 * half).max(1.0)).clamp(0.0, 1.0)
}

/// 将标准滚轮（±120）与高精度触控板小步增量连续映射为音量偏移。
pub fn wheel_volume_delta(accumulated: f32) -> f32 {
    if !accumulated.is_finite() || accumulated.abs() < f32::EPSILON {
        return 0.0;
    }
    (accumulated / 120.0) * VOLUME_STEP
}

pub fn next_focus(current: Option<Control>, forward: bool, can_fav: bool) -> Control {
    let enabled: Vec<Control> = FOCUS_ORDER
        .into_iter()
        .filter(|&c| c != Control::Favorite || can_fav)
        .collect();
    let Some(pos) = current.and_then(|c| enabled.iter().position(|&item| item == c)) else {
        return if forward {
            enabled[0]
        } else {
            enabled[enabled.len() - 1]
        };
    };
    let len = enabled.len();
    let next = if forward {
        (pos + 1) % len
    } else {
        (pos + len - 1) % len
    };
    enabled[next]
}

/// 根据指针所在的屏幕工作区与有效 DPI 计算弹窗左上角，优先对齐右下任务栏左上方。
pub fn place_popup(anchor: POINT, win_size: SIZE, work: RECT, dpi: u32) -> POINT {
    let scale = dpi.max(96) as f32 / 96.0;
    let margin = (WORK_MARGIN_DIP * scale).round() as i32;
    let offset_x = (28.0 * scale).round() as i32;
    let offset_y = (6.0 * scale).round() as i32;
    let flip_x = (18.0 * scale).round() as i32;
    let flip_y = (8.0 * scale).round() as i32;

    let min_x = work.left + margin;
    let max_x = (work.right - win_size.cx - margin).max(min_x);
    let min_y = work.top + margin;
    let max_y = (work.bottom - win_size.cy - margin).max(min_y);

    let mut left = anchor.x - win_size.cx + offset_x;
    let mut top = anchor.y - win_size.cy + offset_y;
    if left < min_x {
        left = (anchor.x - flip_x).min(max_x);
    }
    if left > max_x {
        left = max_x;
    }
    if top < min_y {
        top = (anchor.y + flip_y).min(max_y);
    }
    if top > max_y {
        top = max_y;
    }
    POINT {
        x: left.clamp(min_x, max_x),
        y: top.clamp(min_y, max_y),
    }
}

/// 对齐 WPF BackEase(Amplitude=0.28) 与 150ms CubicEase 入场动画。
pub fn entrance_transform(elapsed_ms: f32) -> (f32, f32, f32) {
    let t_fade = (elapsed_ms / FADE_MS).clamp(0.0, 1.0);
    let opacity = 1.0 - (1.0 - t_fade).powi(3);

    let t = (elapsed_ms / ENTRANCE_MS).clamp(0.0, 1.0);
    let amp = 0.28_f32;
    let eased = if t >= 1.0 {
        1.0
    } else if t <= 0.0 {
        0.0
    } else {
        (1.0 - (1.0 - t).powi(3)) + (t * std::f32::consts::PI).sin() * (1.0 - t) * amp * 0.35
    };
    let scale = 0.92 + 0.08 * eased;
    let offset_y = 10.0 * (1.0 - eased);
    (opacity, scale, offset_y)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layout_hit_tests_favorite_over_header_and_all_controls() {
        let l = Layout::build();
        for c in FOCUS_ORDER {
            let r = l.rect_of(c);
            let cx = (r.left + r.right) * 0.5;
            let cy = (r.top + r.bottom) * 0.5;
            assert_eq!(l.hit_test(cx, cy), Some(c), "{c:?}");
        }
        assert!(l.win_height > 340.0 && l.win_height < 460.0);
        assert!(l.card.left >= SHADOW_PAD && l.card.right <= WIN_WIDTH - SHADOW_PAD);
    }

    #[test]
    fn place_popup_handles_multi_monitor_negative_coords_and_dpi() {
        // 副屏在主屏左侧（负坐标）且 150% DPI。
        let work = RECT {
            left: -1920,
            top: 0,
            right: 0,
            bottom: 1032,
        };
        let size = SIZE { cx: 468, cy: 615 };
        let pos = place_popup(POINT { x: -80, y: 1050 }, size, work, 144);
        assert!(pos.x >= work.left + 9 && pos.x + size.cx <= work.right - 9);
        assert!(pos.y >= work.top + 9 && pos.y + size.cy <= work.bottom - 9);

        // 任务栏在顶部时应向下翻转。
        let top_work = RECT {
            left: 0,
            top: 48,
            right: 1920,
            bottom: 1080,
        };
        let pos_top = place_popup(POINT { x: 1800, y: 24 }, size, top_work, 96);
        assert!(pos_top.y >= top_work.top + 6);
        assert!(pos_top.x + size.cx <= top_work.right - 6);

        // 工作区小于窗口时钳制到左上安全边距，避免溢出。
        let tiny = RECT {
            left: 100,
            top: 100,
            right: 300,
            bottom: 300,
        };
        let pos_tiny = place_popup(POINT { x: 200, y: 200 }, size, tiny, 96);
        assert_eq!(pos_tiny, POINT { x: 106, y: 106 });
    }

    #[test]
    fn drag_and_wheel_volume_support_endpoints_and_high_precision() {
        let track = BoxF::new(100.0, 0.0, 100.0, 22.0);
        assert_eq!(drag_volume(0.0, track), 0.0);
        assert_eq!(drag_volume(100.0, track), 0.0);
        assert_eq!(drag_volume(200.0, track), 1.0);
        assert_eq!(drag_volume(400.0, track), 1.0);
        assert!((drag_volume(150.0, track) - 0.5).abs() < 0.001);

        assert!((wheel_volume_delta(120.0) - 0.05).abs() < 0.0001);
        assert!((wheel_volume_delta(-120.0) + 0.05).abs() < 0.0001);
        assert!((wheel_volume_delta(24.0) - 0.01).abs() < 0.0001);
        assert!((wheel_volume_delta(-12.0) + 0.005).abs() < 0.0001);
        assert_eq!(wheel_volume_delta(0.0), 0.0);
        assert_eq!(wheel_volume_delta(f32::NAN), 0.0);
    }

    #[test]
    fn focus_traversal_skips_disabled_favorite_and_wraps() {
        assert_eq!(next_focus(None, true, true), Control::Header);
        assert_eq!(next_focus(None, false, true), Control::Exit);
        assert_eq!(
            next_focus(Some(Control::Header), true, false),
            Control::Prev
        );
        assert_eq!(
            next_focus(Some(Control::Prev), false, false),
            Control::Header
        );
        assert_eq!(next_focus(Some(Control::Exit), true, true), Control::Header);
        assert_eq!(
            next_focus(Some(Control::Header), false, true),
            Control::Exit
        );
    }

    #[test]
    fn entrance_animation_starts_subtle_and_settles_exact() {
        let (o0, s0, y0) = entrance_transform(0.0);
        assert_eq!(o0, 0.0);
        assert!((s0 - 0.92).abs() < 0.001);
        assert!((y0 - 10.0).abs() < 0.001);
        let (o1, s1, y1) = entrance_transform(ENTRANCE_MS);
        assert_eq!(o1, 1.0);
        assert_eq!(s1, 1.0);
        assert_eq!(y1, 0.0);
    }
}
