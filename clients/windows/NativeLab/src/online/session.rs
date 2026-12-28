// 账号或来源变化时仅撤销受影响的旧内容，保留其他来源和本机播放状态。
use super::{access::account, engine::Group, Online, Plugin};
use serde_json::Value;

impl Online {
    pub fn take_invalidated_source(&mut self) -> Option<String> {
        self.invalidated.pop()
    }

    pub(super) fn clear_discovery(&mut self) {
        self.cancel(Group::Discovery);
        self.discovery.clear();
        self.discovery_pending = false;
        self.hot_words.clear();
        self.hot_requested = None;
        self.explore_topic.clear();
    }

    pub fn take_suspended_source(&mut self) -> Option<String> {
        self.suspended.pop()
    }

    // 临时断连、版本变化、停用和凭据续期只撤销运行态，收藏及歌单由客户端保留。
    pub(super) fn suspend(&mut self, id: &str) {
        if !self.suspended.iter().any(|s| s == id) && !self.invalidated.iter().any(|s| s == id) {
            self.suspended.push(id.to_string());
        }
        self.release_runtime(id);
    }

    fn release_runtime(&mut self, id: &str) {
        self.release_card_source(id);
        self.clear_discovery();
        self.search_cache.remove_source(id);
        self.search_buckets.remove_source(id);
        self.cancel(Group::Snapshot);
        self.cancel(Group::Likes);
        self.likes = Default::default();
        self.snapshot = None;
        self.cancel(Group::Library);
        self.cancel(Group::Home);
        self.reset_search();
        if self.playing_source == id {
            self.cancel_playback();
        }
        self.recommend.retain(|s| s.source != id);
        self.shelves.retain(|s| s.source != id);
        self.results.retain(|s| s.source != id);
        self.songs.retain(|s| s.source != id);
    }

    pub(super) fn invalidate(&mut self, id: &str) {
        self.release_runtime(id);
        self.suspended.retain(|s| s != id);
        if let Some(p) = self.plugins.iter_mut().find(|p| p.id == id && !p.lx) {
            p.owner.clear();
            p.epoch.clear();
            p.avatar.clear();
            p.nickname.clear();
            p.membership.clear();
            p.vip = false;
            p.logged_in = false;
        }
        if !self.invalidated.iter().any(|x| x == id) {
            self.invalidated.push(id.to_string());
        }
    }

    pub(super) fn remove_package(&mut self, package: &str) {
        let ids: Vec<_> = self
            .plugins
            .iter()
            .filter(|p| !p.lx && p.package == package)
            .filter(|p| {
                !self.plugins.iter().any(|other| {
                    !other.lx && other.enabled && other.id == p.id && other.package != package
                })
            })
            .map(|p| p.id.clone())
            .collect();
        for id in ids {
            self.invalidate(&id);
        }
    }

    pub(super) fn replace_plugins(&mut self, mut next: Vec<Plugin>) {
        let mut interrupted = Vec::new();
        for old in self.plugins.iter().filter(|p| !p.lx) {
            let Some(p) = next
                .iter_mut()
                .find(|p| !p.lx && p.id == old.id && p.package == old.package)
            else {
                if old.enabled {
                    interrupted.push(old.id.clone());
                }
                continue;
            };
            if old.enabled && (!p.enabled || old.version != p.version) {
                interrupted.push(old.id.clone());
            }
            // 保留身份用于恢复后比对。停用时不展示旧头像和账户信息。
            p.owner.clone_from(&old.owner);
            p.epoch.clone_from(&old.epoch);
            if !old.enabled || !p.enabled {
                continue;
            }
            p.logged_in = old.logged_in;
            p.nickname.clone_from(&old.nickname);
            p.avatar.clone_from(&old.avatar);
            p.vip = old.vip;
            p.membership.clone_from(&old.membership);
            p.description.clone_from(&old.description);
            p.icon.clone_from(&old.icon);
            if old.version == p.version {
                p.has_library = old.has_library;
                p.can_login = old.can_login;
                p.entry.clone_from(&old.entry);
                p.web_url.clone_from(&old.web_url);
                p.web_title.clone_from(&old.web_title);
                p.web_hint.clone_from(&old.web_hint);
                p.web_token_label.clone_from(&old.web_token_label);
                p.login_label.clone_from(&old.login_label);
                p.methods.clone_from(&old.methods);
            }
        }
        for id in interrupted {
            self.suspend(&id);
        }
        let prev_order: Vec<(String, i32)> = self
            .plugins
            .iter()
            .filter(|p| !p.lx)
            .map(|p| (p.id.clone(), p.order))
            .collect();
        self.plugin_ver = self.plugin_ver.wrapping_add(1);
        self.quality_state.invalidate_cache();
        self.plugins = next;
        self.apply_source_order();
        let next_order: Vec<(String, i32)> = self
            .plugins
            .iter()
            .filter(|p| !p.lx)
            .map(|p| (p.id.clone(), p.order))
            .collect();
        if prev_order != next_order {
            self.search_cache.clear_aggregate();
        }
    }

    pub(super) fn replace_accounts(&mut self, summary: &Value) {
        let mut changed = Vec::new();
        let mut next = self.plugins.clone();
        for p in next.iter_mut().filter(|p| p.enabled && !p.lx) {
            let old = p.clone();
            // 空或不完整的摘要不等价于退出登录。待服务返回有效身份后再更新。
            if !account(p, summary) {
                *p = old;
                continue;
            }
            let switched = !old.owner.is_empty() && !p.owner.is_empty() && old.owner != p.owner;
            if switched || (old.logged_in && (!p.logged_in || old.epoch != p.epoch)) {
                changed.push((p.id.clone(), switched));
            }
            // 仅在同一会话纪元内保留既有账号标识，避免纪元变更且缺少 ID 时误沿用旧账号。
            if p.logged_in
                && p.owner.is_empty()
                && !old.owner.is_empty()
                && !old.epoch.is_empty()
                && p.epoch == old.epoch
            {
                p.owner = old.owner;
            }
        }
        for (id, switched) in &changed {
            if *switched {
                self.invalidate(id);
            } else {
                self.suspend(id);
            }
        }
        let prev_order: Vec<(String, i32)> = self
            .plugins
            .iter()
            .filter(|p| !p.lx)
            .map(|p| (p.id.clone(), p.order))
            .collect();
        super::sort_plugins_by_priority(&mut next, &self.primary_source, &self.source_order);
        self.plugins = next;
        let next_order: Vec<(String, i32)> = self
            .plugins
            .iter()
            .filter(|p| !p.lx)
            .map(|p| (p.id.clone(), p.order))
            .collect();
        if prev_order != next_order {
            self.search_cache.clear_aggregate();
        }
        if !changed.is_empty() {
            self.account_ver = self.account_ver.wrapping_add(1);
            self.quality_state.invalidate_cache();
            self.load_home();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::online::{Shelf, Song};
    use serde_json::json;
    #[test]
    fn switching_discovery_source_cancels_previous_wall() {
        let mut online = Online::default();
        online.plugins.push(Plugin {
            id: "second".into(),
            enabled: true,
            ..Default::default()
        });
        online.discovery.push(Shelf {
            source: "first".into(),
            ..Default::default()
        });
        online.hot_words.push("旧来源".into());
        online.discovery_pending = true;
        online.select(Some(0));
        assert_eq!(online.selected, "second");
        assert!(!online.discovery_pending);
        assert!(online.hot_words.is_empty() && online.discovery.is_empty());
        assert!(!online.busy());
    }

    #[test]
    fn removing_one_package_invalidates_all_registered_sources_only() {
        let mut online = Online::default();
        let provider = |id: &str, package: &str| Plugin {
            id: id.into(),
            package: package.into(),
            enabled: true,
            logged_in: true,
            ..Default::default()
        };
        let independent = provider("third", "other-package");
        online.plugins = vec![
            provider("first", "two-sources"),
            provider("second", "two-sources"),
            independent.clone(),
        ];
        for id in ["first", "second", "third"] {
            online.shelves.push(Shelf {
                source: id.into(),
                ..Default::default()
            });
        }
        online.remove_package("two-sources");
        online.replace_plugins(vec![independent]);
        online.invalidated.sort();
        assert_eq!(online.invalidated, ["first", "second"]);
        assert_eq!(online.shelves.len(), 1);
        assert_eq!(online.shelves[0].source, "third");
        assert!(online.plugins[0].logged_in);
    }

    #[test]
    fn same_owner_survives_refresh_and_other_source_survives_logout() {
        let mut o = Online::default();
        let plugins: Vec<_> = ["a", "b"]
            .iter()
            .map(|id| Plugin {
                id: id.to_string(),
                package: id.to_string(),
                enabled: true,
                ..Default::default()
            })
            .collect();
        o.replace_plugins(plugins.clone());
        let state = |a: &str| {
            json!({"platforms":[
                {"source":{"id":"a","pluginId":"a"},"auth":{"loggedIn":true,"profile":{"id":a}}},
                {"source":{"id":"b","pluginId":"b"},"auth":{"loggedIn":true,"profile":{"id":"other"}}}
            ]})
        };
        o.replace_accounts(&state("original"));
        o.shelves.push(Shelf {
            source: "a".into(),
            account: true,
            ..Default::default()
        });
        o.songs.push(Song {
            source: "b".into(),
            ..Default::default()
        });
        o.discovery = o.shelves.clone();
        o.discovery_pending = true;
        o.hot_words.push("虚构热词".into());
        o.replace_plugins(plugins);
        o.replace_accounts(&state("original"));
        assert_eq!(o.shelves.len(), 1);
        assert_eq!(o.discovery.len(), 1);
        o.playing_source = "b".into();
        o.replace_accounts(&state("different"));
        assert_eq!(o.take_invalidated_source().as_deref(), Some("a"));
        assert!(o.shelves.is_empty());
        assert!(!o.discovery_pending && o.discovery.is_empty() && o.hot_words.is_empty());
        assert_eq!(o.songs.len(), 1);
        assert_eq!(o.playing_source, "b");
    }

    #[test]
    fn epoch_change_without_profile_id_never_reuses_old_owner() {
        let mut o = Online::default();
        o.replace_plugins(vec![Plugin {
            id: "a".into(),
            package: "a".into(),
            enabled: true,
            ..Default::default()
        }]);
        o.replace_accounts(&json!({"platforms":[{
            "source":{"id":"a","pluginId":"a"},
            "auth":{"loggedIn":true,"updatedAt":1,"profile":{"id":"user-1","nickname":"旧号"}}
        }]}));
        assert_eq!(o.plugins[0].owner, "user-1");
        o.replace_accounts(&json!({"platforms":[{
            "source":{"id":"a","pluginId":"a"},
            "auth":{"loggedIn":true,"updatedAt":2,"profile":{"nickname":"无编号会话"}}
        }]}));
        assert!(o.plugins[0].owner.is_empty());
        assert_eq!(o.plugins[0].epoch, "2");
        assert_eq!(o.take_suspended_source().as_deref(), Some("a"));
    }

    #[test]
    fn avatarless_profile_refresh_with_stable_epoch_never_suspends_active_playback() {
        let mut o = Online::default();
        o.replace_plugins(vec![Plugin {
            id: "a".into(),
            package: "a".into(),
            enabled: true,
            ..Default::default()
        }]);
        o.playing_source = "a".into();
        let summary = json!({"platforms":[{
            "source":{"id":"a","pluginId":"a"},
            "auth":{"loggedIn":true,"updatedAt":1001,"profile":{"nickname":"无头像用户","storefront":"CN"}}
        }]});
        o.replace_accounts(&summary);
        assert!(o.take_suspended_source().is_none());
        // 再次刷新资料摘要且会话纪元保持不变时，不得中断正在播放的曲目。
        o.replace_accounts(&summary);
        assert!(o.take_suspended_source().is_none());
        assert!(o.take_invalidated_source().is_none());
        assert_eq!(o.playing_source, "a");
        assert_eq!(o.plugins[0].epoch, "1001");
    }
}
