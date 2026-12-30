// Coda-Omni 官方「02 · 破界飞跃双音」纯音乐符号矢量几何（去底框，与 docs/images/logo.svg 1:1 对齐）。
use super::*;

pub(crate) const VIEWBOX: f32 = 168.0;
const OFFSET_X: f32 = 41.75;
const OFFSET_Y: f32 = 43.85;

pub(crate) fn coral_red(light: bool) -> u32 {
    if light {
        0xe52240
    } else {
        0xfa2d48
    }
}

#[inline]
fn pt(x: f32, y: f32) -> Vector2 {
    Vector2 {
        X: x - OFFSET_X,
        Y: y - OFFSET_Y,
    }
}

#[inline]
fn bezier(x1: f32, y1: f32, x2: f32, y2: f32, x3: f32, y3: f32) -> D2D1_BEZIER_SEGMENT {
    D2D1_BEZIER_SEGMENT {
        point1: pt(x1, y1),
        point2: pt(x2, y2),
        point3: pt(x3, y3),
    }
}

pub(crate) fn build_mark_geometry(factory: &ID2D1Factory) -> Result<ID2D1PathGeometry> {
    unsafe {
        let path = factory.CreatePathGeometry()?;
        let sink = path.Open()?;
        // 右侧横梁与高音符
        sink.BeginFigure(pt(194.5, 70.5), D2D1_FIGURE_BEGIN_FILLED);
        sink.AddBezier(&bezier(194.5, 61.2, 186.1, 54.2, 177.0, 56.1));
        sink.AddLine(pt(112.2, 69.2));
        sink.AddBezier(&bezier(104.3, 70.8, 98.8, 77.7, 98.8, 85.7));
        sink.AddBezier(&bezier(98.8, 93.8, 106.1, 99.7, 114.1, 98.1));
        sink.AddLine(pt(172.5, 86.2));
        sink.AddBezier(&bezier(175.8, 85.5, 178.7, 88.0, 178.7, 91.3));
        sink.AddLine(pt(178.7, 140.8));
        sink.AddBezier(&bezier(173.8, 137.6, 167.3, 136.3, 160.5, 137.6));
        sink.AddBezier(&bezier(145.9, 140.4, 135.6, 152.6, 137.8, 165.2));
        sink.AddBezier(&bezier(140.0, 177.8, 153.7, 186.0, 168.5, 183.3));
        sink.AddBezier(&bezier(183.6, 180.5, 194.5, 168.2, 194.5, 155.2));
        sink.EndFigure(D2D1_FIGURE_END_CLOSED);

        // 左侧独立低音符
        sink.BeginFigure(pt(98.3, 120.2), D2D1_FIGURE_BEGIN_FILLED);
        sink.AddBezier(&bezier(98.3, 115.8, 101.8, 112.3, 106.2, 112.3));
        sink.AddBezier(&bezier(110.6, 112.3, 114.1, 115.8, 114.1, 120.2));
        sink.AddLine(pt(114.1, 171.4));
        sink.AddBezier(&bezier(114.1, 184.4, 103.3, 196.7, 88.2, 199.5));
        sink.AddBezier(&bezier(73.4, 202.2, 59.7, 194.0, 57.5, 181.4));
        sink.AddBezier(&bezier(55.3, 168.8, 65.6, 156.6, 80.2, 153.8));
        sink.AddBezier(&bezier(86.9, 152.5, 93.4, 153.8, 98.3, 157.0));
        sink.EndFigure(D2D1_FIGURE_END_CLOSED);

        sink.Close()?;
        Ok(path)
    }
}

pub(crate) fn draw_mark(
    dc: &ID2D1DeviceContext,
    brush: &ID2D1SolidColorBrush,
    cache: &OnceCell<ID2D1PathGeometry>,
    r: Rect,
    light: bool,
) -> Result<()> {
    let w = (r.right - r.left).max(0.);
    let h = (r.bottom - r.top).max(0.);
    if w <= 0. || h <= 0. {
        return Ok(());
    }
    let geo = match cache.get() {
        Some(g) => g,
        None => {
            let factory = unsafe { dc.GetFactory()? };
            let created = build_mark_geometry(&factory)?;
            let _ = cache.set(created);
            cache.get().unwrap()
        }
    };
    let local = Matrix3x2 {
        M11: w / VIEWBOX,
        M22: h / VIEWBOX,
        M31: r.left,
        M32: r.top,
        ..Default::default()
    };
    unsafe {
        let mut old = Matrix3x2::default();
        dc.GetTransform(&mut old);
        dc.SetTransform(&(local * old));
        brush.SetColor(&rgba(coral_red(light), 1.));
        dc.FillGeometry(geo, brush, None);
        dc.SetTransform(&old);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn brand_mark_geometry_fits_centered_viewbox_and_matches_coral_tokens() {
        assert_eq!(coral_red(true), 0xe52240);
        assert_eq!(coral_red(false), 0xfa2d48);
        let factory: ID2D1Factory =
            unsafe { D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None).unwrap() };
        let geo = build_mark_geometry(&factory).unwrap();
        let bounds = unsafe { geo.GetBounds(None).unwrap() };
        assert!(bounds.left > 10. && bounds.right < VIEWBOX - 10.);
        assert!(bounds.top > 8. && bounds.bottom < VIEWBOX - 8.);
        let cx = (bounds.left + bounds.right) * 0.5;
        let cy = (bounds.top + bounds.bottom) * 0.5;
        assert!((cx - VIEWBOX * 0.5).abs() < 2.0, "cx={cx}");
        assert!((cy - VIEWBOX * 0.5).abs() < 2.0, "cy={cy}");
    }
}
