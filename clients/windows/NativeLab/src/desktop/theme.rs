// 桌面歌词和设置预览共用的双色主题，按当前曲目缓存封面取色。
use crate::{
    album::Albums,
    covers::Covers,
    model::Model,
    poster::{analyze_cover_grid, color_math::hsl_to_rgb, CoverGrid},
    shell::DesktopLyricsPreset,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Tones {
    pub high: u32,
    pub low: u32,
    pub accent: u32,
}

impl Tones {
    const fn new(high: u32, low: u32, accent: u32) -> Self {
        Self { high, low, accent }
    }

    pub const SILVER: Self = Self::new(0xffffff, 0x1c1c1c, 0xb8b8b8);
    pub const EMBER: Self = Self::new(0xffe48f, 0x703909, 0xffb84d);

    fn from_grid(grid: &CoverGrid) -> Self {
        let mood = analyze_cover_grid(Some(grid), "", false);
        if mood.mean_saturation < 0.09 && mood.p85_saturation < 0.14 {
            return Self::SILVER;
        }
        let hue = if mood.dominant_sat >= 0.16 {
            mood.dominant_hue
        } else {
            mood.accent_hue
        };
        // 限制明度，避免深蓝封面在深色桌面上失去对比，或浅黄封面在白底上不可见。
        Self::new(
            hsl_to_rgb(hue, 0.88, 0.82),
            hsl_to_rgb(hue, 0.64, 0.25),
            hsl_to_rgb(hue, 0.90, 0.68),
        )
    }
}

impl DesktopLyricsPreset {
    pub(crate) fn tones(self, m: &Model) -> Tones {
        match self {
            Self::Silver => Tones::SILVER,
            Self::Ember => Tones::EMBER,
            Self::Sakura => Tones::new(0xffb6c9, 0x792043, 0xff719b),
            Self::Grove => Tones::new(0x93f3c7, 0x085440, 0x49dba4),
            Self::Ocean => Tones::new(0x9cdeff, 0x124873, 0x55baff),
            Self::Iris => Tones::new(0xdbc1ff, 0x52317a, 0xb18bff),
            Self::AlbumDynamic => m
                .lyric_album
                .current(m.display_index())
                .unwrap_or(Tones::SILVER),
        }
    }
}

#[derive(Default)]
pub(crate) struct AlbumColor {
    cached: Option<(usize, u64, Tones)>,
    hidden_request: Option<(usize, Box<Covers>)>,
}

impl AlbumColor {
    pub(crate) fn current(&self, id: usize) -> Option<Tones> {
        self.cached.filter(|c| c.0 == id).map(|c| c.2)
    }

    pub(crate) fn remember(&mut self, id: usize, grid: &CoverGrid) {
        if !self.cached.is_some_and(|c| (c.0, c.1) == (id, grid.hash)) {
            self.cached = Some((id, grid.hash, Tones::from_grid(grid)));
        }
    }
}

pub(crate) fn sync_album(m: &mut Model, albums: Option<&Albums>, hidden: bool) {
    let dynamic = m.shell.prefs.desktop
        && m.shell.prefs.desktop_color_preset == DesktopLyricsPreset::AlbumDynamic;
    if !dynamic {
        m.lyric_album.hidden_request = None;
        return;
    }
    let id = m.display_index();
    let cache = &mut m.lyric_album;
    if id == usize::MAX {
        *cache = AlbumColor::default();
        return;
    }
    if let Some(grid) = albums.and_then(|a| a.cover_grid(id)) {
        cache.remember(id, grid);
    }
    // 主窗口最小化后会释放场景，只有在此时切歌且缺少取色时才异步解码一张封面。
    if !hidden || cache.current(id).is_some() {
        cache.hidden_request = None;
        return;
    }
    if let Some((_, covers)) = cache.hidden_request.as_mut().filter(|(key, _)| *key == id) {
        if let Some((_, decoded)) = covers.poll() {
            if let Some(grid) = decoded.mood_grid {
                cache.remember(id, &grid);
            }
        } else if covers.has_pending() {
            return;
        }
        // 无内嵌封面的曲目也缓存本次结果，释放解码线程，避免静息时反复重试。
        if cache.current(id).is_none() {
            cache.cached = Some((id, 0, Tones::SILVER));
        }
        cache.hidden_request = None;
    } else {
        cache.hidden_request = None;
        let path = if let Some(url) = m.shell.covers.get(&id) {
            m.online.cover_priority(url)
        } else {
            m.media.tracks.get(id).map(|t| t.path.clone())
        };
        if let Some(path) = path.filter(|p| !p.as_os_str().is_empty()) {
            let mut covers = Box::<Covers>::default();
            covers.request_priority(id, &path);
            cache.hidden_request = Some((id, covers));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{covers::Pixels, poster::color_math::compute_contrast_ratio};

    #[test]
    fn album_changes_follow_pixels_and_never_reuse_a_previous_tracks_hue() {
        let mut m = Model::fixture();
        let id = m.display_index();
        let theme = DesktopLyricsPreset::AlbumDynamic;
        assert_eq!(theme.tones(&m), Tones::SILVER);
        for (i, bgra) in [[20, 35, 240, 255], [240, 70, 20, 255], [80, 80, 80, 255]]
            .into_iter()
            .enumerate()
        {
            let grid = CoverGrid::from_pixels(&Pixels {
                width: 1,
                height: 1,
                bgra: bgra.to_vec(),
            })
            .unwrap();
            m.lyric_album.remember(id, &grid);
            let tone = theme.tones(&m);
            match i {
                0 => assert!(tone.high >> 16 > tone.high & 255),
                1 => assert!(tone.high >> 16 < tone.high & 255),
                _ => assert_eq!(tone, Tones::SILVER),
            }
            assert!(compute_contrast_ratio(tone.high, 0x282828) > 6.);
            assert!(compute_contrast_ratio(tone.low, 0xffffff) > 7.);
            assert!(m.lyric_album.current(id + 1).is_none());
            m.lyric_album.remember(id, &grid);
            assert_eq!(tone, theme.tones(&m));
        }
    }
}
