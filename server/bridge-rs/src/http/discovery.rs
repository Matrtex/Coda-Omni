// 去中心化社区扩展自动发现模块：基于开放 GitHub Topic 协议、持久化仓库兜底与多节点 jsDelivr / Raw 镜像回退（零硬编码仓库）。

use super::BridgeState;
use crate::domain::models::now_ms;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashSet;
use std::fs;
use std::path::Path;
use std::time::Duration;
use url::Url;

pub const COMMUNITY_PLUGIN_TOPIC: &str = "coda-omni-plugin";
pub const COMMUNITY_DISCOVERY_API: &str =
    "https://api.github.com/search/repositories?q=topic:coda-omni-plugin&sort=stars&order=desc&per_page=10";
pub const DISCOVERY_CACHE_TTL_MS: i64 = 10 * 60 * 1000;
const JSDELIVR_MIRROR_HOSTS: &[&str] = &[
    "cdn.jsdelivr.net",
    "fastly.jsdelivr.net",
    "gcore.jsdelivr.net",
];
const DISCOVERED_REPOS_FILE: &str = "discovered-repos.json";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct DiscoveredRepo {
    full_name: String,
    branch: String,
}

/// 校验字符串是否为有效的 64 位十六进制 SHA-256 摘要。
pub fn is_valid_sha256_hex(raw: &str) -> bool {
    let s = raw.trim();
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

fn is_valid_catalog_plugin_id(id: &str) -> bool {
    let s = id.trim();
    !s.is_empty()
        && s.len() <= 64
        && s != "."
        && s != ".."
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
}

/// 严格校验扩展目录 JSON 结构、条目 ID、下载/图标 URL 安全边界及可选 SHA-256 格式（不安全或畸形条目直接 fail-closed 拒绝）。
pub fn validate_catalog_feed(
    raw_url: &str,
    data: Value,
    allow_url: impl Fn(&str) -> bool,
) -> Result<Value, String> {
    let parsed = Url::parse(raw_url).map_err(|_| "无效的插件源地址".to_string())?;
    let obj = data.as_object().ok_or("插件目录根结构必须是 JSON 对象")?;
    let raw_plugins = obj
        .get("plugins")
        .and_then(|v| v.as_array())
        .ok_or("插件目录缺少有效的 plugins 列表")?;
    if raw_plugins.is_empty() {
        return Err("插件目录为空，已拒绝加载".to_string());
    }
    let name = obj
        .get("name")
        .and_then(|v| v.as_str())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| parsed.host_str().unwrap_or("插件源"));

    let mut plugins = Vec::with_capacity(raw_plugins.len());
    for raw_item in raw_plugins {
        let mut item = raw_item.clone();
        let entry = item
            .as_object_mut()
            .ok_or("插件目录包含非对象条目，已拒绝加载")?;
        // 目录不能自报来源；社区发现只在拿到真实仓库与目录地址后写入。
        for key in ["sourceRepo", "catalogUrl", "nativePublisher"] {
            entry.remove(key);
        }
        let id = entry
            .get("id")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .unwrap_or("")
            .to_string();
        if !is_valid_catalog_plugin_id(&id) {
            return Err("插件目录包含非法插件 ID，已拒绝加载".to_string());
        }
        let raw_dl = entry
            .get("url")
            .or_else(|| entry.get("downloadUrl"))
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| format!("插件 {id} 缺少下载地址，已拒绝加载"))?;
        let abs_dl = parsed
            .join(raw_dl)
            .map_err(|_| format!("插件 {id} 下载地址无效，已拒绝加载"))?;
        if (abs_dl.scheme() != "http" && abs_dl.scheme() != "https")
            || !allow_url(abs_dl.as_str())
        {
            return Err(format!("插件 {id} 下载地址不受信任，已拒绝加载"));
        }
        entry.insert("url".to_string(), Value::String(abs_dl.to_string()));

        if let Some(ver_val) = entry.get("version") {
            match ver_val.as_str() {
                Some(s) if parse_semver_segments(s).is_some() => {}
                _ => {
                    return Err(format!("插件 {id} 版本号格式无效，已拒绝加载"));
                }
            }
        }

        if let Some(min_val) = entry.get("minVersion") {
            match min_val.as_str() {
                Some(s) if s.trim().is_empty() => {}
                Some(s) if parse_semver_segments(s).is_some() => {}
                None if min_val.is_null() => {}
                _ => return Err(format!("插件 {id} 的 minVersion 格式无效，已拒绝加载")),
            }
        }

        if let Some(sha_val) = entry.get("sha256") {
            match sha_val.as_str() {
                Some(s) if s.trim().is_empty() => {}
                Some(s) if is_valid_sha256_hex(s) => {}
                None if sha_val.is_null() => {}
                _ => {
                    return Err(format!("插件 {id} 的 SHA-256 摘要格式无效，已拒绝加载"));
                }
            }
        }

        if let Some(raw_icon) = entry
            .get("iconUrl")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
        {
            match parsed.join(&raw_icon) {
                Ok(abs_icon)
                    if (abs_icon.scheme() == "http" || abs_icon.scheme() == "https")
                        && allow_url(abs_icon.as_str()) =>
                {
                    entry.insert("iconUrl".to_string(), Value::String(abs_icon.to_string()));
                }
                _ => {
                    entry.remove("iconUrl");
                }
            }
        }
        super::catalog_variants::sanitize_catalog_variants(entry, &parsed, &allow_url);
        plugins.push(item);
    }

    Ok(json!({
        "name": name,
        "url": raw_url,
        "plugins": plugins,
        "fetchedAt": now_ms(),
    }))
}

/// 只比较版本号的数字主体，忽略 v/V 前缀、预发布与构建后缀，拒绝空段或非数字段。
pub fn parse_semver_segments(v: &str) -> Option<Vec<u64>> {
    let trimmed = v.trim();
    let stripped = trimmed
        .strip_prefix('v')
        .or_else(|| trimmed.strip_prefix('V'))
        .unwrap_or(trimmed);
    let core = stripped.split(['-', '+']).next().unwrap_or("");
    if core.is_empty() {
        return None;
    }
    let mut segs = Vec::new();
    for seg in core.split('.') {
        if seg.is_empty() || !seg.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        segs.push(seg.parse::<u64>().ok()?);
    }
    (!segs.is_empty()).then_some(segs)
}

/// 按数字段补零比较：任一版本非法返回 false；仅远端严格高于本地返回 true。
pub fn is_newer_semver(remote: &str, local: &str) -> bool {
    let (Some(r), Some(l)) = (parse_semver_segments(remote), parse_semver_segments(local)) else {
        return false;
    };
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

fn parse_github_cdn_coords(raw_url: &str) -> Option<(String, String, String, String)> {
    let parsed = Url::parse(raw_url.trim()).ok()?;
    // 禁止对含查询参数、凭据、片段或非标准端口的地址派生第三方镜像，防止签名或令牌泄露。
    if parsed.scheme() != "https"
        || !parsed.username().is_empty()
        || parsed.password().is_some()
        || parsed.query().is_some()
        || parsed.fragment().is_some()
        || parsed.port().is_some()
    {
        return None;
    }
    let host = parsed
        .host_str()?
        .trim_end_matches('.')
        .to_ascii_lowercase();
    let path = parsed.path();
    let (owner, repo, git_ref, path_in_repo) = if JSDELIVR_MIRROR_HOSTS.contains(&host.as_str()) {
        let rest = path.strip_prefix("/gh/")?;
        let (owner, rest_after_owner) = rest.split_once('/')?;
        let (repo_and_ref, path_in_repo) = rest_after_owner.split_once('/')?;
        let (repo, git_ref) = repo_and_ref.split_once('@')?;
        (owner, repo, git_ref, path_in_repo)
    } else if host == "raw.githubusercontent.com" {
        let rest = path.strip_prefix('/')?;
        let mut parts = rest.splitn(4, '/');
        (parts.next()?, parts.next()?, parts.next()?, parts.next()?)
    } else {
        return None;
    };
    if owner.is_empty()
        || repo.is_empty()
        || git_ref.is_empty()
        || path_in_repo.is_empty()
        || path_in_repo.split('/').any(|s| s == ".." || s.is_empty())
    {
        return None;
    }
    Some((
        owner.to_string(),
        repo.to_string(),
        git_ref.to_string(),
        path_in_repo.to_string(),
    ))
}

/// 推导全部受信任多节点镜像备用地址（jsDelivr 多边缘节点 + GitHub Raw），提升国内免 VPN 可达性。
pub fn derive_fallback_download_urls(raw_url: &str) -> Vec<String> {
    let trimmed = raw_url.trim();
    let Some((owner, repo, git_ref, path_in_repo)) = parse_github_cdn_coords(trimmed) else {
        return Vec::new();
    };
    let mut out = Vec::with_capacity(JSDELIVR_MIRROR_HOSTS.len() + 1);
    for host in JSDELIVR_MIRROR_HOSTS {
        let candidate = format!("https://{host}/gh/{owner}/{repo}@{git_ref}/{path_in_repo}");
        if candidate != trimmed {
            out.push(candidate);
        }
    }
    let raw_candidate = format!("https://raw.githubusercontent.com/{owner}/{repo}/{git_ref}/{path_in_repo}");
    if raw_candidate != trimmed {
        out.push(raw_candidate);
    }
    out
}

/// 在 jsDelivr CDN 与 GitHub Raw 之间自动推导双通道备用下载地址，保持旧接口兼容。
pub fn derive_fallback_download_url(raw_url: &str) -> Option<String> {
    let trimmed = raw_url.trim();
    let (owner, repo, git_ref, path_in_repo) = parse_github_cdn_coords(trimmed)?;
    if trimmed.starts_with("https://raw.githubusercontent.com/") {
        return Some(format!(
            "https://cdn.jsdelivr.net/gh/{owner}/{repo}@{git_ref}/{path_in_repo}"
        ));
    }
    Some(format!(
        "https://raw.githubusercontent.com/{owner}/{repo}/{git_ref}/{path_in_repo}"
    ))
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
        .get_with_proxy_retry(
            &url,
            &[
                ("Accept", "application/vnd.github.sha"),
                ("User-Agent", "Coda-Omni-Extension-Discovery/1.0"),
            ],
            Duration::from_secs(4),
        )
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

fn read_persisted_community_repos(data_dir: &Path) -> Vec<(String, String)> {
    let path = data_dir.join(DISCOVERED_REPOS_FILE);
    if let Ok(text) = fs::read_to_string(&path) {
        if let Ok(list) = serde_json::from_str::<Vec<DiscoveredRepo>>(&text) {
            let valid: Vec<(String, String)> = list
                .into_iter()
                .filter(|r| !r.full_name.trim().is_empty() && r.full_name.contains('/'))
                .map(|r| {
                    let b = if r.branch.trim().is_empty() { "main".to_string() } else { r.branch.trim().to_string() };
                    (r.full_name.trim().to_string(), b)
                })
                .take(6)
                .collect();
            if !valid.is_empty() {
                return valid;
            }
        }
    }
    // 兼容历史用户：从已存在的 bootstrap-cache.json 中提取曾发现的社区仓库，免去重新依赖 GitHub API。
    let cache_path = data_dir.join("bootstrap-cache.json");
    let Ok(text) = fs::read_to_string(&cache_path) else {
        return Vec::new();
    };
    let Ok(cached) = serde_json::from_str::<Value>(&text) else {
        return Vec::new();
    };
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    if let Some(repos) = cached.get("repos").and_then(|v| v.as_array()) {
        for r in repos {
            if let Some(full) = r.as_str().map(str::trim).filter(|s| s.contains('/')) {
                if seen.insert(full.to_string()) {
                    out.push((full.to_string(), "main".to_string()));
                }
            }
        }
    }
    if let Some(plugins) = cached.get("plugins").and_then(|v| v.as_array()) {
        for p in plugins {
            if let Some(full) = p.get("sourceRepo").and_then(|v| v.as_str()).map(str::trim).filter(|s| s.contains('/')) {
                if seen.insert(full.to_string()) {
                    out.push((full.to_string(), "main".to_string()));
                }
            }
        }
    }
    out.truncate(6);
    out
}

fn save_persisted_community_repos(data_dir: &Path, repos: &[(String, String)]) {
    if repos.is_empty() {
        return;
    }
    let payload: Vec<DiscoveredRepo> = repos
        .iter()
        .map(|(full_name, branch)| DiscoveredRepo {
            full_name: full_name.clone(),
            branch: branch.clone(),
        })
        .collect();
    if let Ok(text) = serde_json::to_string_pretty(&payload) {
        let _ = fs::write(data_dir.join(DISCOVERED_REPOS_FILE), text);
    }
}

fn build_repo_catalog_candidates(full_name: &str, branch: &str, head_sha: Option<&str>) -> Vec<String> {
    let mut candidates = Vec::with_capacity(11);
    if let Some(sha) = head_sha {
        for host in JSDELIVR_MIRROR_HOSTS {
            candidates.push(format!("https://{host}/gh/{full_name}@{sha}/dist/catalog.json"));
        }
        candidates.push(format!("https://raw.githubusercontent.com/{full_name}/{sha}/dist/catalog.json"));
    }
    for host in JSDELIVR_MIRROR_HOSTS {
        candidates.push(format!("https://{host}/gh/{full_name}@{branch}/dist/catalog.json"));
    }
    candidates.push(format!("https://cdn.jsdelivr.net/gh/{full_name}@{branch}/catalog.json"));
    candidates.push(format!("https://fastly.jsdelivr.net/gh/{full_name}@{branch}/catalog.json"));
    candidates.push(format!("https://raw.githubusercontent.com/{full_name}/{branch}/dist/catalog.json"));
    candidates.push(format!("https://raw.githubusercontent.com/{full_name}/{branch}/catalog.json"));
    candidates
}

async fn fetch_repo_catalog_dual_channel(
    st: &BridgeState,
    full_name: &str,
    branch: &str,
    try_github_sha: bool,
) -> Option<(String, Value)> {
    let sha = if try_github_sha {
        resolve_branch_head_sha(st, full_name, branch).await
    } else {
        None
    };
    let candidates = build_repo_catalog_candidates(full_name, branch, sha.as_deref());
    for url in candidates {
        if let Ok(feed) = st
            .plugin_manager
            .fetch_repo_feed_with_timeout(&url, Duration::from_secs(8))
            .await
        {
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

fn parse_discovery_repos(body: &Value) -> Vec<(String, String)> {
    body.get("items")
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
        .collect()
}

async fn fetch_discovery_repo_list(st: &BridgeState) -> Result<(Vec<(String, String)>, bool), String> {
    let mut endpoints = vec![std::env::var("CODA_DISCOVERY_API_URL")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| COMMUNITY_DISCOVERY_API.to_string())];
    if let Ok(mirrors) = std::env::var("CODA_DISCOVERY_MIRROR_URLS") {
        for raw in mirrors.split(',') {
            let u = raw.trim();
            if !u.is_empty()
                && st.plugin_manager.is_allowed_catalog_url(u)
                && !endpoints.iter().any(|e| e == u)
            {
                endpoints.push(u.to_string());
            }
        }
    }
    let mut last_err = String::from("社区扩展自动发现网络不可达");
    for api_url in endpoints {
        let resp = match st
            .network
            .get_with_proxy_retry(
                &api_url,
                &[
                    ("Accept", "application/vnd.github+json"),
                    ("User-Agent", "Coda-Omni-Extension-Discovery/1.0"),
                ],
                Duration::from_secs(10),
            )
            .await
        {
            Ok(r) => r,
            Err(e) => {
                last_err = format!("社区扩展自动发现网络不可达: {e}");
                continue;
            }
        };
        if !resp.status().is_success() {
            last_err = format!("社区扩展发现接口响应异常: HTTP {}", resp.status().as_u16());
            continue;
        }
        match resp.json::<Value>().await {
            Ok(body) => {
                let repos = parse_discovery_repos(&body);
                save_persisted_community_repos(&st.data_dir, &repos);
                return Ok((repos, true));
            }
            Err(e) => last_err = format!("解析社区扩展发现结果失败: {e}"),
        }
    }
    let persisted = read_persisted_community_repos(&st.data_dir);
    if !persisted.is_empty() {
        return Ok((persisted, false));
    }
    Err(last_err)
}

/// 通过开放 GitHub Topic 协议自动发现社区 .codaplugin 扩展目录（支持离线仓库兜底与多节点 jsDelivr / Raw 回退）。
pub async fn discover_community_catalog(st: &BridgeState) -> Result<Value, String> {
    let (repos, github_api_ok) = fetch_discovery_repo_list(st).await?;

    let mut seen_ids: HashSet<String> = HashSet::new();
    let mut merged_plugins: Vec<Value> = Vec::new();
    let mut discovered_sources: Vec<String> = Vec::new();
    let mut primary_name: Option<String> = None;

    for (full_name, branch) in repos {
        if let Some((feed_url, feed)) =
            fetch_repo_catalog_dual_channel(st, &full_name, &branch, github_api_ok).await
        {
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

    if !github_api_ok && merged_plugins.is_empty() {
        return Err("社区扩展发现与镜像目录均暂不可达".to_string());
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
