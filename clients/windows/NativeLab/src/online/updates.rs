// 管理插件版本比对、可见期定时检查与更新角标汇总，仅在用户确认后安装。
use super::{engine::Group, Online, Plugin};
use std::{
    collections::HashSet,
    time::{Duration, Instant},
};

pub(super) const CHECK_INTERVAL: Duration = Duration::from_secs(30 * 60);
pub(super) const RETRY_INTERVAL: Duration = Duration::from_secs(5 * 60);
pub(super) const STARTUP_CHECK_DELAY: Duration = Duration::from_secs(6);

#[derive(Default)]
pub(super) struct UpdateReminder {
    pub(super) catalog_stale: bool,
    pub(super) catalog_gen: u64,
    pub(super) next_check: Option<Instant>,
    pub(super) count: usize,
    pub(super) details: String,
}

/// 解析常见语义化版本号并比较远端是否高于本机，支持可选 v 前缀。
pub(super) fn is_newer_version(remote: &str, local: &str) -> bool {
    let parse = |raw: &str| -> Option<Vec<u64>> {
        let core = raw
            .trim()
            .strip_prefix('v')
            .or_else(|| raw.trim().strip_prefix('V'))
            .unwrap_or(raw.trim());
        let core = core.split(['-', '+']).next()?;
        if core.is_empty() {
            return None;
        }
        core.split('.')
            .map(|part| part.parse::<u64>().ok())
            .collect()
    };
    let (r, l) = (remote.trim(), local.trim());
    if r.is_empty() || l.is_empty() || r == l {
        return false;
    }
    match (parse(r), parse(l)) {
        (Some(rv), Some(lv)) => {
            let len = rv.len().max(lv.len());
            for i in 0..len {
                let a = rv.get(i).copied().unwrap_or(0);
                let b = lv.get(i).copied().unwrap_or(0);
                if a != b {
                    return a > b;
                }
            }
            false
        }
        _ => false,
    }
}

/// 严格按插件包 ID 关联本机清单与目录条目，避免音源 ID 误匹配，并按包去重计数。
pub(super) fn reconcile_catalog_updates(
    catalog: &mut [Plugin],
    plugins: &mut [Plugin],
    stale: bool,
) -> (usize, String) {
    for local in plugins.iter_mut().filter(|p| !p.lx) {
        local.update = false;
        local.latest_version.clear();
    }
    let mut seen = HashSet::new();
    let mut lines = Vec::new();
    for entry in catalog.iter_mut() {
        let local_match = plugins.iter().find(|x| !x.lx && x.package == entry.id);
        entry.installed = local_match.is_some();
        entry.enabled = local_match.is_some_and(|x| x.enabled);
        let local_ver = local_match
            .map(|x| x.version.trim().to_string())
            .unwrap_or_default();
        if !local_ver.is_empty() {
            entry.installed_version = local_ver.clone();
        }
        let has_update = !stale
            && local_match.is_some()
            && !local_ver.is_empty()
            && !entry.version.trim().is_empty()
            && entry.version.trim() != local_ver
            && is_newer_version(&entry.version, &local_ver);
        entry.update = has_update;
        if has_update {
            for local in plugins
                .iter_mut()
                .filter(|x| !x.lx && x.package == entry.id)
            {
                local.update = true;
                local.latest_version = entry.version.clone();
            }
            if seen.insert(entry.id.as_str()) {
                let name = if entry.name.is_empty() {
                    &entry.id
                } else {
                    &entry.name
                };
                lines.push(format!("{name}  {local_ver} → {}", entry.version));
            }
        }
    }
    (seen.len(), lines.join("\n"))
}

impl Online {
    pub fn update_count(&self) -> usize {
        self.updates.count
    }

    pub fn update_badge(&self) -> String {
        match self.updates.count {
            0 => String::new(),
            1..=99 => format!("插件更新 {}", self.updates.count),
            _ => "插件更新 99+".into(),
        }
    }

    pub fn update_details(&self) -> &str {
        &self.updates.details
    }

    /// 仅在窗口可见且到达检查周期时静默拉取清单与目录，不自动安装插件。
    pub fn check_updates_if_due(&mut self, visible: bool) -> bool {
        if !visible || !self.ready || self.plugins.is_empty() {
            return false;
        }
        let now = Instant::now();
        if self.updates.next_check.is_some_and(|next| now < next) {
            return false;
        }
        self.updates.next_check = Some(now + RETRY_INTERVAL);
        let gen = self.updates.catalog_gen;
        let plugin_ver = self.plugin_ver;
        self.submit(Group::Hub, move |task| {
            let root = task.http.get("/api/bootstrap?refresh=1")?;
            task.deliver(move |o| {
                if o.updates.catalog_gen != gen || o.plugin_ver != plugin_ver {
                    return;
                }
                if o.apply_hub(&root, true) && !o.updates.catalog_stale {
                    o.updates.next_check = Some(Instant::now() + CHECK_INTERVAL);
                }
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pkg(id: &str, package: &str, version: &str) -> Plugin {
        Plugin {
            id: id.into(),
            package: package.into(),
            name: id.into(),
            version: version.into(),
            installed: true,
            enabled: true,
            ..Default::default()
        }
    }

    #[test]
    fn compares_semver_and_deduplicates_multi_source_updates() {
        assert!(is_newer_version("1.2.0", "1.1.9"));
        assert!(is_newer_version("v0.2.0", "0.1.99"));
        assert!(!is_newer_version("1.1.0", "1.2.0"));
        assert!(!is_newer_version("1.2.0", "1.2"));

        let mut plugins = vec![
            pkg("src-a", "pack-one", "1.0.0"),
            pkg("src-b", "pack-one", "1.0.0"),
            // 音源 ID 与另一目录包 ID 同名，绝不可误匹配。
            pkg("pack-other", "unrelated-pack", "0.1.0"),
        ];
        let mut catalog = vec![
            Plugin {
                id: "pack-one".into(),
                name: "扩展包".into(),
                version: "1.1.0".into(),
                update: true,
                ..Default::default()
            },
            Plugin {
                id: "pack-other".into(),
                name: "同名其他包".into(),
                version: "2.0.0".into(),
                update: true,
                ..Default::default()
            },
        ];
        let (count, details) = reconcile_catalog_updates(&mut catalog, &mut plugins, false);
        assert_eq!(count, 1);
        assert_eq!(details, "扩展包  1.0.0 → 1.1.0");
        assert!(catalog[0].installed && catalog[0].update);
        assert_eq!(catalog[0].installed_version, "1.0.0");
        assert!(!catalog[1].installed && !catalog[1].update);
        assert!(plugins[0].update && plugins[0].latest_version == "1.1.0");
        assert!(plugins[1].update && plugins[1].latest_version == "1.1.0");
        assert!(!plugins[2].update);

        // 缓存目录不发出更新提醒角标。
        let (stale_count, stale_details) =
            reconcile_catalog_updates(&mut catalog, &mut plugins, true);
        assert_eq!(stale_count, 0);
        assert!(stale_details.is_empty());
        assert!(!plugins[0].update);
    }

    #[test]
    fn background_check_pauses_when_hidden_and_respects_interval() {
        let mut o = Online::default();
        assert!(!o.check_updates_if_due(true));
        o.ready = true;
        assert!(!o.check_updates_if_due(false));
        o.updates.next_check = Some(Instant::now() + CHECK_INTERVAL);
        assert!(!o.check_updates_if_due(true));
        assert_eq!(o.update_badge(), "");
        o.updates.count = 120;
        assert_eq!(o.update_badge(), "插件更新 99+");

        // 后台自动刷新目录静默更新，不弹出「插件目录已更新」提示；仅手动刷新/配置时写入状态。
        let root = serde_json::json!({
            "repoUrl": "https://repo.example.test/catalog.json",
            "availablePlatforms": []
        });
        o.status.clear();
        assert!(o.apply_hub(&root, true));
        assert!(o.status.is_empty());
        assert!(o.apply_hub(&root, false));
        assert_eq!(o.status, "插件目录已更新");
    }
}
