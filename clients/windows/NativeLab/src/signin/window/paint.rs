// 以 Direct2D 和 DirectWrite 绘制登录窗口，复用主程序矢量图标和连续圆角。
use super::*;
use crate::{
    glyphs,
    paint::{rect, rgba, transform, Contours, Rect},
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

pub(super) struct Canvas {
    target: ID2D1DCRenderTarget,
    contours: Contours,
    brush: ID2D1SolidColorBrush,
    icon: ID2D1PathGeometry,
    info: ID2D1PathGeometry,
    factory: IDWriteFactory,
    bg: u32,
    fg: u32,
    field: u32,
    error: u32,
}

impl Canvas {
    pub unsafe fn new(light: bool, icon: &str) -> WinResult<Self> {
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
        let path = |key| {
            let (_, data) = glyphs::ICONS
                .iter()
                .find(|(k, _)| *k == key)
                .ok_or_else(Error::empty)?;
            glyphs::path(&d2d, data)
        };
        let (bg, fg, field, error) = if light {
            (0xfafafb, 0x141518, 0xffffff, 0xb71436)
        } else {
            (0x141518, 0xf4f5f8, 0x202126, 0xff8295)
        };
        Ok(Self {
            icon: path(icon)?,
            info: path("info")?,
            contours: Contours::new(d2d),
            brush: target.CreateSolidColorBrush(&rgba(fg, 1.), None)?,
            factory: DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?,
            target,
            bg,
            fg,
            field,
            error,
        })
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

    unsafe fn label(
        &self,
        value: &str,
        r: Rect,
        size: f32,
        weight: DWRITE_FONT_WEIGHT,
        ink: (u32, f32),
        align: DWRITE_TEXT_ALIGNMENT,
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
        fmt.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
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
        self.brush.SetColor(&rgba(ink.0, ink.1));
        self.target.DrawText(
            &value.encode_utf16().collect::<Vec<_>>(),
            &fmt,
            &r,
            &self.brush,
            D2D1_DRAW_TEXT_OPTIONS_CLIP,
            DWRITE_MEASURING_MODE_NATURAL,
        );
        Ok(())
    }
}

const LEFT: DWRITE_TEXT_ALIGNMENT = DWRITE_TEXT_ALIGNMENT_LEADING;
const CENTER: DWRITE_TEXT_ALIGNMENT = DWRITE_TEXT_ALIGNMENT_CENTER;
const RIGHT: DWRITE_TEXT_ALIGNMENT = DWRITE_TEXT_ALIGNMENT_TRAILING;
const REGULAR: DWRITE_FONT_WEIGHT = DWRITE_FONT_WEIGHT_NORMAL;
const BOLD: DWRITE_FONT_WEIGHT = DWRITE_FONT_WEIGHT_SEMI_BOLD;

impl View {
    pub unsafe fn draw_body(&self, hwnd: HWND, dc: HDC) -> WinResult<()> {
        let mut area = RECT::default();
        GetClientRect(hwnd, &mut area)?;
        let c = &self.canvas;
        let fg = c.fg;
        let focus = GetDlgCtrlID(GetFocus());
        c.draw(dc, area, self.dpi.get(), |_, _| {
            c.shape(rect(24., 19., 46., 46.), 15., fg, 0.065, 0.)?;
            c.glyph(&c.icon, rect(35., 30., 24., 24.), fg, 0.9);
            c.label(
                &self.name,
                rect(82., 15., 244., 30.),
                20.,
                BOLD,
                (fg, 1.),
                LEFT,
            )?;
            c.shape(rect(336., 18., 80., 25.), 12.5, fg, 0.065, 0.)?;
            c.label(
                self.layout.title,
                rect(336., 18., 80., 25.),
                12.,
                BOLD,
                (fg, 0.85),
                CENTER,
            )?;
            if let Some((source, plugin)) = self.identity.split_once('\n') {
                c.label(
                    source,
                    rect(82., 46., 146., 21.),
                    12.,
                    REGULAR,
                    (fg, 0.67),
                    LEFT,
                )?;
                c.shape(rect(238., 50., 1., 13.), 0., fg, 0.18, 0.)?;
                c.label(
                    plugin,
                    rect(250., 46., 166., 21.),
                    12.,
                    REGULAR,
                    (fg, 0.67),
                    LEFT,
                )?;
            } else {
                c.label(
                    &self.identity,
                    rect(82., 46., 334., 21.),
                    12.,
                    REGULAR,
                    (fg, 0.67),
                    LEFT,
                )?;
            }
            c.shape(rect(24., 83., 392., 1.), 0., fg, 0.09, 0.)?;
            for field in self.layout.controls.iter().filter(|f| f.edit()) {
                let [x, y, w, h] = field.area.map(|p| p as f32);
                let r = rect(x, y, w, h);
                c.shape(r, 12., c.field, 1., 0.)?;
                let (color, alpha, stroke) = if self.invalid.get() == field.id {
                    (c.error, 0.9, 1.5)
                } else if focus == field.id {
                    (fg, 0.78, 1.5)
                } else {
                    (fg, 0.15, 1.)
                };
                c.shape(r, 12., color, alpha, stroke)?;
            }
            Ok(())
        })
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
                NOTICE => {
                    let ink = if self.invalid.get() == 0 {
                        (fg, 0.69)
                    } else {
                        (c.error, 1.)
                    };
                    c.glyph(&c.info, rect(0., 4., 16., 16.), ink.0, ink.1);
                    c.label(&label, rect(22., 0., w - 22., h), 12.5, REGULAR, ink, LEFT)
                }
                PREFIX => {
                    c.shape(area, 12., fg, 0.055, 0.)?;
                    c.label(&label, area, 15., REGULAR, (fg, 0.72), CENTER)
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
                    )?;
                    c.label(
                        suffix,
                        rect(w - 112., 0., 96., h),
                        12.5,
                        REGULAR,
                        (fg, 0.68),
                        RIGHT,
                    )
                }
                SUBMIT | CANCEL | SEND | PASTE => {
                    let primary = id == SUBMIT;
                    let hover = self.hovered.get() == item.hwndItem && !disabled;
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
                    c.shape(r, h / 2., fg, alpha, 0.)?;
                    let ink = if primary { c.bg } else { fg };
                    if focus {
                        c.shape(rect(4., 4., w - 8., h - 8.), h / 2., ink, 0.65, 1.25)?;
                    }
                    c.label(
                        &label,
                        area,
                        13.5,
                        if primary { BOLD } else { REGULAR },
                        (ink, if disabled { 0.55 } else { 1. }),
                        CENTER,
                    )
                }
                _ => c.label(&label, area, 13., BOLD, (fg, 0.88), LEFT),
            }
        })
    }
}
