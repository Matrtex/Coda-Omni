// 按原版 IosSquircleGeometry 的三段贝塞尔构造连续圆角，主窗和独立浮窗共用。
use super::*;
use std::collections::VecDeque;

const LIMIT: usize = 256;
type Key = [u32; 5];
type OriginKey = [u32; 3];

pub(crate) struct Contours {
    factory: ID2D1Factory,
    entries: RefCell<HashMap<Key, ID2D1Geometry>>,
    order: RefCell<VecDeque<Key>>,
    origin_entries: RefCell<HashMap<OriginKey, ID2D1Geometry>>,
    origin_order: RefCell<VecDeque<OriginKey>>,
}

impl Contours {
    pub fn new(factory: ID2D1Factory) -> Self {
        Self {
            factory,
            entries: RefCell::default(),
            order: RefCell::default(),
            origin_entries: RefCell::default(),
            origin_order: RefCell::default(),
        }
    }

    // 与屏幕坐标解耦的原点几何缓存，滚动时仅平移变换，彻底消除每帧重建贝塞尔路径。
    pub fn get_origin(&self, w: f32, h: f32, radius: f32) -> Result<ID2D1Geometry> {
        let key = [w, h, radius].map(f32::to_bits);
        let mut entries = self.origin_entries.borrow_mut();
        if let Some(geo) = entries.get(&key) {
            return Ok(geo.clone());
        }
        let geo = squircle_path(&self.factory, rect(0., 0., w, h), radius)?;
        let mut order = self.origin_order.borrow_mut();
        if order.len() >= LIMIT {
            if let Some(old) = order.pop_front() {
                entries.remove(&old);
            }
        }
        order.push_back(key);
        entries.insert(key, geo.clone());
        Ok(geo)
    }

    // 几何对象与所属 D2D 工厂同寿命，动画中产生的临时形状按插入顺序淘汰。
    pub fn get(&self, r: Rect, radius: f32) -> Result<ID2D1Geometry> {
        let key = [r.left, r.top, r.right, r.bottom, radius].map(f32::to_bits);
        let mut entries = self.entries.borrow_mut();
        if let Some(geo) = entries.get(&key) {
            return Ok(geo.clone());
        }
        let geo = squircle_path(&self.factory, r, radius)?;
        let mut order = self.order.borrow_mut();
        if order.len() >= LIMIT {
            if let Some(old) = order.pop_front() {
                entries.remove(&old);
            }
        }
        order.push_back(key);
        entries.insert(key, geo.clone());
        Ok(geo)
    }
}

pub(crate) fn squircle_inset(
    factory: &ID2D1Factory,
    r: Rect,
    radius: f32,
    inset: f32,
) -> Result<ID2D1Geometry> {
    let shrunk = Rect {
        left: r.left + inset,
        top: r.top + inset,
        right: (r.right - inset).max(r.left + inset),
        bottom: (r.bottom - inset).max(r.top + inset),
    };
    squircle_path(factory, shrunk, (radius - inset).max(0.))
}

pub(crate) fn squircle_path(factory: &ID2D1Factory, r: Rect, radius: f32) -> Result<ID2D1Geometry> {
    let w = (r.right - r.left).max(0.);
    let h = (r.bottom - r.top).max(0.);
    unsafe {
        let path = factory.CreatePathGeometry()?;
        let sink = path.Open()?;
        if w <= 0.01 || h <= 0.01 {
            sink.Close()?;
            return path.cast();
        }
        let half = 0.5 * w.min(h);
        let t = radius.clamp(0., half);
        if t <= 0.05 {
            sink.BeginFigure(
                Vector2 {
                    X: r.left,
                    Y: r.top,
                },
                D2D1_FIGURE_BEGIN_FILLED,
            );
            sink.AddLine(Vector2 {
                X: r.right,
                Y: r.top,
            });
            sink.AddLine(Vector2 {
                X: r.right,
                Y: r.bottom,
            });
            sink.AddLine(Vector2 {
                X: r.left,
                Y: r.bottom,
            });
            sink.EndFigure(D2D1_FIGURE_END_CLOSED);
            sink.Close()?;
            return path.cast();
        }
        let k = ((half / t - 1.) / 0.6).clamp(0., 1.);
        let lerp = |a: f64, b: f64| (t as f64 * (a + (b - a) * k as f64)) as f32;
        let e = lerp(1., 1.6);
        let a = lerp(0.82446334, 1.20766075);
        let b = lerp(0.65201921, 0.88344781);
        let c = lerp(0.04620626, 0.);
        let d = lerp(0.5, 0.618);
        let f = lerp(0.1339746, 0.094);
        let g = lerp(0.34798079, 0.35747747);
        let h = lerp(0.22174293, 0.18625587);
        sink.BeginFigure(
            Vector2 {
                X: r.left + e,
                Y: r.top,
            },
            D2D1_FIGURE_BEGIN_FILLED,
        );
        for side in 0..4 {
            let p = |x: f32, y: f32| match side {
                0 => Vector2 {
                    X: r.right - x,
                    Y: r.top + y,
                },
                1 => Vector2 {
                    X: r.right - y,
                    Y: r.bottom - x,
                },
                2 => Vector2 {
                    X: r.left + x,
                    Y: r.bottom - y,
                },
                _ => Vector2 {
                    X: r.left + y,
                    Y: r.top + x,
                },
            };
            sink.AddLine(p(e, 0.));
            for [point1, point2, point3] in [
                [p(a, 0.), p(b, c), p(d, f)],
                [p(g, h), p(h, g), p(f, d)],
                [p(c, b), p(0., a), p(0., e)],
            ] {
                sink.AddBezier(&D2D1_BEZIER_SEGMENT {
                    point1,
                    point2,
                    point3,
                });
            }
        }
        sink.EndFigure(D2D1_FIGURE_END_CLOSED);
        sink.Close()?;
        path.cast()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn contours_share_the_wpf_recipe_with_the_glass_shader() -> Result<()> {
        let original =
            include_str!("../../../CodaOmni.Windows/Services/Platform/IosSquircleGeometry.cs");
        let shader = include_str!("../gpu/effects.hlsl");
        let rust = include_str!("contour.rs")
            .split("#[cfg(test)]")
            .next()
            .unwrap();
        for value in [
            "1.6",
            "0.82446334",
            "1.20766075",
            "0.65201921",
            "0.88344781",
            "0.04620626",
            "0.618",
            "0.1339746",
            "0.094",
            "0.34798079",
            "0.35747747",
            "0.22174293",
            "0.18625587",
        ] {
            assert!(
                original.contains(value) && shader.contains(value) && rust.contains(value),
                "{value}"
            );
        }
        let factory = unsafe { D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)? };
        let cache = Contours::new(factory);
        let area = rect(0., 0., 72., 30.);
        let first = cache.get(area, 9.)?;
        assert_eq!(first, cache.get(area, 9.)?);
        for i in 0..=LIMIT {
            let _ = cache.get(area, 15. * i as f32 / LIMIT as f32)?;
        }
        assert_eq!(cache.entries.borrow().len(), LIMIT);
        assert_eq!(cache.order.borrow().len(), LIMIT);
        Ok(())
    }
}
