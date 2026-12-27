// 以 Direct2D 绘制独立授权窗口的标题、液态玻璃来源卡片与安全提醒，测量与绘制共享同一份文字布局。
use super::*;
use windows_numerics::Vector2;

impl Canvas {
    pub(crate) unsafe fn web_button(
        &self,
        item: &DRAWITEMSTRUCT,
        dpi: u32,
        hover: bool,
    ) -> WinResult<()> {
        self.draw(item.hDC, item.rcItem, dpi, |w, h| {
            self.button(
                &text(item.hwndItem),
                rect(0., 0., w, h),
                false,
                hover,
                item.itemState.0,
            )
        })
    }

    pub(crate) unsafe fn web_title(&self, item: &DRAWITEMSTRUCT, dpi: u32) -> WinResult<()> {
        self.draw(item.hDC, item.rcItem, dpi, |w, h| {
            self.label(
                &text(item.hwndItem),
                rect(0., 0., w, h),
                17.,
                BOLD,
                (self.fg, 1.),
                LEFT,
                false,
            )
        })
    }

    pub(super) unsafe fn info_icon(&self, x: f32, cy: f32, ink: (u32, f32)) {
        self.glyph(&self.info, rect(x, cy - 8., 16., 16.), ink.0, ink.1);
    }

    unsafe fn glass_card(&self, r: Rect) -> WinResult<()> {
        let surface = crate::glass::standalone(self.light);
        let shape = self.contours.get(r, 16.)?;
        let rt: &ID2D1RenderTarget = &self.target;
        let gradient = |stops: &[(f32, u32)], vertical: bool| {
            let stops: Vec<_> = stops
                .iter()
                .map(|&(position, argb)| D2D1_GRADIENT_STOP {
                    position,
                    color: rgba(argb, (argb >> 24) as f32 / 255.),
                })
                .collect();
            let stops =
                rt.CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)?;
            rt.CreateLinearGradientBrush(
                &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                    startPoint: Vector2 {
                        X: r.left,
                        Y: r.top,
                    },
                    endPoint: Vector2 {
                        X: if vertical { r.left } else { r.right },
                        Y: r.bottom,
                    },
                },
                None,
                &stops,
            )
        };
        rt.FillGeometry(&shape, &gradient(&surface.face, true)?, None);
        rt.FillGeometry(&shape, &gradient(&surface.sheen, false)?, None);
        rt.DrawGeometry(&shape, &gradient(&surface.rim, false)?, 0.85, None);
        Ok(())
    }

    unsafe fn lines(
        &self,
        value: &str,
        width: f32,
        size: f32,
        weight: DWRITE_FONT_WEIGHT,
    ) -> WinResult<(IDWriteTextLayout, f32)> {
        let fmt = self.factory.CreateTextFormat(
            w!("Microsoft YaHei UI"),
            None,
            weight,
            DWRITE_FONT_STYLE_NORMAL,
            DWRITE_FONT_STRETCH_NORMAL,
            size,
            w!("zh-CN"),
        )?;
        fmt.SetWordWrapping(DWRITE_WORD_WRAPPING_CHARACTER)?;
        let layout = self.factory.CreateTextLayout(
            &value.encode_utf16().collect::<Vec<_>>(),
            &fmt,
            width.max(1.),
            4096.,
        )?;
        let mut metrics = DWRITE_TEXT_METRICS::default();
        layout.GetMetrics(&mut metrics)?;
        Ok((layout, metrics.height.ceil()))
    }

    pub(crate) unsafe fn web_card(
        &self,
        site: &str,
        notice: &str,
        width: f32,
        dpi: u32,
        draw: Option<&DRAWITEMSTRUCT>,
    ) -> WinResult<i32> {
        let (origin, oh) = self.lines(site, width - 58., 14., BOLD)?;
        let (warning, nh) = self.lines(notice, width - 58., 13., REGULAR)?;
        if let Some(item) = draw {
            self.draw(item.hDC, item.rcItem, dpi, |w, h| {
                self.glass_card(rect(1., 1., w - 2., h - 2.))?;
                let icon = glyphs::path(&self.target.GetFactory()?, self.icon_data)?;
                self.glyph(&icon, rect(16., 14., 16., 16.), self.fg, 0.92);
                self.brush.SetColor(&rgba(self.fg, 1.));
                self.target.DrawTextLayout(
                    Vector2 { X: 40., Y: 12. },
                    &origin,
                    &self.brush,
                    D2D1_DRAW_TEXT_OPTIONS_NONE,
                );
                self.info_icon(16., oh + 26., (self.fg, 0.82));
                self.brush.SetColor(&rgba(self.fg, 0.87));
                self.target.DrawTextLayout(
                    Vector2 {
                        X: 40.,
                        Y: oh + 18.,
                    },
                    &warning,
                    &self.brush,
                    D2D1_DRAW_TEXT_OPTIONS_NONE,
                );
                Ok(())
            })?;
        }
        Ok((oh + nh + 32.) as i32)
    }
}
