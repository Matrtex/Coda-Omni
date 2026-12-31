// 搜索框实时联想与自动补全下拉浮层：纯本地防抖匹配（搜索历史、热搜词、资料库、歌单、缓存），静息零 GPU 占用。
use crate::{
    glass::{self, Variant},
    model::{Action, Model, Page},
    paint::{inside, rect, Font::*, Rect},
    shell::{Cmd, Edit},
    view::Scene,
};
use std::{
    collections::HashSet,
    time::{Duration, Instant},
};
use windows::core::Result;

const SUGGEST_DEBOUNCE: Duration = Duration::from_millis(60);
const MAX_SUGGESTIONS: usize = 8;
const ROW_H: f32 = 36.;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SuggestItem {
    pub text: String,
    pub subtitle: String,
    pub tag: &'static str,
    pub glyph: &'static str,
}

#[derive(Default)]
pub struct SuggestState {
    draft: String,
    built_for: Option<(String, bool, usize, usize)>,
    pending_since: Option<Instant>,
    pub items: Vec<SuggestItem>,
    pub selected: Option<usize>,
    pub dismissed: bool,
    panel_rect: Option<Rect>,
    row_rects: Vec<(usize, Rect)>,
}

impl SuggestState {
    /// 搜索框获得焦点时立即解除收起态并触发首帧无防抖联想填充（覆盖空输入时的历史/热搜/资料库联想）。
    pub fn on_focus(&mut self) {
        self.dismissed = false;
        self.built_for = None;
        self.pending_since = None;
    }

    pub fn set_draft(&mut self, text: &str) -> bool {
        if self.draft == text {
            return false;
        }
        self.draft.clear();
        self.draft.push_str(text);
        self.dismissed = false;
        self.selected = None;
        self.built_for = None;
        if text.trim().is_empty() {
            // 空输入聚焦无需防抖，立刻展示搜索历史 + 热门搜索 / 资料库快捷联想。
            self.pending_since = None;
        } else {
            self.pending_since = Some(Instant::now());
        }
        true
    }

    pub fn dismiss(&mut self) {
        self.dismissed = true;
        self.selected = None;
        self.pending_since = None;
        self.panel_rect = None;
        self.row_rects.clear();
    }

    pub fn clear(&mut self) {
        self.draft.clear();
        self.built_for = None;
        self.pending_since = None;
        self.items.clear();
        self.selected = None;
        self.dismissed = false;
        self.panel_rect = None;
        self.row_rects.clear();
    }

    pub fn visible(&self) -> bool {
        !self.dismissed && !self.items.is_empty()
    }

    pub fn debounce_pending(&self) -> Option<Duration> {
        let since = self.pending_since?;
        if self.dismissed || self.draft.trim().is_empty() {
            return None;
        }
        let elapsed = since.elapsed();
        Some(if elapsed >= SUGGEST_DEBOUNCE {
            Duration::from_millis(1)
        } else {
            SUGGEST_DEBOUNCE - elapsed
        })
    }

    pub fn move_selection(&mut self, delta: i32) -> bool {
        if !self.visible() || self.items.is_empty() || delta == 0 {
            return false;
        }
        let len = self.items.len();
        self.selected = Some(match self.selected {
            None if delta > 0 => 0,
            None => len - 1,
            Some(cur) if delta > 0 => (cur + 1) % len,
            Some(0) => len - 1,
            Some(cur) => cur - 1,
        });
        true
    }

    pub fn selected_text(&self) -> Option<String> {
        if !self.visible() {
            return None;
        }
        let idx = self.selected?;
        self.items.get(idx).map(|i| i.text.clone())
    }

    pub fn contains(&self, x: f32, y: f32) -> bool {
        self.visible() && self.panel_rect.is_some_and(|r| inside(r, x, y))
    }

    pub fn hit_text(&self, x: f32, y: f32) -> Option<String> {
        if !self.contains(x, y) {
            return None;
        }
        self.row_rects
            .iter()
            .find(|(_, r)| inside(*r, x, y))
            .and_then(|(idx, _)| self.items.get(*idx).map(|item| item.text.clone()))
    }
}

/// 记录最近搜索词至持久化历史（大小写无关去重，最多保留 12 条）。
pub(crate) fn record_history(history: &mut Vec<String>, query: &str) {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return;
    }
    let key = trimmed.to_lowercase();
    history.retain(|h| h.trim().to_lowercase() != key);
    history.insert(0, trimmed.to_string());
    history.truncate(12);
}

fn match_rank(candidate: &str, needle_low: &str) -> Option<u8> {
    let clean = candidate.trim();
    if clean.is_empty() {
        return None;
    }
    let low = clean.to_lowercase();
    if low == needle_low {
        return Some(2);
    }
    if low.starts_with(needle_low) {
        return Some(0);
    }
    if low.contains(needle_low) {
        return Some(1);
    }
    None
}

/// 基于本机搜索历史、热搜词、搜索缓存与资料库即时生成建议列表（支持空输入聚焦快捷联想，零额外网络延迟）。
pub(crate) fn collect_suggestions(m: &Model, raw_query: &str) -> Vec<SuggestItem> {
    let needle = raw_query.trim();
    if needle.is_empty() {
        return collect_empty_focus_suggestions(m);
    }
    let low = needle.to_lowercase();
    let mut ranked: Vec<(u8, u8, SuggestItem)> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();

    let mut push = |source_prio: u8, text: &str, subtitle: String, tag: &'static str, glyph: &'static str| {
        let trimmed = text.trim();
        let Some(rank) = match_rank(trimmed, &low) else {
            return;
        };
        let key = trimmed.to_lowercase();
        if !seen.insert(key) {
            return;
        }
        ranked.push((
            rank,
            source_prio,
            SuggestItem {
                text: trimmed.to_string(),
                subtitle,
                tag,
                glyph,
            },
        ));
    };

    // 1. 最近搜索历史
    for word in &m.shell.prefs.search_history {
        push(0, word, String::new(), "历史", "\u{e81c}");
    }
    // 2. 实时热搜词
    if !m.mosaic.library_only {
        for word in &m.online.hot_words {
            push(1, word, String::new(), "热搜", "\u{e721}");
        }
        // 3. 已有搜索缓存（关键词、曲目、歌手、专辑）
        for (text, sub, tag) in m.online.suggest_from_cache(needle) {
            let glyph = match tag {
                "歌手" => "\u{e77b}",
                "专辑" => "\u{e8a9}",
                "歌单" => "\u{e8fd}",
                _ => "\u{e8d6}",
            };
            push(2, &text, sub, tag, glyph);
        }
    }
    // 4. 本地曲库与收藏曲目/歌手
    for track in m.media.tracks.iter().take(600) {
        push(3, &track.title, track.artist.clone(), "曲库", "\u{e8d6}");
        for artist in track.artist.split('/').map(str::trim).filter(|s| !s.is_empty()) {
            push(3, artist, String::new(), "歌手", "\u{e77b}");
        }
    }
    // 5. 本地歌单与云端歌单/专辑/推荐
    for pl in &m.media.playlists {
        push(4, &pl.name, format!("{} 首", pl.tracks.len()), "歌单", "\u{e8fd}");
    }
    for shelf in m
        .online
        .shelves
        .iter()
        .filter(|s| s.account && s.kind == "playlist")
        .take(80)
    {
        push(4, &shelf.name, shelf.artist.clone(), "歌单", "\u{e8fd}");
    }
    if !m.mosaic.library_only {
        for shelf in m.online.shelves.iter().filter(|s| !s.account).take(120) {
            let (tag, glyph) = match shelf.kind.as_str() {
                "artist" => ("歌手", "\u{e77b}"),
                "album" => ("专辑", "\u{e8a9}"),
                _ => ("歌单", "\u{e8fd}"),
            };
            push(4, &shelf.name, shelf.artist.clone(), tag, glyph);
        }
        for song in m.online.recommend.iter().take(120) {
            push(5, &song.title, song.artist.clone(), "推荐", "\u{e8d6}");
        }
    }

    ranked.sort_by_key(|(rank, prio, _)| (*rank, *prio));
    ranked
        .into_iter()
        .take(MAX_SUGGESTIONS)
        .map(|(_, _, item)| item)
        .collect()
}

/// 空输入聚焦时的即时下拉建议：优先展示最近搜索历史，再补齐热门搜索（全部声源）或资料库快捷联想（你的资料库）。
fn collect_empty_focus_suggestions(m: &Model) -> Vec<SuggestItem> {
    let mut out = Vec::with_capacity(MAX_SUGGESTIONS);
    let mut seen: HashSet<String> = HashSet::new();
    let mut push = |text: &str, subtitle: String, tag: &'static str, glyph: &'static str| {
        if out.len() >= MAX_SUGGESTIONS {
            return;
        }
        let trimmed = text.trim();
        if trimmed.is_empty() || !seen.insert(trimmed.to_lowercase()) {
            return;
        }
        out.push(SuggestItem {
            text: trimmed.to_string(),
            subtitle,
            tag,
            glyph,
        });
    };

    // 1. 最近搜索历史（两种范围均优先展示，最多 4 条，为下方热搜/资料库留足席位）
    for word in m.shell.prefs.search_history.iter().take(4) {
        push(word, String::new(), "历史", "\u{e81c}");
    }
    if !m.mosaic.library_only {
        // 2A. 全部声源：热门搜索词 + 推荐快捷词
        for word in &m.online.hot_words {
            push(word, String::new(), "热搜", "\u{e721}");
        }
        for song in m.online.recommend.iter().take(8) {
            push(&song.title, song.artist.clone(), "推荐", "\u{e8d6}");
        }
    } else {
        // 2B. 你的资料库：最近播放、红心喜欢、云端与本地歌单及本地曲库快捷联想
        for &id in m.media.history.iter().take(4) {
            if let Some(t) = m.media.tracks.get(id) {
                push(&t.title, t.artist.clone(), "最近", "\u{e81c}");
            }
        }
        for &id in m.media.favorites.iter().take(6) {
            if let Some(t) = m.media.tracks.get(id) {
                push(&t.title, t.artist.clone(), "喜欢", "\u{eb52}");
            }
        }
        for shelf in m
            .online
            .shelves
            .iter()
            .filter(|s| s.account && s.kind == "playlist")
            .take(6)
        {
            push(&shelf.name, shelf.artist.clone(), "歌单", "\u{e8fd}");
        }
        for pl in m.media.playlists.iter().take(6) {
            push(&pl.name, format!("{} 首", pl.tracks.len()), "歌单", "\u{e8fd}");
        }
        for t in m.media.tracks.iter().take(8) {
            if !t.path.as_os_str().is_empty() {
                push(&t.title, t.artist.clone(), "曲库", "\u{e8d6}");
            }
        }
    }
    // 兜底：全部声源若热搜尚未到达，补全更多搜索历史与收藏快捷项，避免聚焦空框（push 内部已守卫 MAX_SUGGESTIONS）。
    for word in m.shell.prefs.search_history.iter().skip(4) {
        push(word, String::new(), "历史", "\u{e81c}");
    }
    for &id in m.media.favorites.iter().take(6) {
        if let Some(t) = m.media.tracks.get(id) {
            push(&t.title, t.artist.clone(), "喜欢", "\u{eb52}");
        }
    }
    out
}

pub(crate) fn refresh_suggestions(m: &mut Model, force: bool) {
    if m.mosaic.suggest.dismissed {
        return;
    }
    let draft = m.mosaic.suggest.draft.clone();
    let sig = (
        draft.clone(),
        m.mosaic.library_only,
        m.online.hot_words.len(),
        m.shell.prefs.search_history.len() + m.media.favorites.len() + m.online.shelves.len(),
    );
    let ready = force
        || draft.trim().is_empty()
        || m.mosaic
            .suggest
            .pending_since
            .is_some_and(|t| t.elapsed() >= SUGGEST_DEBOUNCE);
    if m.mosaic.suggest.built_for.as_ref() == Some(&sig) {
        return;
    }
    if !ready && m.mosaic.suggest.pending_since.is_some() {
        return;
    }
    let items = collect_suggestions(m, &draft);
    let s = &mut m.mosaic.suggest;
    s.built_for = Some(sig);
    s.pending_since = None;
    s.items = items;
    if let Some(sel) = s.selected {
        if sel >= s.items.len() {
            s.selected = None;
        }
    }
}

impl Model {
    pub(crate) fn layout_search_suggestions(&mut self, box_rect: Rect) -> Option<Rect> {
        self.mosaic.hot_rects.clear();
        self.mosaic.hot_strip = None;
        self.mosaic.suggest.panel_rect = None;
        self.mosaic.suggest.row_rects.clear();
        if !matches!(self.page, Page::Wall | Page::Search)
            || self.shell.edit != Some(Edit::Search)
            || self.mosaic.search_blurred
        {
            return None;
        }
        refresh_suggestions(self, false);
        if !self.mosaic.suggest.visible() {
            return None;
        }

        // 联想可能在热搜条淡入或拖动中途到达，首帧即停止动画和旧手势。
        self.mosaic.cancel_hot();
        self.mosaic.hot_max = 0.;
        self.mosaic.reveal.words = 0.;
        let suggest = &mut self.mosaic.suggest;
        let width = (box_rect.right - box_rect.left).max(240.);
        let height = 12. + suggest.items.len() as f32 * ROW_H;
        let drop_rect = rect(box_rect.left, box_rect.bottom + 8., width, height);
        suggest.panel_rect = Some(drop_rect);
        for idx in 0..suggest.items.len() {
            let y = drop_rect.top + 6. + idx as f32 * ROW_H;
            let row = rect(drop_rect.left + 8., y, width - 16., ROW_H - 2.);
            suggest.row_rects.push((idx, row));
        }
        self.register(drop_rect, Action::Do(Cmd::Block));
        Some(drop_rect)
    }
}

impl Scene {
    pub(super) fn draw_search_suggestions(&mut self, m: &Model, drop_rect: Rect) -> Result<()> {
        let suggest = &m.mosaic.suggest;
        let light = m.light;
        self.gpu
            .surface(drop_rect, 18., light, 1., Variant::Panel, 0.)?;
        let (fg, fg_a) = glass::ink(light, false);
        let (sub, sub_a) = glass::ink(light, true);
        let sel_bg_a = if light { 0.085 } else { 0.14 };
        let hov_bg_a = if light { 0.05 } else { 0.085 };

        for &(idx, row) in &suggest.row_rects {
            let item = &suggest.items[idx];
            let is_sel = suggest.selected == Some(idx);
            let is_hov = inside(row, m.cursor.0, m.cursor.1);
            if is_sel || is_hov {
                self.p
                    .fill(row, 10., fg, if is_sel { sel_bg_a } else { hov_bg_a });
            }
            self.p.text(
                item.glyph,
                rect(row.left + 10., row.top, 16., row.bottom - row.top),
                12.5,
                Icon,
                if is_sel || is_hov { fg } else { sub },
                if is_sel || is_hov { fg_a } else { sub_a },
            )?;
            let tag_w = 38.;
            let tag_rect = rect(row.right - tag_w - 8., row.top + 7., tag_w, 20.);
            self.p.fill(tag_rect, 10., fg, if light { 0.05 } else { 0.09 });
            self.p
                .text(item.tag, tag_rect, 10., Center, sub, sub_a * 0.92)?;
            let text_left = row.left + 34.;
            let text_avail = (tag_rect.left - text_left - 8.).max(20.);
            if item.subtitle.is_empty() {
                self.p.text(
                    &item.text,
                    rect(text_left, row.top, text_avail, row.bottom - row.top),
                    13.,
                    if is_sel { Bold } else { Text },
                    fg,
                    fg_a,
                )?;
            } else {
                let line = format!("{}  ·  {}", item.text, item.subtitle);
                self.p.text(
                    &line,
                    rect(text_left, row.top, text_avail, row.bottom - row.top),
                    12.5,
                    if is_sel { Bold } else { Text },
                    fg,
                    fg_a,
                )?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        media::{PlayMode, Playlist, Track},
        shell::Prefs,
    };

    #[test]
    fn collects_deduplicated_local_suggestions_and_handles_keyboard_nav() {
        let mut m = Model::new();
        record_history(&mut m.shell.prefs.search_history, "周杰伦 晴天");
        record_history(&mut m.shell.prefs.search_history, "周杰伦 晴天");
        assert_eq!(m.shell.prefs.search_history.len(), 1);
        m.online.hot_words = vec!["周杰伦 稻香".into(), "周杰伦 晴天".into()];
        m.media.tracks.push(Track {
            path: Default::default(),
            title: "夜曲".into(),
            artist: "周杰伦".into(),
            album: "十一月的萧邦".into(),
            duration: 226.,
        });
        m.media.playlists.push(Playlist {
            name: "周杰伦精选".into(),
            tracks: vec![0],
            ..Default::default()
        });

        let items = collect_suggestions(&m, "周杰伦");
        assert!(items.len() >= 4);
        assert_eq!(items[0].text, "周杰伦 晴天");
        assert_eq!(items[0].tag, "历史");
        assert!(items.iter().any(|i| i.text == "周杰伦 稻香" && i.tag == "热搜"));
        assert!(items.iter().any(|i| i.text == "周杰伦" && i.tag == "歌手"));
        assert!(items.iter().any(|i| i.text == "周杰伦精选" && i.tag == "歌单"));

        assert!(m.mosaic.suggest.set_draft("周杰伦"));
        refresh_suggestions(&mut m, true);
        assert!(m.mosaic.suggest.visible());
        assert!(m.mosaic.suggest.move_selection(1));
        assert_eq!(m.mosaic.suggest.selected, Some(0));
        assert_eq!(m.mosaic.suggest.selected_text().as_deref(), Some("周杰伦 晴天"));
        assert!(m.mosaic.suggest.move_selection(-1));
        assert_eq!(m.mosaic.suggest.selected, Some(m.mosaic.suggest.items.len() - 1));
        m.mosaic.suggest.dismiss();
        assert!(!m.mosaic.suggest.visible());
    }

    #[test]
    fn prefs_backward_compat_and_play_mode_roundtrip() {
        // 旧版 preferences.json 不含 play_mode 与 search_history 字段，反序列化须平稳回退。
        let old: Prefs = serde_json::from_str(r#"{"dark":false,"offset":2}"#).unwrap();
        assert!(!old.dark);
        assert_eq!(old.offset, 2);
        assert_eq!(old.play_mode, None);
        assert!(old.search_history.is_empty());

        let mut next = old;
        next.play_mode = Some(PlayMode::Shuffle);
        record_history(&mut next.search_history, "丁世光");
        let saved = serde_json::to_string(&next).unwrap();
        let loaded: Prefs = serde_json::from_str(&saved).unwrap();
        assert_eq!(loaded.play_mode, Some(PlayMode::Shuffle));
        assert_eq!(loaded.search_history, vec!["丁世光"]);
    }

    #[test]
    fn focus_with_empty_input_shows_history_hot_and_library_shortcuts() {
        let mut m = Model::new();
        record_history(&mut m.shell.prefs.search_history, "晴天");
        m.online.hot_words = vec!["稻香".into(), "晴天".into()];
        m.mosaic.suggest.on_focus();
        refresh_suggestions(&mut m, false);
        assert!(m.mosaic.suggest.visible(), "聚焦空搜索框应立即弹出历史+热搜联想");
        assert_eq!(m.mosaic.suggest.items[0].text, "晴天");
        assert_eq!(m.mosaic.suggest.items[0].tag, "历史");
        assert!(m.mosaic.suggest.items.iter().any(|i| i.text == "稻香" && i.tag == "热搜"));

        // 切换至「你的资料库」后聚焦空搜索框，应展示搜索历史与资料库快捷联想。
        m.mosaic.library_only = true;
        m.media.playlists.push(Playlist {
            name: "通勤歌单".into(),
            tracks: vec![],
            ..Default::default()
        });
        m.mosaic.suggest.on_focus();
        refresh_suggestions(&mut m, false);
        assert!(m.mosaic.suggest.visible());
        assert!(m.mosaic.suggest.items.iter().any(|i| i.text == "通勤歌单" && i.tag == "歌单"));
    }
}
