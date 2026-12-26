// 「我喜欢的音乐」页的 Apple 风格液态玻璃排序工具条，提供 5 种排序模式与时间戳回退提示。

use super::*;
use crate::interactions::Kind;
use crate::media::FavoriteSort;

const LABEL_W: f32 = 34.;
const CHIP_H: f32 = 28.;
const CHIP_GAP: f32 = 8.;
const ROW_GAP: f32 = 8.;

pub(super) fn favorites_sort_hint(
    sort: FavoriteSort,
    with_ts: usize,
    total: usize,
) -> Option<&'static str> {
    if total == 0 || !matches!(sort, FavoriteSort::AddedDesc | FavoriteSort::AddedAsc) {
        return None;
    }
    Some(if with_ts == total {
        "按精确添加时间排序"
    } else if with_ts > 0 {
        "部分按时间 · 其余按喜欢序"
    } else {
        "平台未返回时间 · 按喜欢序交错"
    })
}

fn chip_width(label: &str) -> f32 {
    (badges::estimate_text_width(label, 12.) + 24.).clamp(48., 96.)
}

impl Scene {
    pub(super) fn favorites_sort_bar(&mut self, m: &mut Model, y: f32, w: f32) -> Result<f32> {
        let active = m.shell.prefs.favorites_sort;
        let max_x = X + w;
        let visible = y + CHIP_H > 0. && y < self.h;
        if visible {
            self.p
                .text("排序", rect(X, y, LABEL_W, CHIP_H), 12., Text, ink(m), 0.52)?;
        }
        let mut cx = X + LABEL_W + 4.;
        let mut cy = y;
        let mut wrapped = false;
        for sort in FavoriteSort::ALL {
            let label = sort.label();
            let cw = chip_width(label);
            if cx + cw > max_x && cx > X + LABEL_W + 4. {
                cx = X;
                cy += CHIP_H + ROW_GAP;
                wrapped = true;
            }
            let r = rect(cx, cy, cw, CHIP_H);
            if r.bottom > 0. && r.top < self.h {
                self.sort_chip(m, r, label, sort, active == sort)?;
            }
            cx += cw + CHIP_GAP;
        }
        if !wrapped && visible {
            let (with_ts, total) = m.media.favorites_timestamp_stats();
            if let Some(hint) = favorites_sort_hint(active, with_ts, total) {
                let hint_w = badges::estimate_text_width(hint, 11.) + 6.;
                let avail = max_x - (cx + 8.);
                if avail >= hint_w {
                    self.p.text(
                        hint,
                        rect(max_x - hint_w, cy, hint_w, CHIP_H),
                        11.,
                        Text,
                        ink(m),
                        0.46,
                    )?;
                }
            }
        }
        Ok(cy + CHIP_H + 14.)
    }

    fn sort_chip(
        &mut self,
        m: &mut Model,
        r: Rect,
        label: &str,
        sort: FavoriteSort,
        active: bool,
    ) -> Result<()> {
        let act = Action::Do(Cmd::FavoritesSort(sort));
        let (face, hover, press) = m.effect(Kind::Button, act, r);
        let glow = 0.72 * hover * (1. - press) + 0.95 * press;
        if active {
            let (bg_col, bg_a, edge_col, edge_a, fg_col) = if m.light {
                (0x161820, 0.95 - 0.05 * press, 0x000000, 0.14, 0xffffff)
            } else {
                (0xf4f6fa, 0.95 - 0.05 * press, 0xffffff, 0.16, 0x0e0f12)
            };
            self.p.fill(face, 14., bg_col, bg_a);
            self.p.edge(face, 14., edge_col, edge_a);
            self.p.text(label, face, 12., CenterBold, fg_col, 1.)?;
        } else {
            self.gpu
                .surface(face, 14., m.light, 1., Variant::Standalone, glow)?;
            self.p
                .text(label, face, 12., Center, ink(m), 0.84 + 0.14 * hover)?;
        }
        m.register(r, act);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sort_hint_reflects_timestamp_coverage_and_mode() {
        assert_eq!(favorites_sort_hint(FavoriteSort::AddedDesc, 0, 0), None);
        assert_eq!(
            favorites_sort_hint(FavoriteSort::AddedDesc, 10, 10),
            Some("按精确添加时间排序")
        );
        assert_eq!(
            favorites_sort_hint(FavoriteSort::AddedAsc, 3, 10),
            Some("部分按时间 · 其余按喜欢序")
        );
        assert_eq!(
            favorites_sort_hint(FavoriteSort::AddedDesc, 0, 10),
            Some("平台未返回时间 · 按喜欢序交错")
        );
        assert_eq!(favorites_sort_hint(FavoriteSort::TitleAsc, 10, 10), None);
        assert_eq!(
            favorites_sort_hint(FavoriteSort::PlatformDefault, 0, 10),
            None
        );
    }
}
