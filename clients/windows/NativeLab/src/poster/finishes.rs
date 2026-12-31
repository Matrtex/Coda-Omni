// 在离屏烘焙时按字形边缘生成纸面、喷漆、晶体与颗粒，所有位置由实体种子固定。
use super::{
    catalog::{WordmarkSurface as Finish, WordmarkTemplateSpec},
    geometry::{build_sculpted_line, contours_to_d2d_geometry},
    render::{translate_matrix, RenderCtx, WordmarkRenderPalette},
};
use crate::paint::rect;
use windows::core::Result;
use windows_numerics::Vector2;

#[allow(clippy::too_many_arguments)]
pub fn draw_finish(
    ctx: &RenderCtx<'_>, text: &str, cx: f32, baseline: f32, size: f32,
    spec: &WordmarkTemplateSpec, pal: WordmarkRenderPalette, seed: u64,
) -> Result<()> {
    let mut line = build_sculpted_line(ctx.fonts, text, cx, baseline, spec, size, seed);
    let b = line.bounds;
    let ink = pal.primary_ink;
    let back = pal.canvas_backdrop;
    let accent = pal.accent_color;
    let step = (size / 19.).max(1.);
    if spec.surface == Finish::Arcade {
        for point in line.contours.iter_mut().flat_map(|c| c.points.iter_mut()) {
            point[0] = (point[0] / step).round() * step;
            point[1] = (point[1] / step).round() * step;
        }
    }
    let geo = contours_to_d2d_geometry(ctx.d2d_factory, &line.contours)?;
    let offset = |dx, dy, color, opacity| {
        let brush = ctx.solid(color, opacity)?;
        ctx.with_transform(translate_matrix(dx, dy), || {
            unsafe { ctx.dc.FillGeometry(&geo, &brush, None) };
            Ok(())
        })
    };
    let mut diagonal = false;
    let colors = match spec.surface {
        Finish::FoldedPaper => {
            diagonal = true;
            vec![(0., ink, 1.), (0.44, pal.secondary_ink, 1.), (0.445, ink, 0.58),
                (0.6, ink, 1.), (0.605, pal.secondary_ink, 0.78), (1., ink, 1.)]
        }
        Finish::Graffiti => {
            offset(1.6, 2.8, accent, 0.82)?;
            vec![(0., ink, 1.), (1., ink, 0.92)]
        }
        Finish::Receipt => {
            let w = b.right - b.left + 16.;
            ctx.fill_rect(rect(b.left - 8., b.top - 7., w, b.bottom - b.top + 14.), 0xf4eedf, 1.)?;
            for i in 0..(w / 6.) as usize {
                let x = b.left - 8. + i as f32 * 6.;
                let y = b.bottom + 7.;
                ctx.fill_polygon(&[[x,y],[x+3.,y+3.],[x+6.,y]], 0xf4eedf, 1.)?;
            }
            vec![(0., 0x29241f, 1.), (1., 0x50483d, 1.)]
        }
        Finish::Dissolve => {
            diagonal = true;
            vec![(0., ink, 1.), (0.65, ink, 1.), (1., accent, 0.58)]
        }
        Finish::Molten => {
            let stroke = ctx.solid(accent, 0.85)?;
            unsafe { ctx.dc.DrawGeometry(&geo, &stroke, step * 1.8, &ctx.round_stroke()?) };
            vec![(0., 0x9be6ff, 1.), (0.5, ink, 1.), (0.74, 0x4584e5, 1.), (1., 0xb6d6fd, 1.)]
        }
        Finish::Frost => {
            offset(0., 2., 0x41769a, 0.85)?;
            vec![(0., 0xf1fbff, 1.), (0.5, 0x82c5ed, 1.), (0.52, 0xdbfaff, 1.), (1., 0x71a7ce, 1.)]
        }
        Finish::Ember => {
            offset(0., 1.6, 0x8b2415, 0.93)?;
            vec![(0., 0xffe29b, 1.), (0.47, 0xff9034, 1.), (1., 0xde3922, 1.)]
        }
        Finish::Arcade => {
            offset(step, step, 0xd74aa2, 1.)?;
            vec![(0., 0x73edff, 1.), (0.54, ink, 1.), (0.55, 0xa38aff, 1.), (1., ink, 1.)]
        }
        Finish::Prism => {
            diagonal = true;
            vec![(0., 0x70dafd, 1.), (0.21, 0xe0bfff, 1.), (0.38, 0xffbbcd, 1.),
                 (0.5, 0xfff4c6, 1.), (0.64, 0x8af7dd, 1.), (0.84, 0xb3b9ff, 1.), (1., 0xedcafa, 1.)]
        }
        Finish::Stipple => vec![(0., ink, 1.), (1., accent, 0.86)],
        _ => unreachable!(),
    };
    let brush = ctx.linear_grad(
        Vector2 { X:b.left, Y:b.top },
        Vector2 { X:if diagonal { b.right } else { b.left }, Y:b.bottom },
        &colors,
    )?;
    if matches!(spec.surface, Finish::Prism | Finish::Frost | Finish::Ember | Finish::Arcade | Finish::Molten) {
        let outline = ctx.solid(ink, 0.88)?;
        unsafe { ctx.dc.DrawGeometry(&geo, &outline, 1.6, None) };
    }
    unsafe { ctx.dc.FillGeometry(&geo, &brush, None) };
    let mut state = seed;
    let mut random = || {
        state = state.wrapping_mul(6364136223846793005).wrapping_add(1);
        (state >> 40) as f32 / 16777216.
    };
    // 取有限个轮廓顶点，避免复杂字形放大绘制成本。
    let count: usize = line.contours.iter().map(|c| c.points.len()).sum();
    for &[x,y] in line.contours.iter().flat_map(|c| &c.points).step_by((count / 200).max(1)) {
        let r = random();
        match spec.surface {
            Finish::Graffiti if y > b.bottom - 3. && r < 0.25 => {
                ctx.draw_line(x,y,x,y + r * size * 0.7, ink, 0.92, 1.4)?;
            }
            Finish::Dissolve if x > cx => {
                ctx.fill_rect(rect(x + r * size * 0.24, y + random()*4. - 2., step*0.6, step*0.6), accent, 1.-r)?;
            }
            Finish::Frost if r < 0.09 => {
                let dy = if y < baseline - size * 0.4 { 1. } else { -1. };
                ctx.draw_line(x, y, x+2., y+dy*4., 0x39648a, 0.75, 0.9)?;
                ctx.draw_line(x+2., y+dy*4., x-1., y+dy*8., 0x39648a, 0.65, 0.7)?;
            }
            Finish::Ember if y < b.top + size * 0.23 && r < 0.5 => {
                ctx.fill_circle(x + random()*4., y - r*size*0.35, 0.5 + random(), 0xffab4c, 0.92)?;
            }
            Finish::Stipple => ctx.fill_circle(x,y,r*1.15, if r < 0.6 { accent } else { back }, 0.85)?,
            _ => {}
        }
    }
    Ok(())
}
