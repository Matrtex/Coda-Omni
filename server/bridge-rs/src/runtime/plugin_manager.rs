// 插件生命周期管理器：统一安装、校验、启停、卸载与调度 .codaplugin (Coda) 及 .qplug (QPlayer) 音源插件。

use crate::runtime::host_net::build_plugin_sandbox_state;
use crate::runtime::js_runtime::{spawn_sandbox_actor, PluginActorHandle, SandboxKind};
use crate::domain::models::{
    now_ms, parse_and_validate_manifest, ActiveSourceSummary, InstalledPluginRecord,
    PluginEnableMode, PluginFormat, PluginLogEntry, PluginMetadataEntry, PluginMetadataFile,
    RegisteredSourceInfo,
};
use crate::runtime::zip_util::{extract_zip_entries, sha256_hex, write_entries_to_dir};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, RwLock};
use std::time::Duration;
use url::Url;

#[derive(Clone)]
pub struct SourceRuntimeEntry {
    pub plugin_id: String,
    pub source_id: String,
    pub format: PluginFormat,
    pub name: String,
    pub short_name: String,
    pub palette: Option<[String; 4]>,
    pub glyph: Option<String>,
    pub capabilities: Vec<String>,
    pub foreign_songs: bool,
    pub actor: PluginActorHandle,
}

pub struct PluginManager {
    plugins_dir: PathBuf,
    storage_dir: PathBuf,
    secrets_dir: PathBuf,
    cookies_dir: PathBuf,
    meta_path: PathBuf,
    http_client: reqwest::Client,
    meta: RwLock<PluginMetadataFile>,
    records: RwLock<HashMap<String, InstalledPluginRecord>>,
    sources: RwLock<HashMap<String, SourceRuntimeEntry>>,
    actors: RwLock<HashMap<String, PluginActorHandle>>,
    logs: Arc<Mutex<Vec<PluginLogEntry>>>,
}

impl PluginManager {
    pub fn new(data_dir: &Path, http_client: reqwest::Client) -> Result<Self, String> {
        let plugins_dir = data_dir.join("plugins");
        let storage_dir = data_dir.join("plugin-storage");
        let secrets_dir = data_dir.join("plugin-secrets");
        let cookies_dir = data_dir.join("plugin-cookies");
        let meta_path = data_dir.join("plugins-registry.json");

        for dir in [data_dir, &plugins_dir, &storage_dir, &secrets_dir, &cookies_dir] {
            fs::create_dir_all(dir).map_err(|e| format!("初始化数据目录失败: {e}"))?;
        }

        let meta: PluginMetadataFile = fs::read_to_string(&meta_path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();

        Ok(Self {
            plugins_dir,
            storage_dir,
            secrets_dir,
            cookies_dir,
            meta_path,
            http_client,
            meta: RwLock::new(meta),
            records: RwLock::new(HashMap::new()),
            sources: RwLock::new(HashMap::new()),
            actors: RwLock::new(HashMap::new()),
            logs: Arc::new(Mutex::new(Vec::new())),
        })
    }

    fn save_registry(&self) {
        if let Ok(meta) = self.meta.read() {
            if let Ok(text) = serde_json::to_string_pretty(&*meta) {
                let _ = fs::write(&self.meta_path, text);
            }
        }
    }

    fn push_log(&self, plugin_id: &str, level: &str, msg: String) {
        if let Ok(mut logs) = self.logs.lock() {
            logs.insert(
                0,
                PluginLogEntry {
                    timestamp: now_ms(),
                    plugin_id: plugin_id.to_string(),
                    level: level.to_string(),
                    message: msg,
                },
            );
            if logs.len() > 300 {
                logs.truncate(300);
            }
        }
    }

    pub fn get_logs(&self, plugin_id: Option<&str>) -> Vec<PluginLogEntry> {
        let Ok(logs) = self.logs.lock() else {
            return Vec::new();
        };
        match plugin_id.filter(|s| !s.is_empty()) {
            Some(pid) => logs.iter().filter(|l| l.plugin_id == pid).cloned().collect(),
            None => logs.clone(),
        }
    }

    pub async fn initialize(&self) {
        let entries = self.meta.read().map(|m| m.plugins.clone()).unwrap_or_default();
        for entry in entries {
            if Path::new(&entry.directory).exists() {
                let _ = self.load_plugin_from_entry(&entry).await;
            }
        }
        if let Ok(dev_dir) = std::env::var("CODA_PLUGIN_DEV_DIR") {
            let p = PathBuf::from(dev_dir);
            if p.exists() {
                if p.join("plugin.json").exists() {
                    let _ = self.install_from_directory(&p, true).await;
                } else if let Ok(rd) = fs::read_dir(&p) {
                    for item in rd.flatten() {
                        let sub = item.path();
                        if sub.is_dir() && sub.join("plugin.json").exists() {
                            let _ = self.install_from_directory(&sub, true).await;
                        }
                    }
                }
            }
        }
    }

    pub fn list_plugins(&self) -> Vec<InstalledPluginRecord> {
        self.records
            .read()
            .map(|m| m.values().cloned().collect())
            .unwrap_or_default()
    }

    pub fn list_sources(&self) -> Vec<ActiveSourceSummary> {
        let records = self.records.read().ok();
        let sources = self.sources.read().ok();
        let (Some(records), Some(sources)) = (records, sources) else {
            return Vec::new();
        };
        sources
            .values()
            .filter_map(|s| {
                let mode = records
                    .get(&s.plugin_id)
                    .map(|r| r.mode)
                    .unwrap_or(PluginEnableMode::Disabled);
                if mode == PluginEnableMode::Disabled {
                    return None;
                }
                Some(ActiveSourceSummary {
                    id: s.source_id.clone(),
                    plugin_id: s.plugin_id.clone(),
                    name: s.name.clone(),
                    short_name: s.short_name.clone(),
                    mode,
                    capabilities: s.capabilities.clone(),
                    palette: s.palette.clone(),
                    glyph: s.glyph.clone(),
                    format: s.format,
                })
            })
            .collect()
    }

    pub fn get_source_runtime(&self, source_id: &str) -> Option<SourceRuntimeEntry> {
        let src = self.sources.read().ok()?.get(source_id)?.clone();
        let mode = self.records.read().ok()?.get(&src.plugin_id)?.mode;
        if mode == PluginEnableMode::Disabled {
            return None;
        }
        Some(src)
    }

    pub fn list_foreign_playback_sources(&self, exclude_source_id: &str) -> Vec<SourceRuntimeEntry> {
        let records = self.records.read().ok();
        let sources = self.sources.read().ok();
        let (Some(records), Some(sources)) = (records, sources) else {
            return Vec::new();
        };
        sources
            .values()
            .filter(|s| {
                s.source_id != exclude_source_id
                    && s.foreign_songs
                    && s.capabilities.iter().any(|c| c == "playback.audio@1")
                    && records
                        .get(&s.plugin_id)
                        .map(|r| r.mode != PluginEnableMode::Disabled)
                        .unwrap_or(false)
            })
            .cloned()
            .collect()
    }

    pub async fn install_from_zip(
        &self,
        zip_bytes: &[u8],
        expected_sha256: Option<&str>,
    ) -> Result<InstalledPluginRecord, String> {
        let sha256 = sha256_hex(zip_bytes);
        if let Some(exp) = expected_sha256.filter(|s| !s.trim().is_empty()) {
            if !exp.eq_ignore_ascii_case(&sha256) {
                return Err(format!("插件包 SHA-256 校验失败：期望 {exp}，实际 {sha256}"));
            }
        }
        let entries = extract_zip_entries(zip_bytes)?;
        let manifest_entry = entries
            .iter()
            .find(|e| e.name == "plugin.json" || e.name.ends_with("/plugin.json"))
            .ok_or_else(|| "压缩包中未找到 plugin.json".to_string())?;
        let prefix = if manifest_entry.name == "plugin.json" {
            ""
        } else {
            &manifest_entry.name[..manifest_entry.name.len() - "plugin.json".len()]
        };

        let raw_manifest: Value = serde_json::from_slice(&manifest_entry.data)
            .map_err(|_| "plugin.json 不是有效的 JSON".to_string())?;
        let parsed = parse_and_validate_manifest(raw_manifest)?;
        let target_dir = self.plugins_dir.join(&parsed.id);
        write_entries_to_dir(&entries, prefix, &target_dir)?;

        let entry_meta = PluginMetadataEntry {
            id: parsed.id.clone(),
            format: parsed.format,
            mode: PluginEnableMode::Enabled,
            installed_at: now_ms(),
            sha256,
            directory: target_dir.to_string_lossy().into_owned(),
            is_dev_folder: false,
        };
        if let Ok(mut meta) = self.meta.write() {
            meta.plugins.retain(|p| p.id != entry_meta.id);
            meta.plugins.push(entry_meta.clone());
        }
        self.save_registry();
        self.load_plugin_from_entry(&entry_meta).await
    }

    pub async fn install_from_url(
        &self,
        raw_url: &str,
        expected_sha256: Option<&str>,
    ) -> Result<InstalledPluginRecord, String> {
        let parsed = Url::parse(raw_url).map_err(|_| "无效的插件下载地址".to_string())?;
        if parsed.scheme() != "http" && parsed.scheme() != "https" {
            return Err("仅支持 http/https 插件下载地址".to_string());
        }
        let res = self
            .http_client
            .get(raw_url)
            .timeout(Duration::from_secs(30))
            .send()
            .await
            .map_err(|e| format!("下载插件失败: {e}"))?;
        if !res.status().is_success() {
            return Err(format!("下载插件失败: HTTP {}", res.status().as_u16()));
        }
        let bytes = res.bytes().await.map_err(|e| format!("读取插件包失败: {e}"))?;
        self.install_from_zip(&bytes, expected_sha256).await
    }

    pub async fn install_from_directory(
        &self,
        dir_path: &Path,
        is_dev_folder: bool,
    ) -> Result<InstalledPluginRecord, String> {
        let resolved = fs::canonicalize(dir_path).unwrap_or_else(|_| dir_path.to_path_buf());
        let manifest_path = resolved.join("plugin.json");
        if !manifest_path.exists() {
            return Err(format!("目录下未找到 plugin.json: {}", resolved.display()));
        }
        let raw_bytes = fs::read(&manifest_path).map_err(|e| format!("读取 plugin.json 失败: {e}"))?;
        let raw_manifest: Value =
            serde_json::from_slice(&raw_bytes).map_err(|_| "plugin.json 格式无效".to_string())?;
        let parsed = parse_and_validate_manifest(raw_manifest)?;
        let entry_meta = PluginMetadataEntry {
            id: parsed.id.clone(),
            format: parsed.format,
            mode: PluginEnableMode::Enabled,
            installed_at: now_ms(),
            sha256: sha256_hex(&raw_bytes),
            directory: resolved.to_string_lossy().into_owned(),
            is_dev_folder,
        };
        if let Ok(mut meta) = self.meta.write() {
            meta.plugins.retain(|p| p.id != entry_meta.id);
            meta.plugins.push(entry_meta.clone());
        }
        self.save_registry();
        self.load_plugin_from_entry(&entry_meta).await
    }

    pub async fn set_plugin_mode(
        &self,
        plugin_id: &str,
        mode: PluginEnableMode,
    ) -> Result<InstalledPluginRecord, String> {
        let entry_opt = {
            let mut meta = self.meta.write().map_err(|_| "锁失败".to_string())?;
            if let Some(item) = meta.plugins.iter_mut().find(|p| p.id == plugin_id) {
                item.mode = mode;
                Some(item.clone())
            } else {
                None
            }
        };
        let entry = entry_opt.ok_or_else(|| format!("插件不存在: {plugin_id}"))?;
        self.save_registry();

        if mode == PluginEnableMode::Disabled {
            self.unload_plugin(plugin_id);
            if let Ok(mut recs) = self.records.write() {
                if let Some(rec) = recs.get_mut(plugin_id) {
                    rec.mode = PluginEnableMode::Disabled;
                    rec.active = false;
                    return Ok(rec.clone());
                }
            }
        }
        self.load_plugin_from_entry(&entry).await
    }

    pub fn uninstall_plugin(&self, plugin_id: &str) {
        self.unload_plugin(plugin_id);
        let removed_entry = self.meta.write().ok().and_then(|mut meta| {
            let idx = meta.plugins.iter().position(|p| p.id == plugin_id)?;
            Some(meta.plugins.remove(idx))
        });
        self.save_registry();
        if let Ok(mut recs) = self.records.write() {
            recs.remove(plugin_id);
        }
        if let Some(entry) = removed_entry {
            if !entry.is_dev_folder {
                let p = Path::new(&entry.directory);
                if p.exists() {
                    let _ = fs::remove_dir_all(p);
                }
            }
        }
    }

    pub fn list_repo_urls(&self) -> Vec<String> {
        self.meta.read().map(|m| m.repos.clone()).unwrap_or_default()
    }

    pub fn add_repo_url(&self, raw_url: &str) -> Result<Vec<String>, String> {
        let normalized = raw_url.trim().to_string();
        Url::parse(&normalized).map_err(|_| "无效的插件源地址".to_string())?;
        if let Ok(mut meta) = self.meta.write() {
            if !meta.repos.contains(&normalized) {
                meta.repos.push(normalized);
            }
        }
        self.save_registry();
        Ok(self.list_repo_urls())
    }

    pub fn remove_repo_url(&self, raw_url: &str) -> Vec<String> {
        if let Ok(mut meta) = self.meta.write() {
            meta.repos.retain(|r| r != raw_url);
        }
        self.save_registry();
        self.list_repo_urls()
    }

    pub async fn fetch_repo_feed(&self, raw_url: &str) -> Result<Value, String> {
        let parsed = Url::parse(raw_url).map_err(|_| "无效的插件源地址".to_string())?;
        let res = self
            .http_client
            .get(raw_url)
            .timeout(Duration::from_secs(15))
            .send()
            .await
            .map_err(|e| format!("拉取插件源失败: {e}"))?;
        if !res.status().is_success() {
            return Err(format!("拉取插件源失败: HTTP {}", res.status().as_u16()));
        }
        let data: Value = res.json().await.map_err(|e| format!("解析插件源 JSON 失败: {e}"))?;
        let name = data
            .get("name")
            .and_then(|v| v.as_str())
            .unwrap_or_else(|| parsed.host_str().unwrap_or("插件源"));
        let plugins = data.get("plugins").and_then(|v| v.as_array()).cloned().unwrap_or_default();
        Ok(json!({
            "name": name,
            "url": raw_url,
            "plugins": plugins,
            "fetchedAt": now_ms(),
        }))
    }

    fn unload_plugin(&self, plugin_id: &str) {
        if let Ok(mut actors) = self.actors.write() {
            actors.remove(plugin_id);
        }
        if let Ok(mut sources) = self.sources.write() {
            sources.retain(|_, s| s.plugin_id != plugin_id);
        }
    }

    async fn load_plugin_from_entry(
        &self,
        entry: &PluginMetadataEntry,
    ) -> Result<InstalledPluginRecord, String> {
        self.unload_plugin(&entry.id);
        let dir = PathBuf::from(&entry.directory);
        let manifest_path = dir.join("plugin.json");
        let raw_bytes = fs::read(&manifest_path).map_err(|e| format!("读取 plugin.json 失败: {e}"))?;
        let raw_manifest: Value =
            serde_json::from_slice(&raw_bytes).map_err(|_| "plugin.json 解析失败".to_string())?;
        let parsed = parse_and_validate_manifest(raw_manifest)?;

        let mut record = InstalledPluginRecord {
            id: parsed.id.clone(),
            manifest: parsed.normalized_manifest.clone(),
            format: parsed.format,
            mode: entry.mode,
            installed_at: entry.installed_at,
            sha256: entry.sha256.clone(),
            directory: entry.directory.clone(),
            is_dev_folder: Some(entry.is_dev_folder),
            active: false,
            registered_sources: Vec::new(),
            last_error: None,
        };

        if entry.mode == PluginEnableMode::Disabled {
            if let Ok(mut recs) = self.records.write() {
                recs.insert(record.id.clone(), record.clone());
            }
            return Ok(record);
        }

        let main_path = dir.join(&parsed.main_entry);
        let entry_code = match fs::read_to_string(&main_path) {
            Ok(c) => c,
            Err(e) => {
                record.last_error = Some(format!("入口脚本读取失败 ({}): {e}", parsed.main_entry));
                if let Ok(mut recs) = self.records.write() {
                    recs.insert(record.id.clone(), record.clone());
                }
                return Ok(record);
            }
        };

        let state = build_plugin_sandbox_state(
            &parsed,
            &dir,
            &self.storage_dir,
            &self.secrets_dir,
            &self.cookies_dir,
            self.logs.clone(),
            self.http_client.clone(),
        );
        let kind = match parsed.format {
            PluginFormat::Coda => SandboxKind::Coda,
            PluginFormat::Qplug => SandboxKind::Qplug,
        };

        match spawn_sandbox_actor(kind, state.clone(), entry_code).await {
            Ok(actor) => {
                let reg_list = state
                    .registered_sources
                    .lock()
                    .map(|g| g.clone())
                    .unwrap_or_default();
                let mut reg_infos = Vec::new();
                if let Ok(mut sources) = self.sources.write() {
                    for reg in reg_list {
                        let declared = parsed
                            .declared_sources
                            .iter()
                            .find(|d| d.id == reg.id)
                            .or_else(|| parsed.declared_sources.first());
                        let sname = declared.map(|d| d.name.clone()).unwrap_or_else(|| reg.id.clone());
                        let sshort = declared.map(|d| d.short_name.clone()).unwrap_or_else(|| sname.clone());
                        let palette = declared.and_then(|d| d.palette.clone());
                        let glyph = declared.and_then(|d| d.glyph.clone());

                        sources.insert(
                            reg.id.clone(),
                            SourceRuntimeEntry {
                                plugin_id: parsed.id.clone(),
                                source_id: reg.id.clone(),
                                format: parsed.format,
                                name: sname.clone(),
                                short_name: sshort.clone(),
                                palette: palette.clone(),
                                glyph: glyph.clone(),
                                capabilities: reg.capabilities.clone(),
                                foreign_songs: reg.foreign_songs,
                                actor: actor.clone(),
                            },
                        );
                        reg_infos.push(RegisteredSourceInfo {
                            id: reg.id,
                            name: sname,
                            short_name: sshort,
                            capabilities: reg.capabilities,
                            palette,
                            glyph,
                        });
                    }
                }
                if let Ok(mut actors) = self.actors.write() {
                    actors.insert(parsed.id.clone(), actor);
                }
                record.active = true;
                record.registered_sources = reg_infos;
                self.push_log(
                    &parsed.id,
                    "info",
                    format!(
                        "插件激活成功 ({:?})，注册音源数量: {}",
                        parsed.format,
                        record.registered_sources.len()
                    ),
                );
            }
            Err(err) => {
                record.active = false;
                record.last_error = Some(err.clone());
                self.push_log(&parsed.id, "error", format!("插件激活失败: {err}"));
            }
        }

        if let Ok(mut recs) = self.records.write() {
            recs.insert(record.id.clone(), record.clone());
        }
        Ok(record)
    }

    pub async fn invoke_capability(
        &self,
        source_id: &str,
        capability: &str,
        method: &str,
        args: &[Value],
    ) -> Result<Value, String> {
        let rt = self
            .get_source_runtime(source_id)
            .ok_or_else(|| format!("音源未启用或不存在: {source_id}"))?;
        if !rt.capabilities.iter().any(|c| c == capability) {
            return Err(format!("音源 {source_id} 不支持能力 {capability}"));
        }
        rt.actor
            .invoke_capability(source_id, capability, method, args)
            .await
    }

    /// 探测音源的登录与资料库同步支持情况（二维码渠道、短信、Cookie、个人资料等）。
    pub async fn inspect_auth(&self, source_id: &str) -> Value {
        let Some(rt) = self.get_source_runtime(source_id) else {
            return json!({ "supported": false });
        };
        match rt.actor.inspect_auth(source_id).await {
            Ok(v) => v,
            Err(_) => json!({
                "supported": rt.capabilities.iter().any(|c| c == "auth@1"),
                "hasLibrary": rt.capabilities.iter().any(|c| c == "library@1"),
            }),
        }
    }
}
