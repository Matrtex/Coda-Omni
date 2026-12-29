// 字形级矢量轮廓提取与艺术变形引擎：将 DirectWrite 真实字形轮廓离散为顶点并实施撕裂、做旧、斜切、液态波浪与透视雕刻。
use super::{
    catalog::{GlyphDeform, WordmarkTemplateSpec},
    fonts::PosterFontBank,
    mood::fnv1a64,
};
use crate::paint::Rect;
use std::cell::RefCell;
use windows::{
    core::Result,
    Win32::Graphics::{
        Direct2D::{Common::*, *},
        DirectWrite::*,
    },
};
use windows_numerics::Vector2;

/// 单条闭合矢量轮廓（浮点折线顶点列表）。
#[derive(Clone, Debug)]
pub struct Contour {
    pub points: Vec<[f32; 2]>,
    pub closed: bool,
}

/// 已提取并可施以任意艺术变形的完整字形轮廓集合及其边界框。
#[derive(Clone, Debug)]
pub struct SculptedGlyphs {
    pub contours: Vec<Contour>,
    pub bounds: Rect,
}

/// 单个字符的排版测量与轮廓提取单元。
#[derive(Clone, Debug)]
pub struct MeasuredGlyph {
    pub ch: char,
    pub advance: f32,
    pub contours: Vec<Contour>,
}

/// DirectWrite 轮廓接收器：把直线与三次贝塞尔曲线自适应细分展平为可控矢量折线，供后续纯 Rust 艺术变形使用。
#[windows_core::implement(ID2D1SimplifiedGeometrySink)]
struct OutlineCollector {
    contours: RefCell<Vec<Contour>>,
    current: RefCell<Vec<[f32; 2]>>,
}

impl OutlineCollector {
    fn new() -> Self {
        Self {
            contours: RefCell::new(Vec::new()),
            current: RefCell::new(Vec::new()),
        }
    }

    fn take_contours(&self) -> Vec<Contour> {
        std::mem::take(&mut *self.contours.borrow_mut())
    }
}

impl ID2D1SimplifiedGeometrySink_Impl for OutlineCollector_Impl {
    fn SetFillMode(&self, _fillmode: D2D1_FILL_MODE) {}
    fn SetSegmentFlags(&self, _vertexflags: D2D1_PATH_SEGMENT) {}

    fn BeginFigure(&self, startpoint: &Vector2, _figurebegin: D2D1_FIGURE_BEGIN) {
        let mut cur = self.current.borrow_mut();
        cur.clear();
        cur.push([startpoint.X, startpoint.Y]);
    }

    fn AddLines(&self, points: *const Vector2, pointscount: u32) {
        if points.is_null() || pointscount == 0 {
            return;
        }
        let slice = unsafe { std::slice::from_raw_parts(points, pointscount as usize) };
        let mut cur = self.current.borrow_mut();
        for p in slice {
            cur.push([p.X, p.Y]);
        }
    }

    fn AddBeziers(&self, beziers: *const D2D1_BEZIER_SEGMENT, bezierscount: u32) {
        if beziers.is_null() || bezierscount == 0 {
            return;
        }
        let slice = unsafe { std::slice::from_raw_parts(beziers, bezierscount as usize) };
        let mut cur = self.current.borrow_mut();
        for seg in slice {
            let p0 = cur.last().copied().unwrap_or([seg.point1.X, seg.point1.Y]);
            let p1 = [seg.point1.X, seg.point1.Y];
            let p2 = [seg.point2.X, seg.point2.Y];
            let p3 = [seg.point3.X, seg.point3.Y];
            let chord = ((p3[0] - p0[0]).hypot(p3[1] - p0[1]))
                + ((p1[0] - p0[0]).hypot(p1[1] - p0[1]))
                + ((p2[0] - p3[0]).hypot(p2[1] - p3[1]));
            let steps = ((chord / 4.5).ceil() as usize).clamp(3, 14);
            for s in 1..=steps {
                let t = s as f32 / steps as f32;
                let u = 1.0 - t;
                let x = u * u * u * p0[0]
                    + 3.0 * u * u * t * p1[0]
                    + 3.0 * u * t * t * p2[0]
                    + t * t * t * p3[0];
                let y = u * u * u * p0[1]
                    + 3.0 * u * u * t * p1[1]
                    + 3.0 * u * t * t * p2[1]
                    + t * t * t * p3[1];
                cur.push([x, y]);
            }
        }
    }

    fn EndFigure(&self, figureend: D2D1_FIGURE_END) {
        let pts = std::mem::take(&mut *self.current.borrow_mut());
        if pts.len() >= 2 {
            self.contours.borrow_mut().push(Contour {
                points: pts,
                closed: figureend == D2D1_FIGURE_END_CLOSED,
            });
        }
    }

    fn Close(&self) -> Result<()> {
        Ok(())
    }
}

/// 提取单个字符在指定字号下的原始矢量轮廓与排字前进宽（应用 scale_x 与字距）。
pub fn extract_char_glyph(
    fonts: &PosterFontBank,
    ch: char,
    spec: &WordmarkTemplateSpec,
    size_px: f32,
) -> MeasuredGlyph {
    if ch.is_whitespace() {
        return MeasuredGlyph {
            ch,
            advance: size_px * 0.34 * spec.scale_x,
            contours: Vec::new(),
        };
    }
    let Some((face, gid)) = fonts.resolve_glyph(ch, spec.glyph, spec.cjk_focused) else {
        return MeasuredGlyph {
            ch,
            advance: size_px * 0.55 * spec.scale_x,
            contours: Vec::new(),
        };
    };

    let mut fm = DWRITE_FONT_METRICS::default();
    let mut gm = DWRITE_GLYPH_METRICS::default();
    let advance = unsafe {
        face.GetMetrics(&mut fm);
        let upem = fm.designUnitsPerEm.max(1) as f32;
        if face
            .GetDesignGlyphMetrics(&gid, 1, &mut gm, false)
            .is_ok()
        {
            (gm.advanceWidth as f32 / upem) * size_px
        } else {
            size_px * 0.62
        }
    };

    let collector = OutlineCollector::new();
    let sink: ID2D1SimplifiedGeometrySink = collector.into();
    let ok = unsafe {
        face.GetGlyphRunOutline(
            size_px,
            &gid,
            None,
            None,
            1,
            false,
            false,
            &sink,
        )
        .is_ok()
    };

    let mut contours = if ok {
        let impl_ref: &OutlineCollector = unsafe { windows_core::AsImpl::as_impl(&sink) };
        impl_ref.take_contours()
    } else {
        Vec::new()
    };

    // 应用模板字形宽高比（scale_x）与艺术斜切（skew_x）。
    if (spec.scale_x - 1.0).abs() > 0.001 || spec.skew_x.abs() > 0.001 {
        for c in &mut contours {
            for p in &mut c.points {
                p[0] = p[0] * spec.scale_x + p[1] * spec.skew_x;
            }
        }
    }

    let scaled_advance = (advance * spec.scale_x + size_px * spec.letter_spacing_em).max(size_px * 0.14);
    MeasuredGlyph {
        ch,
        advance: scaled_advance,
        contours,
    }
}

/// 测量整行文本在当前模板字面与字距下的视觉总宽度。
pub fn measure_line_width(
    fonts: &PosterFontBank,
    text: &str,
    spec: &WordmarkTemplateSpec,
    size_px: f32,
) -> f32 {
    if text.is_empty() {
        return 0.0;
    }
    let mut total = 0.0f32;
    let mut count = 0usize;
    for ch in text.chars() {
        if ch.is_whitespace() {
            total += size_px * 0.34 * spec.scale_x;
        } else if let Some((face, gid)) = fonts.resolve_glyph(ch, spec.glyph, spec.cjk_focused) {
            let mut fm = DWRITE_FONT_METRICS::default();
            let mut gm = DWRITE_GLYPH_METRICS::default();
            let adv = unsafe {
                face.GetMetrics(&mut fm);
                let upem = fm.designUnitsPerEm.max(1) as f32;
                if face.GetDesignGlyphMetrics(&gid, 1, &mut gm, false).is_ok() {
                    (gm.advanceWidth as f32 / upem) * size_px
                } else {
                    size_px * 0.62
                }
            };
            total += (adv * spec.scale_x + size_px * spec.letter_spacing_em).max(size_px * 0.14);
        } else {
            total += size_px * 0.55 * spec.scale_x;
        }
        count += 1;
    }
    if count > 0 {
        total -= size_px * spec.letter_spacing_em;
    }
    total.max(0.0)
}

/// 提取整行居中定位的矢量字形轮廓，并直接执行模板对应的字形级轮廓变形（撕裂/做旧/波浪/透视/干笔）。
pub fn build_sculpted_line(
    fonts: &PosterFontBank,
    text: &str,
    cx: f32,
    baseline_y: f32,
    spec: &WordmarkTemplateSpec,
    size_px: f32,
    seed_hash: u64,
) -> SculptedGlyphs {
    let glyphs: Vec<MeasuredGlyph> = text
        .chars()
        .map(|ch| extract_char_glyph(fonts, ch, spec, size_px))
        .collect();
    let mut total_w: f32 = glyphs.iter().map(|g| g.advance).sum();
    if !glyphs.is_empty() {
        total_w -= size_px * spec.letter_spacing_em;
    }
    let mut cursor_x = cx - total_w * 0.5;
    let mut contours = Vec::new();

    for (idx, g) in glyphs.into_iter().enumerate() {
        if !g.contours.is_empty() {
            // 对手写狂草、做旧海报、干笔扫墨额外施加逐字有机基线微摆与倾角，打破机械对齐感。
            let (dy, rot_rad, char_scale_y) = per_glyph_rhythm(spec.deform, seed_hash, idx, g.ch, size_px);
            let pivot_x = g.advance * 0.5;
            let pivot_y = -size_px * 0.34;
            let (sin_r, cos_r) = rot_rad.sin_cos();

            for mut c in g.contours {
                for p in &mut c.points {
                    let lx = p[0] - pivot_x;
                    let ly = (p[1] - pivot_y) * char_scale_y;
                    let rx = lx * cos_r - ly * sin_r + pivot_x;
                    let ry = lx * sin_r + ly * cos_r + pivot_y;
                    p[0] = cursor_x + rx;
                    p[1] = baseline_y + dy + ry;
                }
                contours.push(c);
            }
        }
        cursor_x += g.advance;
    }

    let bounds = compute_bounds(&contours);
    apply_contour_deformation(&mut contours, bounds, spec.deform, size_px, seed_hash);
    let final_bounds = compute_bounds(&contours);
    SculptedGlyphs {
        contours,
        bounds: final_bounds,
    }
}

/// 生成 AC/DC 标志性锐角几何闪电分隔符（取代生硬斜杠 `/`）。
pub fn build_lightning_bolt_contour(cx: f32, baseline_y: f32, size_px: f32) -> Contour {
    let bolt_w = size_px * 0.38;
    let top_y = baseline_y - size_px * 0.84;
    let bot_y = baseline_y + size_px * 0.14;
    let mid_y = (top_y + bot_y) * 0.50;
    Contour {
        points: vec![
            [cx + bolt_w * 0.34, top_y],
            [cx - bolt_w * 0.40, mid_y + size_px * 0.02],
            [cx + bolt_w * 0.05, mid_y + size_px * 0.02],
            [cx - bolt_w * 0.34, bot_y],
            [cx + bolt_w * 0.46, mid_y - size_px * 0.08],
            [cx + bolt_w * 0.03, mid_y - size_px * 0.08],
        ],
        closed: true,
    }
}

/// 将纯 Rust 轮廓列表烘焙为硬件加速 Direct2D `ID2D1PathGeometry`。
pub fn contours_to_d2d_geometry(
    factory: &ID2D1Factory,
    contours: &[Contour],
) -> Result<ID2D1PathGeometry> {
    unsafe {
        let path = factory.CreatePathGeometry()?;
        let sink = path.Open()?;
        sink.SetFillMode(D2D1_FILL_MODE_WINDING);
        for c in contours {
            if c.points.len() < 2 {
                continue;
            }
            let first = c.points[0];
            sink.BeginFigure(
                Vector2 { X: first[0], Y: first[1] },
                D2D1_FIGURE_BEGIN_FILLED,
            );
            let rest: Vec<Vector2> = c.points[1..]
                .iter()
                .map(|&[x, y]| Vector2 { X: x, Y: y })
                .collect();
            sink.AddLines(&rest);
            sink.EndFigure(if c.closed {
                D2D1_FIGURE_END_CLOSED
            } else {
                D2D1_FIGURE_END_OPEN
            });
        }
        sink.Close()?;
        Ok(path)
    }
}

pub fn compute_bounds(contours: &[Contour]) -> Rect {
    let mut left = f32::INFINITY;
    let mut top = f32::INFINITY;
    let mut right = f32::NEG_INFINITY;
    let mut bottom = f32::NEG_INFINITY;
    for c in contours {
        for &[x, y] in &c.points {
            left = left.min(x);
            top = top.min(y);
            right = right.max(x);
            bottom = bottom.max(y);
        }
    }
    if !left.is_finite() {
        return Rect::default();
    }
    Rect {
        left,
        top,
        right,
        bottom,
    }
}

fn per_glyph_rhythm(
    deform: GlyphDeform,
    seed_hash: u64,
    idx: usize,
    ch: char,
    size_px: f32,
) -> (f32, f32, f32) {
    let h = fnv1a64(&format!("rhythm:{seed_hash}:{idx}:{ch}"));
    let f0 = ((h & 0xFF) as f32 / 255.0) - 0.5;
    let f1 = (((h >> 8) & 0xFF) as f32 / 255.0) - 0.5;
    let f2 = ((h >> 16) & 0xFF) as f32 / 255.0;
    match deform {
        GlyphDeform::TornScratch => {
            let dy = f0 * size_px * 0.16;
            let deg = f1 * 13.5;
            let sy = 1.02 + f2 * 0.22;
            (dy, deg.to_radians(), sy)
        }
        GlyphDeform::DistressedGrunge => {
            let dy = f0 * size_px * 0.085;
            let deg = f1 * 5.6;
            let sy = 0.96 + f2 * 0.10;
            (dy, deg.to_radians(), sy)
        }
        GlyphDeform::OrganicBrush => {
            let dy = f0 * size_px * 0.09;
            let deg = f1 * 6.5;
            let sy = 0.97 + f2 * 0.12;
            (dy, deg.to_radians(), sy)
        }
        _ => (0.0, 0.0, 1.0),
    }
}

/// 对真实字形轮廓顶点执行可重复的确定性几何艺术变形（彻底告别规整系统字）。
pub fn apply_contour_deformation(
    contours: &mut [Contour],
    bounds: Rect,
    deform: GlyphDeform,
    size_px: f32,
    seed_hash: u64,
) {
    let w = (bounds.right - bounds.left).max(1.0);
    let h = (bounds.bottom - bounds.top).max(1.0);
    let cx = (bounds.left + bounds.right) * 0.5;
    let cy = (bounds.top + bounds.bottom) * 0.5;

    match deform {
        GlyphDeform::None => {}
        GlyphDeform::TornScratch => {
            // 细密重采样 + 法向锯齿尖刺扰动：还原 Korn 狂草手写撕裂笔锋同时保持字形辨识度。
            let step = (size_px * 0.055).clamp(1.8, 3.2);
            let amp = (size_px * 0.028).clamp(0.85, 1.85);
            for (ci, c) in contours.iter_mut().enumerate() {
                resample_and_roughen(c, step, amp, 0.52, seed_hash ^ (ci as u64 * 0x9E37_79B9));
            }
        }
        GlyphDeform::DistressedGrunge => {
            // 有机粗糙海报边沿 + 低频咬墨抖动：还原 GREEN DAY 粗犷丝网摇滚海报字！
            let step = (size_px * 0.068).clamp(2.2, 4.0);
            let amp = (size_px * 0.036).clamp(1.0, 2.2);
            for (ci, c) in contours.iter_mut().enumerate() {
                resample_and_roughen(c, step, amp, 0.35, seed_hash ^ (ci as u64 * 0x517C_C1B7));
            }
        }
        GlyphDeform::OrganicBrush => {
            // 克制干笔飞白拉丝感：保留行楷/碑刻细笔锋连续性，赋予手工宣纸墨韵。
            let step = (size_px * 0.085).clamp(2.4, 4.4);
            let amp = (size_px * 0.014).clamp(0.38, 0.92);
            for (ci, c) in contours.iter_mut().enumerate() {
                resample_and_roughen(c, step, amp, 0.32, seed_hash ^ (ci as u64 * 0x85EB_CA6B));
            }
        }
        GlyphDeform::WaveLiquid => {
            // 液态水银雕塑微波浪：让金属铬字形拥有流体张力，绝非呆板静态直线。
            let amp_y = (size_px * 0.055).clamp(1.4, 3.4);
            let amp_x = (size_px * 0.024).clamp(0.6, 1.6);
            for c in contours.iter_mut() {
                resample_contour(c, (size_px * 0.08).clamp(2.5, 5.0));
                for p in &mut c.points {
                    let nx = (p[0] - bounds.left) / w;
                    let ny = (p[1] - bounds.top) / h;
                    p[1] += (nx * std::f32::consts::TAU * 1.45).sin() * amp_y;
                    p[0] += (ny * std::f32::consts::PI * 2.0).sin() * amp_x;
                }
            }
        }
        GlyphDeform::PerspectiveWedge => {
            // 电影海报英雄梯形透视：顶部略展宽、中部微拱起，营造金属/巨石雕塑压迫感。
            for c in contours.iter_mut() {
                for p in &mut c.points {
                    let ny = ((p[1] - bounds.top) / h).clamp(0.0, 1.0);
                    let nx = (p[0] - cx) / (w * 0.5).max(1.0);
                    let taper = 1.055 - ny * 0.11;
                    p[0] = cx + (p[0] - cx) * taper;
                    let arch = (1.0 - nx * nx).max(0.0) * size_px * 0.055;
                    p[1] = cy + (p[1] - cy) - arch * (1.0 - ny * 0.7);
                }
            }
        }
        GlyphDeform::DiagonalSlice => {
            // 赛博锐利斜切错层：保留矢量锐度，仅按斜切线做微幅顶点错位（配合特效层双色/激光切缝）。
            let shear = (size_px * 0.048).clamp(1.4, 3.2);
            for c in contours.iter_mut() {
                for p in &mut c.points {
                    let nx = ((p[0] - bounds.left) / w).clamp(0.0, 1.0);
                    let cut_y = bounds.top + h * (0.56 - nx * 0.18);
                    if p[1] < cut_y {
                        p[0] += shear;
                    } else {
                        p[0] -= shear * 0.75;
                    }
                }
            }
        }
    }
}

fn resample_contour(c: &mut Contour, max_seg: f32) {
    if c.points.len() < 2 {
        return;
    }
    let mut out = Vec::with_capacity(c.points.len() * 2);
    let n = c.points.len();
    let count = if c.closed { n } else { n - 1 };
    for i in 0..count {
        let a = c.points[i];
        let b = c.points[(i + 1) % n];
        let dist = (b[0] - a[0]).hypot(b[1] - a[1]);
        let subs = (dist / max_seg).ceil().clamp(1.0, 20.0) as usize;
        for s in 0..subs {
            let t = s as f32 / subs as f32;
            out.push([a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]);
        }
    }
    if !c.closed {
        if let Some(&last) = c.points.last() {
            out.push(last);
        }
    }
    c.points = out;
}

fn resample_and_roughen(c: &mut Contour, step: f32, amp: f32, spike_bias: f32, seed: u64) {
    resample_contour(c, step);
    let n = c.points.len();
    if n < 3 {
        return;
    }
    let orig = c.points.clone();
    for i in 0..n {
        let prev = orig[(i + n - 1) % n];
        let next = orig[(i + 1) % n];
        let tx = next[0] - prev[0];
        let ty = next[1] - prev[1];
        let len = tx.hypot(ty).max(0.001);
        let nx = -ty / len;
        let ny = tx / len;

        let h = hash_u64(seed ^ (i as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15));
        let u0 = ((h & 0xFFFF) as f32 / 65535.0) * 2.0 - 1.0;
        let u1 = (((h >> 16) & 0xFFFF) as f32 / 65535.0) * 2.0 - 1.0;
        let spike = if ((h >> 32) & 0xFF) < (spike_bias * 64.0) as u64 {
            1.65
        } else {
            1.0
        };
        let disp = u0 * amp * spike;
        let tang = u1 * amp * 0.35;
        c.points[i] = [
            orig[i][0] + nx * disp + (tx / len) * tang,
            orig[i][1] + ny * disp + (ty / len) * tang,
        ];
    }
}

fn hash_u64(mut x: u64) -> u64 {
    x ^= x >> 33;
    x = x.wrapping_mul(0xff51_afd7_ed55_8ccd);
    x ^= x >> 33;
    x = x.wrapping_mul(0xc4ce_b9fe_1a85_ec53);
    x ^= x >> 33;
    x
}
