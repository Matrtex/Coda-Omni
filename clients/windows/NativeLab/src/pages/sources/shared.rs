// 专辑与歌手详情页共用的 WPF 玻璃按钮、封面投影、色彩标尺、元信息格式化与按需分页。
use super::super::{
    badges::{estimate_text_width, resolve_badge},
    X,
};
use crate::{
    glass::{self, Variant},
    interactions::Kind,
    model::{Action, Model, Page},
    paint::{inside, rect, rgba, Font::*, Paint, Rect},
    shell::Cmd,
    view::{ink, Scene},
};
use windows::{
    core::Result,
    Win32::Graphics::Direct2D::{Common::*, *},
};
use windows_numerics::Vector2;

pub(in crate::pages) const WORKSPACE_LEFT: f32 = 240.;

/// 对齐 CodaTheme / CodaThemeLight 与封面主色自动反色的文本及表层视觉令牌。
#[derive(Clone, Copy)]
pub(in crate::pages) struct Palette {
    pub(in crate::pages) primary: u32,
    pub(in crate::pages) primary_a: f32,
    pub(in crate::pages) secondary: u32,
    pub(in crate::pages) secondary_a: f32,
    pub(in crate::pages) tertiary: u32,
    pub(in crate::pages) tertiary_a: f32,
    pub(in crate::pages) divider: u32,
    pub(in crate::pages) divider_a: f32,
    pub(in crate::pages) hover: u32,
    pub(in crate::pages) hover_a: f32,
    pub(in crate::pages) badge: u32,
    pub(in crate::pages) badge_a: f32,
    pub(in crate::pages) input: u32,
    pub(in crate::pages) input_a: f32,
}

impl Palette {
    pub(in crate::pages) fn from_detail_tone(tone: &crate::poster::DetailTonePalette) -> Self {
        Self {
            primary: tone.ink_primary,
            primary_a: tone.ink_primary_a,
            secondary: tone.ink_secondary,
            secondary_a: tone.ink_secondary_a,
            tertiary: tone.ink_tertiary,
            tertiary_a: tone.ink_tertiary_a,
            divider: tone.divider,
            divider_a: tone.divider_a,
            hover: tone.hover,
            hover_a: tone.hover_a,
            badge: tone.badge,
            badge_a: tone.badge_a,
            input: tone.input,
            input_a: tone.input_a,
        }
    }

    pub(in crate::pages) fn of(light: bool) -> Self {
        if light {
            Self {
                primary: 0x141518,
                primary_a: 242. / 255.,
                secondary: 0x1a1b1f,
                secondary_a: 158. / 255.,
                tertiary: 0x1a1b1f,
                tertiary_a: 102. / 255.,
                divider: 0x000000,
                divider_a: 10. / 255.,
                hover: 0x000000,
                hover_a: 9. / 255.,
                badge: 0x000000,
                badge_a: 11. / 255.,
                input: 0x000000,
                input_a: 9. / 255.,
            }
        } else {
            Self {
                primary: 0xffffff,
                primary_a: 247. / 255.,
                secondary: 0xffffff,
                secondary_a: 158. / 255.,
                tertiary: 0xffffff,
                tertiary_a: 92. / 255.,
                divider: 0xffffff,
                divider_a: 20. / 255.,
                hover: 0xffffff,
                hover_a: 18. / 255.,
                badge: 0xffffff,
                badge_a: 22. / 255.,
                input: 0xffffff,
                input_a: 18. / 255.,
            }
        }
    }
}

/// 与 WPF ResponsiveGridHelper.ComputeColumns 完全一致的响应式列数计算。
pub(super) fn wpf_responsive_columns(
    available_width: f32,
    target_item_width: f32,
    min_columns: usize,
    max_columns: usize,
) -> usize {
    let lo = min_columns.max(1);
    let hi = max_columns.max(lo);
    if available_width <= 1. || target_item_width <= 1. {
        return lo;
    }
    let cols = ((available_width + 14.) / target_item_width).floor() as usize;
    let wide = (available_width / (target_item_width * 1.3)).ceil() as usize;
    cols.clamp(lo, hi.max(wide))
}

/// 解析平台展示名称，严格遵循插件运行时清单。
pub(super) fn platform_label(m: &Model, source_id: &str) -> String {
    resolve_badge(source_id, &m.online.plugins).label
}

/// 判断远端歌曲是否与当前正在播放曲目一致。
pub(super) fn is_current_remote(m: &Model, source: &str, id: &str) -> bool {
    m.shell
        .current
        .as_ref()
        .is_some_and(|(_, cur)| cur.source == source && cur.id == id)
}

/// 从已加载专辑曲目中查找最适合点击跳转到歌手主页的曲目索引。
pub(super) fn find_album_artist_song_index(
    songs: &[crate::online::Song],
    album_artist: &str,
) -> Option<usize> {
    let target = album_artist.trim();
    if !target.is_empty() {
        if let Some(i) = songs.iter().position(|s| {
            s.artist_shelf().is_some()
                && s.artist
                    .split('/')
                    .any(|part| part.trim().eq_ignore_ascii_case(target))
        }) {
            return Some(i);
        }
    }
    songs.iter().position(|s| s.artist_shelf().is_some())
}

/// 构造专辑头图元信息行（曲目数、已加载进度与来源平台）。
pub(super) fn album_meta_line(total: Option<usize>, loaded: usize, platform: &str) -> String {
    let mut parts = Vec::new();
    let count = total.unwrap_or(0).max(loaded);
    if count > 0 {
        parts.push(format!("{count} 首歌曲"));
    }
    if let Some(t) = total {
        if loaded > 0 && loaded < t {
            parts.push(format!("已加载 {loaded} 首"));
        }
    }
    if !platform.trim().is_empty() {
        parts.push(platform.trim().to_owned());
    }
    parts.join(" · ")
}

/// 构造歌手简介卡统计行，与 WPF ArtistItem.StatsLine 对齐。
pub(super) fn artist_stats_line(song_count: usize, album_count: usize, platform: &str) -> String {
    let mut parts = Vec::new();
    if song_count > 0 {
        parts.push(format!("{song_count} 首歌曲"));
    }
    if album_count > 0 {
        parts.push(format!("{album_count} 张专辑"));
    }
    if !parts.is_empty() {
        parts.join(" · ")
    } else if !platform.trim().is_empty() {
        platform.trim().to_owned()
    } else {
        "歌手主页".to_owned()
    }
}

/// 构造歌手详情分区右侧统计文案，与 WPF ArtistSongsMoreLabel / ArtistAlbumsMoreLabel 对齐。
pub(super) fn artist_more_label(total: usize, shown: usize, unit: &str, full_unit: &str) -> String {
    if total > shown {
        format!("全部 {total} {full_unit}")
    } else if total > 0 {
        format!("{total} {unit}")
    } else {
        String::new()
    }
}

/// 估算多行中文/英文混排文本所需高度，供专辑简介与歌手简介卡自适应布局。
pub(in crate::pages) fn wrapped_text_height(
    text: &str,
    width: f32,
    font_size: f32,
    line_height: f32,
    max_lines: usize,
) -> f32 {
    if text.trim().is_empty() || width <= 1. {
        return 0.;
    }
    let avail = width.max(font_size * 4.);
    let mut lines = 0usize;
    for paragraph in text.lines() {
        let est = estimate_text_width(paragraph.trim(), font_size);
        lines += (est / avail).ceil().max(1.) as usize;
    }
    lines.clamp(1, max_lines.max(1)) as f32 * line_height
}

/// 创建线性渐变画刷（ARGB 十六进制色值），供歌手头图羽化与融底使用。
pub(super) fn argb_linear_gradient<const N: usize>(
    p: &Paint,
    start: Vector2,
    end: Vector2,
    points: [(f32, u32); N],
) -> Result<ID2D1LinearGradientBrush> {
    let stops = points.map(|(position, argb)| D2D1_GRADIENT_STOP {
        position,
        color: rgba(argb & 0x00ff_ffff, (argb >> 24) as f32 / 255.),
    });
    unsafe {
        let rt: &ID2D1RenderTarget = &p.dc;
        let coll =
            rt.CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)?;
        p.dc.CreateLinearGradientBrush(
            &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                startPoint: start,
                endPoint: end,
            },
            None,
            &coll,
        )
    }
}

impl Scene {
    /// 绘制与 WPF GlassPillButtonStyle 一致的 34×34 液态玻璃返回圆钮（空栈时安全回到主页）。
    pub(in crate::pages) fn back_pill_button(&mut self, m: &mut Model, r: Rect) -> Result<()> {
        if r.bottom <= 0. || r.top >= self.h {
            return Ok(());
        }
        let cmd = if m.shell.back.is_empty() {
            Cmd::Go(Page::Home)
        } else {
            Cmd::Back
        };
        let action = Action::Do(cmd);
        m.register(r, action);
        let (face, hover, press) = m.effect(Kind::Glass, action, r);
        self.gpu.surface(
            face,
            16.,
            m.light,
            1.,
            Variant::Standalone,
            0.68 * hover * (1. - press) + 0.95 * press,
        )?;
        let (col, alpha) = glass::ink(m.light, false);
        self.p.text(
            "\u{e72b}",
            face,
            14. * (1. + 0.032 * hover - 0.067 * press),
            Icon,
            col,
            alpha,
        )
    }

    /// 绘制与 WPF PrimaryPillButtonStyle 一致的带播放图标主胶囊按钮。
    pub(in crate::pages) fn primary_play_pill(
        &self,
        m: &mut Model,
        r: Rect,
        text: &str,
        cmd: Cmd,
    ) -> Result<()> {
        let (bg, fg) = if m.light {
            (0x141518, 0xffffff)
        } else {
            (0xf4f5f8, 0x0e0f12)
        };
        self.primary_play_pill_themed(m, r, text, cmd, bg, fg, !m.light)
    }

    /// 支持封面点缀色联动与自动反色的主播放胶囊按钮。
    #[allow(clippy::too_many_arguments)]
    pub(in crate::pages) fn primary_play_pill_themed(
        &self,
        m: &mut Model,
        r: Rect,
        text: &str,
        cmd: Cmd,
        bg: u32,
        fg: u32,
        edge_highlight: bool,
    ) -> Result<()> {
        if r.bottom <= 0. || r.top >= self.h {
            return Ok(());
        }
        let action = Action::Do(cmd);
        m.register(r, action);
        let (face, hover, press) = m.effect(Kind::Button, action, r);
        let scale = (face.right - face.left) / (r.right - r.left).max(1.);
        let opacity = 1. - 0.06 * hover - 0.12 * press;
        let radius = (face.bottom - face.top) * 0.5;
        self.p.fill(face, radius, bg, opacity);
        if edge_highlight {
            self.p.edge(face, radius, 0xffffff, 0.10 * opacity);
        }
        let text_w = estimate_text_width(text, 13.5);
        let icon_s = 12. * scale;
        let gap = 7.;
        let content_w = icon_s + gap + text_w;
        let left = (face.left + face.right - content_w) * 0.5;
        let h = face.bottom - face.top;
        self.p.text(
            "\u{e768}",
            rect(left, face.top, icon_s, h),
            icon_s,
            Icon,
            fg,
            opacity,
        )?;
        self.p.text(
            text,
            rect(left + icon_s + gap, face.top, text_w + 6., h),
            13.5 * scale,
            Bold,
            fg,
            opacity,
        )
    }

    /// 绘制克制多层柔和封面落影，复刻 WPF DropShadowEffect 层次。
    pub(super) fn cover_shadow(&self, r: Rect, radius: f32, blur: f32, dy: f32, opacity: f32) {
        for (spread, factor) in [
            (blur * 0.42, 0.24),
            (blur * 0.22, 0.38),
            (blur * 0.08, 0.44),
        ] {
            let shadow = Rect {
                left: r.left - spread * 0.5,
                top: r.top + dy - spread * 0.25,
                right: r.right + spread * 0.5,
                bottom: r.bottom + dy + spread * 0.6,
            };
            self.p
                .fill(shadow, radius + spread * 0.3, 0x000000, opacity * factor);
        }
    }

    /// 绘制在线封面，按绘制尺寸选用缩略图档；图片未就绪时渲染中性 InputBgBrush 底板与音符占位。
    pub(super) fn draw_cover_or_placeholder(
        &self,
        m: &mut Model,
        url: &str,
        r: Rect,
        radius: f32,
    ) -> Result<()> {
        let size = crate::online::CoverSize::for_extent((r.right - r.left).max(r.bottom - r.top));
        self.draw_cover_or_placeholder_sized(m, url, r, radius, size)
    }

    /// 绘制详情页头图等高清封面，始终保持原图分辨率。
    #[allow(dead_code)]
    pub(super) fn draw_cover_or_placeholder_full(
        &self,
        m: &mut Model,
        url: &str,
        r: Rect,
        radius: f32,
    ) -> Result<()> {
        self.draw_cover_or_placeholder_sized(m, url, r, radius, crate::online::CoverSize::Full)
    }

    fn draw_cover_or_placeholder_sized(
        &self,
        m: &mut Model,
        url: &str,
        r: Rect,
        radius: f32,
        size: crate::online::CoverSize,
    ) -> Result<()> {
        let pal = Palette::of(m.light);
        if !url.is_empty() {
            let key = self.p.queue_remote_sized(&mut m.online, url, size);
            if self.p.albums.bitmap(key, false).is_some() {
                return self.p.image(key, r, radius, false, 1.);
            }
        }
        self.p.fill(r, radius, pal.input, pal.input_a);
        self.p.text(
            "\u{e8d6}",
            r,
            ((r.right - r.left) * 0.28).clamp(13., 40.),
            Icon,
            ink(m),
            0.34,
        )
    }

    /// 裸文字链接热点：仅注册点击并驱动平滑文字提亮，不绘制悬停背景底框（用于歌手详情分区标题与计数）。
    pub(super) fn bare_link_hover(&self, m: &mut Model, r: Rect, cmd: Cmd) -> f32 {
        let action = Action::Do(cmd);
        let (_, hover, _) = m.effect(Kind::Button, action, r);
        m.register(r, action);
        hover
    }

    /// 绘制与 WPF TextLinkButtonStyle 一致的悬停高亮文字链接按钮。
    pub(super) fn text_link_hit(
        &self,
        m: &mut Model,
        r: Rect,
        cmd: Option<Cmd>,
        light: bool,
    ) -> f32 {
        let Some(cmd) = cmd else {
            return 0.;
        };
        let action = Action::Do(cmd);
        m.register(r, action);
        let hovered = inside(r, m.cursor.0, m.cursor.1);
        if hovered {
            let pal = Palette::of(light);
            self.p.fill(r, 7., pal.hover, pal.hover_a);
            1.
        } else {
            0.
        }
    }

    /// 卡片底色跟随内容文字的明暗来源，避免封面反色与系统主题冲突。
    pub(in crate::pages) fn detail_status_card(&self, light: bool, r: Rect) -> Result<()> {
        self.p.water(r, 16., light, 0.7)
    }

    /// 详情页统一按需分页页脚：距底 360 DIP 自动预取、紧凑加载条或手动「加载更多」按钮。
    pub(in crate::pages) fn detail_pagination_footer(
        &mut self,
        m: &mut Model,
        mut t: f32,
        w: f32,
    ) -> Result<f32> {
        if m.online.can_prefetch() && t - self.h < 360. {
            m.online.more();
        }
        if m.online.paging() {
            self.p.loading_compact(
                m,
                rect(X, t + 12., w, 32.),
                if matches!(m.page, crate::model::Page::Browse(_)) {
                    "正在加载更多专辑…"
                } else {
                    "正在加载更多曲目…"
                },
                true,
                1.,
            )?;
            t += 52.;
        } else if m.online.has_more {
            let btn = rect(X + (w - 116.) * 0.5, t + 12., 116., 32.);
            if btn.bottom > 0. && btn.top < self.h {
                self.material_button(m, btn, "加载更多", Cmd::More, Variant::Standalone)?;
            }
            t += 52.;
        }
        Ok(t)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::online::Song;

    #[test]
    fn wpf_responsive_columns_matches_desktop_breakpoints() {
        // 1300px 窗口右侧宽 1060，专辑区宽 988 + Margin -18 = 1006 -> floor((1006+14)/202) = 5
        assert_eq!(wpf_responsive_columns(1006., 202., 4, 8), 5);
        // 1300px 窗口歌曲排行右栏宽 672 + Margin -16 = 688 -> floor((688+14)/300) = 2
        assert_eq!(wpf_responsive_columns(688., 300., 2, 4), 2);
        // 1600px 窗口歌曲排行右栏宽 972 + 16 = 988 -> floor((988+14)/300) = 3
        assert_eq!(wpf_responsive_columns(988., 300., 2, 4), 3);
        // 1920px 窗口专辑区宽 1608 + 18 = 1626 -> floor((1626+14)/202) = 8
        assert_eq!(wpf_responsive_columns(1626., 202., 4, 8), 8);
    }

    #[test]
    fn album_meta_and_artist_stats_format_without_empty_separators() {
        assert_eq!(
            album_meta_line(Some(12), 12, "测试源"),
            "12 首歌曲 · 测试源"
        );
        assert_eq!(
            album_meta_line(Some(40), 20, "测试源"),
            "40 首歌曲 · 已加载 20 首 · 测试源"
        );
        assert_eq!(album_meta_line(None, 0, "测试源"), "测试源");
        assert_eq!(artist_stats_line(88, 12, "测试源"), "88 首歌曲 · 12 张专辑");
        assert_eq!(artist_stats_line(0, 0, "测试源"), "测试源");
        assert_eq!(artist_stats_line(0, 0, ""), "歌手主页");
        assert_eq!(artist_more_label(50, 9, "首", "首"), "全部 50 首");
        assert_eq!(artist_more_label(8, 9, "首", "首"), "8 首");
        assert_eq!(artist_more_label(18, 10, "张", "张专辑"), "全部 18 张专辑");
    }

    #[test]
    fn album_artist_song_lookup_prefers_matching_artist() {
        let mut s0 = Song::default();
        s0.source = "alpha".into();
        s0.id = "1".into();
        s0.title = "A".into();
        s0.artist = "甲".into();
        let mut s1 = Song::default();
        s1.source = "alpha".into();
        s1.id = "2".into();
        s1.title = "B".into();
        s1.artist = "乙".into();
        assert_eq!(find_album_artist_song_index(&[s0, s1], "乙"), None);
    }
}
