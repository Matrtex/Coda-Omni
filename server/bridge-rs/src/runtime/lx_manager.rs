// 洛雪自定义音源脚本 (globalThis.lx) 沙盒管理器：支持脚本安装、启停、平台码映射与音频流解析。

use crate::domain::models::{
    extract_artist_text, now_ms, CustomLxSourceRecord, PluginFormat, PluginLogEntry,
};
use crate::domain::session_scope::{Scope, SessionScopes};
use crate::http::network::NetworkProxyManager;
use crate::runtime::cookie_jar::{CookieDiskAuthority, PluginCookieStore};
use crate::runtime::host_ops::SandboxState;
use crate::runtime::js_runtime::{spawn_sandbox_actor, PluginActorHandle, SandboxKind};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, RwLock};
use std::time::Duration;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct LxScriptMeta {
    id: String,
    name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    version: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    author: Option<String>,
    enabled: bool,
    installed_at: i64,
    filename: String,
}

#[derive(Clone)]
struct LoadedLxRuntime {
    meta: LxScriptMeta,
    platforms: BTreeMap<String, Vec<String>>,
    scope: Scope,
    actor: Option<PluginActorHandle>,
    last_error: Option<String>,
}

pub struct LxSourceManager {
    scripts_dir: PathBuf,
    meta_path: PathBuf,
    pub(crate) registry_error: Option<&'static str>,
    network: Arc<NetworkProxyManager>,
    entries: RwLock<Vec<LoadedLxRuntime>>,
    mutation: tokio::sync::Mutex<()>,
    scopes: SessionScopes,
    logs: Arc<Mutex<Vec<PluginLogEntry>>>,
}

pub const MAX_SCRIPT: usize = 2 << 20;
pub(crate) fn valid_url(raw: &str) -> bool {
    raw.len() <= 2048
        && (raw.starts_with("https://") || raw.starts_with("http://"))
        && super::cookie_jar::is_safe_external_url(raw)
        && url::Url::parse(raw).is_ok_and(|u| u.username().is_empty() && u.password().is_none())
}

pub(crate) async fn download(url: &str) -> Result<String, String> {
    if !url.starts_with("https://") || !valid_url(url) {
        return Err("请输入有效的公网 HTTPS 脚本地址".into());
    }
    static SLOTS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(4);
    let _permit = SLOTS.try_acquire().map_err(|_| "LX 下载繁忙，请稍后重试")?;
    let client = reqwest::Client::builder()
        .no_proxy()
        .https_only(true)
        .dns_resolver(Arc::new(
            super::cookie_jar::SafeExternalDnsResolver::default(),
        ))
        .redirect(reqwest::redirect::Policy::custom(|attempt| {
            if attempt.previous().len() >= 4
                || attempt.url().scheme() != "https"
                || !valid_url(attempt.url().as_str())
            {
                return attempt.error("地址不允许");
            }
            attempt.follow()
        }))
        .timeout(Duration::from_secs(12))
        .build()
        .map_err(|_| "LX 下载服务不可用")?;
    let response = client
        .get(url)
        .send()
        .await
        .map_err(|_| "LX 下载失败，请检查网络和 HTTPS 地址")?;
    read_response(response).await
}

async fn read_response(mut response: reqwest::Response) -> Result<String, String> {
    if !response.status().is_success() {
        return Err("LX 下载失败，请检查脚本直链".into());
    }
    if response
        .content_length()
        .is_some_and(|n| n > MAX_SCRIPT as u64)
    {
        return Err(SIZE_ERROR.into());
    }
    let mut data = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|_| "LX 下载中断")? {
        if data.len() + chunk.len() > MAX_SCRIPT {
            return Err(SIZE_ERROR.into());
        }
        data.extend_from_slice(&chunk);
    }
    String::from_utf8(data).map_err(|_| SIZE_ERROR.into())
}

const SAVE_ERROR: &str = "LX 脚本保存失败，请检查磁盘空间和写入权限";
const SIZE_ERROR: &str = "请选择非空且不超过 2 MB 的 UTF-8 JS 脚本";

impl LoadedLxRuntime {
    fn new(meta: LxScriptMeta) -> Self {
        Self {
            meta,
            platforms: Default::default(),
            scope: Scope::default(),
            actor: None,
            last_error: None,
        }
    }
    fn record(&self) -> CustomLxSourceRecord {
        let m = self.meta.clone();
        CustomLxSourceRecord {
            id: m.id,
            name: m.name,
            description: m.description,
            version: m.version,
            author: m.author,
            enabled: m.enabled,
            installed_at: m.installed_at,
            supported_platforms: self.platforms.keys().cloned().collect(),
            last_error: self.last_error.clone(),
        }
    }
}

fn atomic_write(path: &Path, data: &[u8]) -> Result<(), String> {
    let temp = path.with_extension(format!("{}.tmp", uuid::Uuid::new_v4()));
    if fs::write(&temp, data)
        .and_then(|_| fs::rename(&temp, path))
        .is_err()
    {
        let _ = fs::remove_file(temp);
        return Err(SAVE_ERROR.into());
    }
    Ok(())
}

fn read_code(path: &Path) -> Result<String, String> {
    let mut code = String::new();
    fs::File::open(path)
        .map_err(|_| "LX 脚本文件丢失，请重新导入")?
        .take(MAX_SCRIPT as u64 + 1)
        .read_to_string(&mut code)
        .map_err(|_| SIZE_ERROR)?;
    if code.len() > MAX_SCRIPT || code.trim().is_empty() {
        return Err(SIZE_ERROR.into());
    }
    Ok(code)
}

fn parse_script_header(
    code: &str,
    fallback_name: &str,
) -> (String, Option<String>, String, Option<String>) {
    let pick = |tag: &str| -> Option<String> {
        let prefix = format!("@{tag}");
        for line in code.lines().take(40) {
            let trimmed = line.trim().trim_start_matches(['/', '*']).trim();
            if let Some(rest) = trimmed.strip_prefix(&prefix) {
                if rest.starts_with(char::is_whitespace) {
                    let val = rest.trim().trim_end_matches("*/").trim();
                    if !val.is_empty() {
                        return Some(val.chars().filter(|c| !c.is_control()).take(96).collect());
                    }
                }
            }
        }
        None
    };
    let name = pick("name").unwrap_or_else(|| fallback_name.to_string());
    let description = pick("description");
    let version = pick("version").unwrap_or_else(|| "1.0.0".to_string());
    let author = pick("author");
    (name, description, version, author)
}

impl LxSourceManager {
    pub fn new(data_dir: &Path, network: Arc<NetworkProxyManager>) -> Result<Self, String> {
        let scripts_dir = data_dir.join("lx-sources");
        let meta_path = data_dir.join("lx-registry.json");
        fs::create_dir_all(&scripts_dir).map_err(|e| format!("初始化洛雪脚本目录失败: {e}"))?;
        // 损坏的注册表只暂停 LX，保留原文件并让普通插件照常启动。
        let registry = match fs::read(&meta_path) {
            Ok(bytes) => serde_json::from_slice::<Vec<LxScriptMeta>>(&bytes)
                .ok()
                .filter(|metas| {
                    metas.iter().all(|m| {
                        m.id.starts_with("lx-")
                            && m.id.len() > 3
                            && m.id[3..].bytes().all(|c| c.is_ascii_hexdigit())
                            && m.filename == format!("{}.js", m.id)
                    })
                }),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Some(Vec::new()),
            Err(_) => None,
        };
        let registry_error = registry
            .is_none()
            .then_some("LX 注册表不可读，请检查 lx-registry.json");
        let metas = registry.unwrap_or_default();
        Ok(Self {
            scripts_dir,
            meta_path,
            registry_error,
            network,
            entries: RwLock::new(metas.into_iter().map(LoadedLxRuntime::new).collect()),
            mutation: Default::default(),
            scopes: Default::default(),
            logs: Arc::new(Mutex::new(Vec::new())),
        })
    }

    fn snapshot(&self) -> Vec<LoadedLxRuntime> {
        self.entries.read().unwrap().clone()
    }

    fn commit(&self, mut entries: Vec<LoadedLxRuntime>, id: &str) -> Result<(), String> {
        let metas: Vec<_> = entries.iter().map(|e| &e.meta).collect();
        let bytes = serde_json::to_vec_pretty(&metas).map_err(|_| SAVE_ERROR)?;
        atomic_write(&self.meta_path, &bytes)?;
        let mut guard = self.entries.write().unwrap();
        self.scopes.revoke(id);
        if let Some(e) = entries.iter_mut().find(|e| e.meta.id == id) {
            e.scope = self.scopes.snapshot(id);
        }
        *guard = entries;
        Ok(())
    }

    pub async fn initialize(&self) {
        let _guard = self.mutation.lock().await;
        let mut entries = self.snapshot();
        // 并发恢复，单个无响应脚本不会让所有源的启动时间叠加。
        let mut active = 0;
        let mut jobs = Vec::new();
        for entry in entries.iter_mut().filter(|e| e.meta.enabled) {
            active += 1;
            if active > 8 {
                entry.last_error = Some("最多同时启用 8 个 LX 脚本".into());
                continue;
            }
            jobs.push(async {
                entry.scope = self.scopes.snapshot(&entry.meta.id);
                if let Err(e) = self.restore(entry).await {
                    entry.last_error = Some(e);
                }
            });
        }
        futures_util::future::join_all(jobs).await;
        *self.entries.write().unwrap() = entries;
    }

    pub fn list(&self) -> Vec<CustomLxSourceRecord> {
        self.entries
            .read()
            .unwrap()
            .iter()
            .map(LoadedLxRuntime::record)
            .collect()
    }

    pub async fn install_script(
        &self,
        code: &str,
        filename: Option<&str>,
    ) -> Result<CustomLxSourceRecord, String> {
        if let Some(error) = self.registry_error {
            return Err(error.into());
        }
        let code = code.trim_start_matches('\u{feff}');
        if code.len() > MAX_SCRIPT || code.trim().is_empty() {
            return Err(SIZE_ERROR.into());
        }
        let _guard = self.mutation.lock().await;
        let fallback: String = filename
            .unwrap_or("custom-source.js")
            .rsplit(['/', '\\'])
            .next()
            .unwrap_or("")
            .trim_end_matches(".js")
            .chars()
            .filter(|c| !c.is_control())
            .take(96)
            .collect();
        let (name, description, version, author) = parse_script_header(code, &fallback);
        let id = format!("lx-{}", &hex::encode(Sha256::digest(code.as_bytes()))[..24]);
        let mut entries = self.snapshot();
        let prior = entries.iter().position(|e| e.meta.id == id);
        if prior.is_none() && entries.len() >= 32 {
            return Err("最多安装 32 个 LX 脚本".into());
        }
        if entries
            .iter()
            .filter(|e| e.meta.id != id && e.actor.is_some())
            .count()
            >= 8
        {
            return Err("最多同时启用 8 个 LX 脚本".into());
        }
        let mut entry = LoadedLxRuntime::new(LxScriptMeta {
            filename: format!("{id}.js"),
            id: id.clone(),
            name,
            description,
            version: Some(version),
            author,
            enabled: true,
            installed_at: now_ms(),
        });
        self.boot(&mut entry, code.to_owned()).await?;
        let path = self.scripts_dir.join(&entry.meta.filename);
        atomic_write(&path, code.as_bytes())?;
        let record = entry.record();
        if let Some(i) = prior {
            entries[i] = entry;
        } else {
            entries.push(entry);
        }
        if let Err(e) = self.commit(entries, &id) {
            if prior.is_none() {
                let _ = fs::remove_file(path);
            }
            return Err(e);
        }
        Ok(record)
    }

    pub async fn set_enabled(
        &self,
        id: &str,
        enabled: bool,
    ) -> Result<CustomLxSourceRecord, String> {
        let _guard = self.mutation.lock().await;
        let mut entries = self.snapshot();
        if enabled
            && entries
                .iter()
                .filter(|e| e.meta.id != id && e.actor.is_some())
                .count()
                >= 8
        {
            return Err("最多同时启用 8 个 LX 脚本".into());
        }
        let entry = entries
            .iter_mut()
            .find(|e| e.meta.id == id)
            .ok_or("LX 脚本不存在")?;
        entry.meta.enabled = enabled;
        entry.actor = None;
        entry.last_error = None;
        if enabled {
            self.restore(entry).await?;
        }
        let record = entry.record();
        self.commit(entries, id)?;
        Ok(record)
    }

    pub async fn remove(&self, id: &str) -> Result<(), String> {
        let _guard = self.mutation.lock().await;
        let mut entries = self.snapshot();
        let i = entries
            .iter()
            .position(|e| e.meta.id == id)
            .ok_or("LX 脚本不存在")?;
        let path = self.scripts_dir.join(entries.remove(i).meta.filename);
        self.commit(entries, id)?;
        match fs::remove_file(path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                Err("LX 已注销，脚本文件删除失败".into())
            }
            _ => Ok(()),
        }
    }

    async fn restore(&self, entry: &mut LoadedLxRuntime) -> Result<(), String> {
        let code = read_code(&self.scripts_dir.join(&entry.meta.filename))?;
        self.boot(entry, code).await
    }

    async fn boot(&self, entry: &mut LoadedLxRuntime, code: String) -> Result<(), String> {
        let meta = &entry.meta;
        let state = Arc::new(SandboxState {
            plugin_id: meta.id.clone(),
            format: PluginFormat::Coda,
            name: meta.name.clone(),
            version: meta.version.clone().unwrap_or_else(|| "1.0.0".to_string()),
            description: meta.description.clone().unwrap_or_default(),
            author: meta.author.clone().unwrap_or_default(),
            main_entry: meta.filename.clone(),
            raw_script: code.clone(),
            directory: self.scripts_dir.clone(),
            permissions: HashSet::new(),
            hosts: Vec::new(),
            allowed_secrets: Some(HashSet::new()),
            locales: HashMap::new(),
            storage_file: self.scripts_dir.join(format!("{}.storage.json", meta.id)),
            secrets_file: self.scripts_dir.join(format!("{}.secrets.json", meta.id)),
            storage: Mutex::new(Map::new()),
            secrets: Mutex::new(HashMap::new()),
            cookies: Arc::new(PluginCookieStore::new(
                self.scripts_dir.join(format!("{}.cookies.json", meta.id)),
                Vec::new(),
                CookieDiskAuthority::standalone(),
            )),
            registered_sources: Mutex::new(Vec::new()),
            lx_platforms: Default::default(),
            logs: self.logs.clone(),
            body_budget: Default::default(),
            network: self.network.clone(),
            media_blobs: None,
            package_sha256: String::new(),
            native_addons: HashMap::new(),
            native_addon_approvals: Arc::new(std::sync::RwLock::new(HashMap::new())),
            overseas: false,
            device_id: meta.id.clone(),
        });

        let actor = spawn_sandbox_actor(SandboxKind::Lx, state.clone(), code).await?;
        entry.platforms = state.lx_platforms.lock().unwrap().clone();
        entry.actor = Some(actor);
        Ok(())
    }
}

#[path = "lx_playback.rs"]
mod playback;
