// 管理插件版本比对、可见期定时检查、强制更新状态同步与更新角标汇总。
use super::{engine::Group, Online, Plugin};
use serde_json::{json, Value};
use std::{
    collections::HashSet,
    time::{Duration, Instant},
};

pub(super) const CHECK_INTERVAL: Duration = Duration::from_secs(30 * 60);
pub(super) const RETRY_INTERVAL: Duration = Duration::from_secs(5 * 60);
pub(super) const STARTUP_CHECK_DELAY: Duration = Duration::from_secs(6);
const STATUS_POLL_INTERVAL: Duration = Duration::from_millis(1200);

#[derive(Default, Clone, PartialEq, Eq)]
pub(super) struct ForceUpdateView {
    pub(super) state: String,
    pub(super) blocking: bool,
    pub(super) revision: u64,
    pub(super) message: String,
    pub(super) failed_count: usize,
    pub(super) updated_count: usize,
}

#[derive(Default)]
pub(super) struct UpdateReminder {
    pub(super) catalog_stale: bool,
    pub(super) catalog_gen: u64,
    pub(super) next_check: Option<Instant>,
    pub(super) next_status_poll: Option<Instant>,
    pub(super) force_status: ForceUpdateView,
    pub(super) last_synced_rev: u64,
    pub(super) count: usize,
    pub(super) details: String,
    pub(super) notice: Option<String>,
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

/// 判断自定义插件源地址是否指向本机回环或常见内网主机，便于在检查更新失败时给出明确引导。
pub(super) fn is_local_or_private_repo_url(raw: &str) -> bool {
    let trimmed = raw.trim();
    let Some(rest) = trimmed
        .strip_prefix("http://")
        .or_else(|| trimmed.strip_prefix("https://"))
    else {
        return false;
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    let host_port = authority.rsplit('@').next().unwrap_or(authority);
    let host = if let Some(inner) = host_port.strip_prefix('[') {
        inner.split(']').next().unwrap_or("")
    } else {
        host_port.split(':').next().unwrap_or("")
    }
    .trim_end_matches('.')
    .to_ascii_lowercase();
    if host.is_empty() {
        return false;
    }
    if host == "localhost"
        || host.ends_with(".localhost")
        || host.starts_with("localhost.")
        || host.ends_with(".local")
        || host.ends_with(".internal")
        || host == "::1"
        || host == "0.0.0.0"
    {
        return true;
    }
    if let Ok(ip) = host.parse::<std::net::Ipv4Addr>() {
        let [a, b, ..] = ip.octets();
        return ip.is_loopback()
            || ip.is_private()
            || ip.is_link_local()
            || ip.is_unspecified()
            || (a == 100 && (64..=127).contains(&b));
    }
    if let Ok(ip) = host.parse::<std::net::Ipv6Addr>() {
        return ip.is_loopback()
            || ip.is_unspecified()
            || (ip.segments()[0] & 0xfe00) == 0xfc00
            || (ip.segments()[0] & 0xffc0) == 0xfe80;
    }
    false
}

/// 根据 Bridge 返回的 errorCode / error / repoUrl 生成明确可操作的检查更新失败提示。
pub(super) fn hub_failure_message(root: &serde_json::Value, manual_check: bool) -> String {
    let code = root["errorCode"].as_str().unwrap_or("").trim();
    let err = root["error"].as_str().unwrap_or("").trim();
    let repo = root["repoUrl"].as_str().unwrap_or("").trim();
    if code == "local_repo_blocked"
        || err.contains("SSRF")
        || err.contains("内网")
        || is_local_or_private_repo_url(repo)
    {
        return "当前插件源指向本地地址并被拦截，请在高级选项留空重置为默认社区源".to_string();
    }
    if !repo.is_empty() && (code == "custom_repo_failed" || !err.is_empty()) {
        return "当前自定义插件源不可达，请在高级选项留空重置为默认社区源".to_string();
    }
    if manual_check {
        "检查更新失败，已保留已有列表".to_string()
    } else {
        "插件目录暂不可用，已保留已有列表".to_string()
    }
}

impl Online {
    pub fn update_count(&self) -> usize {
        self.updates.count
    }

    pub fn force_update_banner(&self) -> Option<(&str, bool)> {
        match self.updates.force_status.state.as_str() {
            "updating" | "checking" if self.updates.force_status.blocking || self.updates.force_status.state == "updating" => {
                let msg = if self.updates.force_status.message.is_empty() {
                    "正在更新必要插件…"
                } else {
                    self.updates.force_status.message.as_str()
                };
                Some((msg, false))
            }
            "failed" => {
                let msg = if self.updates.force_status.message.is_empty() {
                    "插件更新失败，请重试"
                } else {
                    self.updates.force_status.message.as_str()
                };
                Some((msg, true))
            }
            _ => None,
        }
    }

    pub(super) fn force_update_hash(&self) -> (&str, bool, u64, &str) {
        (
            &self.updates.force_status.state,
            self.updates.force_status.blocking,
            self.updates.force_status.revision,
            &self.updates.force_status.message,
        )
    }

    pub fn update_badge(&self) -> String {
        match self.updates.force_status.state.as_str() {
            "updating" => return "更新插件…".into(),
            "failed" => return "更新失败".into(),
            _ => {}
        }
        match self.updates.count {
            0 => String::new(),
            1..=99 => format!("插件更新 {}", self.updates.count),
            _ => "插件更新 99+".into(),
        }
    }

    pub fn update_details(&self) -> &str {
        if let Some((msg, _)) = self.force_update_banner() {
            return msg;
        }
        &self.updates.details
    }

    pub fn take_update_notice(&mut self) -> Option<String> {
        self.updates.notice.take()
    }

    pub(super) fn apply_force_update_status(&mut self, val: &Value) {
        let Some(state) = val["state"].as_str() else {
            return;
        };
        let rev = val["revision"].as_u64().unwrap_or(0);
        let prev_state = self.updates.force_status.state.clone();
        let updated_count = val["updatedIds"].as_array().map(|a| a.len()).unwrap_or(0);
        self.updates.force_status = ForceUpdateView {
            state: state.to_string(),
            blocking: val["blocking"] == true,
            revision: rev,
            message: val["message"].as_str().unwrap_or("").trim().to_string(),
            failed_count: val["failedCount"].as_u64().unwrap_or(0) as usize,
            updated_count,
        };
        if state == "updating" || state == "checking" {
            self.updates.next_status_poll = Some(Instant::now() + STATUS_POLL_INTERVAL);
        } else {
            self.updates.next_status_poll = None;
        }
        if state == "up_to_date" && updated_count > 0 && rev > self.updates.last_synced_rev {
            self.updates.last_synced_rev = rev;
            let msg = if self.updates.force_status.message.is_empty() {
                format!("已自动更新 {updated_count} 个插件至最新版本")
            } else {
                self.updates.force_status.message.clone()
            };
            self.status = msg.clone();
            if prev_state == "updating" || prev_state == "failed" {
                self.updates.notice = Some(msg);
            }
            self.sync_plugins();
        } else if state == "failed" && prev_state != "failed" {
            let msg = self.updates.force_status.message.clone();
            if !msg.is_empty() {
                self.status = msg.clone();
                self.updates.notice = Some(msg);
            }
        }
    }

    /// 立即触发或重试失败的插件强制更新任务。
    pub fn retry_force_update(&mut self) {
        if !self.ready {
            return;
        }
        self.updates.force_status.state = "updating".into();
        self.updates.force_status.blocking = true;
        self.updates.force_status.message = "正在更新必要插件…".into();
        self.status = "正在更新必要插件…".into();
        self.submit(Group::Mutation, |task| {
            let status = task.http.post("/api/plugins/force-update", &json!({"refresh": true}))?;
            task.deliver(move |o| {
                o.apply_force_update_status(&status);
                if o.updates.force_status.state != "failed" {
                    o.sync_plugins();
                }
            })
        });
    }

    /// 用户在「音乐平台」页面手动点击「检查更新」时触发，结束后给出明确副标题与 Toast 反馈。
    pub fn check_updates_manual(&mut self) {
        if !self.ready {
            self.retry_catalog = true;
            if !self.root.as_os_str().is_empty() {
                self.start(self.root.clone());
            }
            return;
        }
        self.sync_plugins();
        self.cancel(Group::Hub);
        self.updates.catalog_gen = self.updates.catalog_gen.wrapping_add(1);
        self.updates.next_check = Some(Instant::now() + RETRY_INTERVAL);
        self.status = "正在检查插件更新…".into();
        let gen = self.updates.catalog_gen;
        self.submit(Group::Hub, move |task| {
            let root = task.http.get("/api/bootstrap?refresh=1")?;
            task.deliver(move |o| {
                if o.updates.catalog_gen != gen {
                    return;
                }
                o.finish_manual_update_check(&root);
            })
        });
    }

    pub(super) fn finish_manual_update_check(&mut self, root: &serde_json::Value) {
        let applied = self.apply_hub(root, false);
        let msg = if !applied {
            hub_failure_message(root, true)
        } else if self.updates.catalog_stale {
            "插件目录暂不可用，正在显示上次缓存的目录".to_string()
        } else if self.updates.count > 0 {
            format!("发现 {} 个插件更新", self.updates.count)
        } else {
            "当前已是最新版本".to_string()
        };
        if applied && !self.updates.catalog_stale {
            self.updates.next_check = Some(Instant::now() + CHECK_INTERVAL);
        }
        self.status = msg.clone();
        self.updates.notice = Some(msg);
    }

    /// 仅在窗口可见且到达检查周期时静默拉取清单与目录；若存在进行中的强制更新则短周期同步状态。
    pub fn check_updates_if_due(&mut self, visible: bool) -> bool {
        if !visible || !self.ready || self.plugins.is_empty() {
            return false;
        }
        let now = Instant::now();
        if let Some(poll_at) = self.updates.next_status_poll {
            if now >= poll_at {
                self.updates.next_status_poll = Some(now + STATUS_POLL_INTERVAL);
                return self.submit(Group::Hub, |task| {
                    let status = task.http.get("/api/plugins/update-status")?;
                    task.deliver(move |o| o.apply_force_update_status(&status))
                });
            }
        }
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
        assert!(o.take_update_notice().is_none());
    }

    #[test]
    fn manual_update_check_emits_explicit_toast_and_status_while_background_stays_silent() {
        let mut o = Online {
            plugins: vec![
                pkg("netease", "netease", "1.0.5"),
                pkg("qq", "qqmusic", "1.1.8"),
            ],
            ..Default::default()
        };

        // 1. 后台自动巡检发现 0 更新：保持完全静默（不改状态、不弹 Toast）
        let up_to_date = serde_json::json!({
            "repoUrl": "https://repo.example.test/catalog.json",
            "availablePlatforms": [
                { "id": "netease", "name": "网易云音乐", "version": "1.0.5", "url": "https://repo.example.test/ne.codaplugin" },
                { "id": "qqmusic", "name": "QQ 音乐", "version": "1.1.8", "url": "https://repo.example.test/qq.codaplugin" }
            ]
        });
        o.status.clear();
        assert!(o.apply_hub(&up_to_date, true));
        assert!(o.status.is_empty());
        assert!(o.take_update_notice().is_none());

        // 2. 手动点击「检查更新」且 0 更新：明确提示「当前已是最新版本」
        o.finish_manual_update_check(&up_to_date);
        assert_eq!(o.update_count(), 0);
        assert_eq!(o.status, "当前已是最新版本");
        assert_eq!(o.take_update_notice().as_deref(), Some("当前已是最新版本"));
        assert!(o.take_update_notice().is_none());

        // 3. 手动点击「检查更新」且发现 2 个更新：明确提示「发现 2 个插件更新」
        let two_updates = serde_json::json!({
            "repoUrl": "https://repo.example.test/catalog.json",
            "availablePlatforms": [
                { "id": "netease", "name": "网易云音乐", "version": "1.0.6", "url": "https://repo.example.test/ne.codaplugin" },
                { "id": "qqmusic", "name": "QQ 音乐", "version": "1.2.0", "url": "https://repo.example.test/qq.codaplugin" }
            ]
        });
        o.finish_manual_update_check(&two_updates);
        assert_eq!(o.update_count(), 2);
        assert_eq!(o.status, "发现 2 个插件更新");
        assert_eq!(o.take_update_notice().as_deref(), Some("发现 2 个插件更新"));

        // 4. 后台再次静默巡检发现更新：仅更新角标计数，绝不触发 Toast
        o.status.clear();
        assert!(o.apply_hub(&two_updates, true));
        assert_eq!(o.update_count(), 2);
        assert!(o.status.is_empty());
        assert!(o.take_update_notice().is_none());
    }

    #[test]
    fn local_dev_repo_ssrf_failure_shows_actionable_reset_guidance() {
        let mut o = Online::default();
        let blocked = serde_json::json!({
            "configured": true,
            "stale": false,
            "discoveryMode": "custom",
            "repoUrl": "http://127.0.0.1:47900/catalog.json",
            "availablePlatforms": [],
            "errorCode": "local_repo_blocked",
            "error": "当前插件源指向本地或内网地址并被安全规则拦截，请在高级选项留空重置为默认社区源"
        });
        o.finish_manual_update_check(&blocked);
        assert_eq!(o.hub, "http://127.0.0.1:47900/catalog.json");
        assert!(o.status.contains("本地地址并被拦截"));
        assert!(o.status.contains("高级选项留空重置"));
        assert_eq!(o.take_update_notice().as_deref(), Some(o.status.as_str()));

        // 即使旧版 Bridge 未返回 errorCode，仅凭本地 repoUrl 也能给出明确引导。
        let legacy_local = serde_json::json!({
            "repoUrl": "http://localhost:47900/catalog.json",
            "availablePlatforms": [],
            "error": "拉取插件源失败"
        });
        assert!(hub_failure_message(&legacy_local, true).contains("本地地址并被拦截"));
        assert!(is_local_or_private_repo_url("http://192.168.1.10:8080/catalog.json"));
        assert!(!is_local_or_private_repo_url("https://cdn.jsdelivr.net/gh/demo/pack@main/dist/catalog.json"));

        // 普通外部自定义源不可达时给出自定义源重置提示；无自定义源时保持原有兜底文案。
        let custom_err = serde_json::json!({
            "repoUrl": "https://hub.example.test/catalog.json",
            "availablePlatforms": [],
            "errorCode": "custom_repo_failed",
            "error": "拉取插件源失败: timeout"
        });
        assert!(hub_failure_message(&custom_err, true).contains("自定义插件源不可达"));
        let generic_err = serde_json::json!({
            "availablePlatforms": [],
            "error": "社区扩展自动发现网络不可达"
        });
        assert_eq!(
            hub_failure_message(&generic_err, true),
            "检查更新失败，已保留已有列表"
        );
    }

    #[test]
    fn force_update_status_exposes_updating_failed_and_clears_on_recovery() {
        let mut o = Online::default();
        o.apply_force_update_status(&json!({ "state": "updating", "blocking": true, "revision": 1, "message": "正在更新必要插件…" }));
        assert_eq!(o.force_update_banner(), Some(("正在更新必要插件…", false)));
        assert_eq!(o.update_badge(), "更新插件…");
        o.apply_force_update_status(&json!({ "state": "failed", "blocking": true, "revision": 2, "failedCount": 1, "message": "插件更新失败，请重试" }));
        assert_eq!(o.force_update_banner(), Some(("插件更新失败，请重试", true)));
        assert_eq!(o.update_badge(), "更新失败");
        assert_eq!(o.take_update_notice().as_deref(), Some("插件更新失败，请重试"));
        o.apply_force_update_status(&json!({ "state": "up_to_date", "blocking": false, "revision": 3, "updatedIds": ["demo"], "message": "已自动更新 1 个插件" }));
        assert_eq!(o.force_update_banner(), None);
        assert_eq!(o.take_update_notice().as_deref(), Some("已自动更新 1 个插件"));
    }
}
