// 搜索结果歌手圆形肖像、专辑卡片、资料库歌单、空态与远程详情加载页脚。
#[cfg(test)]
use super::search::{
    is_empty_search_query, matching_library_tracks, search_banner_state, search_status_summary,
    SearchBanner,
};
use super::{
    badges::{resolve_badge, responsive_columns, should_show_badge, SourceBadge},
    X,
};
use crate::{
    glass::Variant,
    model::{Action, Model, Page},
    paint::{rect, Font::*},
    shell::Cmd,
    view::{ink, Scene},
};
use windows::core::Result;

impl Scene {
    pub(super) fn remote_detail(&mut self, m: &mut Model, mut t: f32) -> Result<f32> {
        let w = self.w - X - 36.;
        let c = ink(m);
        if m.shell.busy && m.online.songs.is_empty() && m.online.results.is_empty() {
            self.p.loading_full(
                m,
                rect(X, t + 16., w, 130.),
                "正在加载曲目列表…",
                "严格从当前来源平台读取",
            )?;
            return Ok(t + 160.);
        }
        if !m.shell.busy && m.online.songs.is_empty() && m.online.results.is_empty() {
            self.p.fill(
                rect(X, t, w, 72.),
                16.,
                if m.light { 0xf2f3f6 } else { 0x16161a },
                1.,
            );
            self.p.text(
                "暂时未能加载到曲目，请返回重试",
                rect(X, t, w, 72.),
                13.,
                Center,
                c,
                0.62,
            )?;
            return Ok(t + 92.);
        }
        if !m.online.results.is_empty() {
            t = self.shelves(m, t, true)?;
        }
        if !m.online.songs.is_empty() {
            t = self.remote_rows(m, t, false)?;
        }
        if m.online.can_prefetch() && t - self.h < 360. {
            m.online.more();
        }
        if m.shell.busy && !m.online.songs.is_empty() {
            self.p
                .loading_compact(m, rect(X, t, w, 34.), "正在加载更多曲目…", true, 1.)?;
            t += 46.;
        } else if m.online.has_more {
            self.material_button(
                m,
                rect(X + (w - 120.) * 0.5, t, 120., 34.),
                "加载更多",
                Cmd::More,
                Variant::Standalone,
            )?;
            t += 46.;
        }
        Ok(t)
    }

    pub(super) fn search_artist_row(
        &self,
        m: &mut Model,
        t: f32,
        w: f32,
        indices: &[usize],
    ) -> Result<f32> {
        self.section_title(m, t, "歌手", None)?;
        let cols = responsive_columns(w + 14., 148., 5, 10);
        let step = (w + 14.) / cols as f32;
        let show_badge = should_show_badge(&m.online.selected);
        let c = ink(m);
        let start = t + 40.;
        let shown = indices.len().min(cols);
        let row_h = if show_badge { 154. } else { 138. };

        if start + row_h > 0. && start < self.h {
            for (slot, &orig_idx) in indices.iter().take(shown).enumerate() {
                let item = m.online.results[orig_idx].clone();
                let badge: Option<SourceBadge> =
                    show_badge.then(|| resolve_badge(&item.source, &m.online.plugins));
                let cx = X + slot as f32 * step + (step - 14.) * 0.5;
                let portrait = rect(cx - 52., start, 104., 104.);
                self.artist_portrait(m, portrait, &item.name, &item.cover, badge.as_ref())?;
                self.p.text(
                    &item.name,
                    rect(cx - 56., start + 112., 112., 19.),
                    12.5,
                    Center,
                    c,
                    0.94,
                )?;
                if let Some(ref b) = badge {
                    self.p.text(
                        &b.label,
                        rect(cx - 56., start + 132., 112., 16.),
                        10.8,
                        Center,
                        c,
                        0.48,
                    )?;
                }
                m.register(
                    rect(cx - 56., start, 112., row_h),
                    Action::Do(Cmd::Shelf(orig_idx, true)),
                );
            }
        }
        Ok(start + row_h + 18.)
    }

    pub(super) fn search_album_grid(
        &self,
        m: &mut Model,
        t: f32,
        w: f32,
        heading: &str,
        indices: &[usize],
    ) -> Result<f32> {
        self.section_title(m, t, heading, None)?;
        let cols = responsive_columns(w + 18., 202., 4, 8);
        let gap = 18.;
        let side = (w - gap * (cols - 1) as f32) / cols as f32;
        let show_badge = should_show_badge(&m.online.selected);
        let c = ink(m);
        let start = t + 40.;
        let cell_h = side + 58.;
        let shown = indices.len().min(cols * 2);
        let rows = shown.div_ceil(cols);

        for (slot, &orig_idx) in indices.iter().take(shown).enumerate() {
            let r_idx = slot / cols;
            let c_idx = slot % cols;
            let y = start + r_idx as f32 * cell_h;
            if y + cell_h < 0. || y > self.h {
                continue;
            }
            let x = X + c_idx as f32 * (side + gap);
            let item = m.online.results[orig_idx].clone();
            let cover = rect(x, y, side, side);
            let action = Action::Do(Cmd::Shelf(orig_idx, true));
            let (face, _, _) = m.effect(crate::interactions::Kind::Card, action, cover);
            self.remote_image(m, &item.cover, face, 14.)?;
            if show_badge {
                let badge = resolve_badge(&item.source, &m.online.plugins);
                self.album_overlay_badge(m, face, &badge)?;
            }
            self.p.text(
                &item.name,
                rect(x, y + side + 8., side, 20.),
                13.,
                Bold,
                c,
                0.94,
            )?;
            let sub = if item.artist.is_empty() {
                resolve_badge(&item.source, &m.online.plugins).label
            } else {
                item.artist.clone()
            };
            self.p.text(
                &sub,
                rect(x, y + side + 29., side, 18.),
                11.5,
                Text,
                c,
                0.60,
            )?;
            m.register(rect(x, y, side, side + 48.), action);
        }
        Ok(start + rows as f32 * cell_h + 14.)
    }

    pub(super) fn search_local_playlists(
        &self,
        m: &mut Model,
        t: f32,
        w: f32,
        indices: &[usize],
    ) -> Result<f32> {
        self.section_title(m, t, "我的歌单", None)?;
        let cols = responsive_columns(w + 16., 196., 3, 6);
        let gap = 16.;
        let side = (w - gap * (cols - 1) as f32) / cols as f32;
        let c = ink(m);
        let start = t + 40.;
        let cell_h = side + 58.;
        let rows = indices.len().div_ceil(cols);

        for (slot, &pl_idx) in indices.iter().enumerate() {
            let r_idx = slot / cols;
            let c_idx = slot % cols;
            let y = start + r_idx as f32 * cell_h;
            if y + cell_h < 0. || y > self.h {
                continue;
            }
            let x = X + c_idx as f32 * (side + gap);
            let pl = &m.media.playlists[pl_idx];
            let name = pl.name.clone();
            let track_count = pl.tracks.len();
            let first_track = pl.tracks.first().copied();
            let cover = rect(x, y, side, side);
            if let Some(id) = first_track {
                self.p.queue_cover(m, id);
                self.p.image(id, cover, 14., false, 1.)?;
            } else {
                self.p
                    .fill(cover, 14., if m.light { 0xededf1 } else { 0x1b1c22 }, 1.);
                self.p.text("\u{e8d6}", cover, 34., Icon, c, 0.45)?;
            }
            self.p
                .text(&name, rect(x, y + side + 8., side, 20.), 13., Bold, c, 0.94)?;
            self.p.text(
                &format!("本地歌单 · {track_count} 首"),
                rect(x, y + side + 29., side, 18.),
                11.5,
                Text,
                c,
                0.60,
            )?;
            m.register(
                rect(x, y, side, side + 48.),
                Action::Do(Cmd::Go(Page::Playlist(pl_idx))),
            );
        }
        Ok(start + rows as f32 * cell_h + 14.)
    }

    pub(super) fn search_empty_state(&mut self, m: &mut Model, t: f32, w: f32) -> Result<f32> {
        let c = ink(m);
        let cx = X + w * 0.5;
        self.p.text(
            "未找到匹配内容",
            rect(X, t + 56., w, 28.),
            18.,
            Center,
            c,
            0.94,
        )?;
        self.p.text(
            "可尝试更换关键词，或切换右上角「全部声源 / 你的资料库」继续检索",
            rect(X, t + 90., w, 22.),
            12.5,
            Center,
            c,
            0.54,
        )?;
        self.material_button(
            m,
            rect(cx - 56., t + 126., 112., 34.),
            "返回专辑墙",
            Cmd::Go(Page::Wall),
            Variant::Standalone,
        )?;
        Ok(t + 190.)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::media::Track;
    use std::path::PathBuf;

    #[test]
    fn large_search_reuses_hits_until_data_or_query_changes() {
        let mut m = Model::new();
        for i in 0..10_000 {
            m.media.tracks.push(Track {
                path: PathBuf::from("C:/fixture.wav"),
                title: format!("曲目{i}"),
                artist: String::new(),
                album: String::new(),
                duration: 0.,
            });
        }
        assert!(m.update_search_hits("曲目"));
        assert_eq!(m.shell.selection.len(), 10_000);
        for _ in 0..144 {
            assert!(!m.update_search_hits("曲目"));
        }
        m.media.revision += 1;
        assert!(m.update_search_hits("曲目"));
        assert!(m.update_search_hits("曲目9999"));
        assert_eq!(m.shell.selection, [9999]);
    }

    #[test]
    fn empty_search_never_dumps_local_library() {
        let mut m = Model::new();
        m.media.tracks.push(Track {
            path: PathBuf::from("C:/music/a.flac"),
            title: "晴天".into(),
            artist: "歌手甲".into(),
            album: "叶惠美".into(),
            duration: 240.,
        });
        assert!(is_empty_search_query(""));
        assert!(is_empty_search_query("   \t"));
        assert!(matching_library_tracks(&m, "").is_empty());
        assert!(matching_library_tracks(&m, "   ").is_empty());
        assert_eq!(matching_library_tracks(&m, "晴天"), vec![0]);
        assert_eq!(matching_library_tracks(&m, "叶惠美"), vec![0]);
        assert!(matching_library_tracks(&m, "不存在").is_empty());
    }

    #[test]
    fn streaming_and_library_banner_states_and_summaries_align() {
        assert_eq!(
            search_banner_state(true, false, false),
            SearchBanner::FullLoading
        );
        assert_eq!(
            search_banner_state(true, false, true),
            SearchBanner::StreamingAppend
        );
        assert_eq!(
            search_banner_state(false, false, false),
            SearchBanner::EmptyResults
        );
        assert_eq!(search_banner_state(false, false, true), SearchBanner::None);
        assert_eq!(
            search_banner_state(true, true, false),
            SearchBanner::EmptyResults
        );

        let mut m = Model::new();
        m.shell.busy = true;
        assert_eq!(
            search_status_summary(&m, "夜曲", 5, 1, 2, 0, 0),
            "跨平台聚合 · 已加载 5 首单曲，持续补全中…"
        );
        m.shell.busy = false;
        assert_eq!(
            search_status_summary(&m, "夜曲", 5, 1, 2, 0, 0),
            "跨平台聚合 · 5 首单曲 · 1 位歌手 · 2 张专辑"
        );
        m.mosaic.library_only = true;
        assert_eq!(
            search_status_summary(&m, "夜曲", 5, 1, 2, 3, 1),
            "你的资料库 · 3 首曲目 · 1 个歌单"
        );
    }
}
