// 集合页「我的歌单」平台与分类分组、顶部筛选胶囊与 172px 大卡网格。
use super::{shelves::Item, *};
use crate::{
    interactions::Kind,
    pages::badges::{estimate_text_width, resolve_badge},
};
use std::collections::HashMap;

#[derive(Clone, Debug, PartialEq)]
pub(super) struct PlaylistGroup {
    pub key: String,
    pub title: String,
    pub icon_url: String,
    pub dot_color: u32,
    pub is_local: bool,
    pub items: Vec<Item>,
}

fn group_label(raw: &str) -> &str {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        "创建的歌单"
    } else {
        trimmed
    }
}

fn group_rank(raw: &str) -> u8 {
    match raw.trim() {
        "创建的歌单" => 10,
        "收藏的歌单" => 20,
        "" => 40,
        _ => 30,
    }
}

/// 按当前声源范围将云端歌单与本地自建歌单划分为稳定有序分组，顺序对齐 WPF。
pub(super) fn build_groups(m: &Model) -> Vec<PlaylistGroup> {
    let selected = m.online.selected.trim();
    let aggregate = selected.is_empty() || selected.eq_ignore_ascii_case("aggregate");
    let platform_info: HashMap<&str, (usize, String, String, u32)> = m
        .online
        .plugins
        .iter()
        .enumerate()
        .map(|(rank, p)| {
            let badge = resolve_badge(&p.id, &m.online.plugins);
            (
                p.id.as_str(),
                (rank, badge.label, badge.icon_url, badge.dot_color),
            )
        })
        .collect();

    struct Bucket {
        platform_rank: usize,
        group_rank: u8,
        seen_order: usize,
        group: PlaylistGroup,
    }

    let mut buckets: Vec<Bucket> = Vec::new();
    let mut by_key: HashMap<String, usize> = HashMap::new();

    for (idx, shelf) in m.online.shelves.iter().enumerate() {
        if !shelf.account || shelf.kind != "playlist" {
            continue;
        }
        if !aggregate && shelf.source != selected {
            continue;
        }
        let label = group_label(&shelf.group);
        let source_lower = shelf.source.trim().to_ascii_lowercase();
        let key = format!("{}:{}:{}", source_lower.len(), source_lower, label);
        if let Some(&slot) = by_key.get(&key) {
            buckets[slot].group.items.push(Item::Shelf(idx, false));
            continue;
        }
        let (platform_rank, platform_name, icon_url, dot_color) = platform_info
            .get(shelf.source.as_str())
            .cloned()
            .unwrap_or_else(|| {
                let badge = resolve_badge(&shelf.source, &m.online.plugins);
                (500, badge.label, badge.icon_url, badge.dot_color)
            });
        let title = if aggregate {
            format!("{platform_name} · {label}")
        } else {
            label.to_owned()
        };
        let slot = buckets.len();
        by_key.insert(key.clone(), slot);
        buckets.push(Bucket {
            platform_rank,
            group_rank: group_rank(&shelf.group),
            seen_order: slot,
            group: PlaylistGroup {
                key,
                title,
                icon_url,
                dot_color,
                is_local: false,
                items: vec![Item::Shelf(idx, false)],
            },
        });
    }

    buckets.sort_by_key(|b| (b.platform_rank, b.group_rank, b.seen_order));
    let mut groups: Vec<PlaylistGroup> = buckets.into_iter().map(|b| b.group).collect();

    if !m.media.playlists.is_empty() {
        groups.push(PlaylistGroup {
            key: "local:created".to_owned(),
            title: "本地歌单".to_owned(),
            icon_url: String::new(),
            dot_color: 0x8e8e93,
            is_local: true,
            items: (0..m.media.playlists.len()).map(Item::LocalList).collect(),
        });
    }
    groups
}

/// 校验当前筛选键是否仍命中有效分组；失效时自动回退至「全部」避免空屏。
pub(super) fn resolve_filter<'a>(selected: &'a str, groups: &[PlaylistGroup]) -> &'a str {
    if !selected.is_empty() && groups.iter().any(|g| g.key == selected) {
        selected
    } else {
        ""
    }
}

struct ChipCursor {
    x: f32,
    t: f32,
    max_x: f32,
}

impl Scene {
    pub(super) fn collection_empty_card(&self, m: &Model, t: f32, w: f32) -> Result<f32> {
        let card = rect(X, t, w, 72.);
        self.p.water(card, 16., m.light, 0.7)?;
        self.p.text(
            "当前分类暂时没有可展示的内容",
            card,
            13.,
            Center,
            ink(m),
            0.62,
        )?;
        Ok(t + 90.)
    }

    pub(super) fn collection_footer(&self, m: &Model, t: f32, w: f32, text: &str) -> Result<f32> {
        if t < self.h && t + 36. > 0. {
            self.p.text(
                text,
                rect(X, t + 6., w, 24.),
                11.5,
                Center,
                ink(m),
                if m.light { 0.40 } else { 0.36 },
            )?;
        }
        Ok(t + 36.)
    }

    fn draw_filter_chip(
        &self,
        m: &mut Model,
        cur: &mut ChipCursor,
        text: &str,
        key: &str,
        selected: bool,
    ) -> Result<()> {
        let row_h = 30.;
        let chip_w = (estimate_text_width(text, 12.) + 26.).clamp(58., 240.);
        if cur.x + chip_w > cur.max_x && cur.x > X {
            cur.x = X;
            cur.t += row_h + 8.;
        }
        let r = rect(cur.x, cur.t, chip_w, row_h);
        if r.bottom > 0. && r.top < self.h {
            use std::hash::{DefaultHasher, Hash, Hasher};
            let mut slot = DefaultHasher::new();
            key.hash(&mut slot);
            let act = Action::Do(Cmd::FilterChip(slot.finish()));
            let (face, hover, press) = m.effect(Kind::Button, act, r);
            let (bg, bg_a, fg, fg_a, edge_col, edge_a) = if selected {
                if m.light {
                    (0x161820, 0.96, 0xffffff, 1., 0xffffff, 0.16)
                } else {
                    (0xf4f6fa, 0.96, 0x0e0f12, 1., 0xffffff, 0.22)
                }
            } else if m.light {
                (
                    0xffffff,
                    0.92 + 0.08 * hover,
                    0x141518,
                    0.86,
                    0x000000,
                    0.06 + 0.05 * hover,
                )
            } else {
                (
                    0xffffff,
                    0.085 + 0.065 * hover + 0.04 * press,
                    0xffffff,
                    0.88,
                    0xffffff,
                    0.12 + 0.08 * hover,
                )
            };
            self.p.fill(face, 15., bg, bg_a);
            self.p.edge(face, 15., edge_col, edge_a);
            self.p.text(
                text,
                face,
                12.,
                if selected { CenterBold } else { Center },
                fg,
                fg_a,
            )?;
            m.register(r, act);
            m.shell.carousels.push_chip(r, key.to_owned());
        }
        cur.x += chip_w + 8.;
        Ok(())
    }

    pub(super) fn collection_playlists(&self, m: &mut Model, mut t: f32) -> Result<f32> {
        if m.shell.carousels.take_scroll_reset() {
            m.scroll = 0.;
            m.target = 0.;
        }
        let w = (self.w - X - 36.).max(220.);
        let groups = build_groups(m);
        let total: usize = groups.iter().map(|g| g.items.len()).sum();

        let active_key = resolve_filter(m.shell.carousels.collection_filter(), &groups).to_owned();
        if active_key != m.shell.carousels.collection_filter() {
            m.shell.carousels.set_collection_filter(active_key.clone());
        }

        // 顶部筛选胶囊栏（左侧自适应折行）+ 右侧歌单导入/导出全部/新建入口。
        let actions_w = if m.media.playlists.is_empty() { 206. } else { 298. };
        let chip_right = X + (w - actions_w - 12.).max(140.);
        let mut bx = X + w;
        let create_btn = rect(bx - 96., t, 96., 30.);
        bx -= 104.;
        if create_btn.bottom > 0. && create_btn.top < self.h {
            label(&self.p, m, create_btn, "新建歌单", Cmd::Input(Edit::Create))?;
        }
        if !m.media.playlists.is_empty() {
            let export_btn = rect(bx - 84., t, 84., 30.);
            bx -= 92.;
            if export_btn.bottom > 0. && export_btn.top < self.h {
                label(&self.p, m, export_btn, "导出全部", Cmd::ExportAllPlaylists)?;
            }
        }
        let import_btn = rect(bx - 96., t, 96., 30.);
        if import_btn.bottom > 0. && import_btn.top < self.h {
            label(&self.p, m, import_btn, "导入 JSON", Cmd::ImportPlaylists)?;
        }
        if !groups.is_empty() {
            let mut cur = ChipCursor {
                x: X,
                t,
                max_x: chip_right,
            };
            let all_label = format!("全部 ({total})");
            self.draw_filter_chip(m, &mut cur, &all_label, "", active_key.is_empty())?;
            for group in &groups {
                let text = format!("{} ({})", group.title, group.items.len());
                self.draw_filter_chip(m, &mut cur, &text, &group.key, active_key == group.key)?;
            }
            t = cur.t + 48.;
        } else {
            t += 44.;
            return self.collection_empty_card(m, t, w);
        }

        let card_w = 172.;
        let card_h = 236.;
        let gap_x = 18.;
        let gap_y = 22.;
        let cols = ((w + gap_x) / (card_w + gap_x)).floor().max(1.) as usize;
        let step_y = card_h + gap_y;
        let c = ink(m);
        let mut shown_total = 0;

        for group in groups
            .iter()
            .filter(|g| active_key.is_empty() || g.key == active_key)
        {
            shown_total += group.items.len();
            // 分组标题行：左侧 24×24 平台/本地微图标 + 18px 粗体标题，右侧「N 个歌单」胶囊。
            if t + 28. > 0. && t < self.h {
                let icon_box = rect(X, t + 1., 24., 24.);
                let plate = if m.light { 0x000000 } else { 0xffffff };
                let plate_a = if m.light { 9. / 255. } else { 18. / 255. };
                self.p.fill(icon_box, 6., plate, plate_a);
                if group.is_local {
                    self.p.text("\u{e8d6}", icon_box, 13., Icon, c, 0.62)?;
                } else {
                    self.source_mark(m, icon_box, 6., &group.icon_url, group.dot_color, 10.)?;
                }
                let count_label = format!("{} 个歌单", group.items.len());
                let badge_w = (estimate_text_width(&count_label, 11.2) + 18.).clamp(54., 112.);
                self.p.text(
                    &group.title,
                    rect(X + 33., t, (w - 33. - badge_w - 12.).max(60.), 26.),
                    18.,
                    Bold,
                    c,
                    0.95,
                )?;
                let badge = rect(X + w - badge_w, t + 2., badge_w, 22.);
                self.p.fill(badge, 9., plate, plate_a);
                self.p
                    .text(&count_label, badge, 11.2, CenterBold, c, 0.62)?;
            }
            t += 40.;

            let rows = group.items.len().div_ceil(cols);
            let grid_bottom = t + rows as f32 * step_y;
            if grid_bottom > 0. && t < self.h {
                let start = ((-t / step_y).floor().max(0.) as usize) * cols;
                let end = (((self.h - t) / step_y).ceil().max(0.) as usize) * cols;
                for (n, &item) in group.items.iter().enumerate().take(end).skip(start) {
                    let x = X + (n % cols) as f32 * (card_w + gap_x);
                    let y = t + (n / cols) as f32 * step_y;
                    self.large_playlist_card(m, item, rect(x, y, card_w, card_h))?;
                }
            }
            t = grid_bottom + 12.;
        }

        let summary = format!("已展示全部 {shown_total} 个歌单");
        self.collection_footer(m, t, w, &summary)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        media::Playlist,
        online::{Plugin, Shelf},
    };

    fn plugin(id: &str, name: &str) -> Plugin {
        let mut p = Plugin::default();
        p.id = id.into();
        p.name = name.into();
        p.enabled = true;
        p
    }

    fn shelf(source: &str, group: &str, name: &str) -> Shelf {
        let mut s = Shelf::default();
        s.account = true;
        s.kind = "playlist".into();
        s.source = source.into();
        s.group = group.into();
        s.name = name.into();
        s
    }

    #[test]
    fn groups_playlists_by_platform_and_category_then_local() {
        let mut m = Model::new();
        m.online.plugins.push(plugin("alpha", "甲平台"));
        m.online.plugins.push(plugin("beta", "乙平台"));
        m.online.shelves.push(shelf("beta", "收藏的歌单", "乙收藏"));
        m.online
            .shelves
            .push(shelf("alpha", "收藏的歌单", "甲收藏"));
        m.online
            .shelves
            .push(shelf("alpha", "创建的歌单", "甲创建"));
        m.media.playlists.push(Playlist {
            name: "本地自建".into(),
            tracks: vec![],
            ..Default::default()
        });

        let groups = build_groups(&m);
        let titles: Vec<&str> = groups.iter().map(|g| g.title.as_str()).collect();
        assert_eq!(
            titles,
            vec![
                "甲平台 · 创建的歌单",
                "甲平台 · 收藏的歌单",
                "乙平台 · 收藏的歌单",
                "本地歌单"
            ]
        );
        assert_eq!(resolve_filter(&groups[1].key, &groups), groups[1].key);
        assert_eq!(resolve_filter("missing:key", &groups), "");

        m.online.selected = "alpha".into();
        let single = build_groups(&m);
        let single_titles: Vec<&str> = single.iter().map(|g| g.title.as_str()).collect();
        assert_eq!(single_titles, vec!["创建的歌单", "收藏的歌单", "本地歌单"]);
    }

    #[test]
    fn chip_commits_on_release_and_cancels_on_drag_or_leave() {
        for page in [Page::Collection, Page::Browse(Row::Mine)] {
            let mut m = Model::new();
            m.page = page;
            let chip = rect(276., 140., 110., 30.);
            m.register(chip, Action::Do(Cmd::Block));
            m.shell
                .carousels
                .push_chip(chip, "5:alpha:创建的歌单".into());

            // 按下瞬间不切筛选，松手后才生效并触发滚动复位。
            m.down(310., 155.);
            assert_eq!(m.shell.carousels.collection_filter(), "");
            assert!(!m.shell.carousels.take_scroll_reset());
            m.up(310., 155., false);
            assert_eq!(m.shell.carousels.collection_filter(), "5:alpha:创建的歌单");
            assert!(m.shell.carousels.take_scroll_reset());

            // 未收到抬起就失去捕获，不能提交筛选。
            let pending = rect(524., 140., 72., 30.);
            m.register(pending, Action::Do(Cmd::FilterChip(4)));
            m.shell.carousels.push_chip(pending, "pending".into());
            m.down(539., 152.);
            m.up(0., 0., true);
            assert_eq!(m.shell.carousels.collection_filter(), "5:alpha:创建的歌单");

            // 拖动超过阈值时取消点击，不改变筛选键。
            let all_chip = rect(394., 140., 80., 30.);
            m.register(all_chip, Action::Do(Cmd::Block));
            m.shell.carousels.push_chip(all_chip, String::new());
            m.down(410., 155.);
            m.pointer(418., 155.);
            m.up(418., 155., false);
            assert_eq!(m.shell.carousels.collection_filter(), "5:alpha:创建的歌单");
            assert!(!m.shell.carousels.take_scroll_reset());

            // 移出芯片范围即使距离小于阈值也不误触发。
            m.down(396., 155.);
            m.pointer(392., 155.);
            m.up(392., 155., false);
            assert_eq!(m.shell.carousels.collection_filter(), "5:alpha:创建的歌单");
        }
    }
}
