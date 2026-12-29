// 歌手详情页电影级通顶通边肖像 Hero：双层自适应保人脸构图、柔焦两翼、羽化融底与三正圆操作钮。
use super::{
    super::badges::{artist_initial, estimate_text_width},
    detail_hero::hero_bottom_fade_stops_for_color,
    shared::{argb_linear_gradient, platform_label, WORKSPACE_LEFT},
};
use crate::{
    interactions::Kind,
    model::{Action, Model},
    online::Shelf,
    paint::{rect, rgba, workspace_color, Font::*, Rect},
    poster::{DetailEntityKind, DetailTonePalette},
    shell::Cmd,
    view::Scene,
};
use std::mem::ManuallyDrop;
use windows::{
    core::{Interface, Result},
    Win32::Graphics::Direct2D::{Common::*, *},
};
use windows_numerics::{Matrix3x2, Vector2};

/// 歌手 Hero 底部柔和多段缓动（S-curve）垂直融底色标：严格同色相单调融入页面底色，消除浅色厚白带与生硬横切缝。
pub(super) fn artist_hero_bottom_fade_stops(light: bool) -> [(f32, u32); 9] {
    hero_bottom_fade_stops_for_color(workspace_color(light), light)
}

/// 计算歌手 Hero 横幅响应高度，与 WPF ArtistDetailPageView.UpdateResponsiveLayout 一致。
pub(super) fn artist_hero_height(banner_w: f32) -> f32 {
    (banner_w * 0.27).round().clamp(380., 480.)
}

/// 按 UniformToFill 顶部锚定规则裁切位图源区域，完整保留歌手头肩与人脸。
pub(super) fn uniform_to_fill_top_src(bmp_w: f32, bmp_h: f32, dst_w: f32, dst_h: f32) -> Rect {
    if bmp_w <= 0. || bmp_h <= 0. || dst_w <= 0. || dst_h <= 0. {
        return rect(0., 0., bmp_w.max(1.), bmp_h.max(1.));
    }
    let bmp_aspect = bmp_w / bmp_h;
    let dst_aspect = dst_w / dst_h;
    if bmp_aspect > dst_aspect {
        let crop_w = bmp_h * dst_aspect;
        let left = (bmp_w - crop_w) * 0.5;
        Rect {
            left,
            top: 0.,
            right: left + crop_w,
            bottom: bmp_h,
        }
    } else {
        let crop_h = (bmp_w / dst_aspect).min(bmp_h);
        Rect {
            left: 0.,
            top: 0.,
            right: bmp_w,
            bottom: crop_h,
        }
    }
}

/// 计算居中清晰肖像宽度与是否需要同源柔焦两翼延展。
pub(super) fn portrait_frame_layout(
    bmp_w: f32,
    bmp_h: f32,
    banner_w: f32,
    hero_h: f32,
) -> (f32, bool) {
    let aspect = if bmp_w > 0. && bmp_h > 0. {
        bmp_w / bmp_h
    } else {
        1.0
    };
    if aspect >= 1.45 {
        return (banner_w, false);
    }
    let target_ratio = (aspect * 1.24).max(1.36).clamp(1.08, 1.42);
    let target_w = (hero_h * target_ratio)
        .max(banner_w * 0.56)
        .min(banner_w)
        .round();
    (target_w, target_w < banner_w - 4.)
}

impl Scene {
    /// 解析歌手详情页封面情绪与调色板（按封面+实体键缓存，支持排行子页复用同一主色氛围）。
    pub(super) fn resolve_artist_tone(
        &self,
        m: &mut Model,
        item: &Shelf,
    ) -> (Option<usize>, DetailTonePalette) {
        let portrait_url = if !item.cover.is_empty() {
            item.cover.clone()
        } else if !m.online.loading_search() {
            m.online
                .songs
                .iter()
                .find(|s| !s.cover.is_empty())
                .map(|s| s.cover.clone())
                .unwrap_or_default()
        } else {
            String::new()
        };
        let portrait_key = if portrait_url.is_empty() {
            None
        } else {
            Some(self.p.queue_remote_hero(&mut m.online, &portrait_url))
        };
        let grid = portrait_key.and_then(|k| self.p.albums.cover_grid(k).cloned());
        let title = if item.name.trim().is_empty() {
            "歌手"
        } else {
            item.name.trim()
        };
        let entity_key = format!("{}:{}", item.source, item.id);
        let tone = self.p.poster.resolve_palette(
            grid.as_ref(),
            &entity_key,
            title,
            DetailEntityKind::Artist,
            m.light,
            &item.bio,
        );
        (portrait_key, tone)
    }

    /// 绘制全幅通顶通边歌手肖像 Hero（无缝主色融底 + 缓存海报级艺术字 + 克制点缀色联动三正圆钮）。
    pub(super) fn artist_hero_banner(
        &mut self,
        m: &mut Model,
        item: &Shelf,
        y: f32,
    ) -> Result<(f32, DetailTonePalette)> {
        let banner_w = (self.w - WORKSPACE_LEFT).max(320.);
        let hero_h = artist_hero_height(banner_w);
        let hero_top = y - 40.;
        let hero_r = rect(WORKSPACE_LEFT, hero_top, banner_w, hero_h);

        let (portrait_key, tone) = self.resolve_artist_tone(m, item);
        self.paint_detail_backdrop(&tone)?;

        if hero_r.bottom <= 0. || hero_r.top >= self.h {
            return Ok((hero_r.bottom, tone));
        }

        let title = if item.name.trim().is_empty() {
            "歌手"
        } else {
            item.name.trim()
        };
        let title_w = (banner_w - 56.).clamp(180., 760.);
        // 必须在压入 D2D 裁切栈前完成离屏艺术字缓存查找或单次烘焙。
        let cached_wordmark = self.prepare_wordmark_bitmap(title, &tone, title_w)?;
        let has_portrait = portrait_key.is_some_and(|k| self.p.albums.bitmap(k, false).is_some());

        self.p.clip(hero_r);
        let draw_result = (|| -> Result<()> {
            let base_grad = argb_linear_gradient(
                &self.p,
                Vector2 { X: hero_r.left, Y: hero_r.top },
                Vector2 { X: hero_r.right, Y: hero_r.bottom },
                [
                    (0.0, 0xff00_0000 | (tone.canvas_top & 0x00ff_ffff)),
                    (0.55, 0xff00_0000 | (tone.canvas_top & 0x00ff_ffff)),
                    (1.0, 0xff00_0000 | (tone.canvas_bottom & 0x00ff_ffff)),
                ],
            )?;
            unsafe { self.p.dc.FillRectangle(&hero_r, &base_grad) };
            if !has_portrait {
                let initial = artist_initial(&item.name);
                self.p.text(
                    &initial,
                    rect(hero_r.left, hero_r.top - 36., banner_w, hero_h),
                    128.,
                    CenterBold,
                    tone.ink_primary,
                    0.12,
                )?;
            } else if let Some(bmp) = portrait_key.and_then(|k| self.p.albums.bitmap(k, false)) {
                self.draw_artist_portrait_layers(bmp, hero_r, banner_w, hero_h)?;
            }
            self.draw_hero_vignette(hero_r, banner_w, hero_h)?;
            let top_scrim = argb_linear_gradient(
                &self.p,
                Vector2 { X: hero_r.left, Y: hero_r.top },
                Vector2 { X: hero_r.left, Y: hero_r.top + hero_h * 0.24 },
                [
                    (0.0, if tone.is_bright_backdrop { 0x10000000 } else { 0x1e0b0b0d }),
                    (0.55, if tone.is_bright_backdrop { 0x05000000 } else { 0x090b0b0d }),
                    (1.0, 0x00000000),
                ],
            )?;
            unsafe { self.p.dc.FillRectangle(&hero_r, &top_scrim) };
            if tone.is_bright_backdrop {
                self.draw_hero_title_scrim(hero_r, banner_w)?;
            }
            let fade_brush = argb_linear_gradient(
                &self.p,
                Vector2 { X: hero_r.left, Y: hero_r.top },
                Vector2 { X: hero_r.left, Y: hero_r.bottom },
                hero_bottom_fade_stops_for_color(tone.canvas_top, tone.is_bright_backdrop),
            )?;
            unsafe { self.p.dc.FillRectangle(&hero_r, &fade_brush) };
            self.draw_hero_focal_controls(m, item, hero_r, banner_w, &tone, cached_wordmark.as_ref())?;
            Ok(())
        })();
        self.p.unclip();
        draw_result?;

        let back_r = rect(WORKSPACE_LEFT + 22., hero_top + 18., 34., 34.);
        self.back_pill_button(m, back_r)?;
        Ok((hero_r.bottom, tone))
    }

    fn draw_artist_portrait_layers(
        &self,
        bmp: &ID2D1Bitmap1,
        hero_r: Rect,
        banner_w: f32,
        hero_h: f32,
    ) -> Result<()> {
        let size = unsafe { bmp.GetSize() };
        let (target_w, use_wings) =
            portrait_frame_layout(size.width, size.height, banner_w, hero_h);
        if use_wings {
            // 1A. 同源克制柔焦两翼（外扩 44px 消除高斯模糊边缘暗边，Opacity 0.56）。
            let expanded = Rect {
                left: hero_r.left - 44.,
                top: hero_r.top - 44.,
                right: hero_r.right + 44.,
                bottom: hero_r.bottom + 44.,
            };
            let bg_src = uniform_to_fill_top_src(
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
                    0.56,
                    D2D1_INTERPOLATION_MODE_LINEAR,
                    Some(&bg_src),
                    None,
                );
                dc.SetTarget(&original);
                list.Close()?;
                let blur = dc.CreateEffect(&CLSID_D2D1GaussianBlur)?;
                blur.SetInput(0, &list, true);
                blur.SetValue(
                    D2D1_GAUSSIANBLUR_PROP_STANDARD_DEVIATION.0 as u32,
                    D2D1_PROPERTY_TYPE_FLOAT,
                    &(6.0_f32).to_ne_bytes(),
                )?;
                let output = blur.GetOutput()?;
                let at = Vector2 {
                    X: hero_r.left,
                    Y: hero_r.top,
                };
                dc.DrawImage(
                    &output,
                    Some(&at),
                    Some(&hero_r),
                    D2D1_INTERPOLATION_MODE_LINEAR,
                    D2D1_COMPOSITE_MODE_SOURCE_OVER,
                );
            }

            // 1B. 居中宽画幅清晰肖像，仅左右最外侧 12.5% 细腻羽化融入两翼。
            let portrait_r = rect(
                hero_r.left + (banner_w - target_w) * 0.5,
                hero_r.top,
                target_w,
                hero_h,
            );
            let cy = (portrait_r.top + portrait_r.bottom) * 0.5;
            let feather = argb_linear_gradient(
                &self.p,
                Vector2 {
                    X: portrait_r.left,
                    Y: cy,
                },
                Vector2 {
                    X: portrait_r.right,
                    Y: cy,
                },
                [
                    (0.000, 0x00000000),
                    (0.055, 0xa8000000),
                    (0.125, 0xff000000),
                    (0.875, 0xff000000),
                    (0.945, 0xa8000000),
                    (1.000, 0x00000000),
                ],
            )?;
            let fg_src = uniform_to_fill_top_src(size.width, size.height, target_w, hero_h);
            unsafe {
                let mut params = D2D1_LAYER_PARAMETERS1 {
                    contentBounds: portrait_r,
                    maskTransform: Matrix3x2::identity(),
                    opacity: 1.,
                    opacityBrush: ManuallyDrop::new(Some(feather.cast()?)),
                    ..Default::default()
                };
                self.p.dc.PushLayer(&params, None);
                ManuallyDrop::drop(&mut params.opacityBrush);
                self.p.dc.DrawBitmap(
                    bmp,
                    Some(&portrait_r),
                    1.,
                    D2D1_INTERPOLATION_MODE_LINEAR,
                    Some(&fg_src),
                    None,
                );
                self.p.dc.PopLayer();
            }
        } else {
            let fg_src = uniform_to_fill_top_src(size.width, size.height, banner_w, hero_h);
            unsafe {
                self.p.dc.DrawBitmap(
                    bmp,
                    Some(&hero_r),
                    1.,
                    D2D1_INTERPOLATION_MODE_LINEAR,
                    Some(&fg_src),
                    None,
                );
            }
        }
        Ok(())
    }

    fn draw_hero_vignette(&self, hero_r: Rect, banner_w: f32, hero_h: f32) -> Result<()> {
        let stops = [
            D2D1_GRADIENT_STOP {
                position: 0.56,
                color: rgba(0x000000, 0.),
            },
            D2D1_GRADIENT_STOP {
                position: 1.00,
                color: rgba(0x080a0f, 68. / 255.),
            },
        ];
        unsafe {
            let rt: &ID2D1RenderTarget = &self.p.dc;
            let coll =
                rt.CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)?;
            let brush = self.p.dc.CreateRadialGradientBrush(
                &D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES {
                    center: Vector2 {
                        X: hero_r.left + banner_w * 0.5,
                        Y: hero_r.top + hero_h * 0.36,
                    },
                    gradientOriginOffset: Vector2::default(),
                    radiusX: banner_w * 0.82,
                    radiusY: hero_h * 0.78,
                },
                None,
                &coll,
            )?;
            self.p.dc.FillRectangle(&hero_r, &brush);
        }
        Ok(())
    }

    fn draw_hero_title_scrim(&self, hero_r: Rect, banner_w: f32) -> Result<()> {
        let cx = hero_r.left + banner_w * 0.5;
        let cy = hero_r.bottom - 118.;
        let stops = [
            D2D1_GRADIENT_STOP {
                position: 0.0,
                color: rgba(0x0a0c12, 0.28),
            },
            D2D1_GRADIENT_STOP {
                position: 0.55,
                color: rgba(0x0a0c12, 0.12),
            },
            D2D1_GRADIENT_STOP {
                position: 1.0,
                color: rgba(0x0a0c12, 0.0),
            },
        ];
        unsafe {
            let rt: &ID2D1RenderTarget = &self.p.dc;
            let coll =
                rt.CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)?;
            let brush = self.p.dc.CreateRadialGradientBrush(
                &D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES {
                    center: Vector2 { X: cx, Y: cy },
                    gradientOriginOffset: Vector2::default(),
                    radiusX: (banner_w * 0.34).clamp(180., 340.),
                    radiusY: 66.,
                },
                None,
                &coll,
            )?;
            self.p.dc.FillRectangle(&hero_r, &brush);
        }
        Ok(())
    }

    fn draw_hero_focal_controls(
        &self,
        m: &mut Model,
        item: &Shelf,
        hero_r: Rect,
        banner_w: f32,
        tone: &DetailTonePalette,
        cached_wordmark: Option<&(ID2D1Bitmap1, f32)>,
    ) -> Result<()> {
        let cx = hero_r.left + banner_w * 0.5;
        let btn_cy = hero_r.bottom - 18. - 26.;

        let title_w = (banner_w - 56.).clamp(180., 760.);
        let tag_h = 21.;
        let title = if item.name.trim().is_empty() {
            "歌手"
        } else {
            item.name.trim()
        };
        let (size, wm_h) = self.detail_title_layout(title, title_w, cached_wordmark, 36.);
        let title_y = btn_cy - 26. - 12. - tag_h - 6. - wm_h;
        let title_r = rect(cx - title_w * 0.5, title_y, title_w, wm_h);
        self.draw_wordmark_or_fallback(title, cached_wordmark, tone, title_r, size)?;

        let tag = platform_label(m, &item.source);
        let tag_w = (estimate_text_width(&tag, 11.) + 20.).clamp(42., 180.);
        let tag_r = rect(cx - tag_w * 0.5, title_r.bottom + 4., tag_w, tag_h);
        let (pill_bg, pill_bg_a) = if tone.is_bright_backdrop {
            (0x141518, 22. / 255.)
        } else {
            (0x10121a, 88. / 255.)
        };
        self.p.fill(tag_r, 9., pill_bg, pill_bg_a);
        self.p.edge(tag_r, 9., tone.ink_primary, 48. / 255.);
        self.p
            .text(&tag, tag_r, 11., Center, tone.ink_primary, 232. / 255.)?;

        let followed = m
            .shell
            .followed
            .contains(&(item.source.clone(), item.id.clone()));
        let star_override = followed.then_some(0xFFD60A);
        self.draw_detail_action_orbs(
            m,
            cx,
            btn_cy,
            tone,
            Some(("info", Cmd::ArtistInfo, m.shell.show_bio)),
            Cmd::DetailPlay(false),
            Some((
                if followed { "starFill" } else { "starOutline" },
                Cmd::FollowArtist,
                followed,
                star_override,
            )),
        )
    }

    #[allow(dead_code)]
    fn artist_buttons(&self, m: &mut Model, cx: f32, cy: f32, followed: bool) -> Result<()> {
        let info = rect(cx - 78., cy - 18., 36., 36.);
        self.hero_small_circle(m, info, "info", Cmd::ArtistInfo, m.shell.show_bio)?;
        let play = rect(cx - 26., cy - 26., 52., 52.);
        let action = Action::Do(Cmd::DetailPlay(false));
        m.register(play, action);
        let (face, hover, _) = m.effect(Kind::ArtistPlay, action, play);
        let scale = (face.right - face.left) / 52.;
        self.p.artist_disc(
            face,
            rgba(0xffffff, (250. + 5. * hover.min(1.)) / 255.),
            true,
        );

        // WPF 会居中包含左边距的整个图标框，2.5 DIP 单侧边距只移动半个边距。
        let size = 22. * scale;
        let glyph = rect(cx + 1.25 * scale - size * 0.5, cy - size * 0.5, size, size);
        self.p
            .artist_icon("play", glyph, size, rgba(0x101218, 1.))?;

        let follow = rect(cx + 42., cy - 18., 36., 36.);
        self.hero_small_circle(
            m,
            follow,
            if followed { "starFill" } else { "starOutline" },
            Cmd::FollowArtist,
            followed,
        )
    }

    fn hero_small_circle(
        &self,
        m: &mut Model,
        r: Rect,
        glyph: &str,
        cmd: Cmd,
        active: bool,
    ) -> Result<()> {
        let action = Action::Do(cmd);
        m.register(r, action);
        let (face, hover, _) = m.effect(Kind::ArtistSide, action, r);
        let scale = (face.right - face.left) / 36.;
        let tint = if hover > 0.01 {
            rgba(0xffffff, 80. / 255.)
        } else if active {
            rgba(0xffffff, 54. / 255.)
        } else {
            rgba(0x10121a, 82. / 255.)
        };
        self.p.artist_disc(face, tint, false);
        self.p
            .artist_icon(glyph, face, 15.5 * scale, rgba(0xffffff, 250. / 255.))
    }
}

#[cfg(test)]
mod button_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hero_height_and_portrait_framing_follow_wpf_rules() {
        assert_eq!(artist_hero_height(1060.), 380.);
        assert_eq!(artist_hero_height(1500.), 405.);
        assert_eq!(artist_hero_height(2400.), 480.);

        // 横幅 >= 1.45 全幅无两翼模糊。
        assert_eq!(
            portrait_frame_layout(1600., 900., 1060., 380.),
            (1060., false)
        );
        // 方图在宽屏下居中呈现并开启同源柔焦两翼。
        let (w, wings) = portrait_frame_layout(500., 500., 1060., 380.);
        assert!(wings);
        assert!((w - 594.).abs() <= 1.);
    }

    #[test]
    fn uniform_to_fill_top_preserves_face_anchor_and_centers_wide_images() {
        // 方图放入 1.36:1 容器：保宽、顶部从 0 锚定。
        let sq = uniform_to_fill_top_src(500., 500., 680., 500.);
        assert_eq!(sq.left, 0.);
        assert_eq!(sq.top, 0.);
        assert_eq!(sq.right, 500.);
        assert!((sq.bottom - 367.65).abs() < 0.1);

        // 超宽图放入 2:1 容器：水平居中裁切、保留完整高度。
        let wide = uniform_to_fill_top_src(2000., 500., 1000., 500.);
        assert_eq!(wide.top, 0.);
        assert_eq!(wide.bottom, 500.);
        assert_eq!(wide.left, 500.);
        assert_eq!(wide.right, 1500.);
    }

    #[test]
    fn hero_bottom_fade_uses_monotone_eased_stops_matching_workspace_color() {
        for light in [true, false] {
            let stops = artist_hero_bottom_fade_stops(light);
            let bg = workspace_color(light) & 0x00ff_ffff;
            assert_eq!(stops.first().unwrap().1 >> 24, 0x00);
            assert_eq!(stops.last().unwrap().0, 1.0);
            assert_eq!(stops.last().unwrap().1, 0xff00_0000 | bg);
            // 同色相无暗白突变，且位置与透明度严格单调递增。
            for pair in stops.windows(2) {
                let (p0, c0) = pair[0];
                let (p1, c1) = pair[1];
                assert!(p1 > p0, "停靠点位置应严格递增");
                assert_eq!(c0 & 0x00ff_ffff, bg, "融底停靠点必须严格复用工作区底色");
                assert_eq!(c1 & 0x00ff_ffff, bg, "融底停靠点必须严格复用工作区底色");
                let a0 = (c0 >> 24) as i32;
                let a1 = (c1 >> 24) as i32;
                assert!(a1 > a0, "融底透明度应严格单调递增");
                assert!(a1 - a0 <= 60, "相邻停靠点透明度跳变过大易出横带: {a0}->{a1}");
            }
            // 浅色模式按钮中心附近（y=0.89）保持柔和过渡（<72% 不透明），杜绝厚白带。
            if light {
                let at_btn = stops.iter().find(|(p, _)| (*p - 0.89).abs() < 0.01).unwrap();
                assert!((at_btn.1 >> 24) <= 0xb0, "浅色按钮背后不应压成厚白带");
            }
        }
    }
}
