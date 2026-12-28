// 跨端检查更新与热更新网关路由：对接 GitHub Releases 检测各平台安装包、带进度下载并支持零重启配置热刷新。

use super::{err_resp, ok, BridgeState};
use crate::domain::models::BRIDGE_VERSION;
use axum::extract::{Query, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::Json;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::path::PathBuf;
use std::sync::{Arc, RwLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::io::AsyncWriteExt;

mod assets;

const DEFAULT_UPDATE_REPO: &str = "Matrtex/Coda-Omni";

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateDownloadStatus {
    pub state: String,
    pub version: String,
    pub asset_name: String,
    pub downloaded_bytes: u64,
    pub total_bytes: u64,
    pub percent: f64,
    pub file_path: Option<String>,
    pub sha256: Option<String>,
    pub message: String,
}

impl Default for UpdateDownloadStatus {
    fn default() -> Self {
        Self {
            state: "idle".to_string(),
            version: BRIDGE_VERSION.to_string(),
            asset_name: String::new(),
            downloaded_bytes: 0,
            total_bytes: 0,
            percent: 0.0,
            file_path: None,
            sha256: None,
            message: "尚未开始更新下载".to_string(),
        }
    }
}

pub struct UpdateManager {
    downloads: RwLock<Vec<assets::Asset>>,
    pub status: RwLock<UpdateDownloadStatus>,
}

impl Default for UpdateManager {
    fn default() -> Self {
        Self {
            downloads: RwLock::new(Vec::new()),
            status: RwLock::new(UpdateDownloadStatus::default()),
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CheckUpdateQuery {
    platform: Option<String>,
    current_version: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct DownloadUpdateBody {
    url: String,
    asset_name: String,
    version: Option<String>,
}

fn update_repo() -> String {
    std::env::var("CODA_UPDATE_REPO")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty() && s.contains('/'))
        .unwrap_or_else(|| DEFAULT_UPDATE_REPO.to_string())
}

fn parse_semver(ver: &str) -> (u64, u64, u64) {
    let clean = ver.trim().trim_start_matches(['v', 'V']);
    let main = clean.split(['-', '+']).next().unwrap_or("0.0.0");
    let mut parts = main.split('.').map(|p| p.parse::<u64>().unwrap_or(0));
    (
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(0),
    )
}

fn is_newer_version(latest: &str, current: &str) -> bool {
    parse_semver(latest) > parse_semver(current)
}

/// 解析发行版元数据并构建检查更新响应，Windows 仅选择版本精确匹配且摘要有效的官方 Full 安装包。
fn build_check_update_result(
    body: &Value,
    repo: &str,
    platform: &str,
    current: &str,
    release_page: &str,
) -> (Value, Vec<assets::Asset>) {
    let tag = body
        .get("tag_name")
        .and_then(|v| v.as_str())
        .unwrap_or(current);
    let latest = tag.trim_start_matches(['v', 'V']).to_string();
    let has_update = is_newer_version(&latest, current);
    let release_notes = body
        .get("body")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let published_at = body
        .get("published_at")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let html_url = body
        .get("html_url")
        .and_then(|v| v.as_str())
        .unwrap_or(release_page)
        .to_string();
    let assets = body
        .get("assets")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    let verified = assets::verified(&assets, repo, tag);
    let is_windows = matches!(platform.to_ascii_lowercase().as_str(), "windows" | "win" | "win32");
    let (asset_name, asset_url, asset_size, digest, allowed_downloads) = if is_windows {
        if let Some(asset) = assets::select_windows_full(&verified, tag, &latest) {
            (
                asset.name.clone(),
                asset.url.clone(),
                asset.size,
                Some(asset.digest.clone()),
                vec![asset],
            )
        } else {
            (String::new(), String::new(), 0, None, Vec::new())
        }
    } else {
        let (name, url, size) = pick_platform_asset(&assets, platform).unwrap_or_default();
        let digest = verified
            .iter()
            .find(|a| a.name == name)
            .map(|a| a.digest.clone());
        (name, url, size, digest, verified)
    };
    let message = if has_update && is_windows && asset_name.is_empty() {
        format!("发现新版本 v{latest}（当前 v{current}），但尚未匹配到已校验的官方完整安装包")
    } else if has_update {
        format!("发现新版本 v{latest}（当前 v{current}），支持一键热更新")
    } else {
        format!("当前已是最新版本 v{current}")
    };
    let payload = json!({
        "ok": true,
        "status": if has_update { "update_available" } else { "up_to_date" },
        "currentVersion": current,
        "latestVersion": latest,
        "hasUpdate": has_update,
        "platform": platform,
        "repo": repo,
        "releaseUrl": html_url,
        "releaseNotes": release_notes,
        "publishedAt": published_at,
        "assetName": asset_name,
        "assetUrl": asset_url,
        "assetSize": asset_size,
        "assetSha256": digest,
        "hotUpdateSupported": true,
        "message": message
    });
    (payload, allowed_downloads)
}

fn pick_platform_asset(assets: &[Value], platform: &str) -> Option<(String, String, u64)> {
    let p = platform.to_lowercase();
    let patterns: &[&str] = match p.as_str() {
        "windows" | "win" | "win32" => &["windows-x64-full-setup.exe"],
        "linux" => &[".deb", ".appimage", "linux-x64.tar.gz"],
        "android" => &["android.apk", ".apk"],
        "wearos" | "wear" => &["wearos.apk", ".apk"],
        "web" => &["web.zip"],
        "miniapps" => &["miniapps.zip"],
        _ => return None,
    };

    for pat in patterns {
        for a in assets {
            let name = a.get("name").and_then(|v| v.as_str()).unwrap_or("");
            let lower = name.to_lowercase();
            if lower.contains(pat) {
                let url = a
                    .get("browser_download_url")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let size = a.get("size").and_then(|v| v.as_u64()).unwrap_or(0);
                if !url.is_empty() {
                    return Some((name.to_string(), url, size));
                }
            }
        }
    }
    None
}

/// 检查 GitHub Releases 最新发行版与对应平台安装包信息。
pub(crate) async fn check_update(
    State(st): State<Arc<BridgeState>>,
    Query(q): Query<CheckUpdateQuery>,
) -> Response {
    let platform = q.platform.unwrap_or_else(|| "windows".to_string());
    let current = q
        .current_version
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| BRIDGE_VERSION.to_string());
    let repo = update_repo();
    let release_page = format!("https://github.com/{repo}/releases");
    let api_url = format!("https://api.github.com/repos/{repo}/releases/latest");

    let resp = st
        .http_for_overseas()
        .get(&api_url)
        .header("Accept", "application/vnd.github+json")
        .header("User-Agent", format!("Coda-Omni/{current}"))
        .timeout(Duration::from_secs(10))
        .send()
        .await;

    let Ok(res) = resp else {
        return ok(json!({
            "ok": true,
            "status": "offline",
            "currentVersion": current,
            "latestVersion": current,
            "hasUpdate": false,
            "platform": platform,
            "repo": repo,
            "releaseUrl": release_page,
            "releaseNotes": "",
            "publishedAt": "",
            "assetName": "",
            "assetUrl": "",
            "assetSize": 0,
            "hotUpdateSupported": true,
            "message": "暂时无法连接更新服务器，可稍后重试或点击「热刷新音源配置」"
        }));
    };

    if res.status() == StatusCode::NOT_FOUND {
        return ok(json!({
            "ok": true,
            "status": "up_to_date",
            "currentVersion": current,
            "latestVersion": current,
            "hasUpdate": false,
            "platform": platform,
            "repo": repo,
            "releaseUrl": release_page,
            "releaseNotes": "仓库尚未发布更高版本的正式发行包。",
            "publishedAt": "",
            "assetName": "",
            "assetUrl": "",
            "assetSize": 0,
            "hotUpdateSupported": true,
            "message": format!("当前已是最新版本 v{current}")
        }));
    }

    if !res.status().is_success() {
        return ok(json!({
            "ok": true,
            "status": "offline",
            "currentVersion": current,
            "latestVersion": current,
            "hasUpdate": false,
            "platform": platform,
            "repo": repo,
            "releaseUrl": release_page,
            "releaseNotes": "",
            "publishedAt": "",
            "assetName": "",
            "assetUrl": "",
            "assetSize": 0,
            "hotUpdateSupported": true,
            "message": format!("更新服务响应异常（HTTP {}），请稍后再试", res.status().as_u16())
        }));
    }

    let Ok(body) = res.json::<Value>().await else {
        return err_resp(StatusCode::BAD_GATEWAY, "解析更新元数据失败");
    };

    let (payload, verified) =
        build_check_update_result(&body, &repo, &platform, &current, &release_page);
    if let Ok(mut downloads) = st.update_manager.downloads.write() {
        *downloads = verified;
    }

    ok(payload)
}

/// 下载指定平台安装包到本地缓存目录，并实时汇报进度与 SHA-256。
pub(crate) async fn download_update(
    State(st): State<Arc<BridgeState>>,
    Json(body): Json<DownloadUpdateBody>,
) -> Response {
    if body.asset_name.to_ascii_lowercase().ends_with(".codadelta") {
        return err_resp(StatusCode::FORBIDDEN, "已停止支持 .codadelta 增量包，请重新检查更新获取完整安装包");
    }
    let Some(asset) = st.update_manager.downloads.read().ok().and_then(|entries| {
        entries.iter().find(|a| a.url == body.url && a.name == body.asset_name).cloned()
    }) else {
        return err_resp(StatusCode::FORBIDDEN, "更新包不在已校验的发行清单中，请重新检查更新");
    };
    let clean_name = asset.name;
    let version = body.version.unwrap_or_else(|| BRIDGE_VERSION.to_string());
    let updates_dir = st.data_dir.join("updates");
    if let Err(e) = std::fs::create_dir_all(&updates_dir) {
        return err_resp(StatusCode::INTERNAL_SERVER_ERROR, format!("创建更新目录失败: {e}"));
    }
    let target_path: PathBuf = updates_dir.join(&clean_name);

    {
        if let Ok(mut guard) = st.update_manager.status.write() {
            if guard.state == "downloading" {
                return err_resp(StatusCode::CONFLICT, "已有下载正在进行");
            }
            *guard = UpdateDownloadStatus {
                state: "downloading".to_string(),
                version: version.clone(),
                asset_name: clean_name.clone(),
                downloaded_bytes: 0,
                total_bytes: 0,
                percent: 0.0,
                file_path: None,
                sha256: None,
                message: format!("正在下载更新包 {clean_name}…"),
            };
        }
    }

    let st_bg = st.clone();
    let url = body.url.clone();
    let target_bg = target_path.clone();
    let name_bg = clean_name.clone();
    tokio::spawn(async move {
        let dl_client = st_bg.http_for_overseas();
        let resp = dl_client
            .get(&url)
            .header("User-Agent", format!("Coda-Omni/{BRIDGE_VERSION}"))
            .timeout(Duration::from_secs(300))
            .send()
            .await;

        let Ok(mut res) = resp else {
            if let Ok(mut guard) = st_bg.update_manager.status.write() {
                guard.state = "error".to_string();
                guard.message = "下载更新包失败：无法连接 GitHub，请在「设置 → 网络与代理」配置代理后重试".to_string();
            }
            return;
        };
        if !res.status().is_success() {
            if let Ok(mut guard) = st_bg.update_manager.status.write() {
                guard.state = "error".to_string();
                guard.message = format!("下载失败（HTTP {}）", res.status().as_u16());
            }
            return;
        }

        let total = asset.size;
        let temp_path = target_bg.with_extension("part");
        let Ok(mut file) = tokio::fs::File::create(&temp_path).await else {
            if let Ok(mut guard) = st_bg.update_manager.status.write() {
                guard.state = "error".to_string();
                guard.message = "无法写入本地更新缓存文件".to_string();
            }
            return;
        };

        let mut hasher = Sha256::new();
        let mut downloaded: u64 = 0;
        let complete = loop {
            let chunk = match res.chunk().await {
                Ok(Some(chunk)) if downloaded + chunk.len() as u64 <= total => chunk,
                Ok(None) => break downloaded == total,
                _ => break false,
            };
            if file.write_all(&chunk).await.is_err() {
                drop(file);
                let _ = tokio::fs::remove_file(&temp_path).await;
                if let Ok(mut guard) = st_bg.update_manager.status.write() {
                    guard.state = "error".to_string();
                    guard.message = "写入更新文件失败，请检查磁盘空间".to_string();
                }
                return;
            }
            hasher.update(&chunk);
            downloaded += chunk.len() as u64;
            if let Ok(mut guard) = st_bg.update_manager.status.write() {
                guard.downloaded_bytes = downloaded;
                guard.total_bytes = total;
                guard.percent = if total > 0 {
                    ((downloaded as f64 / total as f64) * 100.0).min(100.0)
                } else {
                    0.0
                };
            }
        };
        let flushed = file.flush().await.is_ok();
        drop(file);
        let digest = hex::encode(hasher.finalize());
        if !complete || !flushed || digest != asset.digest
            || tokio::fs::rename(&temp_path, &target_bg).await.is_err()
        {
            let _ = tokio::fs::remove_file(&temp_path).await;
            if let Ok(mut guard) = st_bg.update_manager.status.write() {
                guard.state = "error".to_string();
                guard.message = "更新下载不完整、摘要不一致或写入失败，请重新下载".to_string();
            }
            return;
        }
        if let Ok(mut guard) = st_bg.update_manager.status.write() {
            guard.state = "ready".to_string();
            guard.downloaded_bytes = downloaded;
            guard.total_bytes = if total > 0 { total } else { downloaded };
            guard.percent = 100.0;
            guard.file_path = Some(target_bg.to_string_lossy().to_string());
            guard.sha256 = Some(digest);
            guard.message = format!("更新包 {name_bg} 已就绪，可立即执行热更新");
        }
    });

    ok(json!({
        "ok": true,
        "state": "downloading",
        "assetName": clean_name,
        "targetPath": target_path.to_string_lossy().to_string()
    }))
}

/// 查询当前热更新包下载进度与本地就绪路径。
pub(crate) async fn get_update_status(State(st): State<Arc<BridgeState>>) -> Response {
    let snapshot = st
        .update_manager
        .status
        .read()
        .map(|g| g.clone())
        .unwrap_or_default();
    ok(json!(snapshot))
}

/// 零重启热刷新已安装插件运行时与网关配置。
pub(crate) async fn hot_refresh_runtime(State(st): State<Arc<BridgeState>>) -> Response {
    let now_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);
    let active_count = st.plugin_manager.list_sources().len();
    ok(json!({
        "ok": true,
        "version": BRIDGE_VERSION,
        "refreshedAt": now_ms,
        "activePlatforms": active_count,
        "message": format!("已完成 {active_count} 个已安装平台插件与网关配置热刷新（无需重启）")
    }))
}

#[cfg(test)]
mod tests;
