// 插件原子暂存安装与强制升级切换：按 plugin_id 生命周期锁串行化提交，目录切换前停机释放 JS Actor 与原生扩展句柄，失败自动回滚。

use super::PluginManager;
use crate::domain::models::{
    now_ms, parse_and_validate_manifest, InstalledPluginRecord, PendingRecoveryEntry,
    PluginEnableMode, PluginInstallProvenance, PluginMetadataEntry, RecoveryStage,
};
use crate::http::discovery::{is_newer_semver, parse_semver_segments};
use crate::runtime::zip_util::{
    extract_zip_entries, rollback_backup_dir, sha256_hex, swap_staging_dir_with_backup,
    write_entries_to_staging_dir,
};
use serde_json::Value;
use std::fs;
use std::path::Path;

use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Duration;

pub(crate) const UNINSTALLED_DURING_UPDATE_ERR: &str = "插件已在更新途中被卸载，已中止覆盖";

fn versions_strictly_equal(expected: &str, actual: &str) -> bool {
    parse_semver_segments(expected).is_some()
        && parse_semver_segments(actual).is_some()
        && !is_newer_semver(expected, actual)
        && !is_newer_semver(actual, expected)
}

impl PluginManager {
    #[doc(hidden)]
    pub fn set_shutdown_timeout_for_test(&self, timeout: Duration) {
        self.shutdown_timeout_ms
            .store(timeout.as_millis().max(1) as u64, Ordering::Release);
    }

    #[doc(hidden)]
    pub fn set_before_swap_hook_for_test(&self, hook: Option<Arc<dyn Fn(&str) + Send + Sync>>) {
        if let Ok(mut guard) = self.before_swap_hook.write() {
            *guard = hook;
        }
    }

    #[doc(hidden)]
    pub fn set_rollback_hook_for_test(
        &self,
        hook: Option<Arc<dyn Fn(&Path, &Path) -> Result<(), String> + Send + Sync>>,
    ) {
        if let Ok(mut guard) = self.rollback_hook.write() {
            *guard = hook;
        }
    }

    #[doc(hidden)]
    pub fn set_registry_write_hook_for_test(
        &self,
        hook: Option<Arc<dyn Fn(&crate::domain::models::PluginMetadataFile) -> Result<(), String> + Send + Sync>>,
    ) {
        if let Ok(mut guard) = self.registry_write_hook.write() {
            *guard = hook;
        }
    }

    pub(super) fn run_rollback_backup(&self, target_dir: &Path, backup_dir: &Path) -> Result<(), String> {
        if let Some(hook) = self.rollback_hook.read().ok().and_then(|h| h.clone()) {
            return hook(target_dir, backup_dir);
        }
        rollback_backup_dir(target_dir, backup_dir)
    }

    #[doc(hidden)]
    pub async fn active_actor_handle_for_test(
        &self,
        plugin_id: &str,
    ) -> Option<Arc<crate::runtime::js_runtime::PluginActorHandle>> {
        let slot = self.actors.read().ok()?.get(plugin_id).cloned()?;
        slot.current_actor().await
    }

    #[doc(hidden)]
    pub fn active_actor_count_for_test(&self, plugin_id: &str) -> usize {
        self.actor_registry.active_count(plugin_id)
    }

    pub(super) fn ensure_plugin_can_start(&self, plugin_id: &str) -> Result<(), String> {
        crate::runtime::native_addon_pool::ensure_plugin_can_start(plugin_id)?;
        self.actor_registry.ensure_no_unexited(plugin_id)
    }

    /// 停止并等待指定插件的全部未退出 JS Actor（含历史超时滞留实例）与原生扩展句柄完全释放；任一超时或状态未知均 fail-closed 返回 Err。
    pub(super) async fn stop_and_wait_plugin_runtime(
        &self,
        plugin_id: &str,
        purge_blobs: bool,
    ) -> Result<crate::runtime::native_addon_pool::PluginDrainGuard, String> {
        let total = Duration::from_millis(self.shutdown_timeout_ms.load(Ordering::Acquire).max(1));
        let grace = Duration::from_millis((total.as_millis() as u64 / 4).clamp(20, 450));
        // 先切断新能力调用入口，但不丢弃任何已启动 Actor 的退出追踪句柄（ActorShutdown 从启动起已登记在所属追踪表）。
        let slot = self.actors.write().ok().and_then(|mut m| m.remove(plugin_id));
        if let Ok(mut sources) = self.sources.write() {
            sources.retain(|_, s| s.plugin_id != plugin_id);
        }
        if let Some(slot) = slot {
            let _ = slot.take_actor().await;
        }
        let drain_guard = crate::runtime::native_addon_pool::drain_plugin_runtime(
            &self.actor_registry,
            plugin_id,
            grace,
            total,
        )
        .await?;
        if purge_blobs {
            self.media_blobs.purge_plugin(plugin_id);
        }
        Ok(drain_guard)
    }

    pub(super) fn mark_record_inactive(&self, plugin_id: &str, reason: String) {
        if let Ok(mut recs) = self.records.write() {
            if let Some(rec) = recs.get_mut(plugin_id) {
                rec.active = false;
                rec.last_error = Some(reason);
            }
        }
    }

    /// 原子校验并安装/升级插件压缩包；任何校验或激活失败均 fail-closed 并回滚旧可用版本，切换前同步停机释放运行时句柄。
    #[allow(clippy::too_many_arguments)]
    pub(super) async fn install_checked_zip_atomic(
        &self,
        zip_bytes: &[u8],
        expected_sha256: Option<&str>,
        catalog: Option<(&str, Option<&str>)>,
        provenance: PluginInstallProvenance,
        publisher: Option<&str>,
        rebuild_native_approval: bool,
        preserve_mode: bool,
        require_installed: bool,
    ) -> Result<InstalledPluginRecord, String> {
        let sha256 = sha256_hex(zip_bytes);
        let verified_pkg_sha =
            if let Some(exp) = expected_sha256.map(str::trim).filter(|s| !s.is_empty()) {
                if !crate::http::discovery::is_valid_sha256_hex(exp) {
                    return Err("插件包 SHA-256 摘要格式无效，已拒绝安装".to_string());
                }
                if !exp.eq_ignore_ascii_case(&sha256) {
                    return Err(format!("插件包 SHA-256 校验失败：期望 {exp}，实际 {sha256}"));
                }
                true
            } else {
                false
            };

        if require_installed && !verified_pkg_sha {
            return Err("强制更新要求有效的 64 位 SHA-256 摘要，已拒绝安装".to_string());
        }
        let allow_auto_native = publisher.is_some_and(crate::http::discovery::is_valid_sha256_hex);
        if allow_auto_native && !verified_pkg_sha {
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
        let prefix = if manifest_entry.name == "plugin.json" {
            ""
        } else {
            &manifest_entry.name[..manifest_entry.name.len() - "plugin.json".len()]
        };
        let raw_manifest: Value = serde_json::from_slice(&manifest_entry.data)
            .map_err(|_| "plugin.json 不是有效的 JSON".to_string())?;
        let parsed = parse_and_validate_manifest(raw_manifest)?;

        // 严格双向版本相等校验：拒绝包内版本低于或高于目录声明版本。
        if let Some((id, version)) = catalog {
            if parsed.id != id {
                return Err("插件包标识与目录不符，请刷新目录后重试".into());
            }
            if let Some(expected_ver) = version {
                if !versions_strictly_equal(expected_ver, &parsed.version) {
                    return Err(format!(
                        "插件包版本（{}）与目录声明版本（{}）不一致，已拒绝安装",
                        parsed.version, expected_ver
                    ));
                }
            }
        }

        let target_dir = self.plugins_dir.join(&parsed.id);
        let nonce = uuid::Uuid::new_v4();
        let staging_dir = self.plugins_dir.join(format!(".staging-{}-{nonce}", parsed.id));
        let backup_dir = self.plugins_dir.join(format!(".backup-{}-{nonce}", parsed.id));

        if let Err(e) = write_entries_to_staging_dir(&entries, prefix, &staging_dir) {
            let _ = fs::remove_dir_all(&staging_dir);
            return Err(e);
        }

        let pkg_sha = match crate::runtime::native_addon::compute_disk_package_sha256(&staging_dir)
        {
            Ok(s) => s,
            Err(e) => {
                let _ = fs::remove_dir_all(&staging_dir);
                return Err(format!("计算暂存插件包摘要失败，已保留旧版插件: {e}"));
            }
        };

        let has_target_native = parsed.permissions.iter().any(|p| p == "native-addon")
            && crate::runtime::native_addon::current_target_candidates()
                .iter()
                .any(|k| parsed.native_addons.contains_key(*k));
        let binary_sha = match crate::runtime::native_addon::compute_verified_addon_sha256(
            &staging_dir,
            &parsed.permissions,
            &parsed.native_addons,
        ) {
            Ok(sha) => sha,
            Err(e) => {
                let _ = fs::remove_dir_all(&staging_dir);
                return Err(format!("新版本原生扩展校验失败，已保留旧版插件: {e}"));
            }
        };
        if has_target_native && binary_sha.is_none() {
            let _ = fs::remove_dir_all(&staging_dir);
            return Err("新版本原生扩展缺失，已保留旧版插件".to_string());
        }

        // 进入按 plugin_id 隔离的生命周期临界区：先拒绝只读保护态与待恢复/隔离态的覆盖，再二次复核安装态、授权态与版本单调性。
        let lock = self.plugin_lifecycle_lock(&parsed.id);
        let _lifecycle_guard = lock.lock().await;

        if let Err(ro_err) = self.ensure_registry_writable() {
            let _ = fs::remove_dir_all(&staging_dir);
            return Err(ro_err);
        }
        if self.is_plugin_pending_recovery(&parsed.id)
            || crate::runtime::native_addon_pool::plugin_quarantine_reason(&parsed.id).is_some()
        {
            let _ = fs::remove_dir_all(&staging_dir);
            return Err(format!(
                "插件 {} 正处于待恢复/故障隔离状态，禁止普通安装或覆盖，请先完成恢复或卸载后再重装",
                parsed.id
            ));
        }

        let previous_entry = self
            .meta
            .read()
            .ok()
            .and_then(|m| m.plugins.iter().find(|p| p.id == parsed.id).cloned());
        if require_installed && previous_entry.is_none() {
            let _ = fs::remove_dir_all(&staging_dir);
            return Err(UNINSTALLED_DURING_UPDATE_ERR.to_string());
        }
        let local_ver = self
            .records
            .read()
            .ok()
            .and_then(|recs| recs.get(&parsed.id)?.manifest["version"].as_str().map(str::to_string));
        if let Some(ref local) = local_ver {
            if catalog.is_some() && is_newer_semver(local, &parsed.version) {
                let _ = fs::remove_dir_all(&staging_dir);
                return Err("插件包版本低于已安装版本，已保留本机插件".into());
            }
            if require_installed && !is_newer_semver(&parsed.version, local) {
                let _ = fs::remove_dir_all(&staging_dir);
                return Err("插件包版本未高于本机已安装版本，已跳过覆盖".into());
            }
        }

        let is_upgrade = previous_entry.is_some();

        let prev_revoked = previous_entry.as_ref().is_some_and(|p| p.native_addon_revoked);
        // 首次安装可由可信目录授权。任何重装和后台更新必须有同源、未撤销且在磁盘上仍完整的旧授权。
        let renew = match &previous_entry {
            None => !require_installed,
            Some(old) => (!require_installed || rebuild_native_approval)
                && publisher.is_some_and(|key| Self::verified_previous_approval(old, key)),
        };
        let approval = (allow_auto_native && verified_pkg_sha && renew)
            .then(|| Self::build_native_approval(&parsed.id, &pkg_sha, binary_sha.as_deref()))
            .flatten();
        let next_revoked = prev_revoked;

        // 临界区内读取此刻最新 enable_mode，绝不覆盖并发停用操作。
        let mode = if preserve_mode {
            previous_entry
                .as_ref()
                .map(|p| p.mode)
                .unwrap_or(PluginEnableMode::Enabled)
        } else {
            PluginEnableMode::Enabled
        };

        // 目录切换前显式停机并确认全部未退出 JS Actor 与原生扩展句柄释放；超时或状态未知则中止替换、清理暂存，且在旧实例退出前禁止重启。
        let drain_guard = match self.stop_and_wait_plugin_runtime(&parsed.id, false).await {
            Ok(guard) => guard,
            Err(e) => {
                let _ = fs::remove_dir_all(&staging_dir);
                let msg = format!("插件停机确认失败，已中止目录替换并保留旧版插件: {e}");
                self.mark_record_inactive(&parsed.id, msg.clone());
                return Err(msg);
            }
        };

        // 切换目录前先将精确备份归属与恢复阶段（WAL）原子持久化至注册表；写失败立即中止，绝不进入目录改名。
        let mut wal_entry = previous_entry.as_ref().map(|prev| PendingRecoveryEntry {
            plugin_id: parsed.id.clone(),
            backup_dir: backup_dir.to_string_lossy().into_owned(),
            target_dir: target_dir.to_string_lossy().into_owned(),
            previous_entry: prev.clone(),
            previous_sources: None,
            reason: "插件目录原子切换进行中".to_string(),
            stage: RecoveryStage::PendingBackupRestore,
        });
        if let Some(wal) = &mut wal_entry {
            if let Err(wal_err) = self.try_mutate_meta_atomic(|meta| {
                wal.previous_sources = Some(self.source_plan(meta, &wal.previous_entry, false)?);
                meta.pending_recoveries.push(wal.clone());
                Ok(())
            }) {
                let _ = fs::remove_dir_all(&staging_dir);
                drop(drain_guard);
                if let Some(ref prev) = previous_entry {
                    if let Err(reload_err) = self.reload_previous_strict(prev).await {
                        return Err(format!("切换前持久化待恢复记录失败({wal_err})，且重载旧版失败: {reload_err}"));
                    }
                }
                return Err(format!("切换前持久化待恢复记录失败，已中止目录切换并保留旧版插件: {wal_err}"));
            }
        }

        if let Some(hook) = self.before_swap_hook.read().ok().and_then(|h| h.clone()) {
            hook(&parsed.id);
        }
        let had_backup = match swap_staging_dir_with_backup(&staging_dir, &target_dir, &backup_dir) {
            Ok(b) => b,
            Err(e) => {
                let _ = fs::remove_dir_all(&staging_dir);
                if backup_dir.exists() {
                    crate::runtime::native_addon_pool::quarantine_plugin(&parsed.id, e.clone());
                    self.mark_record_inactive(&parsed.id, e.clone());
                    drop(drain_guard);
                    return Err(e);
                }
                if wal_entry.is_some() {
                    if let Err(clear_err) = self.clear_pending_recovery_strict(&parsed.id) {
                        let msg = format!("{e}；且清除待恢复记录失败（已维持隔离）: {clear_err}");
                        crate::runtime::native_addon_pool::quarantine_plugin(&parsed.id, msg.clone());
                        drop(drain_guard);
                        return Err(msg);
                    }
                }
                drop(drain_guard);
                if let Some(ref prev) = previous_entry {
                    if let Err(reload_err) = self.reload_previous_strict(prev).await {
                        return Err(format!("{e}；且重载旧版插件失败: {reload_err}"));
                    }
                }
                return Err(e);
            }
        };

        let entry_meta = PluginMetadataEntry {
            id: parsed.id.clone(),
            format: parsed.format,
            mode,
            installed_at: now_ms(),
            sha256: pkg_sha,
            directory: target_dir.to_string_lossy().into_owned(),
            is_dev_folder: false,
            native_addon_approved: approval.is_some(),
            native_addon_approval: approval.clone(),
            native_addon_revoked: next_revoked,
            install_provenance: Some(provenance),
            native_publisher: publisher.map(str::to_owned),
        };
        if let Err(reg_err) = self.replace_meta_entry(&entry_meta) {
            if had_backup {
                if let (Some(prev), Some(ref wal)) = (previous_entry, wal_entry.as_ref()) {
                    if let Err(rb_err) = self.run_rollback_backup(&target_dir, &backup_dir) {
                        let msg = format!("写入新版本注册表失败且恢复备份失败（已保留备份并隔离）: {reg_err}; {rb_err}");
                        crate::runtime::native_addon_pool::quarantine_plugin(&parsed.id, msg.clone());
                        self.mark_record_inactive(&parsed.id, msg.clone());
                        drop(drain_guard);
                        return Err(msg);
                    }
                    // 旧目录已还原回目标目录，若此时无法清除/重提交注册表，记录 DirectoryRestoredPendingRegistry 并维持隔离。
                    if let Err(commit_err) = self.mutate_meta_atomic(|meta| {
                        meta.plugins.retain(|p| p.id != prev.id);
                        meta.plugins.push(prev.clone());
                        meta.pending_recoveries.retain(|r| r.plugin_id != parsed.id);
                    }) {
                        let msg = format!("写入新版注册表失败({reg_err})，旧目录已恢复但提交旧注册表失败（已进入待提交隔离态）: {commit_err}");
                        self.mark_recovery_directory_restored(wal, msg.clone());
                        self.mark_record_inactive(&parsed.id, msg.clone());
                        drop(drain_guard);
                        return Err(msg);
                    }
                    drop(drain_guard);
                    if let Err(reload_err) = self.reload_previous_strict(&prev).await {
                        return Err(format!("写入注册表失败({reg_err})，已回滚目录但旧版重载失败: {reload_err}"));
                    }
                    return Err(format!("写入新版本注册表失败，已回滚旧版插件: {reg_err}"));
                }
            }
            drop(drain_guard);
            return Err(reg_err);
        }
        if let Ok(mut map) = self.native_addon_approvals.write() {
            if let Some(ref rec) = approval {
                map.insert(parsed.id.clone(), rec.clone());
            } else {
                map.remove(&parsed.id);
            }
        }
        crate::runtime::native_addon_pool::clear_plugin_quarantine(&parsed.id);
        drop(drain_guard);

        // 热升级期间不清空已发布的音频 Blob，保障当前正在播放的音频流平稳过渡。
        let load_res = self
            .load_record_with_options(&entry_meta, false, !is_upgrade)
            .await;

        let activation_err = match &load_res {
            Ok(rec) if rec.mode != PluginEnableMode::Disabled && !rec.active => Some(
                rec.last_error
                    .clone()
                    .unwrap_or_else(|| "新版本插件激活失败".to_string()),
            ),
            Err(e) => Some(e.clone()),
            _ => None,
        };

        if let Some(reason) = activation_err {
            if had_backup {
                if let (Some(prev), Some(ref wal)) = (previous_entry, wal_entry.as_ref()) {
                    let rb_drain = match self.stop_and_wait_plugin_runtime(&parsed.id, false).await {
                        Ok(g) => g,
                        Err(stop_err) => {
                            let msg = format!(
                                "新版本激活失败且回滚停机失败（已保留备份并阻止新任务进入）: {reason}; {stop_err}"
                            );
                            crate::runtime::native_addon_pool::quarantine_plugin(&parsed.id, msg.clone());
                            self.mark_record_inactive(&parsed.id, msg.clone());
                            return Err(msg);
                        }
                    };
                    if let Err(rb_err) = self.run_rollback_backup(&target_dir, &backup_dir) {
                        let msg = format!(
                            "新版本激活失败且恢复旧版备份目录失败（已保留备份并阻止新任务进入）: {reason}; {rb_err}"
                        );
                        crate::runtime::native_addon_pool::quarantine_plugin(&parsed.id, msg.clone());
                        self.mark_record_inactive(&parsed.id, msg.clone());
                        drop(rb_drain);
                        return Err(msg);
                    }
                    // 仅当停机与磁盘备份恢复全部确认成功后，原子回写旧元数据并清除 WAL；写表失败则进入 DirectoryRestoredPendingRegistry 并维持隔离。
                    if let Err(reg_err) = self.mutate_meta_atomic(|meta| {
                        meta.plugins.retain(|p| p.id != prev.id);
                        meta.plugins.push(prev.clone());
                        meta.pending_recoveries.retain(|r| r.plugin_id != parsed.id);
                    }) {
                        let msg = format!("新版本激活失败，已恢复旧目录但写回旧注册表失败（已进入待提交隔离态）: {reason}; {reg_err}");
                        self.mark_recovery_directory_restored(wal, msg.clone());
                        self.mark_record_inactive(&parsed.id, msg.clone());
                        drop(rb_drain);
                        return Err(msg);
                    }
                    if let Ok(mut map) = self.native_addon_approvals.write() {
                        if let Some(ref rec) = prev.native_addon_approval {
                            map.insert(prev.id.clone(), rec.clone());
                        } else {
                            map.remove(&prev.id);
                        }
                    }
                    drop(rb_drain);
                    if let Err(reload_err) = self.reload_previous_strict(&prev).await {
                        return Err(format!("新版本激活失败，已回滚目录但旧版重载失败: {reason}; {reload_err}"));
                    }
                    return Err(format!("新版本激活失败，已回滚旧版插件: {reason}"));
                }
            }
            if wal_entry.is_some() {
                // 没有可回滚的目录时新版记录已经落盘，不能丢弃旧来源快照。
                let current = parsed.declared_sources.iter().map(|s| s.id.clone()).collect();
                self.commit_upgrade_sources(&parsed.id, &current)?;
                self.retry_retired_sources();
            }
            if had_backup {
                let _ = fs::remove_dir_all(&backup_dir);
            }
            return load_res;
        }

        // 新版本已激活成功：先原子清除 WAL 待恢复记录，确认提交后再删除旧备份目录；清除失败则立即停止实例、撤销来源、隔离并拒绝后续调用。
        if wal_entry.is_some() {
            let current = parsed.declared_sources.iter().map(|s| s.id.clone())
                .chain(load_res.iter().flat_map(|rec| rec.registered_sources.iter().map(|s| s.id.clone())))
                .collect();
            if let Err(clear_err) = self.commit_upgrade_sources(&parsed.id, &current) {
                let msg = format!("新版本已激活但清除待恢复记录失败（已停止实例、撤销来源、保留备份并维持隔离）: {clear_err}");
                crate::runtime::native_addon_pool::quarantine_plugin(&parsed.id, msg.clone());
                let _ = self.stop_and_wait_plugin_runtime(&parsed.id, false).await;
                self.mark_record_inactive(&parsed.id, msg.clone());
                return Err(msg);
            }
        }
        self.retry_retired_sources();
        if had_backup {
            let _ = fs::remove_dir_all(&backup_dir);
        }
        load_res
    }

    pub(super) async fn reload_previous_strict(&self, prev: &PluginMetadataEntry) -> Result<(), String> {
        let rec = self.load_record_with_options(prev, true, false).await?;
        if rec.mode != PluginEnableMode::Disabled && !rec.active {
            return Err(rec.last_error.unwrap_or_else(|| "旧版插件重载后未能激活".to_string()));
        }
        Ok(())
    }

    pub(super) fn replace_meta_entry(&self, entry: &PluginMetadataEntry) -> Result<(), String> {
        self.mutate_meta_atomic(|meta| {
            meta.plugins.retain(|p| p.id != entry.id);
            meta.plugins.push(entry.clone());
        })
    }
}
