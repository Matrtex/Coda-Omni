// 歌手详情页电影级通顶通边肖像 Hero：双层自适应保人脸构图、柔焦两翼、羽化融底与三正圆操作钮。
use super::{
    super::badges::{artist_initial, estimate_text_width},
    shared::{argb_linear_gradient, platform_label, WORKSPACE_LEFT},
};
use crate::{
    interactions::Kind,
    model::{Action, Model},
    online::Shelf,
    paint::{rect, rgba, Font::*, Rect},
    shell::Cmd,
    view::Scene,
};
use std::mem::ManuallyDrop;
use windows::{
    core::{Interface, Result},
    Win32::Graphics::Direct2D::{Common::*, *},
};
use windows_numerics::{Matrix3x2, Vector2};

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
    /// 绘制全幅通顶通边歌手肖像 Hero，返回 Hero 底部绝对纵坐标。
    pub(super) fn artist_hero_banner(
        &mut self,
        m: &mut Model,
        item: &Shelf,
        y: f32,
    ) -> Result<f32> {
        let banner_w = (self.w - WORKSPACE_LEFT).max(320.);
        let hero_h = artist_hero_height(banner_w);
        // 传入的 y = 40 - scroll，歌手 Hero 无顶部 40px 边距，通顶紧贴工作区上沿。
        let hero_top = y - 40.;
        let hero_r = rect(WORKSPACE_LEFT, hero_top, banner_w, hero_h);
        if hero_r.bottom <= 0. || hero_r.top >= self.h {
            return Ok(hero_r.bottom);
        }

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
            Some(self.p.queue_remote_priority(&mut m.online, &portrait_url))
        };
        let has_portrait = portrait_key.is_some_and(|k| self.p.albums.bitmap(k, false).is_some());

        self.p.clip(hero_r);
        let draw_result = (|| -> Result<()> {
            // 1. 典雅碳蓝默认渐变底与无图首字水印。
            let base_grad = argb_linear_gradient(
                &self.p,
                Vector2 {
                    X: hero_r.left,
                    Y: hero_r.top,
                },
                Vector2 {
                    X: hero_r.right,
                    Y: hero_r.bottom,
                },
                [(0.0, 0xff191d28), (0.55, 0xff11131b), (1.0, 0xff0b0b0d)],
            )?;
            unsafe {
                self.p.dc.FillRectangle(&hero_r, &base_grad);
            }
            if !has_portrait {
                let initial = artist_initial(&item.name);
                self.p.text(
                    &initial,
                    rect(hero_r.left, hero_r.top - 36., banner_w, hero_h),
                    128.,
                    CenterBold,
                    0xffffff,
                    24. / 255.,
                )?;
            } else if let Some(bmp) = portrait_key.and_then(|k| self.p.albums.bitmap(k, false)) {
                self.draw_artist_portrait_layers(bmp, hero_r, banner_w, hero_h)?;
            }

            // 2. 克制电影级两侧径向暗角。
            self.draw_hero_vignette(hero_r, banner_w, hero_h)?;

            // 3. 底部无缝融底遮罩（深浅双色 1:1 复刻 ArtistHeroBottomFadeBrush）。
            let fade_stops: [(f32, u32); 6] = if m.light {
                [
                    (0.00, 0x0c000000),
                    (0.24, 0x00000000),
                    (0.58, 0x00000000),
                    (0.74, 0x48080a10),
                    (0.91, 0xe2fafafb),
                    (1.00, 0xfffafafb),
                ]
            } else {
                [
                    (0.00, 0x140b0b0d),
                    (0.24, 0x000b0b0d),
                    (0.58, 0x000b0b0d),
                    (0.74, 0x580b0b0d),
                    (0.90, 0xd40b0b0d),
                    (1.00, 0xff0b0b0d),
                ]
            };
            let fade_brush = argb_linear_gradient(
                &self.p,
                Vector2 {
                    X: hero_r.left,
                    Y: hero_r.top,
                },
                Vector2 {
                    X: hero_r.left,
                    Y: hero_r.bottom,
                },
                fade_stops,
            )?;
            unsafe {
                self.p.dc.FillRectangle(&hero_r, &fade_brush);
            }

            // 4. 居中底部视觉焦点：40px 艺名、平台微标签与三正圆操作钮。
            self.draw_hero_focal_controls(m, item, hero_r, banner_w)?;
            Ok(())
        })();
        self.p.unclip();
        draw_result?;

        // 5. 在退出 D2D 裁切栈后绘制左上角液态玻璃返回圆钮，避免与 GPU 玻璃 EndDraw 冲突。
        let back_r = rect(WORKSPACE_LEFT + 22., hero_top + 18., 34., 34.);
        self.back_pill_button(m, back_r)?;
        Ok(hero_r.bottom)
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

    fn draw_hero_focal_controls(
        &self,
        m: &mut Model,
        item: &Shelf,
        hero_r: Rect,
        banner_w: f32,
    ) -> Result<()> {
        let cx = hero_r.left + banner_w * 0.5;
        let btn_cy = hero_r.bottom - 18. - 26.;

        // 1. 40px 居中艺名与柔和托底投影。
        let title_w = (banner_w - 56.).clamp(160., 760.);
        let title_y = btn_cy - 26. - 12. - 21. - 6. - 50.;
        let title = if item.name.trim().is_empty() {
            "歌手"
        } else {
            item.name.trim()
        };
        let title_r = rect(cx - title_w * 0.5, title_y, title_w, 50.);
        self.p.text(
            title,
            Rect {
                top: title_r.top + 2.,
                bottom: title_r.bottom + 2.,
                ..title_r
            },
            40.,
            CenterBold,
            0x000000,
            0.42,
        )?;
        self.p
            .text(title, title_r, 40., CenterBold, 0xffffff, 250. / 255.)?;

        // 2. 来源平台微标签胶囊。
        let tag = platform_label(m, &item.source);
        let tag_w = (estimate_text_width(&tag, 11.) + 20.).clamp(42., 180.);
        let tag_r = rect(cx - tag_w * 0.5, title_r.bottom + 6., tag_w, 21.);
        self.p.fill(tag_r, 9., 0x10121a, 88. / 255.);
        self.p.edge(tag_r, 9., 0xffffff, 56. / 255.);
        self.p
            .text(&tag, tag_r, 11., Center, 0xffffff, 230. / 255.)?;

        let followed = m
            .shell
            .followed
            .contains(&(item.source.clone(), item.id.clone()));
        self.artist_buttons(m, cx, btn_cy, followed)
    }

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
}
