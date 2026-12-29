// 保存已验证的动态音源注册结果，首次调用时合并沙盒启动，空闲时释放无会话的执行线程。

use super::{PluginManager, SourceRuntimeEntry};
use crate::domain::models::{
    parse_and_validate_manifest, InstalledPluginRecord, ParsedManifest, PluginEnableMode,
    PluginFormat, PluginMetadataEntry, RegisteredSourceInfo, BRIDGE_VERSION,
};
use crate::runtime::cookie_jar::CookieDiskAuthority;
use crate::runtime::host_net::build_plugin_sandbox_state;
use crate::runtime::host_ops::RegisteredSourceMeta;
use crate::runtime::js_runtime::{spawn_sandbox_actor_with_registry, PluginActorHandle, SandboxKind};
use crate::runtime::zip_util::sha256_hex;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, atomic::{AtomicBool, Ordering}};
use std::time::Duration;
use tokio::sync::Mutex;
use tokio::time::{sleep_until, Instant};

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
    pub(super) entry: PluginMetadataEntry,
    running: Mutex<Running>,
    pub(super) access: Arc<tokio::sync::RwLock<()>>,
    pub(super) rebuild: AtomicBool,
}

impl PluginSlot {
    pub(super) async fn take_actor(&self) -> Option<Arc<PluginActorHandle>> {
        let mut running = self.running.lock().await;
        running.actor.take()
    }

    pub(super) async fn current_actor(&self) -> Option<Arc<PluginActorHandle>> {
        self.running.lock().await.actor.clone()
    }

    // 任务独立持有原会话代次。弱引用避免命令队列延长已卸载实例的生命周期。
    pub(super) fn session_call(
        self: &Arc<Self>,
        manager: &PluginManager,
        source: &str,
        actor: &Arc<PluginActorHandle>,
        scope: &crate::domain::session_scope::Scope,
    ) -> crate::runtime::js_runtime::SessionCall {
        let slot = Arc::downgrade(self);
        let actor = Arc::downgrade(actor);
        let actors = Arc::downgrade(&manager.actors);
        let sources = Arc::downgrade(&manager.sources);
        let store = manager.auth_store.clone();
        let source = source.to_owned();
        let scope = scope.clone();
        crate::runtime::js_runtime::SessionCall::new(store.clone(), scope.clone(), async move {
            let (Some(slot), Some(actor), Some(actors), Some(sources)) =
                (slot.upgrade(), actor.upgrade(), actors.upgrade(), sources.upgrade())
            else { return false };
            let running = slot.running.lock().await;
            let Ok(actors) = actors.read() else { return false };
            let Ok(sources) = sources.read() else { return false };
            running.actor.as_ref().is_some_and(|current| Arc::ptr_eq(current, &actor))
                && !actor.is_stopped()
                && actors.get(&slot.entry.id).is_some_and(|current| Arc::ptr_eq(current, &slot))
                && sources.get(&source).is_some_and(|rt| rt.plugin_id == slot.entry.id)
                && store.remove_current(&source, Some(&scope)).unwrap_or(false)
        })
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
    ) -> Result<(Option<tokio::sync::RwLockReadGuard<'_, ()>>, Arc<PluginActorHandle>), String> {
        // 普通调用持读锁到响应返回。退出可中断正在等待的登录，不能排在它后面。
        let access = if capability == "auth@1" && matches!(method, "logout" | "revoke") {
            self.access.try_read().ok()
        } else {
            Some(self.access.read().await)
        };
        let actor = self.acquire_inner(manager, source_id, capability, method).await?;
        Ok((access, actor))
    }

    pub(super) async fn acquire_inner(
        self: &Arc<Self>,
        manager: &PluginManager,
        source_id: &str,
        capability: &str,
        method: &str,
    ) -> Result<Arc<PluginActorHandle>, String> {
        let mut running = self.running.lock().await;
        if let Some(reason) = crate::runtime::native_addon_pool::plugin_quarantine_reason(&self.entry.id) {
            return Err(format!("插件处于故障隔离保护态，禁止调用: {reason}"));
        }
        if !self.current(manager) {
            return Err("插件已停用或更新".into());
        }
        if self.rebuild.load(Ordering::Acquire) {
            running.actor.take();
            running.sessions.clear();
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
        let pending_cookies = manager.auth_store.pending_cookies_for_plugin(&self.entry.id);
        let on_cookies_flushed = {
            let auth = manager.auth_store.clone();
            let pid = self.entry.id.clone();
            Some(Arc::new(move |seq| auth.clear_pending_cookies_up_to(&pid, seq))
                as Arc<dyn Fn(u64) + Send + Sync>)
        };
        let state = build_plugin_sandbox_state(
            &self.parsed,
            &dir,
            &manager.storage_dir,
            &manager.secrets_dir,
            &manager.cookies_dir,
            manager.next_cookie_authority(&self.entry.id),
            pending_cookies,
            on_cookies_flushed,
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
        if self.rebuild.load(Ordering::Acquire) {
            // 原包仍在运行，只重建执行实例，不能重新发布并抢占其他插件已接管的来源。
            running.sessions = self.restore_committed(manager, &actor).await?;
            self.rebuild.store(false, Ordering::Release);
        } else {
            self.publish(manager, &reg, true)?;
        }
        running.actor = Some(Arc::new(actor));
        running.last_used = Some(Instant::now());
        self.schedule_release(IDLE_TIME);
        crate::runtime::native_addon::spawn_prewarm_if_approved(state);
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
                    post_capability: source.post_capability.clone(),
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
    pub(super) fn cookie_gate(&self, plugin_id: &str) -> Arc<std::sync::Mutex<u64>> {
        let mut map = self.cookie_generations.lock().unwrap_or_else(|e| e.into_inner());
        map.entry(plugin_id.to_string())
            .or_insert_with(|| Arc::new(std::sync::Mutex::new(0)))
            .clone()
    }

    pub(super) fn bump_cookie_generation(&self, plugin_id: &str) -> u64 {
        let gate = self.cookie_gate(plugin_id);
        let mut gen = gate.lock().unwrap_or_else(|e| e.into_inner());
        *gen = gen.wrapping_add(1);
        *gen
    }

    pub(super) fn next_cookie_authority(&self, plugin_id: &str) -> CookieDiskAuthority {
        let gate = self.cookie_gate(plugin_id);
        let mut gen = gate.lock().unwrap_or_else(|e| e.into_inner());
        *gen = gen.wrapping_add(1);
        CookieDiskAuthority::new(gate.clone(), *gen)
    }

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
        self.unload_plugin_with_blobs(&entry.id, purge_blobs)?;
        let fail_manifest = |reason: String| -> String {
            match self.revoke_native_approval(&entry.id, true, true, Some(super::native_approval::NATIVE_ADDON_TAMPER_MSG)) {
                Ok(()) => reason,
                Err(pe) => format!("{reason}（且持久化撤销失败: {pe}）"),
            }
        };
        let bytes = fs::read(PathBuf::from(&entry.directory).join("plugin.json"))
            .map_err(|e| fail_manifest(format!("读取 plugin.json 失败: {e}")))?;
        let parsed = parse_and_validate_manifest(
            serde_json::from_slice(&bytes)
                .map_err(|_| fail_manifest("plugin.json 解析失败".to_string()))?,
        )
        .map_err(&fail_manifest)?;
        if parsed.id != entry.id {
            return Err(fail_manifest("插件 ID 与注册表不一致".to_string()));
        }
        let has_native_addon = !parsed.native_addons.is_empty();
        let (approved_now, native_addon_error) = self.resolve_load_native_approval(entry, &parsed)?;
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
            native_addon_error,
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
            access: Default::default(),
            rebuild: AtomicBool::new(false),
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
}
