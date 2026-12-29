// 插件生命周期管理器：统一安装、校验、启停、卸载、图标读取与调度 .codaplugin (Coda) 及 .qplug (QPlayer) 音源插件。

mod lifecycle;
mod native_approval;

use crate::domain::models::{
    now_ms, parse_and_validate_manifest, ActiveSourceSummary, InstalledPluginRecord,
    NativeAddonApproval, PluginEnableMode, PluginFormat, PluginInstallProvenance, PluginLogEntry,
    PluginMetadataEntry, PluginMetadataFile,
};
use crate::http::{media_blob::MediaBlobStore, network::NetworkProxyManager};
use crate::runtime::zip_util::{extract_zip_entries, sha256_hex, write_entries_to_dir};
use lifecycle::PluginSlot;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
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
    pub description: String,
    pub brand_color: Option<String>,
    pub palette: Option<[String; 4]>,
    pub glyph: Option<String>,
    pub icon_url: Option<String>,
    pub order: i32,
    pub overseas: bool,
    pub allow_loopback_stream: bool,
    pub has_native_addon: bool,
    pub capabilities: Vec<String>,
    pub foreign_songs: bool,
    pub profile: Option<Value>,
}

pub struct PluginManager {
    plugins_dir: PathBuf,
    storage_dir: PathBuf,
    secrets_dir: PathBuf,
    cookies_dir: PathBuf,
    meta_path: PathBuf,
    network: Arc<NetworkProxyManager>,
    media_blobs: Arc<MediaBlobStore>,
    native_addon_approvals: Arc<RwLock<HashMap<String, NativeAddonApproval>>>,
    meta: RwLock<PluginMetadataFile>,
    records: RwLock<HashMap<String, InstalledPluginRecord>>,
    sources: RwLock<HashMap<String, SourceRuntimeEntry>>,
    actors: RwLock<HashMap<String, Arc<PluginSlot>>>,
    logs: Arc<Mutex<Vec<PluginLogEntry>>>,
    allow_loopback_catalog: AtomicBool,
}

fn sort_summaries(list: &mut [ActiveSourceSummary]) {
    list.sort_by(|a, b| a.order.cmp(&b.order).then_with(|| a.name.cmp(&b.name)).then_with(|| a.id.cmp(&b.id)));
}

impl PluginManager {
    pub fn new(data_dir: &Path, network: Arc<NetworkProxyManager>, media_blobs: Arc<MediaBlobStore>) -> Result<Self, String> {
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
        let approvals = Self::initial_native_approvals(&meta);
        Ok(Self {
            plugins_dir, storage_dir, secrets_dir, cookies_dir, meta_path, network, media_blobs,
            native_addon_approvals: Arc::new(RwLock::new(approvals)),
            meta: RwLock::new(meta), records: RwLock::new(HashMap::new()), sources: RwLock::new(HashMap::new()),
            actors: RwLock::new(HashMap::new()), logs: Arc::new(Mutex::new(Vec::new())),
            allow_loopback_catalog: AtomicBool::new(false),
        })
    }

    #[doc(hidden)]
    pub fn allow_loopback_catalog_for_test(&self) {
        self.allow_loopback_catalog.store(true, Ordering::Release);
    }

    pub fn is_allowed_catalog_url(&self, raw_url: &str) -> bool {
        if crate::runtime::cookie_jar::is_safe_external_url(raw_url) {
            return true;
        }
        self.allow_loopback_catalog.load(Ordering::Acquire)
            && crate::http::network::is_loopback_url_for_catalog(raw_url)
    }

    fn push_log(&self, plugin_id: &str, level: &str, msg: String) {
        let clean = crate::runtime::log_sanitize::sanitize_log_message(&msg);
        if let Ok(mut logs) = self.logs.lock() {
            logs.insert(0, PluginLogEntry { timestamp: now_ms(), plugin_id: plugin_id.to_string(), level: level.to_string(), message: clean });
            if logs.len() > 300 {
                logs.truncate(300);
            }
        }
    }

    pub fn get_logs(&self, plugin_id: Option<&str>) -> Vec<PluginLogEntry> {
        let Ok(logs) = self.logs.lock() else { return Vec::new() };
        match plugin_id.filter(|s| !s.is_empty()) {
            Some(pid) => logs.iter().filter(|l| l.plugin_id == pid).cloned().collect(),
            None => logs.clone(),
        }
    }

    pub async fn initialize(&self) {
        let entries = self.meta.read().map(|m| m.plugins.clone()).unwrap_or_default();
        for entry in entries {
            if Path::new(&entry.directory).exists() {
                if let Err(err) = self.load_record(&entry, true).await {
                    self.push_log(&entry.id, "error", format!("初始化加载插件失败: {err}"));
                }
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
        let mut out: Vec<InstalledPluginRecord> =
            self.records.read().map(|m| m.values().cloned().collect()).unwrap_or_default();
        out.sort_by(|a, b| {
            let order_of = |r: &InstalledPluginRecord| {
                r.registered_sources
                    .first()
                    .map(|s| s.order)
                    .or_else(|| r.manifest.get("order").and_then(|v| v.as_i64()).map(|v| v as i32))
                    .unwrap_or(if r.format == PluginFormat::Qplug { 200 } else { 100 })
            };
            fn name_of(r: &InstalledPluginRecord) -> &str {
                r.registered_sources
                    .first()
                    .map(|s| s.name.as_str())
                    .or_else(|| r.manifest.get("name").and_then(|v| v.as_str()))
                    .unwrap_or("")
            }
            order_of(a)
                .cmp(&order_of(b))
                .then_with(|| name_of(a).cmp(name_of(b)))
                .then_with(|| a.id.cmp(&b.id))
        });
        out
    }

    /// 按远端最新目录的 order 权重同步已安装插件排序（不重置用户账号态或重新下载，冷启动/刷新即生效）。
    pub fn sync_orders_from_catalog(&self, order_map: &HashMap<String, i32>) -> Vec<(PathBuf, i32)> {
        let mut changed_dirs = Vec::new();
        if let Ok(mut records) = self.records.write() {
            for (pid, rec) in records.iter_mut() {
                let Some(&next) = order_map.get(pid) else { continue };
                if rec.manifest.get("order").and_then(|v| v.as_i64()).unwrap_or(100) as i32 != next {
                    if let Some(obj) = rec.manifest.as_object_mut() { obj.insert("order".to_string(), Value::from(next)); }
                    for reg in &mut rec.registered_sources { reg.order = next; }
                    changed_dirs.push((PathBuf::from(&rec.directory), next));
                }
            }
        }
        if let Ok(mut sources) = self.sources.write() {
            for s in sources.values_mut() {
                if let Some(&next) = order_map.get(&s.plugin_id).or_else(|| order_map.get(&s.source_id)) { s.order = next; }
            }
        }
        changed_dirs
    }

    /// 列出全部非停用态音源，按 manifest.order 稳定排序。
    pub fn list_sources(&self) -> Vec<ActiveSourceSummary> {
        let (Ok(records), Ok(sources)) = (self.records.read(), self.sources.read()) else { return Vec::new() };
        let mut out: Vec<ActiveSourceSummary> = sources.values().filter_map(|s| {
            let mode = records.get(&s.plugin_id).map(|r| r.mode).unwrap_or(PluginEnableMode::Disabled);
            (mode != PluginEnableMode::Disabled).then(|| ActiveSourceSummary {
                id: s.source_id.clone(), plugin_id: s.plugin_id.clone(), name: s.name.clone(), short_name: s.short_name.clone(),
                mode, capabilities: s.capabilities.clone(), palette: s.palette.clone(), glyph: s.glyph.clone(),
                icon_url: s.icon_url.clone(), brand_color: s.brand_color.clone(),
                description: (!s.description.is_empty()).then(|| s.description.clone()), order: s.order, overseas: s.overseas, format: s.format,
                profile: s.profile.clone(),
            })
        }).collect();
        sort_summaries(&mut out);
        out
    }

    /// 列出全部已安装插件的音源（含已停用态，便于在平台管理页重新开启或卸载）。
    pub fn list_all_installed_sources(&self) -> Vec<ActiveSourceSummary> {
        let mut out = self.list_sources();
        let active_ids: std::collections::HashSet<String> = out.iter().map(|s| s.id.clone()).collect();
        if let Ok(records) = self.records.read() {
            for rec in records.values() {
                if rec.mode != PluginEnableMode::Disabled {
                    continue;
                }
                let Ok(parsed) = parse_and_validate_manifest(rec.manifest.clone()) else { continue };
                let has_icon = parsed.declared_sources.first().and_then(|d| d.icon_path.as_ref()).is_some();
                let icon_url = has_icon.then(|| format!("/api/plugins/{}/icon", parsed.id));
                for decl in parsed.declared_sources {
                    if active_ids.contains(&decl.id) {
                        continue;
                    }
                    out.push(ActiveSourceSummary {
                        id: decl.id,
                        plugin_id: rec.id.clone(),
                        name: decl.name,
                        short_name: decl.short_name,
                        mode: rec.mode,
                        capabilities: Vec::new(),
                        palette: decl.palette,
                        glyph: decl.glyph,
                        icon_url: icon_url.clone(),
                        brand_color: parsed.brand_color.clone(),
                        description: (!parsed.description.is_empty()).then(|| parsed.description.clone()),
                        order: parsed.order,
                        overseas: parsed.overseas,
                        format: rec.format,
                        profile: decl.profile,
                    });
                }
            }
        }
        sort_summaries(&mut out);
        out
    }

    pub fn find_plugin_id_by_source(&self, id_or_plugin: &str) -> Option<String> {
        if let Ok(records) = self.records.read() {
            if records.contains_key(id_or_plugin) {
                return Some(id_or_plugin.to_string());
            }
        }
        if let Ok(sources) = self.sources.read() {
            if let Some(rt) = sources.get(id_or_plugin) {
                return Some(rt.plugin_id.clone());
            }
        }
        if let Ok(records) = self.records.read() {
            for rec in records.values() {
                if let Ok(parsed) = parse_and_validate_manifest(rec.manifest.clone()) {
                    if parsed.declared_sources.iter().any(|d| d.id == id_or_plugin) {
                        return Some(rec.id.clone());
                    }
                }
            }
        }
        None
    }

    /// 读取已安装插件声明的图标二进制（支持按 pluginId 或 sourceId 查询，严格限制目录边界）。
    pub fn read_plugin_icon(&self, id_or_source: &str) -> Option<(Vec<u8>, &'static str)> {
        let plugin_id = self.find_plugin_id_by_source(id_or_source)?;
        let rec = self.records.read().ok()?.get(&plugin_id)?.clone();
        let parsed = parse_and_validate_manifest(rec.manifest).ok()?;
        let rel = parsed.declared_sources.iter().find_map(|d| d.icon_path.clone())?;
        let dir = PathBuf::from(&rec.directory);
        let canon_root = fs::canonicalize(&dir).ok()?;
        let canon_icon = fs::canonicalize(dir.join(&rel)).ok()?;
        if !canon_icon.starts_with(&canon_root) {
            return None;
        }
        let bytes = fs::read(&canon_icon).ok()?;
        let mime = if rel.to_ascii_lowercase().ends_with(".svg") {
            "image/svg+xml"
        } else if rel.to_ascii_lowercase().ends_with(".webp") {
            "image/webp"
        } else if rel.to_ascii_lowercase().ends_with(".jpg") || rel.to_ascii_lowercase().ends_with(".jpeg") {
            "image/jpeg"
        } else {
            "image/png"
        };
        Some((bytes, mime))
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
        let (Ok(records), Ok(sources)) = (self.records.read(), self.sources.read()) else { return Vec::new() };
        sources
            .values()
            .filter(|s| {
                s.source_id != exclude_source_id
                    && s.foreign_songs
                    && s.capabilities.iter().any(|c| c == "playback.audio@1")
                    && records.get(&s.plugin_id).map(|r| r.mode != PluginEnableMode::Disabled).unwrap_or(false)
            })
            .cloned()
            .collect()
    }

    pub async fn install_from_zip(&self, zip_bytes: &[u8], expected_sha256: Option<&str>) -> Result<InstalledPluginRecord, String> {
        self.install_checked_zip(zip_bytes, expected_sha256, None, PluginInstallProvenance::LocalZip, false).await
    }

    async fn install_checked_zip(
        &self,
        zip_bytes: &[u8],
        expected_sha256: Option<&str>,
        catalog: Option<(&str, Option<&str>)>,
        provenance: PluginInstallProvenance,
        allow_auto_native: bool,
    ) -> Result<InstalledPluginRecord, String> {
        let sha256 = sha256_hex(zip_bytes);
        if let Some(exp) = expected_sha256.map(str::trim).filter(|s| !s.is_empty()) {
            if !crate::http::discovery::is_valid_sha256_hex(exp) {
                return Err("插件包 SHA-256 摘要格式无效，已拒绝安装".to_string());
            }
            if !exp.eq_ignore_ascii_case(&sha256) {
                return Err(format!("插件包 SHA-256 校验失败：期望 {exp}，实际 {sha256}"));
            }
        } else if allow_auto_native {
            return Err("受控目录自动授权缺少有效 64 位 SHA-256 摘要，已拒绝安装".to_string());
        }
        if allow_auto_native && (catalog.is_none() || provenance != PluginInstallProvenance::Catalog) {
            return Err("非受控社区目录来源禁止自动授权原生扩展".to_string());
        }
        let entries = extract_zip_entries(zip_bytes)?;
        let manifest_entry = entries
            .iter()
            .find(|e| e.name == "plugin.json" || e.name.ends_with("/plugin.json"))
            .ok_or_else(|| "压缩包中未找到 plugin.json".to_string())?;
        let prefix = if manifest_entry.name == "plugin.json" { "" } else { &manifest_entry.name[..manifest_entry.name.len() - "plugin.json".len()] };
        let raw_manifest: Value = serde_json::from_slice(&manifest_entry.data).map_err(|_| "plugin.json 不是有效的 JSON".to_string())?;
        let parsed = parse_and_validate_manifest(raw_manifest)?;
        // 部分目录没有摘要，下载通道也可能滞后。覆盖目录前核对包内标识和真实版本。
        if let Some((id, version)) = catalog {
            use crate::http::discovery::is_newer_semver;
            if parsed.id != id || version.is_some_and(|v| is_newer_semver(v, &parsed.version)) {
                return Err("插件包标识或版本与目录不符，请刷新目录后重试".into());
            }
            let records = self.records.read().map_err(|_| "暂时无法读取已安装插件")?;
            if let Some(local) = records.get(id).and_then(|r| r.manifest["version"].as_str()) {
                if is_newer_semver(local, &parsed.version) {
                    return Err("插件包版本低于已安装版本，已保留本机插件".into());
                }
            }
        }
        let target_dir = self.plugins_dir.join(&parsed.id);
        crate::runtime::native_addon::shutdown_plugin_worker(&parsed.id);
        write_entries_to_dir(&entries, prefix, &target_dir)?;

        let pkg_sha = crate::runtime::native_addon::compute_disk_package_sha256(&target_dir)?;
        let binary_sha = crate::runtime::native_addon::compute_verified_addon_sha256(&target_dir, &parsed.permissions, &parsed.native_addons).ok().flatten();
        let approval = allow_auto_native.then(|| Self::build_native_approval(&parsed.id, &pkg_sha, binary_sha.as_deref())).flatten();
        let entry_meta = self.update_registry(|meta| {
            let prev_revoked = !allow_auto_native
                && meta.plugins.iter().find(|p| p.id == parsed.id).is_some_and(|p| p.native_addon_revoked);
            let entry = PluginMetadataEntry {
                id: parsed.id.clone(), format: parsed.format, mode: PluginEnableMode::Enabled,
                installed_at: now_ms(), sha256: pkg_sha.clone(), directory: target_dir.to_string_lossy().into_owned(),
                is_dev_folder: false, native_addon_approved: approval.is_some(), native_addon_approval: approval.clone(),
                native_addon_revoked: prev_revoked, install_provenance: Some(provenance),
            };
            meta.plugins.retain(|p| p.id != entry.id);
            meta.plugins.push(entry.clone());
            Ok((true, entry))
        })?;
        self.sync_memory_native_approval(&parsed.id, approval);
        self.load_plugin_from_entry(&entry_meta).await
    }

    pub async fn install_from_url(&self, raw_url: &str, expected_sha256: Option<&str>) -> Result<InstalledPluginRecord, String> {
        self.install_from_catalog(raw_url, expected_sha256, None, false).await
    }

    pub(crate) async fn install_from_catalog(
        &self,
        raw_url: &str,
        expected_sha256: Option<&str>,
        catalog: Option<(&str, Option<&str>)>,
        controlled_catalog: bool,
    ) -> Result<InstalledPluginRecord, String> {
        let mut urls = vec![raw_url.trim().to_string()];
        urls.extend(crate::http::discovery::derive_fallback_download_urls(raw_url));
        let has_valid_sha = expected_sha256.is_some_and(crate::http::discovery::is_valid_sha256_hex);
        let mut last_err = String::from("下载插件失败");
        for (idx, target) in urls.into_iter().enumerate() {
            if idx > 0 && !has_valid_sha {
                last_err = "镜像回退要求有效的 64 位 SHA-256 摘要，已拒绝不安全下载".to_string();
                break;
            }
            let Ok(parsed) = Url::parse(&target) else {
                return Err("无效的插件下载地址".to_string());
            };
            if parsed.scheme() != "http" && parsed.scheme() != "https" {
                return Err("仅支持 http/https 插件下载地址".to_string());
            }
            if !self.is_allowed_catalog_url(&target) {
                return Err("不允许从内网或受限地址下载插件（SSRF 防护）".to_string());
            }
            let allow_auto_native = controlled_catalog && catalog.is_some() && has_valid_sha && self.is_trusted_catalog_download_url(&parsed);
            let provenance = if allow_auto_native { PluginInstallProvenance::Catalog } else { PluginInstallProvenance::Url };
            match self.network.get_with_proxy_retry(&target, &[], Duration::from_secs(30)).await {
                Ok(res) if res.status().is_success() => match res.bytes().await {
                    Ok(bytes) => match self.install_checked_zip(&bytes, expected_sha256, catalog, provenance, allow_auto_native).await {
                        Ok(rec) => return Ok(rec),
                        Err(e) => last_err = e,
                    },
                    Err(e) => last_err = format!("读取插件包失败: {e}"),
                },
                Ok(res) => last_err = format!("下载插件失败: HTTP {}", res.status().as_u16()),
                Err(e) => last_err = format!("下载插件失败: {e}"),
            }
        }
        Err(last_err)
    }

    pub async fn install_from_directory(&self, dir_path: &Path, is_dev_folder: bool) -> Result<InstalledPluginRecord, String> {
        let resolved = fs::canonicalize(dir_path).unwrap_or_else(|_| dir_path.to_path_buf());
        let manifest_path = resolved.join("plugin.json");
        if !manifest_path.exists() {
            return Err(format!("目录下未找到 plugin.json: {}", resolved.display()));
        }
        let raw_bytes = fs::read(&manifest_path).map_err(|e| format!("读取 plugin.json 失败: {e}"))?;
        let raw_manifest: Value = serde_json::from_slice(&raw_bytes).map_err(|_| "plugin.json 格式无效".to_string())?;
        let parsed = parse_and_validate_manifest(raw_manifest)?;
        let dir_sha = crate::runtime::native_addon::compute_disk_package_sha256(&resolved)?;
        // 本地目录安装一律不继承既有授权，且不静默清除已持久化的 revoked 标记。
        let entry_meta = self.update_registry(|meta| {
            let prev_revoked = meta.plugins.iter().find(|p| p.id == parsed.id).is_some_and(|p| p.native_addon_revoked);
            let entry = PluginMetadataEntry {
                id: parsed.id.clone(), format: parsed.format, mode: PluginEnableMode::Enabled,
                installed_at: now_ms(), sha256: dir_sha.clone(), directory: resolved.to_string_lossy().into_owned(),
                is_dev_folder, native_addon_approved: false, native_addon_approval: None,
                native_addon_revoked: prev_revoked, install_provenance: Some(PluginInstallProvenance::DevFolder),
            };
            meta.plugins.retain(|p| p.id != entry.id);
            meta.plugins.push(entry.clone());
            Ok((true, entry))
        })?;
        self.sync_memory_native_approval(&parsed.id, None);
        self.load_plugin_from_entry(&entry_meta).await
    }

    pub async fn set_plugin_mode(&self, plugin_id: &str, mode: PluginEnableMode) -> Result<InstalledPluginRecord, String> {
        let entry = self.update_registry(|meta| {
            let Some(item) = meta.plugins.iter_mut().find(|p| p.id == plugin_id) else {
                return Err(format!("插件不存在: {plugin_id}"));
            };
            let changed = item.mode != mode;
            item.mode = mode;
            Ok((changed, item.clone()))
        })?;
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

    pub fn uninstall_plugin(&self, plugin_id: &str) -> Result<(), String> {
        let removed_entry = self.update_registry(|meta| {
            let Some(idx) = meta.plugins.iter().position(|p| p.id == plugin_id) else { return Ok((false, None)); };
            Ok((true, Some(meta.plugins.remove(idx))))
        })?;
        self.unload_plugin(plugin_id);
        let _ = fs::remove_file(self.registration_path(plugin_id));
        if let Ok(mut recs) = self.records.write() { recs.remove(plugin_id); }
        if let Ok(mut set) = self.native_addon_approvals.write() { set.remove(plugin_id); }
        if let Some(entry) = removed_entry {
            if !entry.is_dev_folder {
                let p = Path::new(&entry.directory);
                if p.exists() { let _ = fs::remove_dir_all(p); }
            }
        }
        Ok(())
    }

    pub fn list_repo_urls(&self) -> Vec<String> {
        self.meta.read().map(|m| m.repos.clone()).unwrap_or_default()
    }

    pub fn add_repo_url(&self, raw_url: &str) -> Result<Vec<String>, String> {
        let normalized = raw_url.trim().to_string();
        Url::parse(&normalized).map_err(|_| "无效的插件源地址".to_string())?;
        self.update_registry(|meta| {
            let changed = !meta.repos.contains(&normalized);
            if changed { meta.repos.push(normalized.clone()); }
            Ok((changed, meta.repos.clone()))
        })
    }

    pub fn remove_repo_url(&self, raw_url: &str) -> Result<Vec<String>, String> {
        self.update_registry(|meta| {
            let before = meta.repos.len();
            meta.repos.retain(|r| r != raw_url);
            Ok((meta.repos.len() != before, meta.repos.clone()))
        })
    }

    pub async fn fetch_repo_feed(&self, raw_url: &str) -> Result<Value, String> {
        self.fetch_repo_feed_with_timeout(raw_url, Duration::from_secs(15)).await
    }

    pub async fn fetch_repo_feed_with_timeout(&self, raw_url: &str, timeout: Duration) -> Result<Value, String> {
        Url::parse(raw_url).map_err(|_| "无效的插件源地址".to_string())?;
        if !self.is_allowed_catalog_url(raw_url) {
            return Err("不允许拉取内网或受限插件源地址（SSRF 防护）".to_string());
        }
        let res = self.network.get_with_proxy_retry(raw_url, &[], timeout).await
            .map_err(|e| format!("拉取插件源失败: {e}"))?;
        if !res.status().is_success() {
            return Err(format!("拉取插件源失败: HTTP {}", res.status().as_u16()));
        }
        let data: Value = res.json().await.map_err(|e| format!("解析插件源 JSON 失败: {e}"))?;
        crate::http::discovery::validate_catalog_feed(raw_url, data, |u| self.is_allowed_catalog_url(u))
    }

    fn unload_plugin(&self, plugin_id: &str) {
        if let Ok(mut actors) = self.actors.write() { actors.remove(plugin_id); }
        if let Ok(mut sources) = self.sources.write() { sources.retain(|_, s| s.plugin_id != plugin_id); }
        crate::runtime::native_addon::shutdown_plugin_worker(plugin_id);
        self.media_blobs.purge_plugin(plugin_id);
    }

    async fn load_plugin_from_entry(&self, entry: &PluginMetadataEntry) -> Result<InstalledPluginRecord, String> {
        self.load_record(entry, false).await
    }

    pub async fn invoke_capability(&self, source_id: &str, capability: &str, method: &str, args: &[Value]) -> Result<Value, String> {
        let rt = self.get_source_runtime(source_id).ok_or_else(|| format!("音源未启用或不存在: {source_id}"))?;
        if !rt.capabilities.iter().any(|c| c == capability) {
            return Err(format!("音源 {source_id} 不支持能力 {capability}"));
        }
        let slot = self.slot(&rt.plugin_id)?;
        let actor = slot.acquire(self, source_id, capability, method).await?;
        actor.invoke_capability(source_id, capability, method, args).await
    }

    /// 探测音源的登录与资料库同步支持情况（二维码渠道、短信、密码、本机快捷、官方网页登录与资料库）。
    pub async fn inspect_auth(&self, source_id: &str) -> Value {
        let Some(rt) = self.get_source_runtime(source_id) else {
            return json!({ "supported": false });
        };
        if !rt.capabilities.iter().any(|cap| cap == "auth@1") {
            return json!({ "supported": false });
        }
        let inspect = async {
            let slot = self.slot(&rt.plugin_id)?;
            let actor = slot.acquire(self, source_id, "auth@1", "inspect").await?;
            actor.inspect_auth(source_id).await
        };
        match inspect.await {
            Ok(v) => v,
            Err(_) => json!({
                "supported": rt.capabilities.iter().any(|c| c == "auth@1"),
                "hasLibrary": rt.capabilities.iter().any(|c| c == "library@1"),
            }),
        }
    }
}
