// 方案 A 聚合搜索平台微角标解析与绘制，以及防黑洞圆形歌手占位头像。
use crate::{
    model::Model,
    online::Plugin,
    paint::{rect, Font::*, Rect},
    view::{ink, Scene},
};
use std::hash::{DefaultHasher, Hash, Hasher};
use windows::core::Result;

const DOT_PALETTE: &[u32] = &[0x5e9eff, 0x34c759, 0xff9f0a, 0xaf52de, 0x30b0c7, 0xff375f];

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SourceBadge {
    pub(crate) label: String,
    pub(crate) icon_url: String,
    pub(crate) dot_color: u32,
}

/// 仅在跨平台聚合态展示来源微角标，单平台筛选时自动隐藏（方案 A）。
pub(crate) fn should_show_badge(selected_source: &str) -> bool {
    selected_source.trim().is_empty()
}

/// 估算中文/ASCII 混排文本宽度，供微角标胶囊与热搜胶囊紧凑贴合排版。
pub(crate) fn estimate_text_width(text: &str, font_size: f32) -> f32 {
    text.chars()
        .map(|ch| {
            if ch.is_ascii() {
                0.58 * font_size
            } else {
                1.0 * font_size
            }
        })
        .sum()
}

/// 副标题「歌手 · 专辑」精确分段矩形（由 DirectWrite 实测宽度生成）。
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct SubtitleSegments {
    pub(crate) artist: Option<Rect>,
    pub(crate) artist_draw: Option<Rect>,
    pub(crate) sep: Option<Rect>,
    pub(crate) album: Option<Rect>,
    pub(crate) album_draw: Option<Rect>,
}

/// 使用 DirectWrite 实测宽度收紧单段文字热点，超出可用列宽时裁至列宽上限。
pub(crate) fn tight_text_rect(
    p: &crate::paint::Paint,
    text: &str,
    r: Rect,
    size: f32,
    font: crate::paint::Font,
) -> Option<Rect> {
    let trimmed = text.trim();
    let avail = (r.right - r.left).max(0.);
    if trimmed.is_empty() || avail <= 0. {
        return None;
    }
    let w = p.measure_width(trimmed, size, font).ceil().min(avail);
    (w > 0.).then(|| rect(r.left, r.top, w, r.bottom - r.top))
}

/// 按 DirectWrite 实测宽度拆分「歌手 · 专辑」三段，确保歌手/专辑热点严格收紧到各自文字本身。
pub(crate) fn subtitle_link_rects(
    p: &crate::paint::Paint,
    r: Rect,
    size: f32,
    artist: &str,
    album: &str,
    artist_cap_ratio: Option<f32>,
) -> SubtitleSegments {
    let avail = (r.right - r.left).max(0.);
    if avail <= 0. {
        return SubtitleSegments::default();
    }
    let artist = artist.trim();
    let album = album.trim();
    let h = r.bottom - r.top;
    if artist.is_empty() && album.is_empty() {
        return SubtitleSegments::default();
    }
    if album.is_empty() {
        let hit_w = p.measure_width(artist, size, Text).ceil().min(avail);
        let draw_w = (hit_w + 1.5).min(avail);
        return SubtitleSegments {
            artist: (hit_w > 0.).then(|| rect(r.left, r.top, hit_w, h)),
            artist_draw: (hit_w > 0.).then(|| rect(r.left, r.top, draw_w, h)),
            ..Default::default()
        };
    }
    if artist.is_empty() {
        let hit_w = p.measure_width(album, size, Text).ceil().min(avail);
        let draw_w = (hit_w + 1.5).min(avail);
        return SubtitleSegments {
            album: (hit_w > 0.).then(|| rect(r.left, r.top, hit_w, h)),
            album_draw: (hit_w > 0.).then(|| rect(r.left, r.top, draw_w, h)),
            ..Default::default()
        };
    }
    let artist_max = artist_cap_ratio.map_or(avail, |ratio| (avail * ratio).min(avail));
    let artist_w = p.measure_width(artist, size, Text).ceil().min(artist_max);
    let artist_draw_w = (artist_w + 1.5).min(artist_max);
    let sep_x = r.left + artist_w;
    let sep_w = p.measure_width(" · ", size, Text).ceil();
    let album_x = sep_x + sep_w;
    if album_x >= r.right - 1. {
        return SubtitleSegments {
            artist: (artist_w > 0.).then(|| rect(r.left, r.top, artist_w, h)),
            artist_draw: (artist_w > 0.).then(|| rect(r.left, r.top, artist_draw_w, h)),
            ..Default::default()
        };
    }
    let album_avail = (r.right - album_x).max(0.);
    let album_w = p.measure_width(album, size, Text).ceil().min(album_avail);
    let album_draw_w = (album_w + 1.5).min(album_avail);
    SubtitleSegments {
        artist: (artist_w > 0.).then(|| rect(r.left, r.top, artist_w, h)),
        artist_draw: (artist_w > 0.).then(|| rect(r.left, r.top, artist_draw_w, h)),
        sep: Some(rect(sep_x, r.top, (sep_w + 1.5).min(r.right - sep_x), h)),
        album: (album_w > 0.).then(|| rect(album_x, r.top, album_w, h)),
        album_draw: (album_w > 0.).then(|| rect(album_x, r.top, album_draw_w, h)),
    }
}

/// 提取歌手名首字作为缺失头像时的占位字形，避免出现深色黑洞。
pub(crate) fn artist_initial(name: &str) -> String {
    let trimmed = name.trim();
    match trimmed.chars().next() {
        Some(ch) => ch.to_uppercase().collect(),
        None => "歌".to_owned(),
    }
}

/// 从运行时已安装的插件清单动态解析平台微角标，严禁内置商业平台硬编码。
pub(crate) fn resolve_badge(source_id: &str, plugins: &[Plugin]) -> SourceBadge {
    let trimmed = source_id.trim();
    if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("local") {
        return SourceBadge {
            label: "本地".to_owned(),
            icon_url: String::new(),
            dot_color: 0x8e8e93,
        };
    }
    if let Some(plugin) = plugins.iter().find(|p| p.id.eq_ignore_ascii_case(trimmed)) {
        let label = if plugin.name.trim().is_empty() {
            plugin.id.clone()
        } else {
            plugin.name.trim().to_owned()
        };
        return SourceBadge {
            label,
            icon_url: plugin.icon.clone(),
            dot_color: accent_for_source(&plugin.id),
        };
    }
    SourceBadge {
        label: trimmed.to_owned(),
        icon_url: String::new(),
        dot_color: accent_for_source(trimmed),
    }
}

pub(crate) fn accent_for_source(source_id: &str) -> u32 {
    let mut h = DefaultHasher::new();
    source_id.to_ascii_lowercase().hash(&mut h);
    DOT_PALETTE[(h.finish() as usize) % DOT_PALETTE.len()]
}

/// 响应式网格列数计算，与正式端 ResponsiveGridHelper.ComputeColumns 对齐。
pub(crate) fn responsive_columns(width: f32, target: f32, min: usize, max: usize) -> usize {
    if target <= 0. {
        return min;
    }
    // 超宽窗口按列宽上限继续扩列，避免单张封面随视口无限放大。
    let wide = (width / (target * 1.3)).ceil() as usize;
    ((width / target).floor() as usize).clamp(min, max.max(wide))
}

fn cover_key(url: &str) -> usize {
    let mut hash = DefaultHasher::new();
    url.hash(&mut hash);
    hash.finish() as usize | (1usize << (usize::BITS - 1))
}

impl Scene {
    /// 绘制平台小图标（已加载则显示插件图标，否则显示品牌圆点，零缺失黑框）。
    pub(crate) fn source_mark(
        &self,
        m: &mut Model,
        r: Rect,
        radius: f32,
        icon_url: &str,
        dot_color: u32,
        dot_diameter: f32,
    ) -> Result<()> {
        if !icon_url.is_empty() {
            let key = cover_key(icon_url);
            if let Some(path) = m.online.cover(icon_url) {
                self.p.queue_path(key, &path);
            }
            if self.p.albums.bitmap(key, false).is_some() {
                return self.p.image(key, r, radius, false, 1.);
            }
        }
        let cx = (r.left + r.right - dot_diameter) * 0.5;
        let cy = (r.top + r.bottom - dot_diameter) * 0.5;
        self.p.fill(
            rect(cx, cy, dot_diameter, dot_diameter),
            dot_diameter * 0.5,
            dot_color,
            1.,
        );
        Ok(())
    }

    /// 单曲行方案 A 微角标胶囊（返回占据宽度，方便调用方右对齐排布）。
    pub(crate) fn song_badge(
        &self,
        m: &mut Model,
        right: f32,
        cy: f32,
        badge: &SourceBadge,
    ) -> Result<f32> {
        let text_w = estimate_text_width(&badge.label, 10.).clamp(18., 68.);
        let w = 5. + 12. + 4. + text_w + 6.;
        let h = 18.;
        let x = right - w;
        let y = cy - h * 0.5;
        let r = rect(x, y, w, h);
        self.p.fill(
            r,
            6.,
            if m.light { 0x000000 } else { 0xffffff },
            if m.light { 11. / 255. } else { 22. / 255. },
        );
        self.source_mark(
            m,
            rect(x + 5., y + 3., 12., 12.),
            3.,
            &badge.icon_url,
            badge.dot_color,
            6.,
        )?;
        self.p.text(
            &badge.label,
            rect(x + 21., y, text_w + 4., h),
            10.,
            Text,
            ink(m),
            0.66,
        )?;
        Ok(w)
    }

    /// 专辑封面右下角方案 A 半透暗底微角标胶囊。
    pub(crate) fn album_overlay_badge(
        &self,
        m: &mut Model,
        cover: Rect,
        badge: &SourceBadge,
    ) -> Result<()> {
        let text_w = estimate_text_width(&badge.label, 10.).clamp(18., 72.);
        let w = (5. + 13. + 4. + text_w + 6.5).min((cover.right - cover.left - 16.).max(32.));
        let h = 20.;
        let x = cover.right - 8. - w;
        let y = cover.bottom - 8. - h;
        let r = rect(x, y, w, h);
        self.p.fill(r, 8., 0x0b0d14, 148. / 255.);
        self.p.edge(r, 8., 0xffffff, 38. / 255.);
        self.source_mark(
            m,
            rect(x + 5., y + 3.5, 13., 13.),
            3.5,
            &badge.icon_url,
            badge.dot_color,
            6.,
        )?;
        self.p.text(
            &badge.label,
            rect(x + 22., y, (w - 26.).max(1.), h),
            10.,
            Bold,
            0xffffff,
            244. / 255.,
        )
    }

    /// 歌手圆形肖像（底层常驻中性底色与首字占位防黑洞 + 聚合态右下角画布抠边平台图标）。
    pub(crate) fn artist_portrait(
        &self,
        m: &mut Model,
        r: Rect,
        name: &str,
        avatar_url: &str,
        badge: Option<&SourceBadge>,
    ) -> Result<()> {
        let size = r.right - r.left;
        let radius = size * 0.5;
        let plate = if m.light { 0xededf1 } else { 0x1b1c22 };
        self.p.fill(r, radius, plate, 1.);
        let initial = artist_initial(name);
        self.p.text(
            &initial,
            r,
            (size * 0.27).clamp(14., 32.),
            Center,
            ink(m),
            0.56,
        )?;
        if !avatar_url.is_empty() {
            let cover_size = crate::online::CoverSize::for_extent(size);
            let key = self.p.queue_remote_sized(&mut m.online, avatar_url, cover_size);
            if self.p.albums.bitmap(key, false).is_some() {
                self.p.image(key, r, radius, false, 1.)?;
            }
        }
        if let Some(badge) = badge {
            let outer = rect(r.right - 27., r.bottom - 27., 26., 26.);
            let cutout = if m.light { 0xfafafb } else { 0x0b0b0d };
            self.p.fill(outer, 8.5, cutout, 1.);
            if !m.light {
                self.p.edge(outer, 8.5, 0xffffff, 18. / 255.);
            }
            let inner = rect(outer.left + 3., outer.top + 3., 20., 20.);
            self.p.fill(inner, 6., plate, 1.);
            self.source_mark(m, inner, 6., &badge.icon_url, badge.dot_color, 8.)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn badge_resolution_respects_aggregate_visibility_and_plugin_metadata() {
        assert!(should_show_badge(""));
        assert!(should_show_badge("   "));
        assert!(!should_show_badge("plugin-a"));

        let mut plugin = Plugin::default();
        plugin.id = "alpha".into();
        plugin.name = "测试声源".into();
        plugin.icon = "https://example.test/icon.png".into();
        plugin.enabled = true;
        let plugins = vec![plugin];
        let local = resolve_badge("local", &plugins);
        assert_eq!(local.label, "本地");
        assert!(local.icon_url.is_empty());

        let online = resolve_badge("ALPHA", &plugins);
        assert_eq!(online.label, "测试声源");
        assert_eq!(online.icon_url, "https://example.test/icon.png");

        let unknown = resolve_badge("custom-src", &plugins);
        assert_eq!(unknown.label, "custom-src");
        assert!(unknown.icon_url.is_empty());
    }

    #[test]
    fn artist_initial_handles_cjk_latin_and_empty_without_black_hole() {
        assert_eq!(artist_initial("周杰伦"), "周");
        assert_eq!(artist_initial("  daft punk"), "D");
        assert_eq!(artist_initial(""), "歌");
        assert_eq!(artist_initial("   "), "歌");
    }

    #[test]
    fn responsive_columns_matches_search_hub_breakpoints() {
        assert_eq!(responsive_columns(720., 340., 2, 4), 2);
        assert_eq!(responsive_columns(1080., 340., 2, 4), 3);
        assert_eq!(responsive_columns(1600., 340., 2, 4), 4);
        assert_eq!(responsive_columns(900., 148., 5, 10), 6);
        assert_eq!(responsive_columns(900., 202., 4, 8), 4);
    }
}
