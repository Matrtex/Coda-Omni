// 插件原子暂存安装与强制升级切换：按 plugin_id 生命周期锁串行化提交，目录切换前停机释放 JS Actor 与原生扩展句柄，失败自动回滚。

use super::PluginManager;
use crate::domain::models::{
    now_ms, parse_and_validate_manifest, InstalledPluginRecord, NativeAddonApproval,
    PendingRecoveryEntry, PluginEnableMode, PluginMetadataEntry,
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

    fn mark_record_inactive(&self, plugin_id: &str, reason: String) {
        if let Ok(mut recs) = self.records.write() {
            if let Some(rec) = recs.get_mut(plugin_id) {
                rec.active = false;
                rec.last_error = Some(reason);
            }
        }
    }

    /// 原子校验并安装/升级插件压缩包；任何校验或激活失败均 fail-closed 并回滚旧可用版本，切换前同步停机释放运行时句柄。
    pub(super) async fn install_checked_zip_atomic(
        &self,
        zip_bytes: &[u8],
        expected_sha256: Option<&str>,
        catalog: Option<(&str, Option<&str>)>,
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

        // 进入按 plugin_id 隔离的生命周期临界区：二次复核安装态、最新授权态、最新启停模式与版本单调性。
        let lock = self.plugin_lifecycle_lock(&parsed.id);
        let _lifecycle_guard = lock.lock().await;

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

        // 仅在临界区内最新记录仍为 native_addon_approved == true 且强校验包/二进制 SHA-256 时才顺延新三元组授权（待目录替换确认后再落内存）。
        let approval = if rebuild_native_approval
            && verified_pkg_sha
            && previous_entry.as_ref().is_some_and(|p| p.native_addon_approved)
        {
            binary_sha.as_deref().map(|bin_sha| NativeAddonApproval {
                plugin_id: parsed.id.clone(),
                package_sha256: pkg_sha.clone(),
                native_binary_sha256: bin_sha.to_string(),
            })
        } else {
            self.keep_native_approval(&parsed.id, &pkg_sha, binary_sha.as_deref())
        };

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
        if let Some(hook) = self.before_swap_hook.read().ok().and_then(|h| h.clone()) {
            hook(&parsed.id);
        }
        let had_backup = match swap_staging_dir_with_backup(&staging_dir, &target_dir, &backup_dir) {
            Ok(b) => b,
            Err(e) => {
                let _ = fs::remove_dir_all(&staging_dir);
                if backup_dir.exists() {
                    if let Some(prev) = previous_entry {
                        self.persist_pending_recovery(PendingRecoveryEntry {
                            plugin_id: parsed.id.clone(),
                            backup_dir: backup_dir.to_string_lossy().into_owned(),
                            target_dir: target_dir.to_string_lossy().into_owned(),
                            previous_entry: prev,
                            reason: e.clone(),
                        });
                    } else {
                        crate::runtime::native_addon_pool::quarantine_plugin(&parsed.id, e.clone());
                    }
                    self.mark_record_inactive(&parsed.id, e.clone());
                    drop(drain_guard);
                    return Err(e);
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
        };
        if let Err(reg_err) = self.replace_meta_entry(&entry_meta) {
            if had_backup {
                if let Some(prev) = previous_entry {
                    if let Err(rb_err) = self.run_rollback_backup(&target_dir, &backup_dir) {
                        let msg = format!("写入新版本注册表失败且恢复备份失败（已保留备份并隔离）: {reg_err}; {rb_err}");
                        self.persist_pending_recovery(PendingRecoveryEntry {
                            plugin_id: parsed.id.clone(),
                            backup_dir: backup_dir.to_string_lossy().into_owned(),
                            target_dir: target_dir.to_string_lossy().into_owned(),
                            previous_entry: prev,
                            reason: msg.clone(),
                        });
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
                if let Some(prev) = previous_entry {
                    let rb_drain = match self.stop_and_wait_plugin_runtime(&parsed.id, false).await {
                        Ok(g) => g,
                        Err(stop_err) => {
                            let msg = format!(
                                "新版本激活失败且回滚停机失败（已保留备份并阻止新任务进入）: {reason}; {stop_err}"
                            );
                            self.persist_pending_recovery(PendingRecoveryEntry {
                                plugin_id: parsed.id.clone(),
                                backup_dir: backup_dir.to_string_lossy().into_owned(),
                                target_dir: target_dir.to_string_lossy().into_owned(),
                                previous_entry: prev,
                                reason: msg.clone(),
                            });
                            self.mark_record_inactive(&parsed.id, msg.clone());
                            return Err(msg);
                        }
                    };
                    if let Err(rb_err) = self.run_rollback_backup(&target_dir, &backup_dir) {
                        let msg = format!(
                            "新版本激活失败且恢复旧版备份目录失败（已保留备份并阻止新任务进入）: {reason}; {rb_err}"
                        );
                        self.persist_pending_recovery(PendingRecoveryEntry {
                            plugin_id: parsed.id.clone(),
                            backup_dir: backup_dir.to_string_lossy().into_owned(),
                            target_dir: target_dir.to_string_lossy().into_owned(),
                            previous_entry: prev,
                            reason: msg.clone(),
                        });
                        self.mark_record_inactive(&parsed.id, msg.clone());
                        drop(rb_drain);
                        return Err(msg);
                    }
                    // 仅当停机与磁盘备份恢复全部确认成功后，才原子落盘回写旧元数据与旧三元组授权。
                    if let Err(reg_err) = self.replace_meta_entry(&prev) {
                        let msg = format!("新版本激活失败，已恢复旧目录但写回旧注册表失败: {reason}; {reg_err}");
                        crate::runtime::native_addon_pool::quarantine_plugin(&parsed.id, msg.clone());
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
            if had_backup {
                let _ = fs::remove_dir_all(&backup_dir);
            }
            return load_res;
        }

        if had_backup {
            let _ = fs::remove_dir_all(&backup_dir);
        }
        load_res
    }

    async fn reload_previous_strict(&self, prev: &PluginMetadataEntry) -> Result<(), String> {
        let rec = self.load_record_with_options(prev, true, false).await?;
        if rec.mode != PluginEnableMode::Disabled && !rec.active {
            return Err(rec.last_error.unwrap_or_else(|| "旧版插件重载后未能激活".to_string()));
        }
        Ok(())
    }

    pub async fn set_plugin_mode(
        &self,
        plugin_id: &str,
        mode: PluginEnableMode,
    ) -> Result<InstalledPluginRecord, String> {
        let lock = self.plugin_lifecycle_lock(plugin_id);
        let _guard = lock.lock().await;
        let existing = self
            .meta
            .read()
            .map_err(|_| "锁失败".to_string())?
            .plugins
            .iter()
            .find(|p| p.id == plugin_id)
            .cloned()
            .ok_or_else(|| format!("插件不存在: {plugin_id}"))?;
        if mode == PluginEnableMode::Disabled {
            let _drain = self.stop_and_wait_plugin_runtime(plugin_id, false).await?;
            self.mutate_meta_atomic(|meta| {
                if let Some(item) = meta.plugins.iter_mut().find(|p| p.id == plugin_id) {
                    item.mode = PluginEnableMode::Disabled;
                }
            })?;
            self.media_blobs.purge_plugin(plugin_id);
            if let Ok(mut recs) = self.records.write() {
                if let Some(rec) = recs.get_mut(plugin_id) {
                    rec.mode = PluginEnableMode::Disabled;
                    rec.active = false;
                    return Ok(rec.clone());
                }
            }
            let mut next_entry = existing;
            next_entry.mode = PluginEnableMode::Disabled;
            return self.load_plugin_from_entry(&next_entry).await;
        }
        if self.actors.read().ok().is_some_and(|m| m.contains_key(plugin_id)) {
            let drain = self.stop_and_wait_plugin_runtime(plugin_id, false).await?;
            drop(drain);
        } else {
            self.ensure_plugin_can_start(plugin_id)?;
        }
        let mut next_entry = existing;
        next_entry.mode = mode;
        self.mutate_meta_atomic(|meta| {
            if let Some(item) = meta.plugins.iter_mut().find(|p| p.id == plugin_id) {
                item.mode = mode;
            }
        })?;
        self.load_plugin_from_entry(&next_entry).await
    }

    pub async fn set_native_addon_approved_async(
        &self,
        id_or_source: &str,
        approved: bool,
    ) -> Result<InstalledPluginRecord, String> {
        let plugin_id = self
            .find_plugin_id_by_source(id_or_source)
            .unwrap_or_else(|| id_or_source.to_string());
        let lock = self.plugin_lifecycle_lock(&plugin_id);
        let _guard = lock.lock().await;
        self.set_native_addon_approved(&plugin_id, approved)
    }

    /// 唯一公开卸载入口：按 plugin_id 生命周期互斥锁串行化停机确认、探测区分 NotFound/I/O 错误、磁盘删除与原子落盘提交。
    pub async fn uninstall_plugin(&self, plugin_id: &str) -> Result<(), String> {
        let lock = self.plugin_lifecycle_lock(plugin_id);
        let _guard = lock.lock().await;
        let entry = self
            .meta
            .read()
            .ok()
            .and_then(|m| m.plugins.iter().find(|p| p.id == plugin_id).cloned());
        let Some(entry) = entry else {
            return Ok(());
        };
        let drain = self.stop_and_wait_plugin_runtime(plugin_id, false).await?;
        if !entry.is_dev_folder {
            let p = Path::new(&entry.directory);
            match fs::symlink_metadata(p) {
                Ok(_) => match fs::remove_dir_all(p) {
                    Ok(()) => {}
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                    Err(e) => {
                        let msg = format!("删除插件目录失败（已阻止新任务进入并保留记录）: {e}");
                        crate::runtime::native_addon_pool::quarantine_plugin(plugin_id, msg.clone());
                        return Err(msg);
                    }
                },
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => {
                    let msg = format!("探测插件目录失败（已阻止新任务进入并保留记录）: {e}");
                    crate::runtime::native_addon_pool::quarantine_plugin(plugin_id, msg.clone());
                    return Err(msg);
                }
            }
        }
        self.uninstall_plugin_commit_metadata(plugin_id)?;
        self.media_blobs.purge_plugin(plugin_id);
        crate::runtime::native_addon_pool::clear_plugin_quarantine(plugin_id);
        drop(drain);
        Ok(())
    }

    fn uninstall_plugin_commit_metadata(&self, plugin_id: &str) -> Result<(), String> {
        match fs::remove_file(self.registration_path(plugin_id)) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(format!("删除插件注册缓存失败: {e}")),
        }
        self.mutate_meta_atomic(|meta| {
            meta.plugins.retain(|p| p.id != plugin_id);
            meta.pending_recoveries.retain(|r| r.plugin_id != plugin_id);
        })?;
        if let Ok(mut recs) = self.records.write() {
            recs.remove(plugin_id);
        }
        if let Ok(mut set) = self.native_addon_approvals.write() {
            set.remove(plugin_id);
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
