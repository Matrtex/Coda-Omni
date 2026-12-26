// 托盘卡片的连续曲率轮廓、投影和明暗双层高光。
use super::*;

impl Renderer {
    pub(super) fn draw_card_surface(&self, light: bool) -> Result<()> {
        let card = self.layout.card;
        let c = &self.canvas;
        let t = &c.target;
        let lens = glass::Lens::new(
            [card.width(), card.height()],
            CARD_RADIUS,
            light,
            glass::Variant::Panel,
            0.0,
        );
        let [blur, depth, opacity, plate] = lens.shadow;
        let shade = c.solid(0x000000, 1.0 - (1.0 - opacity * plate).powf(1.0 / 10.0))?;
        unsafe {
            for i in 0..10 {
                let z = (i as f32 + 0.5) / 10.0;
                let d = (blur * 0.16 * (z / (1.0 - z)).ln() - 1.0).clamp(-1.0, 12.0);
                let sb = BoxF::new(
                    card.left - d,
                    card.top + depth * 0.65 - d,
                    card.width() + d * 2.0,
                    card.height() + d * 2.0,
                );
                t.FillGeometry(
                    &self.canvas.shape(sb, CARD_RADIUS + d.max(0.0))?,
                    &shade,
                    None,
                );
            }
            let shape = self.canvas.shape(card, CARD_RADIUS)?;
            let style = glass::standalone(light);
            let start = pt(card.left, card.top);
            let end = pt(card.right, card.bottom);
            let face = if light {
                [(0.0_f32, 0xf6ffffff_u32), (1.0, 0xecf3f6fa)]
            } else {
                [(0.0_f32, 0xec181a22_u32), (1.0, 0xe8101219)]
            };
            t.FillGeometry(
                &shape,
                &c.gradient(start, pt(card.left, card.bottom), &face, 1.0)?,
                None,
            );
            t.FillGeometry(&shape, &c.gradient(start, end, &style.sheen, 0.8)?, None);
            let rim = if light {
                [
                    (0.0_f32, 0x38ffffff_u32),
                    (0.5, 0x1a141518),
                    (1.0, 0x22141518),
                ]
            } else {
                [
                    (0.0_f32, 0x3cffffff_u32),
                    (0.5, 0x18e6eeff),
                    (1.0, 0x28e2eaff),
                ]
            };
            t.DrawGeometry(&shape, &c.gradient(start, end, &rim, 1.0)?, 0.9, None);
        }
        Ok(())
    }
}
