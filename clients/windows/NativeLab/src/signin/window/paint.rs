// 以 Direct2D 和 DirectWrite 绘制登录窗口，复用主程序矢量图标、24 DIP 连续圆角与控件绘制。
use super::*;
use crate::{
    glyphs,
    paint::{rect, rgba, squircle_path, transform, Contours, Rect},
};
use windows::Win32::{
    Graphics::{
        Direct2D::{Common::*, *},
        DirectWrite::*,
        Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM,
    },
    UI::Controls::{ODS_DISABLED, ODS_FOCUS, ODS_SELECTED},
};
use windows_numerics::Matrix3x2;

mod web;

pub(crate) struct Canvas {
    target: ID2D1DCRenderTarget,
    contours: Contours,
    brush: ID2D1SolidColorBrush,
    icon_data: &'static str,
    info: ID2D1PathGeometry,
    close: ID2D1PathGeometry,
    factory: IDWriteFactory,
    pub(super) bg: u32,
    fg: u32,
    field: u32,
    error: u32,
    pub(crate) light: bool,
}

impl Canvas {
    pub unsafe fn new(light: bool, icon: &'static str) -> WinResult<Self> {
        let d2d: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
        let target = d2d.CreateDCRenderTarget(&D2D1_RENDER_TARGET_PROPERTIES {
            r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_IGNORE,
            },
            ..Default::default()
        })?;
        target.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
        let find = |key| {
            glyphs::ICONS
                .iter()
                .find(|(k, _)| *k == key)
                .map(|(_, data)| *data)
                .ok_or_else(Error::empty)
        };
        let icon_data = find(icon)?;
        let (bg, fg, field, error) = if light {
            (0xfafafb, 0x141518, 0xffffff, 0xb71436)
        } else {
            (0x141518, 0xf4f5f8, 0x202126, 0xff8295)
        };
        Ok(Self {
            icon_data,
            info: glyphs::path(&d2d, find("info")?)?,
            close: glyphs::path(&d2d, find("close")?)?,
            contours: Contours::new(d2d),
            brush: target.CreateSolidColorBrush(&rgba(fg, 1.), None)?,
            factory: DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?,
            target,
            bg,
            fg,
            field,
            error,
            light,
        })
    }

    unsafe fn button(
        &self,
        label: &str,
        area: Rect,
        primary: bool,
        hover: bool,
        state: u32,
    ) -> WinResult<()> {
        let (w, h) = (area.right, area.bottom);
        let fg = self.fg;
        let selected = state & ODS_SELECTED.0 != 0;
        let focus = state & ODS_FOCUS.0 != 0;
        let disabled = state & ODS_DISABLED.0 != 0;
        let alpha = match (primary, selected, disabled) {
            (true, _, true) => 0.48,
            (true, true, _) => 0.77,
            (true, _, _) if hover => 0.9,
            (true, _, _) => 1.,
            (false, true, _) => 0.17,
            _ if hover => 0.12,
            _ => 0.07,
        };
        let r = rect(1., 1., w - 2., h - 2.);
        self.shape(r, h / 2., fg, alpha, 0.)?;
        if !primary {
            let edge_a = if self.light { 0.14 } else { 0.16 };
            self.shape(r, h / 2., fg, edge_a, 1.)?;
        }
        let ink = if primary { self.bg } else { fg };
        if focus {
            self.shape(rect(4., 4., w - 8., h - 8.), h / 2., ink, 0.65, 1.25)?;
        }
        self.label(
            label,
            area,
            13.5,
            if primary { BOLD } else { REGULAR },
            (ink, if disabled { 0.55 } else { 1. }),
            CENTER,
            false,
        )
    }

    pub unsafe fn brush(&self, dc: HDC, edit: bool) -> LRESULT {
        let rgb = |color: u32| COLORREF(color.swap_bytes() >> 8);
        let bg = rgb(if edit { self.field } else { self.bg });
        SetTextColor(dc, rgb(self.fg));
        SetBkColor(dc, bg);
        SetDCBrushColor(dc, bg);
        LRESULT(GetStockObject(DC_BRUSH).0 as isize)
    }

    unsafe fn draw(
        &self,
        dc: HDC,
        bounds: RECT,
        dpi: u32,
        content: impl FnOnce(f32, f32) -> WinResult<()>,
    ) -> WinResult<()> {
        self.target.BindDC(dc, &bounds)?;
        self.target.SetDpi(dpi as f32, dpi as f32);
        self.target.BeginDraw();
        self.target.Clear(Some(&rgba(self.bg, 1.)));
        let size = self.target.GetSize();
        let result = content(size.width, size.height);
        self.target.EndDraw(None, None)?;
        result
    }

    unsafe fn shape(&self, r: Rect, radius: f32, color: u32, a: f32, edge: f32) -> WinResult<()> {
        let geo = self.contours.get(r, radius)?;
        self.brush.SetColor(&rgba(color, a));
        if edge > 0. {
            self.target.DrawGeometry(&geo, &self.brush, edge, None);
        } else {
            self.target.FillGeometry(&geo, &self.brush, None);
        }
        Ok(())
    }

    unsafe fn glyph(&self, shape: &ID2D1PathGeometry, r: Rect, color: u32, alpha: f32) {
        self.brush.SetColor(&rgba(color, alpha));
        self.target
            .SetTransform(&transform((r.right - r.left) / 24., r.left, r.top));
        self.target.FillGeometry(shape, &self.brush, None);
        self.target.SetTransform(&Matrix3x2::identity());
    }

    #[allow(clippy::too_many_arguments)]
    unsafe fn label_on(
        &self,
        rt: &ID2D1RenderTarget,
        brush: &ID2D1SolidColorBrush,
        value: &str,
        r: Rect,
        size: f32,
        weight: DWRITE_FONT_WEIGHT,
        ink: (u32, f32),
        align: DWRITE_TEXT_ALIGNMENT,
        wrap: bool,
    ) -> WinResult<()> {
        let fmt = self.factory.CreateTextFormat(
            w!("Microsoft YaHei UI"),
            None,
            weight,
            DWRITE_FONT_STYLE_NORMAL,
            DWRITE_FONT_STRETCH_NORMAL,
            size,
            w!("zh-CN"),
        )?;
        fmt.SetWordWrapping(if wrap {
            DWRITE_WORD_WRAPPING_WRAP
        } else {
            DWRITE_WORD_WRAPPING_NO_WRAP
        })?;
        fmt.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
        fmt.SetTextAlignment(align)?;
        let sign = self.factory.CreateEllipsisTrimmingSign(&fmt)?;
        fmt.SetTrimming(
            &DWRITE_TRIMMING {
                granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                ..Default::default()
            },
            &sign,
        )?;
        brush.SetColor(&rgba(ink.0, ink.1));
        rt.DrawText(
            &value.encode_utf16().collect::<Vec<_>>(),
            &fmt,
            &r,
            brush,
            D2D1_DRAW_TEXT_OPTIONS_CLIP,
            DWRITE_MEASURING_MODE_NATURAL,
        );
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    unsafe fn label(
        &self,
        value: &str,
        r: Rect,
        size: f32,
        weight: DWRITE_FONT_WEIGHT,
        ink: (u32, f32),
        align: DWRITE_TEXT_ALIGNMENT,
        wrap: bool,
    ) -> WinResult<()> {
        self.label_on(&self.target, &self.brush, value, r, size, weight, ink, align, wrap)
    }
}

const LEFT: DWRITE_TEXT_ALIGNMENT = DWRITE_TEXT_ALIGNMENT_LEADING;
const CENTER: DWRITE_TEXT_ALIGNMENT = DWRITE_TEXT_ALIGNMENT_CENTER;
const RIGHT: DWRITE_TEXT_ALIGNMENT = DWRITE_TEXT_ALIGNMENT_TRAILING;
const REGULAR: DWRITE_FONT_WEIGHT = DWRITE_FONT_WEIGHT_NORMAL;
const BOLD: DWRITE_FONT_WEIGHT = DWRITE_FONT_WEIGHT_SEMI_BOLD;

impl View {
    pub unsafe fn repaint_chrome(&self, _hwnd: HWND) {
        let chrome = self.chrome.borrow();
        let Some(surface) = chrome.as_ref() else {
            return;
        };
        let focus = GetDlgCtrlID(GetFocus());
        let _ = surface.render(self.canvas.bg, self.canvas.light, |rt, factory, card| {
            self.draw_card_content(rt, factory, card.left, card.top, focus)
        });
    }

    pub unsafe fn draw_body(&self, hwnd: HWND, dc: HDC) -> WinResult<()> {
        let mut area = RECT::default();
        GetClientRect(hwnd, &mut area)?;
        let focus = GetDlgCtrlID(GetFocus());
        let off = self.inset() as f32;
        self.canvas.draw(dc, area, self.dpi.get(), |_, _| {
            let factory = self.canvas.target.GetFactory()?;
            self.draw_card_content(&self.canvas.target, &factory, off, off, focus)
        })
    }

    unsafe fn draw_card_content(
        &self,
        rt: &ID2D1RenderTarget,
        factory: &ID2D1Factory,
        ox: f32,
        oy: f32,
        focus: i32,
    ) -> WinResult<()> {
        let c = &self.canvas;
        let fg = c.fg;
        let brush = rt.CreateSolidColorBrush(&rgba(fg, 1.), None)?;
        let shift = |x, y, w, h| rect(ox + x, oy + y, w, h);
        let fill_sq = |r, radius, color, a| -> WinResult<()> {
            let geo = squircle_path(factory, r, radius)?;
            brush.SetColor(&rgba(color, a));
            rt.FillGeometry(&geo, &brush, None);
            Ok(())
        };
        let stroke_sq = |r, radius, color, a, width| -> WinResult<()> {
            let geo = squircle_path(factory, r, radius)?;
            brush.SetColor(&rgba(color, a));
            rt.DrawGeometry(&geo, &brush, width, None);
            Ok(())
        };
        fill_sq(shift(24., 19., 46., 46.), 15., fg, 0.065)?;
        let icon = glyphs::path(factory, c.icon_data)?;
        brush.SetColor(&rgba(fg, 0.9));
        rt.SetTransform(&transform(1., ox + 35., oy + 30.));
        rt.FillGeometry(&icon, &brush, None);
        rt.SetTransform(&Matrix3x2::identity());

        c.label_on(
            rt,
            &brush,
            &self.name,
            shift(82., 15., 208., 30.),
            20.,
            BOLD,
            (fg, 1.),
            LEFT,
            false,
        )?;
        fill_sq(shift(298., 18., 78., 25.), 12.5, fg, 0.065)?;
        c.label_on(
            rt,
            &brush,
            self.layout.title,
            shift(298., 18., 78., 25.),
            12.,
            BOLD,
            (fg, 0.85),
            CENTER,
            false,
        )?;
        if let Some((source, plugin)) = self.identity.split_once('\n') {
            c.label_on(
                rt,
                &brush,
                source,
                shift(82., 46., 132., 21.),
                12.,
                REGULAR,
                (fg, 0.67),
                LEFT,
                false,
            )?;
            fill_sq(shift(222., 50., 1., 13.), 0., fg, 0.18)?;
            c.label_on(
                rt,
                &brush,
                plugin,
                shift(234., 46., 146., 21.),
                12.,
                REGULAR,
                (fg, 0.67),
                LEFT,
                false,
            )?;
        } else {
            c.label_on(
                rt,
                &brush,
                &self.identity,
                shift(82., 46., 296., 21.),
                12.,
                REGULAR,
                (fg, 0.67),
                LEFT,
                false,
            )?;
        }
        fill_sq(shift(24., 83., 392., 1.), 0., fg, 0.09)?;
        for field in self.layout.controls.iter().filter(|f| f.edit()) {
            let Some([x, y, w, h]) = self.effective_area(field).map(|a| a.map(|p| p as f32)) else {
                continue;
            };
            let r = shift(x, y, w, h);
            fill_sq(r, 12., c.field, 1.)?;
            let (color, alpha, stroke) = if self.invalid.get() == field.id {
                (c.error, 0.9, 1.5)
            } else if focus == field.id {
                (fg, 0.78, 1.5)
            } else {
                (fg, 0.15, 1.)
            };
            stroke_sq(r, 12., color, alpha, stroke)?;
        }
        Ok(())
    }

    pub unsafe fn draw_item(&self, item: &DRAWITEMSTRUCT) -> WinResult<()> {
        let id = item.CtlID as i32;
        let selected = item.itemState.0 & ODS_SELECTED.0 != 0;
        let focus = item.itemState.0 & ODS_FOCUS.0 != 0;
        let disabled = item.itemState.0 & ODS_DISABLED.0 != 0;
        let c = &self.canvas;
        let fg = c.fg;
        let label = if id == LIST {
            self.accounts
                .get(item.itemID as usize)
                .cloned()
                .unwrap_or_default()
        } else {
            text(item.hwndItem)
        };
        c.draw(item.hDC, item.rcItem, self.dpi.get(), |w, h| {
            let area = rect(0., 0., w, h);
            match id {
                CLOSE_BTN => {
                    let hover = self.hovered.get() == item.hwndItem;
                    let a = if selected {
                        0.16
                    } else if hover {
                        0.10
                    } else {
                        0.05
                    };
                    c.shape(rect(1., 1., w - 2., h - 2.), h / 2., fg, a, 0.)?;
                    c.glyph(
                        &c.close,
                        rect(w * 0.5 - 6., h * 0.5 - 6., 12., 12.),
                        fg,
                        if hover { 0.95 } else { 0.68 },
                    );
                    Ok(())
                }
                NOTICE | PASSWORD_WARNING => {
                    let ink = if id == PASSWORD_WARNING || self.invalid.get() == 0 {
                        (fg, 0.78)
                    } else {
                        (c.error, 1.)
                    };
                    if id == NOTICE {
                        c.info_icon(0., h * 0.5, ink);
                    }
                    c.label(
                        &label,
                        rect(22., 0., w - 22., h),
                        12.,
                        REGULAR,
                        ink,
                        LEFT,
                        id == NOTICE && self.layout.notice_tall,
                    )
                }
                PREFIX => {
                    c.shape(area, 12., fg, 0.055, 0.)?;
                    c.label(&label, area, 15., REGULAR, (fg, 0.72), CENTER, false)
                }
                LIST => {
                    let row = rect(1., 3., w - 2., h - 6.);
                    c.shape(row, 12., fg, if selected { 0.105 } else { 0.04 }, 0.)?;
                    if focus {
                        c.shape(row, 12., fg, 0.58, 1.5)?;
                    }
                    let circle = rect(15., h / 2. - 8., 16., 16.);
                    c.shape(circle, 8., fg, if selected { 1. } else { 0.4 }, 1.5)?;
                    if selected {
                        c.shape(rect(19., h / 2. - 4., 8., 8.), 4., fg, 1., 0.)?;
                    }
                    let (name, suffix) = label.rsplit_once("  ·  ").unwrap_or((&label, ""));
                    c.label(
                        if name.trim().is_empty() {
                            "本机账号"
                        } else {
                            name
                        },
                        rect(43., 0., w - 159., h),
                        14.,
                        BOLD,
                        (fg, 0.94),
                        LEFT,
                        false,
                    )?;
                    c.label(
                        suffix,
                        rect(w - 112., 0., 96., h),
                        12.5,
                        REGULAR,
                        (fg, 0.68),
                        RIGHT,
                        false,
                    )
                }
                SUBMIT | CANCEL | SEND | PASTE | OPEN_WEB => {
                    let primary = id == SUBMIT;
                    let hover = self.hovered.get() == item.hwndItem && !disabled;
                    c.button(&label, area, primary, hover, item.itemState.0)
                }
                _ => c.label(&label, area, 13., BOLD, (fg, 0.92), LEFT, false),
            }
        })
    }
}
