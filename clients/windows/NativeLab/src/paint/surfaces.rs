// 沿用原版卡片内描边和音量浮层画刷，避免对播放条做第二次背景折射。
use super::*;
use std::cell::OnceCell;

type Gradient = ID2D1LinearGradientBrush;
pub(super) struct Brushes {
    card: OnceCell<Gradient>,
    thumb: OnceCell<Gradient>,
    artist_shadow: OnceCell<ID2D1RadialGradientBrush>,
    likes: OnceCell<(Gradient, ID2D1PathGeometry)>,
    rim: [OnceCell<Gradient>; 2],
    hud: [OnceCell<Gradient>; 2],
    scroll_fade: [OnceCell<Gradient>; 2],
}

fn gradient<const N: usize>(dc: &ID2D1DeviceContext, colors: [(f32, u32); N]) -> Result<Gradient> {
    let values = colors.map(|(position, argb)| D2D1_GRADIENT_STOP {
        position,
        color: rgba(argb & 0xffffff, (argb >> 24) as f32 / 255.),
    });
    unsafe {
        let rt: &ID2D1RenderTarget = dc;
        let stops =
            rt.CreateGradientStopCollection(&values, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)?;
        dc.CreateLinearGradientBrush(
            &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                startPoint: Vector2 { X: 0., Y: 0. },
                endPoint: Vector2 { X: 1., Y: 1. },
            },
            None,
            &stops,
        )
    }
}

impl Brushes {
    pub(super) fn new() -> Self {
        Self {
            artist_shadow: OnceCell::new(),
            likes: OnceCell::new(),
            card: OnceCell::new(),
            thumb: OnceCell::new(),
            rim: [OnceCell::new(), OnceCell::new()],
            hud: [OnceCell::new(), OnceCell::new()],
            scroll_fade: [OnceCell::new(), OnceCell::new()],
        }
    }

    fn card(&self, dc: &ID2D1DeviceContext) -> Result<&Gradient> {
        if let Some(b) = self.card.get() {
            return Ok(b);
        }
        let b = gradient(dc, [(0., 0x12ffffff), (0.5, 0x06ffffff), (1., 0x0bffffff)])?;
        let _ = self.card.set(b);
        Ok(self.card.get().expect("card brush initialized"))
    }

    fn rim_brush(&self, dc: &ID2D1DeviceContext, light: bool) -> Result<&Gradient> {
        let slot = &self.rim[usize::from(light)];
        if let Some(b) = slot.get() {
            return Ok(b);
        }
        let b = gradient(dc, crate::glass::standalone(light).rim)?;
        let _ = slot.set(b);
        Ok(slot.get().expect("rim brush initialized"))
    }

    fn hud_brush(&self, dc: &ID2D1DeviceContext, light: bool) -> Result<&Gradient> {
        let slot = &self.hud[usize::from(light)];
        if let Some(b) = slot.get() {
            return Ok(b);
        }
        let b = gradient(dc, crate::glass::standalone(light).face)?;
        let _ = slot.set(b);
        Ok(slot.get().expect("hud brush initialized"))
    }

    fn scroll_fade_brush(&self, dc: &ID2D1DeviceContext, light: bool) -> Result<&Gradient> {
        let slot = &self.scroll_fade[usize::from(light)];
        if let Some(b) = slot.get() {
            return Ok(b);
        }
        let stops = if light {
            [
                (0., 0xfffafafb),
                (0.54, 0xf6fafafb),
                (0.78, 0xaafafafb),
                (1., 0x00fafafb),
            ]
        } else {
            [
                (0., 0xff0b0b0d),
                (0.54, 0xf60b0b0d),
                (0.78, 0xaa0b0b0d),
                (1., 0x000b0b0d),
            ]
        };
        let b = gradient(dc, stops)?;
        let _ = slot.set(b);
        Ok(slot.get().expect("scroll_fade brush initialized"))
    }

    fn likes_assets(&self, dc: &ID2D1DeviceContext) -> Result<&(Gradient, ID2D1PathGeometry)> {
        if let Some(pair) = self.likes.get() {
            return Ok(pair);
        }
        let grad = gradient(dc, [(0., 0xff2c1c26), (0.55, 0xff441827), (1., 0xff1b1922)])?;
        let heart = crate::glyphs::path(
            &unsafe { dc.GetFactory()? },
            "M 12,20.2 C 12,20.2 4.2,15.2 4.2,9.5 C 4.2,6.5 6.5,4.3 9.2,4.3 C 10.8,4.3 12,5.4 12,5.4 C 12,5.4 13.2,4.3 14.8,4.3 C 17.5,4.3 19.8,6.5 19.8,9.5 C 19.8,15.2 12,20.2 12,20.2 Z",
        )?;
        let _ = self.likes.set((grad, heart));
        Ok(self.likes.get().expect("likes assets initialized"))
    }

    fn artist_shadow_brush(&self, dc: &ID2D1DeviceContext) -> Result<&ID2D1RadialGradientBrush> {
        if let Some(b) = self.artist_shadow.get() {
            return Ok(b);
        }
        let b = artist_shadow(dc)?;
        let _ = self.artist_shadow.set(b);
        Ok(self.artist_shadow.get().expect("artist shadow initialized"))
    }
}

// WPF 的描边路径向内收半个线宽，渐变端点随当前控件尺寸变化。
impl Paint {
    pub(crate) fn switch_thumb(&self, x: f32, y: f32) -> Result<()> {
        let slot = &self.surfaces.thumb;
        if slot.get().is_none() {
            let _ = slot.set(gradient(
                &self.dc,
                [(0., 0xffffffff), (0.58, 0xfffbfbfd), (1., 0xffd8dae0)],
            )?);
        }
        let brush = slot.get().expect("thumb brush initialized");
        unsafe {
            brush.SetStartPoint(Vector2 { X: x, Y: y - 9. });
            brush.SetEndPoint(Vector2 { X: x, Y: y + 9. });
            self.dc.FillEllipse(
                &D2D1_ELLIPSE {
                    point: Vector2 { X: x, Y: y },
                    radiusX: 9.,
                    radiusY: 9.,
                },
                brush,
            );
        }
        Ok(())
    }

    fn rim(&self, r: Rect, radius: f32, width: f32, brush: &Gradient) -> Result<()> {
        let d = width * 0.5;
        let inner = Rect {
            left: r.left + d,
            top: r.top + d,
            right: r.right - d,
            bottom: r.bottom - d,
        };
        if inner.left >= inner.right || inner.top >= inner.bottom {
            return Ok(());
        }
        let path = self.squircle(inner, (radius - d).max(0.))?;
        unsafe {
            brush.SetStartPoint(Vector2 {
                X: inner.left,
                Y: inner.top,
            });
            brush.SetEndPoint(Vector2 {
                X: inner.right,
                Y: inner.bottom,
            });
            self.dc.DrawGeometry(&path, brush, width, None);
        }
        Ok(())
    }

    pub fn scroll_fade(&self, r: Rect, light: bool, opacity: f32) -> Result<()> {
        let opacity = opacity.clamp(0., 1.);
        if opacity <= 0.001 || r.right <= r.left || r.bottom <= r.top {
            return Ok(());
        }
        let brush = self.surfaces.scroll_fade_brush(&self.dc, light)?;
        unsafe {
            brush.SetOpacity(opacity);
            brush.SetStartPoint(Vector2 {
                X: r.left,
                Y: r.top,
            });
            brush.SetEndPoint(Vector2 {
                X: r.left,
                Y: r.bottom,
            });
            self.dc.FillRectangle(&r, brush);
        }
        Ok(())
    }

    /// 沉浸式详情页顶缘自定义主色滚动羽化，确保滚动时顶栏平滑融入封面主色画布而非回落纯黑白。
    pub fn scroll_fade_color(&self, r: Rect, base_rgb: u32, opacity: f32) -> Result<()> {
        let opacity = opacity.clamp(0., 1.);
        if opacity <= 0.001 || r.right <= r.left || r.bottom <= r.top {
            return Ok(());
        }
        let rgb = base_rgb & 0x00ff_ffff;
        let stops = [
            (0.00, 0xff00_0000 | rgb),
            (0.54, 0xf600_0000 | rgb),
            (0.78, 0xaa00_0000 | rgb),
            (1.00, rgb),
        ];
        let brush = gradient(&self.dc, stops)?;
        unsafe {
            brush.SetOpacity(opacity);
            brush.SetStartPoint(Vector2 {
                X: r.left,
                Y: r.top,
            });
            brush.SetEndPoint(Vector2 {
                X: r.left,
                Y: r.bottom,
            });
            self.dc.FillRectangle(&r, &brush);
        }
        Ok(())
    }

    pub fn water(&self, r: Rect, radius: f32, light: bool, width: f32) -> Result<()> {
        if light {
            self.fill(r, radius, 0xf2f3f6, 1.);
            Ok(())
        } else {
            self.fill(r, radius, 0x16161a, 216. / 255.);
            self.rim(r, radius, width, self.surfaces.card(&self.dc)?)
        }
    }

    pub fn volume_insert(&self, r: Rect, light: bool) -> Result<()> {
        let (col, a) = if light {
            (0xf5f8fc, 242.)
        } else {
            (0x14161f, 204.)
        };
        self.fill(r, 18., col, a / 255.);
        self.rim(r, 18., 0.8, self.surfaces.rim_brush(&self.dc, light)?)
    }

    pub fn volume_bubble(&self, r: Rect, light: bool) -> Result<()> {
        let brush = self.surfaces.hud_brush(&self.dc, light)?;
        let path = self.squircle(r, 8.)?;
        unsafe {
            brush.SetStartPoint(Vector2 {
                X: r.left,
                Y: r.top,
            });
            brush.SetEndPoint(Vector2 {
                X: r.left,
                Y: r.bottom,
            });
            self.dc.FillGeometry(&path, brush, None);
        }
        self.rim(r, 8., 0.7, self.surfaces.rim_brush(&self.dc, light)?)
    }
}

#[test]
fn source_materials_distinguish_live_lenses_from_embedded_controls() {
    let theme = include_str!("../../../CodaOmni.Windows/Styles/CodaTheme.xaml");
    let bar = include_str!("../../../CodaOmni.Windows/Views/Shell/FloatingPlayerBarView.xaml.cs");
    let controls = include_str!("../../../CodaOmni.Windows/Styles/CodaButtons.xaml");
    let home = include_str!("../../../CodaOmni.Windows/Views/Pages/HomePageView.xaml");
    let edge = theme
        .split("x:Key=\"LiquidGlassEdgeBrush\"")
        .nth(1)
        .unwrap()
        .split("</LinearGradientBrush>")
        .next()
        .unwrap();
    for color in ["#12FFFFFF", "#06FFFFFF", "#0BFFFFFF"] {
        assert!(edge.contains(color));
    }
    assert!(theme.contains("#D816161A"));
    assert!(bar.contains("0xCC, 0x14, 0x16, 0x1F"));
    assert!(bar.contains("0xF2, 0xF5, 0xF8, 0xFC"));
    assert!(bar.contains("VolumeHudPill.Background = spec.StandaloneFaceBrush"));
    assert!(bar.contains("BarGlass.SyncBackdrop"));
    assert!(home.contains(
        "Style=\"{StaticResource GlassPillButtonStyle}\" Click=\"OnOpenPlatformsClick\""
    ));
    let style = controls
        .split("x:Key=\"GlassPillButtonStyle\"")
        .nth(1)
        .unwrap()
        .split("</Style>")
        .next()
        .unwrap();
    assert!(
        style.contains("CornerRadius=\"16\" Variant=\"Pill\"") && !style.contains("BackdropSource")
    );
}

impl Paint {
    pub(crate) fn liked_cover(&self, r: Rect) -> Result<()> {
        let (brush, heart) = self.surfaces.likes_assets(&self.dc)?;
        let path = self.squircle(r, 18.)?;
        let k = 56. / 15.9;
        let pos = transform(
            k,
            (r.left + r.right) * 0.5 - 12. * k,
            (r.top + r.bottom) * 0.5 - 12.25 * k,
        );
        unsafe {
            brush.SetStartPoint(Vector2 {
                X: r.left,
                Y: r.top,
            });
            brush.SetEndPoint(Vector2 {
                X: r.right,
                Y: r.bottom,
            });
            self.dc.FillGeometry(&path, brush, None);
            let white = self.dc.CreateSolidColorBrush(&rgba(0xffffff, 1.), None)?;
            let mut old = Matrix3x2::default();
            self.dc.GetTransform(&mut old);
            self.dc.SetTransform(&(pos * old));
            self.dc.FillGeometry(heart, &white, None);
            self.dc.SetTransform(&old);
        }
        Ok(())
    }
}

// 对应原版 52 DIP 圆的投影。按半径缓存柔和衰减，缩放时只更新画刷中心和半径。
fn artist_shadow(dc: &ID2D1DeviceContext) -> Result<ID2D1RadialGradientBrush> {
    let stops = [
        (0., 87.),
        (12., 83.),
        (18., 72.),
        (22., 54.),
        (24., 43.),
        (26., 34.),
        (28., 24.),
        (30., 17.),
        (32., 10.),
        (34., 6.),
        (36., 3.),
        (40., 0.),
    ]
    .map(|(r, a)| D2D1_GRADIENT_STOP {
        position: r / 40.,
        color: rgba(0, a / 255.),
    });
    unsafe {
        let rt: &ID2D1RenderTarget = dc;
        let coll =
            rt.CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)?;
        dc.CreateRadialGradientBrush(
            &D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES {
                radiusX: 40.,
                radiusY: 40.,
                ..Default::default()
            },
            None,
            &coll,
        )
    }
}

impl Paint {
    pub(crate) fn artist_icon(
        &self,
        glyph: &str,
        frame: Rect,
        size: f32,
        color: D2D1_COLOR_F,
    ) -> Result<()> {
        self.icons.draw(&self.dc, glyph, frame, size, color, true)?;
        Ok(())
    }

    pub(crate) fn artist_disc(&self, face: Rect, color: D2D1_COLOR_F, primary: bool) {
        let center = Vector2 {
            X: (face.left + face.right) * 0.5,
            Y: (face.top + face.bottom) * 0.5,
        };
        let radius = (face.right - face.left) * 0.5;
        let border = if primary { 0. } else { 0.85 * radius / 18. };
        let inner = radius - border * 0.5;
        let disc = D2D1_ELLIPSE {
            point: center,
            radiusX: inner,
            radiusY: inner,
        };
        unsafe {
            if primary {
                let s = radius / 26.;
                let d = 4. * std::f32::consts::FRAC_1_SQRT_2 * s;
                let point = Vector2 {
                    X: center.X + d,
                    Y: center.Y + d,
                };
                if let Ok(brush) = self.surfaces.artist_shadow_brush(&self.dc) {
                    brush.SetCenter(point);
                    brush.SetRadiusX(40. * s);
                    brush.SetRadiusY(40. * s);
                    self.dc.FillEllipse(
                        &D2D1_ELLIPSE {
                            point,
                            radiusX: 40. * s,
                            radiusY: 40. * s,
                        },
                        brush,
                    );
                }
            }
            self.brush.SetColor(&color);
            self.dc.FillEllipse(&disc, &self.brush);
            if !primary {
                self.brush.SetColor(&rgba(0xffffff, 72. / 255.));
                self.dc.DrawEllipse(&disc, &self.brush, border, None);
            }
        }
    }
}
