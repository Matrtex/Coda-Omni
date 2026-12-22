// 去中心化社区扩展自动发现模块：基于开放 GitHub Topic 协议与 jsDelivr / GitHub Raw 双通道拉取扩展目录（零硬编码仓库）。

use super::BridgeState;
use crate::domain::models::now_ms;
use serde_json::{json, Value};
use std::collections::HashSet;
use std::time::Duration;
use url::Url;

pub const COMMUNITY_PLUGIN_TOPIC: &str = "coda-omni-plugin";
pub const COMMUNITY_DISCOVERY_API: &str =
    "https://api.github.com/search/repositories?q=topic:coda-omni-plugin&sort=stars&order=desc&per_page=10";
pub const DISCOVERY_CACHE_TTL_MS: i64 = 10 * 60 * 1000;

/// 严格按语义化版本号段比较：仅当远端版本严格高于本地版本时返回 true，防止陈旧 CDN 目录触发降级覆盖。
pub fn is_newer_semver(remote: &str, local: &str) -> bool {
    fn parse(v: &str) -> Vec<u64> {
        let core = v.trim().trim_start_matches(['v', 'V']).split(['-', '+']).next().unwrap_or("");
        core.split('.')
            .map(|seg| seg.trim().parse::<u64>().unwrap_or(0))
            .collect()
    }
    let r = parse(remote);
    let l = parse(local);
    let max_len = r.len().max(l.len());
    for i in 0..max_len {
        let rv = *r.get(i).unwrap_or(&0);
        let lv = *l.get(i).unwrap_or(&0);
        if rv != lv {
            return rv > lv;
        }
    }
    false
}

/// 在 jsDelivr CDN 与 GitHub Raw 之间自动推导双通道备用下载地址，提升弱网与区域可达性。
pub fn derive_fallback_download_url(raw_url: &str) -> Option<String> {
    let trimmed = raw_url.trim();
    if let Some(rest) = trimmed.strip_prefix("https://cdn.jsdelivr.net/gh/") {
        let (owner, rest_after_owner) = rest.split_once('/')?;
        let (repo_and_branch, path_in_repo) = rest_after_owner.split_once('/')?;
        let (repo, branch) = repo_and_branch.split_once('@')?;
        return Some(format!(
            "https://raw.githubusercontent.com/{owner}/{repo}/{branch}/{path_in_repo}"
        ));
    }
    if let Some(rest) = trimmed.strip_prefix("https://raw.githubusercontent.com/") {
        let mut parts = rest.splitn(4, '/');
        let owner = parts.next()?;
        let repo = parts.next()?;
        let branch = parts.next()?;
        let path_in_repo = parts.next()?;
        if !owner.is_empty() && !repo.is_empty() && !branch.is_empty() && !path_in_repo.is_empty() {
            return Some(format!(
                "https://cdn.jsdelivr.net/gh/{owner}/{repo}@{branch}/{path_in_repo}"
            ));
        }
    }
    None
}

/// 解析 codaomni://hub?url=... 深链或普通目录根地址，返回标准 http/https 目录地址。
pub fn normalize_hub_or_deeplink_url(raw: &str) -> Result<String, String> {
    let mut candidate = raw.trim().to_string();
    if candidate.to_ascii_lowercase().starts_with("codaomni://") {
        let parsed_deep =
            Url::parse(&candidate).map_err(|_| "无效的 codaomni:// 插件源深链".to_string())?;
        let extracted = parsed_deep
            .query_pairs()
            .find(|(k, _)| k == "url" || k == "repo" || k == "source")
            .map(|(_, v)| v.into_owned())
            .filter(|s| !s.trim().is_empty())
            .ok_or_else(|| "深链中缺少有效的 url 参数".to_string())?;
        candidate = extracted.trim().to_string();
    }
    let parsed =
        Url::parse(&candidate).map_err(|_| "请输入有效的 http/https 插件中心地址".to_string())?;
    if parsed.scheme() != "http" && parsed.scheme() != "https" {
        return Err("仅支持 http/https 插件中心地址".to_string());
    }
    if parsed.path() == "/" || parsed.path().is_empty() {
        let mut with_path = parsed;
        with_path.set_path("/catalog.json");
        return Ok(with_path.to_string());
    }
    Ok(candidate)
}

/// 查询目标分支最新提交 SHA，用于构造不可变 jsDelivr `@<sha>` 地址，彻底规避 `@main` 分支 12 小时陈旧缓存。
async fn resolve_branch_head_sha(st: &BridgeState, full_name: &str, branch: &str) -> Option<String> {
    let url = format!("https://api.github.com/repos/{full_name}/commits/{branch}");
    let resp = st
        .network
        .client_for_url(&url)
        .get(&url)
        .header("Accept", "application/vnd.github.sha")
        .header("User-Agent", "Coda-Omni-Extension-Discovery/1.0")
        .timeout(Duration::from_secs(5))
        .send()
        .await
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let text = resp.text().await.ok()?;
    let sha = text.trim();
    if sha.len() == 40 && sha.bytes().all(|b| b.is_ascii_hexdigit()) {
        Some(sha.to_string())
    } else {
        None
    }
}

async fn fetch_repo_catalog_dual_channel(
    st: &BridgeState,
    full_name: &str,
    branch: &str,
) -> Option<(String, Value)> {
    let mut candidates: Vec<String> = Vec::with_capacity(6);
    if let Some(sha) = resolve_branch_head_sha(st, full_name, branch).await {
        candidates.push(format!("https://cdn.jsdelivr.net/gh/{full_name}@{sha}/dist/catalog.json"));
        candidates.push(format!("https://raw.githubusercontent.com/{full_name}/{sha}/dist/catalog.json"));
    }
    candidates.push(format!("https://cdn.jsdelivr.net/gh/{full_name}@{branch}/dist/catalog.json"));
    candidates.push(format!("https://cdn.jsdelivr.net/gh/{full_name}@{branch}/catalog.json"));
    candidates.push(format!("https://raw.githubusercontent.com/{full_name}/{branch}/dist/catalog.json"));
    candidates.push(format!("https://raw.githubusercontent.com/{full_name}/{branch}/catalog.json"));
    for url in candidates {
        if let Ok(feed) = st.plugin_manager.fetch_repo_feed(&url).await {
            let count = feed
                .get("plugins")
                .and_then(|v| v.as_array())
                .map(|a| a.len())
                .unwrap_or(0);
            if count > 0 {
                return Some((url, feed));
            }
        }
    }
    None
}

/// 通过开放 GitHub Topic 协议自动发现社区 .codaplugin 扩展目录（优先 jsDelivr CDN，失败自动回退 GitHub Raw）。
pub async fn discover_community_catalog(st: &BridgeState) -> Result<Value, String> {
    let api_url = std::env::var("CODA_DISCOVERY_API_URL")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| COMMUNITY_DISCOVERY_API.to_string());

    let resp = st
        .network
        .client_for_url(&api_url)
        .get(&api_url)
        .header("Accept", "application/vnd.github+json")
        .header("User-Agent", "Coda-Omni-Extension-Discovery/1.0")
        .timeout(Duration::from_secs(12))
        .send()
        .await
        .map_err(|e| format!("社区扩展自动发现网络不可达: {e}"))?;

    if !resp.status().is_success() {
        return Err(format!("社区扩展发现接口响应异常: HTTP {}", resp.status().as_u16()));
    }

    let body: Value = resp
        .json()
        .await
        .map_err(|e| format!("解析社区扩展发现结果失败: {e}"))?;

    let repos: Vec<(String, String)> = body
        .get("items")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .filter(|it| {
            !it.get("archived").and_then(|v| v.as_bool()).unwrap_or(false)
                && !it.get("disabled").and_then(|v| v.as_bool()).unwrap_or(false)
        })
        .filter_map(|it| {
            let full = it.get("full_name")?.as_str()?.trim().to_string();
            if full.is_empty() || !full.contains('/') {
                return None;
            }
            let branch = it
                .get("default_branch")
                .and_then(|v| v.as_str())
                .filter(|s| !s.trim().is_empty())
                .unwrap_or("main")
                .to_string();
            Some((full, branch))
        })
        .take(6)
        .collect();

    let mut seen_ids: HashSet<String> = HashSet::new();
    let mut merged_plugins: Vec<Value> = Vec::new();
    let mut discovered_sources: Vec<String> = Vec::new();
    let mut primary_name: Option<String> = None;

    for (full_name, branch) in repos {
        if let Some((feed_url, feed)) = fetch_repo_catalog_dual_channel(st, &full_name, &branch).await {
            discovered_sources.push(full_name.clone());
            if primary_name.is_none() {
                primary_name = feed.get("name").and_then(|v| v.as_str()).map(|s| s.to_string());
            }
            if let Some(arr) = feed.get("plugins").and_then(|v| v.as_array()) {
                for raw_item in arr {
                    let mut item = raw_item.clone();
                    let Some(obj) = item.as_object_mut() else { continue };
                    let Some(id) = obj.get("id").and_then(|v| v.as_str()).map(|s| s.to_string()) else {
                        continue;
                    };
                    if !seen_ids.insert(id) {
                        continue;
                    }
                    if let Some(dl) = obj.get("url").and_then(|v| v.as_str()).map(|s| s.to_string()) {
                        if let Some(fb) = derive_fallback_download_url(&dl) {
                            obj.insert("fallbackUrl".to_string(), Value::String(fb));
                        }
                    }
                    obj.insert("sourceRepo".to_string(), Value::String(full_name.clone()));
                    obj.insert("catalogUrl".to_string(), Value::String(feed_url.clone()));
                    merged_plugins.push(item);
                }
            }
        }
    }

    merged_plugins.sort_by(|a, b| {
        let oa = a.get("order").and_then(|v| v.as_i64()).unwrap_or(100);
        let ob = b.get("order").and_then(|v| v.as_i64()).unwrap_or(100);
        oa.cmp(&ob).then_with(|| {
            let ia = a.get("id").and_then(|v| v.as_str()).unwrap_or("");
            let ib = b.get("id").and_then(|v| v.as_str()).unwrap_or("");
            ia.cmp(ib)
        })
    });

    Ok(json!({
        "name": primary_name.unwrap_or_else(|| "社区扩展目录".to_string()),
        "discoveryMode": "community",
        "topic": COMMUNITY_PLUGIN_TOPIC,
        "repos": discovered_sources,
        "plugins": merged_plugins,
        "fetchedAt": now_ms(),
    }))
}
