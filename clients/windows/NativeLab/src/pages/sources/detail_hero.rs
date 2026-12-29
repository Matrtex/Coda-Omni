// 歌手/专辑/歌单三页统一电影级 Hero、封面主色无缝融底画布、缓存艺术字绘制与克制点缀色三键交互。
use super::{
    super::{
        badges::estimate_text_width,
        X,
    },
    artist_hero::uniform_to_fill_top_src,
    shared::{argb_linear_gradient, Palette, WORKSPACE_LEFT},
};
use crate::{
    interactions::Kind,
    model::{Action, Model, Page},
    paint::{rect, rgba, Font::*, Rect},
    poster::{
        preferred_wordmark_height, render::WordmarkRenderPalette, should_enable_artistic_title,
        CoverGrid, DetailEntityKind, DetailTonePalette,
    },
    shell::Cmd,
    view::Scene,
};
use windows::{
    core::Result,
    Win32::Graphics::Direct2D::{Common::*, *},
};
use windows_numerics::Vector2;

/// 判断当前页面是否启用全出血通顶详情页 Hero 与封面主色无缝融底。
pub(crate) fn is_immersive_detail_page(m: &Model) -> bool {
    match m.page {
        Page::Remote => {
            !m.shell.ranking
                && m.shell
                    .detail
                    .as_ref()
                    .is_some_and(|d| matches!(d.kind.as_str(), "artist" | "album" | "playlist" | "liked"))
        }
        Page::Artist(_) | Page::Album(_) | Page::Playlist(_) => true,
        _ => false,
    }
}

/// 生成任意封面主色的多段缓动（S-curve）垂直融底色标，确保所有详情页 Hero 无缝消融到主色画布。
pub(super) fn hero_bottom_fade_stops_for_color(bg_rgb: u32, bright: bool) -> [(f32, u32); 9] {
    let bg = bg_rgb & 0x00ff_ffff;
    let pack = |alpha: u32| (alpha << 24) | bg;
    if bright {
        [
            (0.560, pack(0x00)),
            (0.640, pack(0x0c)),
            (0.710, pack(0x20)),
            (0.780, pack(0x42)),
            (0.840, pack(0x70)),
            (0.890, pack(0xa6)),
            (0.940, pack(0xd6)),
            (0.975, pack(0xf2)),
            (1.000, pack(0xff)),
        ]
    } else {
        [
            (0.480, pack(0x00)),
            (0.580, pack(0x10)),
            (0.670, pack(0x2a)),
            (0.750, pack(0x52)),
            (0.820, pack(0x84)),
            (0.880, pack(0xb6)),
            (0.940, pack(0xe0)),
            (0.975, pack(0xf5)),
            (1.000, pack(0xff)),
        ]
    }
}

/// 专辑/歌单等方图封面 Hero 的来源描述（支持远程封面、本地音轨封面与歌单自选图片封面）。
pub(in crate::pages) enum DetailCoverSource<'a> {
    None,
    AlbumKey(usize),
    Custom(&'a crate::media::playlist_cover::PlaylistCoverImage),
}

/// 专辑/歌单电影级 Hero 配置参数。
pub(in crate::pages) struct PosterHeroSpec<'a> {
    pub title: &'a str,
    pub subtitle: &'a str,
    pub subtitle_cmd: Option<Cmd>,
    pub meta_line: &'a str,
    pub placeholder_glyph: &'a str,
    pub play_cmd: Cmd,
    pub shuffle_cmd: Option<Cmd>,
    pub show_info_orb: bool,
    pub info_active: bool,
    pub cover: DetailCoverSource<'a>,
}

impl Scene {
    /// 绘制详情页全工作区封面主色渐变画布与轻胶片颗粒（彻底消除 Hero 与正文间的硬边界）。
    pub(in crate::pages) fn paint_detail_backdrop(&mut self, tone: &DetailTonePalette) -> Result<()> {
        self.detail_backdrop_top = Some(tone.canvas_top);
        let ws = rect(WORKSPACE_LEFT, 0., (self.w - WORKSPACE_LEFT).max(0.), self.h);
        if ws.right <= ws.left || ws.bottom <= ws.top {
            return Ok(());
        }
        let grad = argb_linear_gradient(
            &self.p,
            Vector2 { X: ws.left, Y: 0. },
            Vector2 { X: ws.left, Y: self.h },
            [
                (0.00, 0xff00_0000 | (tone.canvas_top & 0x00ff_ffff)),
                (0.55, 0xff00_0000 | (tone.canvas_top & 0x00ff_ffff)),
                (1.00, 0xff00_0000 | (tone.canvas_bottom & 0x00ff_ffff)),
            ],
        )?;
        unsafe {
            self.p.dc.FillRectangle(&ws, &grad);
        }
        self.p.poster_grain(
            ws,
            tone.is_bright_backdrop,
            if tone.is_bright_backdrop { 0.042 } else { 0.056 },
        );
        Ok(())
    }

    /// 必须在压入任何 D2D 裁切栈之前调用：读取或单次离屏烘焙艺术字位图缓存。
    pub(in crate::pages) fn prepare_wordmark_bitmap(
        &self,
        title: &str,
        tone: &DetailTonePalette,
        width_dip: f32,
    ) -> Result<Option<(ID2D1Bitmap1, f32)>> {
        if !should_enable_artistic_title(title) {
            return Ok(None);
        }
        let h_dip = preferred_wordmark_height(tone.plan.template.layout);
        let render_pal = WordmarkRenderPalette {
            primary_ink: tone.ink_primary,
            secondary_ink: tone.artistic_secondary,
            accent_color: tone.accent_color,
            canvas_backdrop: tone.canvas_top,
            is_bright_backdrop: tone.is_bright_backdrop,
            accent_linked: tone.accent_linked,
        };
        let bmp = self.p.poster.get_or_render(
            &self.p.dc,
            self.p.dw_factory(),
            title,
            &tone.plan,
            render_pal,
            width_dip,
            h_dip,
        )?;
        Ok(bmp.map(|b| (b, h_dip)))
    }

    /// 绘制缓存的艺术字位图（稳态单次 DrawBitmap 零开销）；超长标题回落为自动反色粗体标题。
    pub(in crate::pages) fn draw_wordmark_or_fallback(
        &self,
        title: &str,
        cached: Option<&(ID2D1Bitmap1, f32)>,
        tone: &DetailTonePalette,
        area: Rect,
        fallback_size: f32,
    ) -> Result<()> {
        if let Some((bmp, _)) = cached {
            unsafe {
                self.p.dc.DrawBitmap(
                    bmp,
                    Some(&area),
                    1.0,
                    D2D1_INTERPOLATION_MODE_LINEAR,
                    None,
                    None,
                );
            }
            return Ok(());
        }
        let shadow_col = if tone.is_bright_backdrop { 0xffffff } else { 0x000000 };
        self.p.text(
            title,
            Rect {
                top: area.top + 2.,
                bottom: area.bottom + 2.,
                ..area
            },
            fallback_size,
            CenterBold,
            shadow_col,
            0.38,
        )?;
        self.p.text(
            title,
            area,
            fallback_size,
            CenterBold,
            tone.artistic_primary,
            tone.ink_primary_a,
        )
    }

    /// 专辑/歌单等方图封面通用的通顶氛围柔焦底景（外扩 48px 消除高斯模糊黑边）。
    pub(in crate::pages) fn draw_blurred_hero_backdrop(
        &self,
        bmp: &ID2D1Bitmap1,
        hero_r: Rect,
    ) -> Result<()> {
        let size = unsafe { bmp.GetSize() };
        let expanded = Rect {
            left: hero_r.left - 48.,
            top: hero_r.top - 48.,
            right: hero_r.right + 48.,
            bottom: hero_r.bottom + 48.,
        };
        let src = uniform_to_fill_top_src(
            size.width,
            size.height,
            expanded.right - expanded.left,
            expanded.bottom - expanded.top,
        );
        unsafe {
            let dc = &self.p.dc;
            let list = dc.CreateCommandList()?;
            let original = dc.GetTarget()?;
            dc.SetTarget(&list);
            dc.DrawBitmap(
                bmp,
                Some(&expanded),
                0.76,
                D2D1_INTERPOLATION_MODE_LINEAR,
                Some(&src),
                None,
            );
            dc.SetTarget(&original);
            list.Close()?;
            let blur = dc.CreateEffect(&CLSID_D2D1GaussianBlur)?;
            blur.SetInput(0, &list, true);
            blur.SetValue(
                D2D1_GAUSSIANBLUR_PROP_STANDARD_DEVIATION.0 as u32,
                D2D1_PROPERTY_TYPE_FLOAT,
                &(22.0_f32).to_ne_bytes(),
            )?;
            let output = blur.GetOutput()?;
            let at = Vector2 { X: hero_r.left, Y: hero_r.top };
            dc.DrawImage(
                &output,
                Some(&at),
                Some(&hero_r),
                D2D1_INTERPOLATION_MODE_LINEAR,
                D2D1_COMPOSITE_MODE_SOURCE_OVER,
            );
        }
        Ok(())
    }

    /// 绘制支持克制点缀色联动的 52px 居中播放主圆钮与两侧 36px 玻璃功能圆钮。
    #[allow(clippy::too_many_arguments)]
    pub(in crate::pages) fn draw_detail_action_orbs(
        &self,
        m: &mut Model,
        cx: f32,
        cy: f32,
        tone: &DetailTonePalette,
        left_orb: Option<(&str, Cmd, bool)>,
        play_cmd: Cmd,
        right_orb: Option<(&str, Cmd, bool, Option<u32>)>,
    ) -> Result<()> {
        if let Some((glyph, cmd, active)) = left_orb {
            let r = rect(cx - 78., cy - 18., 36., 36.);
            self.detail_small_orb(m, r, glyph, cmd, active, tone, None)?;
        }

        let play = rect(cx - 26., cy - 26., 52., 52.);
        let action = Action::Do(play_cmd);
        m.register(play, action);
        let (face, hover, _) = m.effect(Kind::ArtistPlay, action, play);
        let scale = (face.right - face.left) / 52.;
        let play_alpha = (250. + 5. * hover.min(1.)) / 255.;
        self.p
            .artist_disc(face, rgba(tone.primary_button_bg, play_alpha), true);
        let size = 22. * scale;
        let glyph = rect(cx + 1.25 * scale - size * 0.5, cy - size * 0.5, size, size);
        self.p
            .artist_icon("play", glyph, size, rgba(tone.primary_button_fg, 1.))?;

        if let Some((glyph, cmd, active, tint_override)) = right_orb {
            let r = rect(cx + 42., cy - 18., 36., 36.);
            self.detail_small_orb(m, r, glyph, cmd, active, tone, tint_override)?;
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn detail_small_orb(
        &self,
        m: &mut Model,
        r: Rect,
        glyph: &str,
        cmd: Cmd,
        active: bool,
        tone: &DetailTonePalette,
        tint_override: Option<u32>,
    ) -> Result<()> {
        let action = Action::Do(cmd);
        m.register(r, action);
        let (face, hover, _) = m.effect(Kind::ArtistSide, action, r);
        let scale = (face.right - face.left) / 36.;
        let tint = if active && tone.accent_linked {
            rgba(tone.primary_button_bg, 0.92)
        } else if hover > 0.01 {
            rgba(tone.ink_primary, 76. / 255.)
        } else if active {
            rgba(tone.ink_primary, 52. / 255.)
        } else if tone.is_bright_backdrop {
            rgba(0x141518, 28. / 255.)
        } else {
            rgba(0x10121a, 86. / 255.)
        };
        let icon_col = if active && tone.accent_linked {
            tone.primary_button_fg
        } else {
            tint_override.unwrap_or(tone.side_orb_icon_tint)
        };
        self.p.artist_disc(face, tint, false);
        if glyph
            .chars()
            .next()
            .is_some_and(|c| ('\u{e000}'..='\u{f8ff}').contains(&c))
        {
            self.p.text(glyph, face, 14.5 * scale, Icon, icon_col, 0.96)
        } else {
            self.p
                .artist_icon(glyph, face, 15.5 * scale, rgba(icon_col, 250. / 255.))
        }
    }

    /// 专辑/歌单统一电影级通顶封面海报 Hero：氛围柔焦融底 + G² 方图封面 + 缓存艺术字 + 元信息 + 联动主操钮。
    pub(in crate::pages) fn cinematic_card_hero(
        &mut self,
        m: &mut Model,
        y: f32,
        tone: &DetailTonePalette,
        spec: PosterHeroSpec<'_>,
        show_orbs: bool,
    ) -> Result<f32> {
        let banner_w = (self.w - WORKSPACE_LEFT).max(320.);
        let wordmark_w = (banner_w - 72.).clamp(200., 760.);
        // 必须在进入裁切栈前完成艺术字位图烘焙/缓存命中。
        let cached_wordmark = self.prepare_wordmark_bitmap(spec.title, tone, wordmark_w)?;
        let wm_h = cached_wordmark.as_ref().map_or(46., |(_, h)| *h);

        let cover_s = 136.;
        let has_sub = !spec.subtitle.trim().is_empty();
        let has_meta = !spec.meta_line.trim().is_empty();
        let meta_block_h = if has_sub { 24. } else { 0. } + if has_meta { 20. } else { 0. };
        let orbs_h = if show_orbs { 66. } else { 14. };
        let hero_h = (28. + cover_s + 12. + wm_h + 6. + meta_block_h + orbs_h + 14.).clamp(336., 468.);

        let hero_top = y - 40.;
        let hero_r = rect(WORKSPACE_LEFT, hero_top, banner_w, hero_h);
        if hero_r.bottom <= 0. || hero_r.top >= self.h {
            return Ok(hero_r.bottom);
        }

        let cover_bmp: Option<ID2D1Bitmap1> = match spec.cover {
            DetailCoverSource::None => None,
            DetailCoverSource::AlbumKey(k) => self.p.albums.bitmap(k, false).cloned(),
            DetailCoverSource::Custom(img) => self.p.custom_cover_bitmap(img),
        };

        self.p.clip(hero_r);
        let draw_res = (|| -> Result<()> {
            if let Some(ref bmp) = cover_bmp {
                self.draw_blurred_hero_backdrop(bmp, hero_r)?;
            } else {
                let bg = argb_linear_gradient(
                    &self.p,
                    Vector2 { X: hero_r.left, Y: hero_r.top },
                    Vector2 { X: hero_r.right, Y: hero_r.bottom },
                    [
                        (0.0, 0xff00_0000 | (tone.canvas_top & 0x00ff_ffff)),
                        (1.0, 0xff00_0000 | (tone.canvas_bottom & 0x00ff_ffff)),
                    ],
                )?;
                unsafe { self.p.dc.FillRectangle(&hero_r, &bg) };
            }

            // 顶部极轻护字暗纱 + 底部 S-curve 无缝融底至主色画布。
            let top_scrim = argb_linear_gradient(
                &self.p,
                Vector2 { X: hero_r.left, Y: hero_r.top },
                Vector2 { X: hero_r.left, Y: hero_r.top + hero_h * 0.24 },
                [
                    (0.0, if tone.is_bright_backdrop { 0x10000000 } else { 0x26000000 }),
                    (1.0, 0x00000000),
                ],
            )?;
            unsafe { self.p.dc.FillRectangle(&hero_r, &top_scrim) };

            let fade = argb_linear_gradient(
                &self.p,
                Vector2 { X: hero_r.left, Y: hero_r.top },
                Vector2 { X: hero_r.left, Y: hero_r.bottom },
                hero_bottom_fade_stops_for_color(tone.canvas_top, tone.is_bright_backdrop),
            )?;
            unsafe { self.p.dc.FillRectangle(&hero_r, &fade) };

            let cx = hero_r.left + banner_w * 0.5;
            let mut cy = hero_top + 28.;

            // 居中高清 G² 圆角封面 + 柔和落影。
            let cover_r = rect(cx - cover_s * 0.5, cy, cover_s, cover_s);
            self.cover_shadow(cover_r, 18., 28., 10., 0.28);
            match spec.cover {
                DetailCoverSource::Custom(img) => {
                    if !self.p.draw_cover_image(img, cover_r, 18., 1.)? {
                        self.draw_placeholder_cover(cover_r, spec.placeholder_glyph, tone)?;
                    }
                }
                DetailCoverSource::AlbumKey(k) if self.p.albums.bitmap(k, false).is_some() => {
                    self.p.image(k, cover_r, 18., false, 1.)?;
                }
                _ => self.draw_placeholder_cover(cover_r, spec.placeholder_glyph, tone)?,
            }
            cy += cover_s + 12.;

            // 缓存海报级艺术字大标题。
            let wm_r = rect(cx - wordmark_w * 0.5, cy, wordmark_w, wm_h);
            self.draw_wordmark_or_fallback(spec.title, cached_wordmark.as_ref(), tone, wm_r, 34.)?;
            cy += wm_h + 4.;

            if has_sub {
                let sub = spec.subtitle.trim();
                let sub_w = estimate_text_width(sub, 14.5).min(wordmark_w - 28.);
                let arrow_w = if spec.subtitle_cmd.is_some() { 16. } else { 0. };
                let link_r = rect(cx - (sub_w + arrow_w + 14.) * 0.5, cy, sub_w + arrow_w + 14., 24.);
                let hover = self.text_link_hit(m, link_r, spec.subtitle_cmd, tone.is_bright_backdrop);
                let sub_col = if tone.accent_linked {
                    tone.accent_color
                } else {
                    tone.ink_primary
                };
                self.p.text(
                    sub,
                    rect(link_r.left + 7., cy, sub_w + 2., 24.),
                    14.5,
                    Bold,
                    sub_col,
                    (0.86 + 0.14 * hover).min(1.),
                )?;
                if spec.subtitle_cmd.is_some() {
                    self.p.text(
                        "\u{e76c}",
                        rect(link_r.left + 9. + sub_w, cy + 1., 12., 22.),
                        10.,
                        Icon,
                        sub_col,
                        0.76,
                    )?;
                }
                cy += 24.;
            }
            if has_meta {
                self.p.text(
                    spec.meta_line.trim(),
                    rect(cx - wordmark_w * 0.5, cy, wordmark_w, 20.),
                    12.,
                    Center,
                    tone.ink_secondary,
                    tone.ink_secondary_a,
                )?;
                cy += 20.;
            }

            if show_orbs {
                let btn_cy = (cy + 34.).min(hero_r.bottom - 34.);
                let left_orb = spec
                    .show_info_orb
                    .then_some(("info", Cmd::ArtistInfo, spec.info_active));
                let right_orb = spec
                    .shuffle_cmd
                    .map(|cmd| ("\u{e8b1}", cmd, false, None));
                self.draw_detail_action_orbs(
                    m,
                    cx,
                    btn_cy,
                    tone,
                    left_orb,
                    spec.play_cmd,
                    right_orb,
                )?;
            }
            Ok(())
        })();
        self.p.unclip();
        draw_res?;

        // 退出裁切栈后绘制左上角液态玻璃返回圆钮。
        let back_r = rect(WORKSPACE_LEFT + 22., hero_top + 18., 34., 34.);
        self.back_pill_button(m, back_r)?;
        Ok(hero_r.bottom)
    }

    fn draw_placeholder_cover(
        &self,
        r: Rect,
        glyph: &str,
        tone: &DetailTonePalette,
    ) -> Result<()> {
        self.p.fill(r, 18., tone.input, (tone.input_a * 1.6).min(0.24));
        self.p
            .text(glyph, r, 46., Icon, tone.ink_primary, 0.42)
    }

    /// 本地歌手 / 本地专辑详情页（Page::Artist / Page::Album）统一接入主色融底、自动反色与艺术字引擎。
    pub(in crate::pages) fn local_detail_page(
        &mut self,
        m: &mut Model,
        y: f32,
        is_artist: bool,
    ) -> Result<f32> {
        let title = match m.page {
            Page::Artist(i) => m.media.tracks.get(i).map_or("歌手", |t| t.artist.as_str()),
            Page::Album(i) => m.media.tracks.get(i).map_or("专辑", |t| t.album.as_str()),
            _ => "",
        }
        .to_owned();
        let cover_id = m.shell.selection.first().copied();
        if let Some(id) = cover_id {
            self.p.queue_cover_priority(m, id);
        }
        let grid: Option<CoverGrid> = cover_id.and_then(|id| self.p.albums.cover_grid(id).cloned());
        let kind = if is_artist {
            DetailEntityKind::Artist
        } else {
            DetailEntityKind::Album
        };
        let tone = self
            .p
            .poster
            .resolve_palette(grid.as_ref(), &format!("local:{title}"), &title, kind, m.light);
        let pal = Palette::from_detail_tone(&tone);
        self.paint_detail_backdrop(&tone)?;

        let meta = format!(
            "{} · {} 首曲目",
            if is_artist { "本地歌手" } else { "本地专辑" },
            m.shell.selection.len()
        );
        let hero_bottom = self.cinematic_card_hero(
            m,
            y,
            &tone,
            PosterHeroSpec {
                title: &title,
                subtitle: "",
                subtitle_cmd: None,
                meta_line: &meta,
                placeholder_glyph: if is_artist { "\u{e77b}" } else { "\u{e93c}" },
                play_cmd: Cmd::PlayAll,
                shuffle_cmd: None,
                show_info_orb: false,
                info_active: false,
                cover: cover_id.map_or(DetailCoverSource::None, DetailCoverSource::AlbumKey),
            },
            true,
        )?;

        let start = hero_bottom + 22.;
        self.p.text(
            if is_artist { "本地曲目" } else { "专辑曲目" },
            rect(X, start, 220., 28.),
            18.,
            Bold,
            pal.primary,
            pal.primary_a,
        )?;
        let end = self.track_grid_themed(
            m,
            start + 38.,
            super::super::library::rows::Group::Selection,
            Some(pal),
        )?;
        Ok(end + 20.)
    }
}
