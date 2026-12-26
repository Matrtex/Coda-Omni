// 正在播放舞台右栏：变高折行景深歌词、跨折行逐字高亮、前奏锁亮与手动浏览时间标。
use super::{layout::StageLayout, theme::Theme};
use crate::{
    model::{Action, Model, ROW},
    paint::{
        lyrics_flow::{row_text_width_scaled, SECONDARY_INSET},
        Font::*,
        *,
    },
    shell::Cmd,
    view::time,
};
use unicode_segmentation::UnicodeSegmentation;
use windows::core::Result;
use windows_numerics::Matrix3x2;

/// 舞台歌词三态状态机：切歌瞬间立即落入 Loading(track_key)，仅当本地与在线解析均显式结算无词后才转入 Empty(track_key)。
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum LyricsState {
    Loading(String),
    Ready,
    Empty(String),
}

impl Model {
    pub fn track_lyrics_key(&self, idx: usize) -> String {
        if let Some(song) = self.shell.streams.get(&idx) {
            format!("{}:{}:{}", song.source.len(), song.source, song.id)
        } else if let Some(t) = self.media.tracks.get(idx) {
            format!("local:{idx}:{}", t.path.to_string_lossy())
        } else {
            String::new()
        }
    }

    /// 严密三态歌词状态机：覆盖切歌瞬时窗口、地址解析中、歌词拉取中、待投递与本地后台解析全链路，杜绝闪现“暂无同步歌词”。
    pub fn lyrics_state(&self) -> LyricsState {
        let idx = self.display_index();
        if idx == usize::MAX || self.demo() {
            return if self.lines().is_empty() {
                LyricsState::Empty(String::new())
            } else {
                LyricsState::Ready
            };
        }
        if !self.lines().is_empty() {
            return LyricsState::Ready;
        }
        let key = self.track_lyrics_key(idx);
        if !self.media.lyrics_settled() {
            return LyricsState::Loading(key);
        }
        if let Some(song) = self.shell.streams.get(&idx) {
            let resolving_track = self
                .shell
                .resolve
                .as_ref()
                .is_some_and(|(id, quality)| *id == idx && quality.is_none());
            let stream_pending = self.media.has_pending_stream();
            let lyrics_in_flight =
                self.online.loading_lyrics() || self.online.has_unapplied_lyrics();
            if resolving_track || stream_pending || lyrics_in_flight {
                return LyricsState::Loading(key);
            }
            let failed_here = self.shell.auto_skip.failed_track == Some(idx);
            let switching_quality = self
                .shell
                .resolve
                .as_ref()
                .is_some_and(|(id, quality)| *id == idx && quality.is_some());
            if !failed_here
                && !switching_quality
                && !self.online.lyrics_settled_for(song)
                && (self.playing() || self.online.ready)
            {
                return LyricsState::Loading(key);
            }
        }
        LyricsState::Empty(key)
    }

    /// 当前曲目处于本地或在线歌词拉取/解析未结算期时返回 true，避免舞台首帧闪现“暂无同步歌词”。
    pub fn lyrics_loading(&self) -> bool {
        matches!(self.lyrics_state(), LyricsState::Loading(_))
    }

    /// 舞台或桌面歌词打开且当前在线曲目尚无歌词亦未结算时主动发起一次在线歌词拉取。
    pub(crate) fn ensure_stage_lyrics(&mut self) {
        if (!self.stage.open && !self.shell.prefs.desktop)
            || !self.online.ready
            || !self.lines().is_empty()
        {
            return;
        }
        let idx = self.display_index();
        if self.shell.auto_skip.failed_track == Some(idx)
            || self.media.has_pending_stream()
            || self.shell.resolve.is_some()
        {
            return;
        }
        if let Some(song) = self.shell.streams.get(&idx).cloned() {
            self.online.ensure_lyrics(&song);
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum LyricsEmptyState {
    Loading,
    Unavailable,
}

/// 决定舞台右栏无歌词行时的展示态：严格依据三态歌词状态机，仅已结算无词时才显示“暂无同步歌词”。
pub(super) fn empty_state(m: &Model, current: bool) -> LyricsEmptyState {
    if current && matches!(m.lyrics_state(), LyricsState::Loading(_)) {
        LyricsEmptyState::Loading
    } else {
        LyricsEmptyState::Unavailable
    }
}

/// 与 KaraokeLyricHelper.ComputeEffectiveLineProgress 一致的行尾回退逻辑，避免 0 值行尾阻断高亮。
#[cfg(test)]
pub(super) fn effective_line_end(
    start: f32,
    explicit_end: Option<f64>,
    next_start: Option<f64>,
    duration: f32,
) -> f32 {
    if let Some(end) = explicit_end.map(|t| t as f32).filter(|&e| e > start + 0.01) {
        return end;
    }
    if let Some(next) = next_start.map(|t| t as f32).filter(|&n| n > start + 0.01) {
        return next;
    }
    duration.max(start + 4.2)
}

/// 计算演唱行逐字游标：仅对具备真实逐字时间轴的歌词按音节推进，纯行级 LRC 整行实心点亮（禁止虚假匀速扫光）。
#[cfg(test)]
pub(super) fn karaoke_cursor(
    chars: usize,
    clock: f32,
    start: f32,
    _end: f32,
    word_progress: Option<f32>,
) -> f32 {
    if chars == 0 {
        return 0.;
    }
    let count = chars as f32;
    if clock < start {
        return count;
    }
    let Some(wp) = word_progress else {
        return count;
    };
    let raw = wp.clamp(0., 1.) * count;
    if raw <= 0.005 && clock - start <= 0.2 {
        return count;
    }
    raw.clamp(0., count)
}

fn sub_line_for(m: &Model, i: usize) -> Option<&str> {
    if !m.shell.prefs.show_lyrics {
        return None;
    }
    m.media
        .translations
        .get(i)
        .map(String::as_str)
        .filter(|s| !s.is_empty())
        .or_else(|| {
            m.media
                .romanizations
                .get(i)
                .map(String::as_str)
                .filter(|s| !s.is_empty())
        })
}

pub(super) fn render_right_column(
    p: &Paint,
    m: &mut Model,
    layout: &StageLayout,
    theme: Theme,
    base: Matrix3x2,
    current: bool,
    h: f32,
) -> Result<()> {
    render_right_column_ex(p, m, layout, theme, base, current, h, 1., true)
}

#[allow(clippy::too_many_arguments)]
pub(super) fn render_right_column_ex(
    p: &Paint,
    m: &mut Model,
    layout: &StageLayout,
    theme: Theme,
    base: Matrix3x2,
    current: bool,
    h: f32,
    opacity: f32,
    interactive: bool,
) -> Result<()> {
    let opacity = opacity.clamp(0., 1.);
    if opacity <= 0.001 {
        return Ok(());
    }
    let faded_layer = opacity < 0.999;
    if faded_layer {
        let mut bounds = layout.right_column(h);
        bounds.left = (bounds.left - 64.).max(0.);
        p.layer(bounds, 0., opacity)?;
    }
    let result = render_lyrics_inner(p, m, layout, theme, base, current, h, interactive);
    if faded_layer {
        p.pop();
    }
    result
}

#[allow(clippy::too_many_arguments)]
fn render_lyrics_inner(
    p: &Paint,
    m: &mut Model,
    layout: &StageLayout,
    theme: Theme,
    base: Matrix3x2,
    current: bool,
    _h: f32,
    interactive: bool,
) -> Result<()> {
    let f = m.stage.frame;
    let ink = theme.ink;
    let light = theme.light;
    let lx = layout.lx;
    let end_x = layout.end_x;
    let column_w = (end_x - lx).max(1.);
    let offset = m.shell.prefs.offset as f64 * 0.5;
    let clock_f64 = m.smooth_time() + offset;
    let clock = clock_f64 as f32;

    let origin = layout.origin;
    let viewport = layout.viewport;
    let lyric_scale = layout.lyric_scale;
    let line_count = if current { m.lines().len() } else { 0 };
    if line_count == 0 {
        p.clip(viewport);
        let middle = (viewport.top + viewport.bottom) * 0.5;
        match empty_state(m, current) {
            LyricsEmptyState::Loading => {
                p.text(
                    "正在加载歌词…",
                    rect(lx, middle - 21. * lyric_scale, column_w, 42. * lyric_scale),
                    24. * lyric_scale,
                    Bold,
                    theme.sub,
                    theme.secondary,
                )?;
            }
            LyricsEmptyState::Unavailable => {
                p.text(
                    "暂无同步歌词",
                    rect(lx, middle - 36. * lyric_scale, column_w, 42. * lyric_scale),
                    28. * lyric_scale,
                    Bold,
                    theme.sub,
                    theme.secondary,
                )?;
                p.wrapped(
                    "轻点任意支持歌词的曲目，享受景深聚焦同步歌词",
                    rect(lx, middle + 12. * lyric_scale, column_w, 46. * lyric_scale),
                    13.5 * lyric_scale,
                    theme.muted,
                    theme.small,
                )?;
            }
        }
        p.unclip();
        return Ok(());
    }

    if interactive {
        m.register(viewport, Action::Do(Cmd::LyricArea));
    }
    let flow = p.lyrics_flow_scaled(
        column_w,
        m.shell.prefs.show_lyrics,
        m.media.lyrics_revision,
        lyric_scale,
        (0..line_count).map(|i| {
            (
                m.lines()[i].1.as_str(),
                sub_line_for(m, i),
                m.media.secondary.get(i) == Some(&true),
            )
        }),
        line_count,
    )?;
    let focal_y = flow.focal_y(m.lyrics.offset);
    let visible = flow.visible_range(focal_y, origin, viewport);
    let active_idx = m.active();

    p.clip(viewport);
    let masked = p.push_lyrics_mask(viewport)?;
    for i in visible {
        let row = flow.rows[i];
        let dy = row.center_y - focal_y;
        let center = origin + dy;
        let cull_half = row.slot_h * 0.5 + 12.;
        if center + cull_half < viewport.top || center - cull_half > viewport.bottom {
            continue;
        }
        let d = dy / (ROW * lyric_scale);
        let is_playback_active = i == active_idx;
        let locked_active = is_playback_active && !m.lyrics.manual;
        let (scale, mut alpha, mut blur) = m.lyrics.focus(d, is_playback_active);
        // 对齐 LyricModels.ApplyContinuousFocus：播放态当前句始终清晰锐利不发暗。
        if locked_active {
            alpha = 1.;
            blur = 0.;
        }
        if interactive {
            if let Some(hit) = row.hit_rect(lx, end_x, center, viewport) {
                m.register(hit, Action::Lyric(i));
            }
        }
        let secondary = m.media.secondary.get(i) == Some(&true);
        let inset = if secondary {
            SECONDARY_INSET * lyric_scale
        } else {
            0.
        };
        let text_w = row_text_width_scaled(column_w, secondary, lyric_scale);
        let boxes = row.local_boxes_scaled(inset, text_w, lyric_scale);
        let (start, line) = &m.lines()[i];
        let extra = sub_line_for(m, i);

        let line_base = transform(
            f.scale * scale,
            base.M31 + f.scale * lx,
            base.M32 + f.scale * center,
        );
        p.matrix(line_base);
        let active_alpha = if light { 220. / 255. } else { 1. };
        let row_opacity = if is_playback_active || d.abs() < 0.48 {
            active_alpha
        } else if light {
            180. / 255.
        } else {
            232. / 255.
        };
        if locked_active {
            let full_chars = line.graphemes(true).count() as f32;
            if let Some(span) = (!m.demo())
                .then(|| m.media.verbatim_span(i, clock_f64))
                .flatten()
            {
                if clock < *start as f32
                    || (span.utf16_start == 0 && span.utf16_len == 0 && clock - *start as f32 <= 0.2)
                {
                    p.lyrics_scaled(line, boxes.primary, full_chars, lyric_scale)?;
                } else {
                    p.lyrics_verbatim_scaled(line, boxes.primary, span, lyric_scale)?;
                }
            } else {
                // 纯行级 LRC（无逐字时间戳）整行清晰高亮，绝不做虚假匀速卡拉 OK 扫光。
                p.lyrics_scaled(line, boxes.primary, full_chars, lyric_scale)?;
            }
            if let (Some(sub_line), Some(sub_rect)) = (extra, boxes.sub) {
                p.lyric_sub_sharp_scaled(
                    sub_line,
                    sub_rect,
                    ink,
                    0.72 * active_alpha * alpha,
                    lyric_scale,
                )?;
            }
        } else {
            p.faded_scaled(line, boxes.primary, row_opacity * alpha, blur, lyric_scale)?;
            if let (Some(sub_line), Some(sub_rect)) = (extra, boxes.sub) {
                p.faded_sub_scaled(
                    sub_line,
                    sub_rect,
                    0.72 * row_opacity * alpha,
                    blur,
                    lyric_scale,
                )?;
            }
        }
        p.matrix(base);
    }
    if masked {
        p.pop();
    }
    p.unclip();

    if m.lyrics.manual {
        if let Some(focus) = flow.focus_index(m.lyrics.offset) {
            if let Some((t, _)) = m.lines().get(focus) {
                p.text(
                    &time(*t as f32),
                    rect(lx - 57., origin - 14., 51., 28.),
                    12.,
                    Text,
                    ink,
                    0.70,
                )?;
            }
        }
    }
    Ok(())
}
