// 封面流卡片异步封面补齐、冷却期重试策略与重建持久化缓存。
use super::deck::push_cover_candidate;
use crate::model::Model;

impl Model {
    /// 将已解析的封面候选回填至重建后的封面流卡片，避免 fingerprint 变更覆盖已补齐的封面。
    pub(super) fn reapply_resolved_flow_covers(&mut self) {
        let flow = &mut self.shell.flow;
        for item in &mut flow.items {
            if let Some(urls) = flow.resolved_covers.get(&item.key) {
                for url in urls {
                    push_cover_candidate(&mut item.cover, &mut item.cover_fallbacks, url);
                }
            }
        }
    }

    /// 消费后台探测返回的封面并主动为可见焦点槽位缺少/失效封面的云端卡片发起补齐（零点击触发）。
    pub(super) fn sync_flow_covers(&mut self) -> bool {
        let mut changed = false;
        for (card_key, urls) in self.online.take_flow_covers() {
            let entry = self
                .shell
                .flow
                .resolved_covers
                .entry(card_key.clone())
                .or_default();
            for url in &urls {
                if !entry.iter().any(|e| e == url) && entry.len() < 4 {
                    entry.push(url.clone());
                }
            }
            if let Some(item) = self.shell.flow.items.iter_mut().find(|i| i.key == card_key) {
                for url in &urls {
                    let prev_cover = item.cover.clone();
                    let prev_len = item.cover_fallbacks.len();
                    push_cover_candidate(&mut item.cover, &mut item.cover_fallbacks, url);
                    if item.cover != prev_cover || item.cover_fallbacks.len() != prev_len {
                        changed = true;
                    }
                }
            }
        }
        let count = self.shell.flow.items.len();
        let active_idx = self.shell.flow.active;
        let mut to_probe = Vec::new();
        for d in [0isize, -1, 1, -2, 2] {
            if let Some(i) = active_idx.checked_add_signed(d).filter(|&i| i < count) {
                let card = &self.shell.flow.items[i];
                let Some(src) = card.shelf.as_ref() else {
                    continue;
                };
                let no_healthy_cover = card.cover.trim().is_empty()
                    || (self.online.cover_cooling_down(
                        &card.cover,
                        crate::online::CoverSize::Full,
                        d.abs() <= 1,
                    ) && card.cover_fallbacks.is_empty());
                if no_healthy_cover {
                    to_probe.push((card.key.clone(), src.clone()));
                }
            }
        }
        for (card_key, src) in to_probe {
            self.online.prefetch_flow_cover(card_key, src);
        }
        changed
    }
}

#[cfg(test)]
mod tests {
    use crate::model::{Model, Page};
    use crate::online::{CoverSize, Plugin, Shelf};
    use std::time::Duration;

    #[test]
    fn flow_cover_ready_invalidates_without_click_and_survives_reset() {
        let mut m = Model::new();
        let mut plugin = Plugin::default();
        plugin.id = "netease".into();
        plugin.name = "网易云音乐".into();
        plugin.enabled = true;
        m.online.plugins.push(plugin);
        let mut shelf = Shelf::default();
        shelf.id = "pl-15".into();
        shelf.name = "方大同专辑正序".into();
        shelf.kind = "playlist".into();
        shelf.source = "netease".into();
        shelf.cover = String::new();
        shelf.track_count = Some(151);
        m.online.shelves.push(shelf);
        m.navigate(Page::Flow);
        assert_eq!(m.shell.flow.items.len(), 1);
        assert!(m.shell.flow.items[0].cover.is_empty());

        // 后台封面补齐到达后，即使从未点击翻卡，sync_flow 必须立即写入主封面并返回 dirty=true。
        let card_key = m.shell.flow.items[0].key.clone();
        m.online.inject_flow_cover_for_test(
            card_key,
            vec!["https://example.invalid/soulboy.jpg".into()],
        );
        assert!(m.sync_flow());
        assert_eq!(
            m.shell.flow.items[0].cover,
            "https://example.invalid/soulboy.jpg"
        );

        // 触发 reset_flow 重建卡片后，已补齐封面仍保留，不退回黑胶占位。
        m.reset_flow();
        assert_eq!(
            m.shell.flow.items[0].cover,
            "https://example.invalid/soulboy.jpg"
        );
    }

    #[test]
    fn cover_cooling_down_isolates_sizes_and_retries_after_cooldown() {
        let mut m = Model::new();
        let url = "https://example.invalid/album.jpg";
        // Card300 失败不应阻断 Cover Flow 请求 Full 高清封面。
        m.online
            .inject_cover_failed_for_test(url, CoverSize::Card300, Duration::from_secs(0));
        assert!(!m.online.cover_cooling_down(url, CoverSize::Full, true));

        // Full 刚失败时进入冷却期，避免同帧空转；超过高优冷却窗口（3s）后自动解除以便重试。
        m.online
            .inject_cover_failed_for_test(url, CoverSize::Full, Duration::from_secs(0));
        assert!(m.online.cover_cooling_down(url, CoverSize::Full, true));
        m.online
            .inject_cover_failed_for_test(url, CoverSize::Full, Duration::from_secs(4));
        assert!(!m.online.cover_cooling_down(url, CoverSize::Full, true));
    }
}
