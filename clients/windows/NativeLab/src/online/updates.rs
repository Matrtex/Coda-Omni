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
pub(super) const FAILED_BANNER_AUTO_DISMISS: Duration = Duration::from_secs(6);
const STATUS_POLL_INTERVAL: Duration = Duration::from_millis(1200);

/// 将原始英文网络/请求报错映射为简洁友好的中文提示，保留插件名等前缀。
pub(crate) fn friendly_update_error_message(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let lower = trimmed.to_ascii_lowercase();
    let is_raw_net_err = lower.contains("error sending request for url")
        || lower.contains("connection reset")
        || lower.contains("connection refused")
        || lower.contains("timed out")
        || lower.contains("operation timed out")
        || lower.contains("dns error")
        || lower.contains("failed to lookup")
        || lower.contains("tls")
        || lower.contains("handshake")
        || lower.contains("hyper::")
        || lower.contains("http://")
        || lower.contains("https://");
    if !is_raw_net_err {
        return trimmed.to_string();
    }
    let friendly = "网络连接超时或受阻，请检查网络或代理后重试";
    if let Some(idx) = trimmed.find('：') {
        let prefix = trimmed[..idx].trim();
        if !prefix.is_empty() && !prefix.contains("http://") && !prefix.contains("https://") {
            return format!("{prefix}：{friendly}");
        }
    }
    if trimmed.starts_with("下载插件失败") {
        return format!("下载插件失败：{friendly}");
    }
    friendly.to_string()
}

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
    pub(super) failed_banner_dismiss_at: Option<Instant>,
    pub(super) failed_banner_dismissed: bool,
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
                if self.updates.failed_banner_dismissed {
                    return None;
                }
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

    pub(super) fn force_update_hash(&self) -> (&str, bool, u64, &str, bool) {
        (
            &self.updates.force_status.state,
            self.updates.force_status.blocking,
            self.updates.force_status.revision,
            &self.updates.force_status.message,
            self.updates.failed_banner_dismissed,
        )
    }

    /// 手动或自动收起失败的强制更新悬浮条，并同步复位侧栏「更新失败」徽标。
    pub fn dismiss_force_update_banner(&mut self) -> bool {
        if self.updates.force_status.state == "failed" && !self.updates.failed_banner_dismissed {
            self.updates.failed_banner_dismissed = true;
            self.updates.failed_banner_dismiss_at = None;
            return true;
        }
        false
    }

    /// 到达 6 秒展示上限时自动收起失败悬浮条（一次性到期触发，严守静息 0 Present）。
    pub fn expire_force_update_banner(&mut self, now: Instant) -> bool {
        if self.updates.force_status.state == "failed"
            && !self.updates.failed_banner_dismissed
            && self
                .updates
                .failed_banner_dismiss_at
                .is_some_and(|deadline| now >= deadline)
        {
            return self.dismiss_force_update_banner();
        }
        false
    }

    /// 返回失败悬浮条距离自动收起的剩余时长，供主循环安排一次性定时唤醒。
    pub fn force_update_banner_remaining(&self) -> Option<Duration> {
        if self.updates.force_status.state != "failed" || self.updates.failed_banner_dismissed {
            return None;
        }
        self.updates
            .failed_banner_dismiss_at
            .map(|deadline| deadline.saturating_duration_since(Instant::now()))
    }

    pub fn update_badge(&self) -> String {
        match self.updates.force_status.state.as_str() {
            "updating" => return "更新插件…".into(),
            "failed" if !self.updates.failed_banner_dismissed => return "更新失败".into(),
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
        let prev_rev = self.updates.force_status.revision;
        let updated_count = val["updatedIds"].as_array().map(|a| a.len()).unwrap_or(0);
        let raw_msg = val["message"].as_str().unwrap_or("").trim();
        let message = if state == "failed" {
            friendly_update_error_message(raw_msg)
        } else {
            raw_msg.to_string()
        };
        self.updates.force_status = ForceUpdateView {
            state: state.to_string(),
            blocking: val["blocking"] == true,
            revision: rev,
            message,
            failed_count: val["failedCount"].as_u64().unwrap_or(0) as usize,
            updated_count,
        };
        if state == "failed" {
            if prev_state != "failed" || rev != prev_rev {
                self.updates.failed_banner_dismissed = false;
                self.updates.failed_banner_dismiss_at =
                    Some(Instant::now() + FAILED_BANNER_AUTO_DISMISS);
            }
        } else {
            self.updates.failed_banner_dismissed = false;
            self.updates.failed_banner_dismiss_at = None;
        }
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
        self.updates.failed_banner_dismissed = false;
        self.updates.failed_banner_dismiss_at = None;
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
#[path = "updates_tests.rs"]
mod tests;
