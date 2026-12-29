// 保存已验证的动态音源注册结果，首次调用时合并沙盒启动，空闲时释放无会话的执行线程。

use super::{PluginManager, SourceRuntimeEntry};
use crate::domain::models::{
    parse_and_validate_manifest, InstalledPluginRecord, NativeAddonApproval, ParsedManifest,
    PluginEnableMode, PluginFormat, PluginMetadataEntry, PluginMetadataFile,
    RegisteredSourceInfo, BRIDGE_VERSION,
};
use crate::runtime::host_net::build_plugin_sandbox_state;
use crate::runtime::host_ops::RegisteredSourceMeta;
use crate::runtime::js_runtime::{spawn_sandbox_actor_with_registry, PluginActorHandle, SandboxKind};
use crate::runtime::zip_util::sha256_hex;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::{fs, path::{Path, PathBuf}, sync::Arc, time::Duration};
use tokio::{sync::Mutex, time::{sleep_until, Instant}};

const IDLE_TIME: Duration = Duration::from_secs(300);

#[derive(Serialize, Deserialize)]
struct Registration {
    bridge: String,
    package: String,
    main: String,
    sources: Vec<RegisteredSourceMeta>,
}

#[derive(Default)]
struct Running {
    actor: Option<Arc<PluginActorHandle>>,
    sessions: HashSet<String>,
    last_used: Option<Instant>,
}

pub(super) struct PluginSlot {
    parsed: ParsedManifest,
    entry: PluginMetadataEntry,
    running: Mutex<Running>,
}

impl PluginSlot {
    pub(super) async fn take_actor(&self) -> Option<Arc<PluginActorHandle>> {
        let mut running = self.running.lock().await;
        running.actor.take()
    }

    pub(super) async fn current_actor(&self) -> Option<Arc<PluginActorHandle>> {
        self.running.lock().await.actor.clone()
    }

    fn current(&self, manager: &PluginManager) -> bool {
        manager
            .slot(&self.entry.id)
            .is_ok_and(|live| std::ptr::eq(live.as_ref(), self))
    }

    fn schedule_release(self: &Arc<Self>, idle: Duration) {
        let weak = Arc::downgrade(self);
        tokio::spawn(async move {
            let mut next = Instant::now() + idle;
            loop {
                sleep_until(next).await;
                let Some(slot) = weak.upgrade() else { break };
                let mut running = slot.running.lock().await;
                let Some(actor) = &running.actor else { break };
                let now = Instant::now();
                next = running.last_used.unwrap_or(now) + idle;
                if next > now {
                    continue;
                }
                if running.sessions.is_empty() && Arc::strong_count(actor) == 1 {
                    let old = running.actor.take();
                    drop(running);
                    if let Some(old) = old { let _ = old.shutdown_and_wait(Duration::from_secs(2)).await; }
                    break;
                }
                next = now + idle;
            }
        });
    }

    /// 同一插件的多个音源共用一个启动锁，等待期间不占用全局注册表锁。
    pub(super) async fn acquire(
        self: &Arc<Self>,
        manager: &PluginManager,
        source_id: &str,
        capability: &str,
        method: &str,
    ) -> Result<Arc<PluginActorHandle>, String> {
        let mut running = self.running.lock().await;
        if !self.current(manager) {
            return Err("插件已停用或更新".into());
        }
        if running.actor.is_none() {
            if manager.actor_registry.active_count(&self.entry.id) > 0 {
                manager.actor_registry.shutdown_all(&self.entry.id, Duration::from_secs(2)).await?;
            }
            manager.ensure_plugin_can_start(&self.entry.id)?;
            let activation = match self.read_main() {
                Ok(code) => self.activate(manager, &mut running, code).await,
                Err(error) => Err(error),
            };
            if let Err(error) = activation {
                if self.current(manager) {
                    if let Ok(mut records) = manager.records.write() {
                        if let Some(record) = records.get_mut(&self.entry.id) {
                            record.last_error = Some(error.clone());
                            record.active = false;
                        }
                    }
                    manager.push_log(&self.entry.id, "error", format!("插件唤醒失败: {error}"));
                }
                return Err(error);
            }
        }
        // 以当前脚本的实际注册结果为准，过期的目录快照不能赋予插件能力。
        let valid = manager.get_source_runtime(source_id).is_some_and(|source| {
            source.plugin_id == self.entry.id && source.capabilities.iter().any(|name| name == capability)
        });
        if !valid || !self.current(manager) {
            return Err("音源已停用或能力已改变".into());
        }
        if capability == "auth@1" {
            match method {
                "restoreSession" => {
                    running.sessions.insert(source_id.to_string());
                }
                "logout" => {
                    running.sessions.remove(source_id);
                }
                _ => {}
            }
        }
        running.last_used = Some(Instant::now());
        running.actor.clone().ok_or_else(|| "插件尚未激活".to_string())
    }

    fn read_main(&self) -> Result<String, String> {
        fs::read_to_string(PathBuf::from(&self.entry.directory).join(&self.parsed.main_entry))
            .map_err(|e| format!("入口脚本读取失败 ({}): {e}", self.parsed.main_entry))
    }

    fn cached(&self, manager: &PluginManager, code: &str) -> Option<Registration> {
        if self.entry.is_dev_folder {
            return None;
        }
        let bytes = fs::read(manager.registration_path(&self.entry.id)).ok()?;
        let reg: Registration = serde_json::from_slice(&bytes).ok()?;
        (reg.bridge == BRIDGE_VERSION
            && reg.package == self.entry.sha256
            && reg.main == sha256_hex(code.as_bytes())
            && !reg.sources.is_empty())
        .then_some(reg)
    }

    async fn activate(
        self: &Arc<Self>,
        manager: &PluginManager,
        running: &mut Running,
        code: String,
    ) -> Result<(), String> {
        let dir = PathBuf::from(&self.entry.directory);
        let state = build_plugin_sandbox_state(
            &self.parsed,
            &dir,
            &manager.storage_dir,
            &manager.secrets_dir,
            &manager.cookies_dir,
            manager.logs.clone(),
            manager.network.clone(),
            manager.media_blobs.clone(),
            self.entry.sha256.clone(),
            manager.native_addon_approvals.clone(),
        );
        let kind = match self.parsed.format {
            PluginFormat::Coda => SandboxKind::Coda,
            PluginFormat::Qplug => SandboxKind::Qplug,
        };
        let hash = sha256_hex(code.as_bytes());
        let actor = spawn_sandbox_actor_with_registry(kind, state.clone(), code, Some(manager.actor_registry.clone())).await?;
        let registered = state.registered_sources.lock().map_err(|_| "注册音源读取失败")?.clone();
        let reg = Registration {
            bridge: BRIDGE_VERSION.into(),
            package: self.entry.sha256.clone(),
            main: hash,
            sources: registered,
        };
        self.publish(manager, &reg, true)?;
        running.actor = Some(Arc::new(actor));
        running.last_used = Some(Instant::now());
        self.schedule_release(IDLE_TIME);
        manager.push_log(
            &self.entry.id,
            "info",
            format!("插件激活成功，注册音源数量: {}", reg.sources.len()),
        );
        Ok(())
    }

    fn publish(&self, manager: &PluginManager, reg: &Registration, save: bool) -> Result<(), String> {
        // 从提交注册到写回快照都核对代次，避免慢启动覆盖刚刚禁用、卸载或替换的插件。
        let slots = manager.actors.read().map_err(|_| "插件状态读取失败")?;
        if !slots
            .get(&self.entry.id)
            .is_some_and(|slot| std::ptr::eq(slot.as_ref(), self))
        {
            return Err("插件已停用或更新".into());
        }
        let mut records = manager.records.write().map_err(|_| "插件注册表写入失败")?;
        let record = records.get_mut(&self.entry.id).ok_or("插件已卸载")?;
        let mut sources = manager.sources.write().map_err(|_| "音源注册表写入失败")?;
        sources.retain(|_, source| source.plugin_id != self.entry.id);
        record.registered_sources.clear();
        let parsed = &self.parsed;
        let order = record
            .manifest
            .get("order")
            .and_then(|v| v.as_i64())
            .unwrap_or(parsed.order as i64) as i32;
        for source in &reg.sources {
            let declared = parsed
                .declared_sources
                .iter()
                .find(|d| d.id == source.id)
                .or_else(|| parsed.declared_sources.first());
            let name = declared.map(|d| d.name.clone()).unwrap_or_else(|| source.id.clone());
            let short_name = declared.map(|d| d.short_name.clone()).unwrap_or_else(|| name.clone());
            let palette = declared.and_then(|d| d.palette.clone());
            let glyph = declared.and_then(|d| d.glyph.clone());
            let icon_url = declared
                .and_then(|d| d.icon_path.as_ref())
                .map(|_| format!("/api/plugins/{}/icon", parsed.id));
            let profile = declared.and_then(|d| d.profile.clone());
            sources.insert(
                source.id.clone(),
                SourceRuntimeEntry {
                    plugin_id: parsed.id.clone(),
                    source_id: source.id.clone(),
                    format: parsed.format,
                    name: name.clone(),
                    short_name: short_name.clone(),
                    description: parsed.description.clone(),
                    brand_color: parsed.brand_color.clone(),
                    palette: palette.clone(),
                    glyph: glyph.clone(),
                    icon_url: icon_url.clone(),
                    order,
                    overseas: parsed.overseas,
                    allow_loopback_stream: crate::runtime::cookie_jar::hosts_allow_loopback_ip(&parsed.hosts),
                    has_native_addon: !parsed.native_addons.is_empty()
                        || parsed.permissions.iter().any(|p| p == "native-addon"),
                    capabilities: source.capabilities.clone(),
                    foreign_songs: source.foreign_songs,
                    profile: profile.clone(),
                },
            );
            record.registered_sources.push(RegisteredSourceInfo {
                id: source.id.clone(),
                name,
                short_name,
                capabilities: source.capabilities.clone(),
                palette,
                glyph,
                icon_url,
                brand_color: parsed.brand_color.clone(),
                description: (!parsed.description.is_empty()).then(|| parsed.description.clone()),
                order,
                profile,
            });
        }
        record.active = true;
        record.last_error = None;
        drop(sources);
        drop(records);
        if save && !self.entry.is_dev_folder {
            if let Ok(bytes) = serde_json::to_vec(reg) {
                let _ = fs::write(manager.registration_path(&self.entry.id), bytes);
            }
        }
        Ok(())
    }
}

impl PluginManager {
    pub(super) fn registration_path(&self, id: &str) -> PathBuf {
        self.meta_path
            .with_file_name(format!("plugin-registration-{}.json", sha256_hex(id.as_bytes())))
    }

    pub(super) fn slot(&self, id: &str) -> Result<Arc<PluginSlot>, String> {
        self.actors
            .read()
            .map_err(|_| "插件状态读取失败")?
            .get(id)
            .cloned()
            .ok_or_else(|| "插件未启用".into())
    }

    pub fn resident_plugin_count(&self) -> usize {
        self.actors
            .read()
            .map(|slots| {
                slots
                    .values()
                    .filter(|slot| slot.running.try_lock().map_or(true, |s| s.actor.is_some()))
                    .count()
            })
            .unwrap_or_default()
    }

    pub(super) async fn load_record(
        &self,
        entry: &PluginMetadataEntry,
        allow_cached: bool,
    ) -> Result<InstalledPluginRecord, String> {
        self.load_record_with_options(entry, allow_cached, true).await
    }

    pub(super) async fn load_record_with_options(
        &self,
        entry: &PluginMetadataEntry,
        allow_cached: bool,
        purge_blobs: bool,
    ) -> Result<InstalledPluginRecord, String> {
        if entry.mode != PluginEnableMode::Disabled {
            self.ensure_plugin_can_start(&entry.id)?;
        }
        self.unload_plugin_with_blobs(&entry.id, purge_blobs);
        let bytes = fs::read(PathBuf::from(&entry.directory).join("plugin.json"))
            .map_err(|e| format!("读取 plugin.json 失败: {e}"))?;
        let parsed = parse_and_validate_manifest(serde_json::from_slice(&bytes).map_err(|_| "plugin.json 解析失败")?)?;
        if parsed.id != entry.id {
            return Err("插件 ID 与注册表不一致".into());
        }
        let has_native_addon = !parsed.native_addons.is_empty();
        let dir_path = Path::new(&entry.directory);
        let disk_package_sha =
            crate::runtime::native_addon::compute_disk_package_sha256(dir_path).ok();
        let package_hash_matches = disk_package_sha
            .as_deref()
            .is_some_and(|s| s.eq_ignore_ascii_case(&entry.sha256));
        let verified_binary_sha = crate::runtime::native_addon::compute_verified_addon_sha256(
            dir_path,
            &parsed.permissions,
            &parsed.native_addons,
        )
        .ok()
        .flatten();
        let valid_approval = entry
            .native_addon_approval
            .as_ref()
            .filter(|_| entry.native_addon_approved && package_hash_matches)
            .filter(|rec| {
                verified_binary_sha.as_deref().is_some_and(|bin_sha| {
                    rec.plugin_id == parsed.id
                        && rec.package_sha256.eq_ignore_ascii_case(&entry.sha256)
                        && rec.native_binary_sha256.eq_ignore_ascii_case(bin_sha)
                })
            })
            .cloned();
        if let Some(ref rec) = valid_approval {
            if let Ok(mut map) = self.native_addon_approvals.write() {
                map.insert(entry.id.clone(), rec.clone());
            }
        } else {
            self.revoke_native_approval(&entry.id, entry.native_addon_approved || entry.native_addon_approval.is_some());
        }
        let approved_now = valid_approval.is_some();
        let record = InstalledPluginRecord {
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
            has_native_addon,
            native_addon_approved: has_native_addon.then_some(approved_now),
        };
        self.records
            .write()
            .map_err(|_| "插件注册表写入失败")?
            .insert(entry.id.clone(), record.clone());
        if entry.mode == PluginEnableMode::Disabled {
            return Ok(record);
        }
        let slot = Arc::new(PluginSlot {
            parsed,
            entry: entry.clone(),
            running: Mutex::default(),
        });
        self.actors
            .write()
            .map_err(|_| "插件状态写入失败")?
            .insert(entry.id.clone(), slot.clone());
        let mut running = slot.running.lock().await;
        let result = match slot.read_main() {
            Ok(code) => {
                if let Some(reg) = allow_cached.then(|| slot.cached(self, &code)).flatten() {
                    slot.publish(self, &reg, false)
                } else {
                    slot.activate(self, &mut running, code).await
                }
            }
            Err(err) => Err(err),
        };
        if !slot.current(self) {
            return Err("插件已停用或更新".into());
        }
        let mut records = self.records.write().map_err(|_| "插件注册表写入失败")?;
        let current = records.get_mut(&entry.id).ok_or("插件已卸载")?;
        if let Err(err) = result {
            current.last_error = Some(err.clone());
            self.push_log(&entry.id, "error", format!("插件激活失败: {err}"));
        }
        Ok(current.clone())
    }

    pub(super) fn initial_native_approvals(
        meta: &PluginMetadataFile,
    ) -> HashMap<String, NativeAddonApproval> {
        meta.plugins
            .iter()
            .filter_map(|p| {
                let rec = p
                    .native_addon_approval
                    .as_ref()
                    .filter(|_| p.native_addon_approved)?;
                (rec.plugin_id == p.id
                    && rec.package_sha256.eq_ignore_ascii_case(&p.sha256)
                    && !rec.native_binary_sha256.is_empty())
                .then(|| (p.id.clone(), rec.clone()))
            })
            .collect()
    }

    pub(super) fn keep_native_approval(
        &self,
        plugin_id: &str,
        next_package_sha256: &str,
        next_binary_sha256: Option<&str>,
    ) -> Option<NativeAddonApproval> {
        let kept = next_binary_sha256.and_then(|bin_sha| {
            self.meta
                .read()
                .ok()
                .and_then(|m| m.plugins.iter().find(|p| p.id == plugin_id).cloned())
                .filter(|old| old.native_addon_approved)
                .and_then(|old| old.native_addon_approval)
                .filter(|rec| {
                    rec.plugin_id == plugin_id
                        && rec.package_sha256.eq_ignore_ascii_case(next_package_sha256)
                        && rec.native_binary_sha256.eq_ignore_ascii_case(bin_sha)
                })
        });
        if let Ok(mut map) = self.native_addon_approvals.write() {
            if let Some(ref rec) = kept {
                map.insert(plugin_id.to_string(), rec.clone());
            } else {
                map.remove(plugin_id);
            }
        }
        kept
    }

    /// 原子清除指定插件的内存授权映射、持久化注册表授权字段及加载态记录，确保任何校验失配 fail-closed。
    fn revoke_native_approval(&self, plugin_id: &str, persist: bool) {
        if let Ok(mut map) = self.native_addon_approvals.write() {
            map.remove(plugin_id);
        }
        if persist {
            let mut changed = false;
            if let Ok(mut meta) = self.meta.write() {
                if let Some(item) = meta.plugins.iter_mut().find(|p| p.id == plugin_id) {
                    if item.native_addon_approved || item.native_addon_approval.is_some() {
                        item.native_addon_approved = false;
                        item.native_addon_approval = None;
                        changed = true;
                    }
                }
            }
            if changed {
                self.save_registry();
            }
        }
        if let Ok(mut recs) = self.records.write() {
            if let Some(rec) = recs.get_mut(plugin_id) {
                if rec.has_native_addon {
                    rec.native_addon_approved = Some(false);
                }
            }
        }
    }

    /// 显式开启或撤销指定插件的原生动态库（native-addon）执行授权，严格核验当前磁盘包哈希与原生二进制哈希。
    pub fn set_native_addon_approved(
        &self,
        id_or_source: &str,
        approved: bool,
    ) -> Result<InstalledPluginRecord, String> {
        let plugin_id = self
            .find_plugin_id_by_source(id_or_source)
            .unwrap_or_else(|| id_or_source.to_string());
        let entry = self
            .meta
            .read()
            .map_err(|_| "锁失败".to_string())?
            .plugins
            .iter()
            .find(|p| p.id == plugin_id)
            .cloned()
            .ok_or_else(|| format!("插件不存在: {plugin_id}"))?;

        let approval_record = if approved {
            let dir = PathBuf::from(&entry.directory);
            let disk_pkg_sha = match crate::runtime::native_addon::compute_disk_package_sha256(&dir) {
                Ok(sha) => sha,
                Err(e) => {
                    self.revoke_native_approval(&plugin_id, true);
                    return Err(format!("计算磁盘插件包摘要失败，拒绝授权: {e}"));
                }
            };
            if !disk_pkg_sha.eq_ignore_ascii_case(&entry.sha256) {
                self.revoke_native_approval(&plugin_id, true);
                return Err("磁盘插件包内容与已安装摘要不匹配，已清除授权并拒绝启用".to_string());
            }
            let raw_manifest = fs::read(dir.join("plugin.json")).map_err(|e| {
                self.revoke_native_approval(&plugin_id, true);
                format!("读取 plugin.json 失败: {e}")
            })?;
            let parsed = parse_and_validate_manifest(
                serde_json::from_slice(&raw_manifest).map_err(|_| {
                    self.revoke_native_approval(&plugin_id, true);
                    "plugin.json 解析失败".to_string()
                })?,
            )
            .inspect_err(|_| self.revoke_native_approval(&plugin_id, true))?;
            let bin_sha = match crate::runtime::native_addon::compute_verified_addon_sha256(
                &dir,
                &parsed.permissions,
                &parsed.native_addons,
            ) {
                Ok(Some(sha)) => sha,
                Ok(None) => {
                    self.revoke_native_approval(&plugin_id, true);
                    return Err("当前平台未声明可授权的原生扩展二进制模块".to_string());
                }
                Err(e) => {
                    self.revoke_native_approval(&plugin_id, true);
                    return Err(format!("原生扩展校验失败，拒绝授权: {e}"));
                }
            };
            Some(NativeAddonApproval {
                plugin_id: plugin_id.clone(),
                package_sha256: disk_pkg_sha,
                native_binary_sha256: bin_sha,
            })
        } else {
            None
        };

        {
            let mut meta = self.meta.write().map_err(|_| "锁失败".to_string())?;
            let Some(item) = meta.plugins.iter_mut().find(|p| p.id == plugin_id) else {
                return Err(format!("插件不存在: {plugin_id}"));
            };
            item.native_addon_approved = approval_record.is_some();
            item.native_addon_approval = approval_record.clone();
        }
        self.save_registry();
        if let Ok(mut map) = self.native_addon_approvals.write() {
            if let Some(rec) = approval_record {
                map.insert(plugin_id.clone(), rec);
            } else {
                map.remove(&plugin_id);
            }
        }
        let mut recs = self.records.write().map_err(|_| "插件注册表写入失败".to_string())?;
        let rec = recs
            .get_mut(&plugin_id)
            .ok_or_else(|| format!("插件未加载: {plugin_id}"))?;
        if rec.has_native_addon {
            rec.native_addon_approved = Some(approved);
        }
        Ok(rec.clone())
    }
}
