// 桌面歌词悬浮工具条与图标矢量绘制（仅悬停出现，静息态零绘制开销）。

use super::{color, point, Frame};
use crate::{
    desktop::{
        contrast::plate,
        layout::{toolbar_buttons, toolbar_separator_dx, FIT_LEFT_CMD, TOGGLE_STYLE_CMD},
    },
    glyphs,
    paint::transform,
};
use windows::{
    core::{Error, Result},
    Win32::Graphics::Direct2D::*,
};

/// 锁定态驻留浮现的解锁开锁图标路径（24×24 坐标系）。
const UNLOCK_ICON_PATH: &str = concat!(
    "M 8,10 V 7.5 C 8,5.0 10.0,3.2 12.4,3.2 C 14.5,3.2 16.2,4.6 16.6,6.6 ",
    "L 14.7,7.0 C 14.4,5.9 13.5,5.1 12.4,5.1 C 11.0,5.1 9.9,6.1 9.9,7.5 V 10 ",
    "H 17.5 C 18.6,10 19.5,10.9 19.5,12 V 19 C 19.5,20.1 18.6,21 17.5,21 ",
    "H 6.5 C 5.4,21 4.5,20.1 4.5,19 V 12 C 4.5,10.9 5.4,10 6.5,10 H 8 Z ",
    "M 12,13.6 C 11.1,13.6 10.4,14.3 10.4,15.2 C 10.4,15.8 10.7,16.3 11.2,16.6 ",
    "V 18.2 H 12.8 V 16.6 C 13.3,16.3 13.6,15.8 13.6,15.2 C 13.6,14.3 12.9,13.6 12,13.6 Z"
);

/// 样式切换图标（经典态显示：左对齐三行鱼眼堆叠，突出中间当前行）。
const STYLE_FISHEYE_ICON_PATH: &str = concat!(
    "M 4,6.4 C 4,5.7 4.6,5.2 5.3,5.2 H 13.5 C 14.2,5.2 14.8,5.7 14.8,6.4 ",
    "C 14.8,7.1 14.2,7.6 13.5,7.6 H 5.3 C 4.6,7.6 4,7.1 4,6.4 Z ",
    "M 3.2,12 C 3.2,11.0 4.0,10.2 5.0,10.2 H 19.8 C 20.8,10.2 21.6,11.0 21.6,12 ",
    "C 21.6,13.0 20.8,13.8 19.8,13.8 H 5.0 C 4.0,13.8 3.2,13.0 3.2,12 Z ",
    "M 4,17.6 C 4,16.9 4.6,16.4 5.3,16.4 H 15.6 C 16.3,16.4 16.9,16.9 16.9,17.6 ",
    "C 16.9,18.3 16.3,18.8 15.6,18.8 H 5.3 C 4.6,18.8 4,18.3 4,17.6 Z"
);

/// 样式切换图标（鱼眼态显示：居中双行经典横条）。
const STYLE_CLASSIC_ICON_PATH: &str = concat!(
    "M 3.2,9.2 C 3.2,8.2 4.0,7.4 5.0,7.4 H 19.0 C 20.0,7.4 20.8,8.2 20.8,9.2 ",
    "C 20.8,10.2 20.0,11.0 19.0,11.0 H 5.0 C 4.0,11.0 3.2,10.2 3.2,9.2 Z ",
    "M 6.2,15.6 C 6.2,14.8 6.8,14.2 7.6,14.2 H 16.4 C 17.2,14.2 17.8,14.8 17.8,15.6 ",
    "C 17.8,16.4 17.2,17.0 16.4,17.0 H 7.6 C 6.8,17.0 6.2,16.4 6.2,15.6 Z"
);

pub(in crate::desktop) fn create_toolbar_icons(
    d2d: &ID2D1Factory,
) -> Result<Vec<(ID2D1PathGeometry, f32)>> {
    let mut icons: Vec<(ID2D1PathGeometry, f32)> = [
        ("prev", 13.),
        ("play", 14.5),
        ("next", 13.),
        ("lock", 12.),
        ("close", 11.),
        ("pause", 14.5),
        ("expandDiagonal", 12.5),
    ]
    .iter()
    .map(|&(key, size)| {
        let d = glyphs::ICONS
            .iter()
            .find(|(k, _)| *k == key)
            .ok_or_else(Error::empty)?
            .1;
        Ok((glyphs::path(d2d, d)?, size))
    })
    .collect::<Result<_>>()?;
    // 索引 7: 解锁图标；8: 切鱼眼图标；9: 切经典图标。
    icons.push((glyphs::path(d2d, UNLOCK_ICON_PATH)?, 13.5));
    icons.push((glyphs::path(d2d, STYLE_FISHEYE_ICON_PATH)?, 13.5));
    icons.push((glyphs::path(d2d, STYLE_CLASSIC_ICON_PATH)?, 13.5));
    Ok(icons)
}

pub(in crate::desktop) fn fisheye_toolbar_pill(width: f32) -> crate::paint::Rect {
    let pill_w = 216.0_f32.min((width - 12.0).max(160.0));
    let x = ((width - pill_w) * 0.5).max(4.0);
    crate::paint::rect(x, 6.0, pill_w, 32.0)
}

pub(in crate::desktop) fn draw_toolbar_chrome(
    t: &ID2D1DCRenderTarget,
    contours: &crate::paint::Contours,
    icons: &[(ID2D1PathGeometry, f32)],
    width: f32,
    height: f32,
    f: &Frame,
) -> Result<()> {
    let h = f.hover;
    let pill = |x, y, w, h, r| contours.get(crate::paint::rect(x, y, w, h), r);
    let solid = |argb: u32, alpha: f32| unsafe {
        t.CreateSolidColorBrush(&color(argb, alpha), None)
    };
    unsafe {
        // 锁定态悬停驻留：仅在顶部居中呈现一枚轻量圆形解锁图标，不铺设整窗底板。
        if f.unlock_alpha > 0.001 {
            let ua = f.unlock_alpha.clamp(0., 1.);
            let cx = width * 0.5;
            let cy = 22.;
            let btn = pill(cx - 14., cy - 14., 28., 28., 14.)?;
            let bg = if f.unlock_press {
                0xd810141e
            } else if f.unlock_hover {
                0xc8141824
            } else {
                0xa612151e
            };
            t.FillGeometry(&btn, &solid(bg, ua)?, None);
            t.DrawGeometry(&btn, &solid(0x34ffffff, ua)?, 0.85, None);
            let (icon, size) = &icons[7];
            let pen = solid(0xffffffff, 0.96 * ua)?;
            let mut prior = windows_numerics::Matrix3x2::default();
            t.GetTransform(&mut prior);
            t.SetTransform(&(transform(*size / 24., cx - *size * 0.5, cy - *size * 0.5) * prior));
            t.FillGeometry(icon, &pen, None);
            t.SetTransform(&prior);
            return Ok(());
        }
        if f.fisheye {
            // 左侧鱼眼常态 100% 全透明无大底板；仅对顶部紧凑胶囊与右下极窄缩放边保留 1/255 命中区，其余空白原生穿透。
            let bar = fisheye_toolbar_pill(width);
            let bar_geom = pill(bar.left, bar.top, bar.right - bar.left, bar.bottom - bar.top, 16.)?;
            let hit_brush = solid(0x01000000, 1.)?;
            t.FillGeometry(&bar_geom, &hit_brush, None);
            // 右侧 6 DIP 细边与右下角 18x18 抓手保留拖拽缩放热区，不遮挡视觉也不拦截正文区点击。
            if height > 60. {
                let edge_rect = crate::paint::rect(width - 6., 40., 6., (height - 58.).max(1.));
                t.FillRectangle(&edge_rect, &hit_brush);
            }
            let corner_rect = crate::paint::rect((width - 18.).max(0.), (height - 18.).max(0.), 18., 18.);
            t.FillRectangle(&corner_rect, &hit_brush);
            if h < 0.001 {
                return Ok(());
            }
            // 悬停时仅绘制顶部紧凑悬浮工具条胶囊，严禁铺设覆盖整窗的深色矩形背景。
            let backdrop = plate(f.light);
            t.FillGeometry(&bar_geom, &solid(backdrop, 0.92 * h)?, None);
            t.DrawGeometry(&bar_geom, &solid(0x26ffffff, h)?, 0.75, None);
        } else {
            let outer = pill(4., 2., width - 8., height - 4., 16.)?;
            // 经典模式沿用紧凑悬浮胶囊底板。
            t.FillGeometry(&outer, &solid(0x01000000, 1.)?, None);
            if h < 0.001 {
                return Ok(());
            }
            let backdrop = plate(f.light);
            t.FillGeometry(&outer, &solid(backdrop, h)?, None);
            t.DrawGeometry(&outer, &solid(0x1cffffff, h)?, 0.75, None);
        }
        let pen = solid(0xffffffff, 0.92 * h)?;
        for &(dx, btn) in toolbar_buttons(f.fisheye) {
            let idx = match btn {
                1 => 0,
                2 if f.playing => 5,
                2 => 1,
                3 => 2,
                4 => 3,
                5 => 4,
                FIT_LEFT_CMD => 6,
                TOGGLE_STYLE_CMD => if f.fisheye { 9 } else { 8 },
                _ => continue,
            };
            let (icon, size) = &icons[idx];
            let mid = width * 0.5 + dx;
            let radius = if btn == 2 { 13. } else { 12. };
            if f.pressed == btn {
                t.FillGeometry(
                    &pill(mid - radius, 22. - radius, radius * 2., radius * 2., radius)?,
                    &solid(0x3affffff, h)?,
                    None,
                );
            } else if f.hovered == btn {
                t.FillGeometry(
                    &pill(mid - radius, 22. - radius, radius * 2., radius * 2., radius)?,
                    &solid(0x22ffffff, h)?,
                    None,
                );
            }
            let mut prior = windows_numerics::Matrix3x2::default();
            t.GetTransform(&mut prior);
            let offset = transform(*size / 24., mid - *size * 0.5, 22. - *size * 0.5);
            t.SetTransform(&(offset * prior));
            t.FillGeometry(icon, &pen, None);
            t.SetTransform(&prior);
        }
        let sep_x = width * 0.5 + toolbar_separator_dx(f.fisheye);
        t.DrawLine(
            point(sep_x, 15.5),
            point(sep_x, 28.5),
            &solid(0xffffffff, 0.16 * h)?,
            1.,
            None,
        );
        // 鱼眼模式悬停时仅在右下角绘制轻量缩放斜纹提示，不绘制整窗边框。
        if f.fisheye {
            let grip = solid(0xffffffff, 0.42 * h)?;
            for inset in [9.5f32, 14.0] {
                t.DrawLine(
                    point(width - inset, height - 6.0),
                    point(width - 6.0, height - inset),
                    &grip,
                    1.15,
                    None,
                );
            }
        }
    }
    Ok(())
}
