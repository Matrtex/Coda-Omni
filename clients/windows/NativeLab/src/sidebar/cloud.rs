// 侧栏云歌单分组、账号声源隔离、底部账号汇总、滚动布局与命中裁切。
use super::PlaylistCover;
use crate::{
    interactions::Kind,
    model::{Action, Model, Page},
    online::Shelf,
    paint::{rect, Font::*, Paint, Rect},
    shell::Cmd,
    view::{ink, Scene},
    widgets::primary,
};
use std::collections::HashMap;
use windows::core::Result;

pub(super) const SOURCE_HEADER_Y: f32 = 58.;
pub(super) const SOURCE_PILL_Y: f32 = 82.;
pub(super) const CONTENT_TOP_PAD: f32 = 4.;
pub(super) const NAV_ROW_H: f32 = 34.;
pub(super) const NAV_ROW_STRIDE: f32 = 37.;
pub(super) const SECTION_HEADER_H: f32 = 34.;
pub(super) const PLAYLIST_HEADER_GAP: f32 = 14.;
pub(super) const PLAYLIST_HEADER_STRIDE: f32 = 30.;
pub(super) const SYNC_HINT_TOP_GAP: f32 = 8.;
pub(super) const SYNC_HINT_H: f32 = 111.;
pub(super) const SYNC_HINT_BOTTOM_GAP: f32 = 11.;
pub(super) const GROUP_TOP_GAP: f32 = 2.;
pub(super) const GROUP_HEADER_H: f32 = 25.;
pub(super) const GROUP_HEADER_STRIDE: f32 = 28.;
pub(super) const GROUP_BOTTOM_GAP: f32 = 4.;
pub(super) const PLAYLIST_ROW_H: f32 = 35.;
pub(super) const PLAYLIST_ROW_STRIDE: f32 = 37.;
pub(super) const CONTENT_BOTTOM_PAD: f32 = 8.;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct CloudGroup {
    pub key: String,
    pub title: String,
    pub first_index: usize,
    pub items: Vec<usize>,
    pub collapsed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct AccountSummary {
    pub title: String,
    pub avatar: String,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct ScrollThumb {
    pub rect: Rect,
    pub radius: f32,
    pub hovered: bool,
}

pub(super) struct SidebarPlan {
    pub top: f32,
    pub bottom: f32,
    pub groups: Vec<CloudGroup>,
    pub show_sync_hint: bool,
    pub hint_height: f32,
    pub show_local: bool,
    pub side_limit: f32,
}

/// 归一化分组展示名称：空值按「歌单」归类。
pub(crate) fn group_label(item: &Shelf) -> &str {
    let trimmed = item.group.trim();
    if trimmed.is_empty() {
        "歌单"
    } else {
        trimmed
    }
}

/// 生成声源隔离的稳定折叠键，避免不同平台的同名分组互相影响。
pub(crate) fn group_key(item: &Shelf) -> String {
    let source = item.source.trim().to_ascii_lowercase();
    format!("{}:{}:{}", source.len(), source, group_label(item))
}

pub(super) fn is_aggregate(selected: &str) -> bool {
    let s = selected.trim();
    s.is_empty() || s.eq_ignore_ascii_case("aggregate")
}

pub(super) fn has_scope_login(m: &Model) -> bool {
    let aggregate = is_aggregate(&m.online.selected);
    m.online
        .plugins
        .iter()
        .any(|p| p.enabled && !p.lx && p.logged_in && (aggregate || p.id == m.online.selected))
}

/// 首页与侧栏共用当前平台的头像，不可用时依次查找其他已登录的账号。
pub(crate) fn account_summary(m: &Model) -> AccountSummary {
    let mut count = 0;
    let mut first = None;
    let mut avatar = "";
    for p in m
        .online
        .plugins
        .iter()
        .filter(|p| p.enabled && !p.lx && p.logged_in)
    {
        first.get_or_insert(p);
        count += 1;
        if (avatar.is_empty() || p.id == m.online.selected) && !p.avatar.trim().is_empty() {
            avatar = p.avatar.as_str();
        }
    }
    let title = match first {
        None => "登录账号".into(),
        Some(_) if count > 1 => format!("已登录 {count} 个平台"),
        Some(p) if p.nickname.trim().is_empty() => p.name.clone(),
        Some(p) => p.nickname.clone(),
    };
    AccountSummary {
        title,
        avatar: avatar.into(),
    }
}

fn group_rank(item: &Shelf) -> u8 {
    match item.group.trim() {
        "创建的歌单" => 10,
        "收藏的歌单" => 20,
        "" => 40,
        _ => 30,
    }
}

/// 按当前声源范围与已登录账号严格筛选账户云歌单，并保留 m.online.shelves 原始索引。
pub(super) fn cloud_groups(m: &Model) -> Vec<CloudGroup> {
    let aggregate = is_aggregate(&m.online.selected);
    let eligible: HashMap<&str, (usize, &str)> = m
        .online
        .plugins
        .iter()
        .enumerate()
        .filter(|(_, p)| {
            p.enabled && !p.lx && p.logged_in && (aggregate || p.id == m.online.selected)
        })
        .map(|(rank, p)| {
            let name = if p.name.trim().is_empty() {
                p.id.as_str()
            } else {
                p.name.as_str()
            };
            (p.id.as_str(), (rank, name))
        })
        .collect();
    if eligible.is_empty() {
        return Vec::new();
    }

    struct Bucket {
        platform_rank: usize,
        group_rank: u8,
        seen_order: usize,
        group: CloudGroup,
    }

    let mut buckets: Vec<Bucket> = Vec::new();
    let mut by_key: HashMap<String, usize> = HashMap::new();
    for (idx, shelf) in m.online.shelves.iter().enumerate() {
        if !shelf.account
            || shelf.kind != "playlist"
            || shelf.id.trim().is_empty()
            || shelf.name.trim().is_empty()
        {
            continue;
        }
        let Some(&(platform_rank, platform_name)) = eligible.get(shelf.source.as_str()) else {
            continue;
        };
        let key = group_key(shelf);
        if let Some(&slot) = by_key.get(&key) {
            buckets[slot].group.items.push(idx);
            continue;
        }
        let label = group_label(shelf);
        let title = if aggregate {
            format!("{platform_name} · {label}")
        } else {
            label.to_string()
        };
        let slot = buckets.len();
        by_key.insert(key.clone(), slot);
        buckets.push(Bucket {
            platform_rank,
            group_rank: group_rank(shelf),
            seen_order: slot,
            group: CloudGroup {
                collapsed: m.shell.collapsed_groups.contains(&key),
                key,
                title,
                first_index: idx,
                items: vec![idx],
            },
        });
    }
    buckets.sort_by_key(|b| (b.platform_rank, b.group_rank, b.seen_order));
    buckets.into_iter().map(|b| b.group).collect()
}

pub(super) fn show_sync_hint(m: &Model, has_cloud_groups: bool) -> bool {
    let logged = has_scope_login(m);
    if is_aggregate(&m.online.selected) {
        !logged
    } else {
        !logged || (!has_cloud_groups && !m.online.loading_library())
    }
}

pub(super) fn is_active_cloud_playlist(m: &Model, shelf: &Shelf) -> bool {
    !m.stage.open
        && m.page == Page::Remote
        && m.shell.detail.as_ref().is_some_and(|item| {
            item.id == shelf.id && item.kind == shelf.kind && item.source == shelf.source
        })
}

/// 区分有平台与无平台时的滚动区起点，确保顶部品牌与声源选择器间距同 WPF 一致。
pub(super) fn scroll_top(has_platforms: bool) -> f32 {
    if has_platforms {
        130.
    } else {
        58.
    }
}

pub(super) fn scroll_bottom(window_h: f32) -> f32 {
    (window_h - 66.).max(0.)
}

/// 在绘制前一次性规划侧栏分组与总内容高度，使滚动上限在折叠或切换声源首帧即时收敛。
pub(super) fn build_plan(m: &Model, window_h: f32) -> SidebarPlan {
    let top = scroll_top(!m.online.plugins.is_empty());
    let bottom = scroll_bottom(window_h);
    let groups = cloud_groups(m);
    let hint = show_sync_hint(m, !groups.is_empty());
    let show_local = is_aggregate(&m.online.selected) && !m.media.playlists.is_empty();

    let mut content_h = CONTENT_TOP_PAD
        + NAV_ROW_STRIDE * 5.
        + SECTION_HEADER_H
        + NAV_ROW_STRIDE * 2.
        + PLAYLIST_HEADER_GAP
        + PLAYLIST_HEADER_STRIDE;
    let hint_room = bottom - top - content_h - SYNC_HINT_TOP_GAP;
    let hint_height = if hint_room < SYNC_HINT_H { 42. } else { SYNC_HINT_H };
    if hint {
        content_h += SYNC_HINT_TOP_GAP + hint_height + SYNC_HINT_BOTTOM_GAP;
    }
    for group in &groups {
        content_h += GROUP_TOP_GAP + GROUP_HEADER_STRIDE;
        if !group.collapsed {
            content_h += PLAYLIST_ROW_STRIDE * group.items.len() as f32;
        }
        content_h += GROUP_BOTTOM_GAP;
    }
    if show_local {
        if !groups.is_empty() {
            content_h += GROUP_TOP_GAP + GROUP_HEADER_STRIDE;
        }
        content_h += PLAYLIST_ROW_STRIDE * m.media.playlists.len() as f32;
    }
    content_h += CONTENT_BOTTOM_PAD;
    let side_limit = (content_h - (bottom - top).max(0.)).max(0.);
    SidebarPlan {
        top,
        bottom,
        groups,
        show_sync_hint: hint,
        hint_height,
        show_local,
        side_limit,
    }
}

pub(super) fn clip_rect(r: Rect, top: f32, bottom: f32) -> Option<Rect> {
    let t = r.top.max(top);
    let b = r.bottom.min(bottom);
    (b > t && r.right > r.left).then_some(Rect {
        left: r.left,
        top: t,
        right: r.right,
        bottom: b,
    })
}

/// 将滚动区内新注册的所有命中区域裁切到可视视口，防止滚出或半裁切条目越界抢占命中。
pub(super) fn clamp_hotspots(m: &mut Model, start: usize, top: f32, bottom: f32) {
    let mut write = start;
    for read in start..m.hotspots.len() {
        let (r, a) = m.hotspots[read];
        if let Some(clipped) = clip_rect(r, top, bottom) {
            m.hotspots[write] = (clipped, a);
            write += 1;
        }
    }
    m.hotspots.truncate(write);
}

/// 计算右侧细胶囊悬浮滚动条位置与宽度，不可滚时隐藏。
pub(super) fn scrollbar_thumb(
    top: f32,
    bottom: f32,
    offset: f32,
    limit: f32,
    cursor: (f32, f32),
) -> Option<ScrollThumb> {
    if limit <= 0.5 {
        return None;
    }
    let viewport_h = (bottom - top).max(0.);
    let track_top = top + 6.;
    let track_h = (bottom - 6.) - track_top;
    if viewport_h <= 1. || track_h <= 20. {
        return None;
    }
    let thumb_h =
        (track_h * (viewport_h / (viewport_h + limit)).clamp(0.05, 1.)).clamp(34., track_h);
    let thumb_y = track_top + (track_h - thumb_h) * (offset / limit).clamp(0., 1.);
    let hovered = cursor.0 >= 224. && cursor.0 <= 239. && cursor.1 >= top && cursor.1 <= bottom;
    let width = if hovered { 6.5 } else { 4.5 };
    Some(ScrollThumb {
        rect: rect(236.5 - width, thumb_y, width, thumb_h),
        radius: width * 0.5,
        hovered,
    })
}

fn ensure_clip(p: &Paint, viewport: Rect, clipped: &mut bool) {
    if !*clipped {
        p.clip(viewport);
        *clipped = true;
    }
}

impl Scene {
    /// 绘制「我的歌单」下方的空态提示卡、云歌单折叠分组与本地自建歌单。
    pub(super) fn sidebar_playlists(
        &mut self,
        m: &mut Model,
        plan: &SidebarPlan,
        viewport: Rect,
        mut y: f32,
        clipped: &mut bool,
    ) -> Result<()> {
        let light = m.light;
        let c = ink(m);
        let hover_tint = if light { 0x000000 } else { 0xffffff };
        let (top, bottom) = (plan.top, plan.bottom);

        // 空态云歌单同步提示卡（保留既有视觉配色与文案）。
        if plan.show_sync_hint {
            y += SYNC_HINT_TOP_GAP;
            if y < bottom && y + plan.hint_height > top {
                ensure_clip(&self.p, viewport, clipped);
                let logged_in = has_scope_login(m);
                let card = rect(18., y, 203., plan.hint_height);
                self.p
                    .fill(card, 14., hover_tint, if light { 0.047 } else { 0.10 });
                self.p
                    .edge(card, 14., hover_tint, if light { 0.012 } else { 0.13 });
                let compact = plan.hint_height < SYNC_HINT_H;
                self.p.text(
                    "同步你的云端歌单",
                    rect(30., y + 10., 104., 19.),
                    12.,
                    Bold,
                    c,
                    0.80,
                )?;
                if !compact {
                    self.p.wrapped(
                        if logged_in {
                            "暂未获取到歌单，可点击下方按钮重新同步。"
                        } else {
                            "登录已下载的音乐平台账号，个人歌单与收藏将自动出现在这里"
                        },
                        rect(30., y + 28., 179., 36.),
                        11.,
                        c,
                        0.62,
                    )?;
                }
                let button = if compact {
                    rect(140., y + 8., 72., 26.)
                } else {
                    rect(30., y + 74., 72., 26.)
                };
                if button.bottom > top && button.top < bottom {
                    primary(
                        &self.p,
                        m,
                        button,
                        if logged_in {
                            "刷新同步"
                        } else {
                            "管理账号"
                        },
                        if logged_in {
                            Cmd::Refresh
                        } else {
                            Cmd::Go(Page::Sources)
                        },
                    )?;
                }
            }
            y += plan.hint_height + SYNC_HINT_BOTTOM_GAP;
        }

        // 云歌单分组与展开/折叠条目。
        for group in &plan.groups {
            y += GROUP_TOP_GAP;
            let header_r = rect(14., y, 212., GROUP_HEADER_H);
            if let Some(hit) = clip_rect(header_r, top, bottom) {
                ensure_clip(&self.p, viewport, clipped);
                let action = Action::Do(Cmd::ToggleGroup(group.first_index));
                let (_, hover, _) = m.effect(Kind::Button, action, hit);
                if hover > 0.001 {
                    self.p.fill(
                        header_r,
                        8.,
                        hover_tint,
                        if light { 9. / 255. } else { 18. / 255. } * hover,
                    );
                }
                self.p.text(
                    &group.title,
                    rect(25., y, 152., GROUP_HEADER_H),
                    11.,
                    Bold,
                    c,
                    0.50,
                )?;
                self.p.text(
                    &group.items.len().to_string(),
                    rect(178., y, 28., GROUP_HEADER_H),
                    10.5,
                    Center,
                    c,
                    0.46,
                )?;
                let glyph = if group.collapsed {
                    "\u{e76c}"
                } else {
                    "\u{e70d}"
                };
                self.p
                    .text(glyph, rect(209., y + 8.5, 8., 8.), 7.5, Icon, c, 0.48)?;
                m.register(hit, action);
            }
            y += GROUP_HEADER_STRIDE;

            if !group.collapsed {
                for &idx in &group.items {
                    let r = rect(14., y, 212., PLAYLIST_ROW_H);
                    if let Some(hit) = clip_rect(r, top, bottom) {
                        if let Some(shelf) = m.online.shelves.get(idx) {
                            let name = shelf.name.clone();
                            let cover_url = shelf.cover.clone();
                            let count = shelf
                                .track_count
                                .filter(|&n| n > 0)
                                .map(|n| n.to_string())
                                .unwrap_or_default();
                            let active = is_active_cloud_playlist(m, shelf);
                            let action = Action::Do(Cmd::Shelf(idx, false));
                            let cover = if cover_url.is_empty() {
                                PlaylistCover::None
                            } else {
                                PlaylistCover::Remote(&cover_url)
                            };
                            self.sidebar_playlist_row(
                                m, r, hit, viewport, action, active, cover, &name, &count, clipped,
                            )?;
                        }
                    }
                    y += PLAYLIST_ROW_STRIDE;
                }
            }
            y += GROUP_BOTTOM_GAP;
        }

        // 本地自建歌单（仅全部声源视图下呈现，不与单一在线声源混杂）。
        if plan.show_local {
            if !plan.groups.is_empty() {
                y += GROUP_TOP_GAP;
                if y + GROUP_HEADER_H > top && y < bottom {
                    ensure_clip(&self.p, viewport, clipped);
                    self.p.text(
                        "本地歌单",
                        rect(25., y, 152., GROUP_HEADER_H),
                        11.,
                        Bold,
                        c,
                        0.50,
                    )?;
                    self.p.text(
                        &m.media.playlists.len().to_string(),
                        rect(187., y, 31., GROUP_HEADER_H),
                        10.5,
                        Center,
                        c,
                        0.46,
                    )?;
                }
                y += GROUP_HEADER_STRIDE;
            }
            for i in 0..m.media.playlists.len() {
                let r = rect(14., y, 212., PLAYLIST_ROW_H);
                if let Some(hit) = clip_rect(r, top, bottom) {
                    let action = Action::Do(Cmd::Go(Page::Playlist(i)));
                    let active = !m.stage.open && m.page == Page::Playlist(i);
                    let embedded = m.media.playlists[i].cover_image.clone();
                    let cover = if let Some(ref img) = embedded {
                        PlaylistCover::Embedded(img)
                    } else {
                        m.media.playlists[i]
                            .tracks
                            .first()
                            .copied()
                            .map_or(PlaylistCover::None, PlaylistCover::Local)
                    };
                    let name = m.media.playlists[i].name.clone();
                    let count = m.media.playlists[i].tracks.len().to_string();
                    self.sidebar_playlist_row(
                        m, r, hit, viewport, action, active, cover, &name, &count, clipped,
                    )?;
                }
                y += PLAYLIST_ROW_STRIDE;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
