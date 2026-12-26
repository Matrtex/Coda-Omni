// 音源优先级与主音源规范排序：统一维护插件列表、侧栏声源、云歌单与聚合搜索的顺序。
use super::{Online, Plugin};
use std::collections::HashSet;

pub(super) const DEFAULT_PLUGIN_ORDER: i32 = 100;

/// 按 `(is_lx, !enabled, !is_primary, order_index, manifest.order, name, id)` 稳定排序。
pub fn sort_plugins_by_priority(
    plugins: &mut [Plugin],
    primary_source: &str,
    source_order: &[String],
) {
    let primary = primary_source.trim();
    plugins.sort_by(|a, b| {
        let rank_a = source_order
            .iter()
            .position(|id| id.eq_ignore_ascii_case(&a.id))
            .unwrap_or(usize::MAX);
        let rank_b = source_order
            .iter()
            .position(|id| id.eq_ignore_ascii_case(&b.id))
            .unwrap_or(usize::MAX);
        let primary_a =
            !primary.is_empty() && a.enabled && !a.lx && a.id.eq_ignore_ascii_case(primary);
        let primary_b =
            !primary.is_empty() && b.enabled && !b.lx && b.id.eq_ignore_ascii_case(primary);
        (
            a.lx,
            !a.enabled,
            !primary_a,
            rank_a,
            a.order,
            a.name.as_str(),
            a.id.as_str(),
        )
            .cmp(&(
                b.lx,
                !b.enabled,
                !primary_b,
                rank_b,
                b.order,
                b.name.as_str(),
                b.id.as_str(),
            ))
    });
}

/// 将当前已启用的普通音源顺序回写至完整优先级表，保留停用或卸载声源的记忆顺位。
pub(crate) fn merge_active_order(existing: &[String], active_ids: &[String]) -> Vec<String> {
    let active_set: HashSet<String> = active_ids
        .iter()
        .map(|id| id.to_ascii_lowercase())
        .collect();
    let mut result = Vec::with_capacity(existing.len() + active_ids.len());
    let mut seen = HashSet::new();
    let mut active_slots = Vec::new();
    for id in existing {
        if id.is_empty() || !seen.insert(id.to_ascii_lowercase()) {
            continue;
        }
        if active_set.contains(&id.to_ascii_lowercase()) {
            active_slots.push(result.len());
        }
        result.push(id.clone());
    }
    let mut iter = active_ids.iter();
    for slot in active_slots {
        if let Some(next_id) = iter.next() {
            result[slot] = next_id.clone();
        }
    }
    for rest in iter {
        result.push(rest.clone());
    }
    result
}

impl Online {
    pub fn set_source_priority(&mut self, primary_source: String, source_order: Vec<String>) {
        self.primary_source = primary_source;
        self.source_order = source_order;
        self.apply_source_order();
    }

    pub fn apply_source_order(&mut self) {
        sort_plugins_by_priority(&mut self.plugins, &self.primary_source, &self.source_order);
    }

    pub fn primary_source_id(&self) -> Option<&str> {
        let primary = self.primary_source.trim();
        if !primary.is_empty() {
            if let Some(p) = self
                .plugins
                .iter()
                .find(|p| p.enabled && !p.lx && p.id.eq_ignore_ascii_case(primary))
            {
                return Some(p.id.as_str());
            }
        }
        self.plugins
            .iter()
            .find(|p| p.enabled && !p.lx)
            .map(|p| p.id.as_str())
    }

    #[cfg(test)]
    pub fn source_rank(&self, source_id: &str) -> usize {
        let target = source_id.trim();
        if target.is_empty() {
            return usize::MAX;
        }
        self.plugins
            .iter()
            .filter(|p| p.enabled && !p.lx)
            .position(|p| p.id.eq_ignore_ascii_case(target))
            .unwrap_or(usize::MAX)
    }

    pub fn active_source_count(&self) -> usize {
        self.plugins.iter().filter(|p| p.enabled && !p.lx).count()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        model::Model,
        online::Song,
        shell::{Cmd, Prefs},
    };

    fn make_plugin(id: &str, name: &str, order: i32, enabled: bool, lx: bool) -> Plugin {
        Plugin {
            id: id.into(),
            package: id.into(),
            name: name.into(),
            order,
            enabled,
            installed: true,
            lx,
            ..Default::default()
        }
    }

    #[test]
    fn default_order_respects_manifest_order_with_apple_music_first() {
        let mut o = Online::default();
        o.replace_plugins(vec![
            make_plugin("beta", "乙平台", 30, true, false),
            make_plugin("alpha", "甲平台", 10, true, false),
            make_plugin("itunes", "Apple Music", 5, true, false),
            make_plugin("lx-custom", "自定义脚本", 1, true, true),
            make_plugin("disabled-top", "已停用", 1, false, false),
        ]);
        let ids: Vec<&str> = o.plugins.iter().map(|p| p.id.as_str()).collect();
        assert_eq!(ids, ["itunes", "alpha", "beta", "disabled-top", "lx-custom"]);
        assert_eq!(o.primary_source_id(), Some("itunes"));
        assert_eq!(o.source_rank("itunes"), 0);
        assert_eq!(o.source_rank("alpha"), 1);
        assert_eq!(o.source_rank("beta"), 2);
        assert_eq!(o.source_rank("disabled-top"), usize::MAX);
        assert_eq!(o.source_rank("lx-custom"), usize::MAX);
    }

    #[test]
    fn disabled_and_uninstalled_sources_retain_remembered_order_on_restore() {
        let mut o = Online::default();
        o.set_source_priority(
            "gamma".into(),
            vec!["gamma".into(), "beta".into(), "alpha".into()],
        );
        // gamma 停用，beta 卸载，仅 alpha 启用。
        o.replace_plugins(vec![
            make_plugin("alpha", "甲", 10, true, false),
            make_plugin("gamma", "丙", 30, false, false),
        ]);
        assert_eq!(
            o.plugins.iter().map(|p| p.id.as_str()).collect::<Vec<_>>(),
            ["alpha", "gamma"]
        );
        assert_eq!(o.primary_source_id(), Some("alpha"));
        assert_eq!(o.source_rank("alpha"), 0);

        // 重新启用 gamma 并重装 beta，同时新装 delta（不在 source_order 中）。
        o.replace_plugins(vec![
            make_plugin("delta", "丁", 2, true, false),
            make_plugin("alpha", "甲", 10, true, false),
            make_plugin("beta", "乙", 20, true, false),
            make_plugin("gamma", "丙", 30, true, false),
        ]);
        assert_eq!(
            o.plugins.iter().map(|p| p.id.as_str()).collect::<Vec<_>>(),
            ["gamma", "beta", "alpha", "delta"]
        );
        assert_eq!(o.primary_source_id(), Some("gamma"));
        assert_eq!(o.source_rank("gamma"), 0);
        assert_eq!(o.source_rank("beta"), 1);
        assert_eq!(o.source_rank("alpha"), 2);
        assert_eq!(o.source_rank("delta"), 3);
    }

    #[test]
    fn prefs_backward_compat_and_priority_roundtrip() {
        let legacy_json = br#"{"dark":false,"source":"alpha"}"#;
        let prefs: Prefs = serde_json::from_slice(legacy_json).unwrap();
        assert!(!prefs.dark);
        assert_eq!(prefs.source, "alpha");
        assert!(prefs.primary_source.is_empty());
        assert!(prefs.source_order.is_empty());

        let updated = Prefs {
            primary_source: "beta".into(),
            source_order: vec!["beta".into(), "itunes".into(), "alpha".into()],
            ..prefs
        };
        let bytes = serde_json::to_vec(&updated).unwrap();
        let restored: Prefs = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(restored.primary_source, "beta");
        assert_eq!(restored.source_order, ["beta", "itunes", "alpha"]);
    }

    #[test]
    fn set_primary_and_move_source_commands_update_order_and_evict_aggregate_cache() {
        let mut m = Model::new();
        m.online.replace_plugins(vec![
            make_plugin("itunes", "Apple Music", 5, true, false),
            make_plugin("alpha", "甲平台", 10, true, false),
            make_plugin("beta", "乙平台", 20, true, false),
            make_plugin("off", "已停用", 15, false, false),
        ]);
        m.online.search_cache.insert(
            "aggregate",
            "jazz",
            vec![Song {
                source: "itunes".into(),
                id: "1".into(),
                ..Default::default()
            }],
            vec![],
        );
        m.online.search_cache.insert(
            "alpha",
            "jazz",
            vec![Song {
                source: "alpha".into(),
                id: "2".into(),
                ..Default::default()
            }],
            vec![],
        );

        // 将乙平台设为主音源
        m.command(Cmd::SetPrimarySource(2));
        assert_eq!(m.shell.prefs.primary_source, "beta");
        assert_eq!(m.shell.prefs.source_order, ["beta", "itunes", "alpha"]);
        assert_eq!(
            m.online
                .plugins
                .iter()
                .map(|p| p.id.as_str())
                .collect::<Vec<_>>(),
            ["beta", "itunes", "alpha", "off"]
        );
        assert_eq!(m.online.primary_source_id(), Some("beta"));
        assert!(m.online.search_cache.get("aggregate", "jazz").is_none());
        assert!(m.online.search_cache.get("alpha", "jazz").is_some());

        // 下移主音源（0 -> 1）自动切换主音源至新首位 itunes
        m.online.search_cache.insert(
            "aggregate",
            "jazz",
            vec![Song {
                source: "beta".into(),
                id: "3".into(),
                ..Default::default()
            }],
            vec![],
        );
        m.command(Cmd::MoveSource(0, 1));
        assert_eq!(m.shell.prefs.primary_source, "itunes");
        assert_eq!(m.shell.prefs.source_order, ["itunes", "beta", "alpha"]);
        assert_eq!(m.online.primary_source_id(), Some("itunes"));
        assert!(m.online.search_cache.get("aggregate", "jazz").is_none());

        // 上移第 2 位（alpha: 2 -> 1），主音源保持 itunes
        m.command(Cmd::MoveSource(2, -1));
        assert_eq!(m.shell.prefs.primary_source, "itunes");
        assert_eq!(m.shell.prefs.source_order, ["itunes", "alpha", "beta"]);
        assert_eq!(
            m.online
                .plugins
                .iter()
                .map(|p| p.id.as_str())
                .collect::<Vec<_>>(),
            ["itunes", "alpha", "beta", "off"]
        );

        // 对停用平台和越界移动应安全忽略
        m.command(Cmd::SetPrimarySource(3));
        m.command(Cmd::MoveSource(0, -1));
        m.command(Cmd::MoveSource(2, 1));
        assert_eq!(m.shell.prefs.primary_source, "itunes");
        assert_eq!(m.shell.prefs.source_order, ["itunes", "alpha", "beta"]);
    }

    #[test]
    fn installed_manifest_order_places_apple_music_before_alphabetical_peers() {
        let plugins = serde_json::json!({
            "plugins": [
                {
                    "id": "alpha-pkg",
                    "mode": "enabled",
                    "manifest": { "name": "甲平台", "version": "1.0", "order": 30 },
                    "registeredSources": [{ "id": "alpha", "name": "甲平台", "order": 30 }]
                },
                {
                    "id": "itunes-pkg",
                    "mode": "enabled",
                    "manifest": { "name": "Apple Music", "version": "1.2", "order": 5 },
                    "registeredSources": [{ "id": "itunes", "name": "Apple Music" }]
                },
                {
                    "id": "beta-pkg",
                    "mode": "enabled",
                    "manifest": { "name": "乙平台", "version": "1.1" },
                    "registeredSources": [{ "id": "beta", "name": "乙平台" }]
                }
            ]
        });
        let lx = serde_json::json!({ "sources": [] });
        let parsed = super::super::catalog::installed(&plugins, &lx).unwrap();
        let ids: Vec<&str> = parsed.iter().map(|p| p.id.as_str()).collect();
        assert_eq!(ids, ["itunes", "alpha", "beta"]);
        assert_eq!(parsed[0].order, 5);
        assert_eq!(parsed[1].order, 30);
        assert_eq!(parsed[2].order, DEFAULT_PLUGIN_ORDER);
    }

    #[test]
    fn priority_matches_case_insensitively_and_tiebreaks_by_order_name_id() {
        let mut o = Online::default();
        o.set_source_priority("BETA".into(), vec!["BETA".into(), "Gamma".into()]);
        o.replace_plugins(vec![
            make_plugin("z-id", "A 名称", 20, true, false),
            make_plugin("a-id", "B 名称", 20, true, false),
            make_plugin("gamma", "丙", 50, true, false),
            make_plugin("beta", "乙", 60, true, false),
        ]);
        assert_eq!(o.primary_source_id(), Some("beta"));
        assert_eq!(o.source_rank("BETA"), 0);
        // beta 主音源第一，gamma 按大小写无关 source_order 排第二，随后按 (order, name, id) 排 z-id("A 名称") 先于 a-id("B 名称")。
        let ids: Vec<&str> = o.plugins.iter().map(|p| p.id.as_str()).collect();
        assert_eq!(ids, ["beta", "gamma", "z-id", "a-id"]);
    }
}
