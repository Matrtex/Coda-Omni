// 插件回滚待恢复记录（WAL）与启动恢复协调器：按阶段恢复备份或重提交注册表，并仅按精确归属与已提交摘要清理备份。

use super::PluginManager;
use crate::domain::models::{PendingRecoveryEntry, PluginMetadataFile, RecoveryStage};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::Write;
use std::path::Path;

/// 从 `.backup-<plugin_id>-<uuid>` 精确解析归属 plugin_id，避免相近前缀（如 foo 与 foo-bar）误归属。
pub(super) fn parse_backup_owner(dir_name: &str) -> Option<&str> {
    let rest = dir_name.strip_prefix(".backup-")?;
    if rest.len() <= 37 {
        return None;
    }
    let split_idx = rest.len() - 37;
    if rest.as_bytes().get(split_idx) != Some(&b'-') {
        return None;
    }
    let uuid_part = &rest[split_idx + 1..];
    if uuid::Uuid::parse_str(uuid_part).is_err() {
        return None;
    }
    let owner = &rest[..split_idx];
    (!owner.is_empty()).then_some(owner)
}

impl PluginManager {
    pub(super) fn read_registry_from_disk(meta_path: &Path) -> (PluginMetadataFile, Option<String>) {
        match fs::read_to_string(meta_path) {
            Ok(raw) => match serde_json::from_str::<PluginMetadataFile>(&raw) {
                Ok(parsed) => (parsed, None),
                Err(e) => (
                    PluginMetadataFile::default(),
                    Some(format!("解析插件注册表失败，已进入只读保护态: {e}")),
                ),
            },
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                (PluginMetadataFile::default(), None)
            }
            Err(e) => (
                PluginMetadataFile::default(),
                Some(format!("读取插件注册表失败，已进入只读保护态: {e}")),
            ),
        }
    }

    pub(super) fn ensure_registry_writable(&self) -> Result<(), String> {
        if let Ok(guard) = self.registry_load_error.read() {
            if let Some(ref reason) = *guard {
                return Err(format!("插件注册表处于启动只读保护态，禁止变更或覆写直至成功重读: {reason}"));
            }
        }
        Ok(())
    }

    pub(super) fn is_registry_read_only(&self) -> bool {
        self.registry_load_error
            .read()
            .ok()
            .is_some_and(|g| g.is_some())
    }

    pub(super) fn write_registry_atomic(&self, snapshot: &PluginMetadataFile) -> Result<(), String> {
        self.ensure_registry_writable()?;
        if let Some(hook) = self.registry_write_hook.read().ok().and_then(|h| h.clone()) {
            hook(snapshot)?;
        }
        let text = serde_json::to_string_pretty(snapshot)
            .map_err(|e| format!("序列化插件注册表失败: {e}"))?;
        let parent = self.meta_path.parent().unwrap_or_else(|| Path::new("."));
        let tmp = parent.join(format!(".plugins-registry-{}.tmp", uuid::Uuid::new_v4()));
        let write_res = (|| -> std::io::Result<()> {
            let mut file = fs::File::create(&tmp)?;
            file.write_all(text.as_bytes())?;
            file.sync_all()
        })();
        if let Err(e) = write_res.and_then(|_| fs::rename(&tmp, &self.meta_path)) {
            let _ = fs::remove_file(&tmp);
            return Err(format!("原子落盘插件注册表失败: {e}"));
        }
        Ok(())
    }

    /// 先校验未处于只读保护态，再在副本变更并原子落盘，确认写盘成功后再提交内存注册表状态，绝不吞错。
    pub(super) fn mutate_meta_atomic<F>(&self, mutate: F) -> Result<(), String>
    where
        F: FnOnce(&mut PluginMetadataFile),
    {
        self.try_mutate_meta_atomic(|meta| { mutate(meta); Ok(()) })
    }

    pub(super) fn try_mutate_meta_atomic(
        &self, mutate: impl FnOnce(&mut PluginMetadataFile) -> Result<(), String>,
    ) -> Result<(), String> {
        self.ensure_registry_writable()?;
        let mut meta = self.meta.write().map_err(|_| "插件注册表锁失败".to_string())?;
        let mut next = meta.clone();
        mutate(&mut next)?;
        self.write_registry_atomic(&next)?;
        *meta = next;
        Ok(())
    }

    /// 切换前严格原子持久化待恢复记录；落盘失败直接返回 Err，绝不吞错。
    pub(super) fn persist_pending_recovery_strict(
        &self,
        entry: PendingRecoveryEntry,
    ) -> Result<(), String> {
        self.mutate_meta_atomic(|meta| {
            meta.pending_recoveries
                .retain(|r| r.plugin_id != entry.plugin_id);
            meta.pending_recoveries.push(entry.clone());
        })
    }

    /// 标记指定待恢复记录进入「目录已恢复、注册表待提交」阶段（尽力落盘，同时更新内存阶段并维持隔离）。
    pub(super) fn mark_recovery_directory_restored(
        &self,
        entry: &PendingRecoveryEntry,
        reason: String,
    ) {
        let mut updated = entry.clone();
        updated.stage = RecoveryStage::DirectoryRestoredPendingRegistry;
        updated.reason = reason.clone();
        crate::runtime::native_addon_pool::quarantine_plugin(&updated.plugin_id, reason);
        if self.persist_pending_recovery_strict(updated.clone()).is_err() {
            if let Ok(mut meta) = self.meta.write() {
                meta.pending_recoveries
                    .retain(|r| r.plugin_id != updated.plugin_id);
                meta.pending_recoveries.push(updated);
            }
        }
    }

    pub(super) fn clear_pending_recovery_strict(&self, plugin_id: &str) -> Result<(), String> {
        self.mutate_meta_atomic(|meta| {
            meta.pending_recoveries
                .retain(|r| r.plugin_id != plugin_id);
        })
    }

    pub(super) fn is_plugin_pending_recovery(&self, plugin_id: &str) -> bool {
        self.meta
            .read()
            .ok()
            .is_some_and(|m| m.pending_uninstalls.contains_key(plugin_id) || m.pending_recoveries.iter().any(|r| r.plugin_id == plugin_id))
    }

    /// 对单条待恢复记录执行恢复：支持 PendingBackupRestore（先恢复备份）与 DirectoryRestoredPendingRegistry（核验旧版摘要后重提交注册表）。
    fn recover_single_pending_entry(&self, item: &PendingRecoveryEntry) -> Result<(), String> {
        let target = Path::new(&item.target_dir);
        let backup = Path::new(&item.backup_dir);
        let prev = item.previous_entry.clone();
        let pid = item.plugin_id.clone();

        let dir_already_restored = item.stage == RecoveryStage::DirectoryRestoredPendingRegistry
            || (!backup.exists()
                && target.is_dir()
                && crate::runtime::native_addon::compute_disk_package_sha256(target)
                    .ok()
                    .is_some_and(|sha| sha.eq_ignore_ascii_case(&prev.sha256)));

        if dir_already_restored {
            let actual_sha = crate::runtime::native_addon::compute_disk_package_sha256(target)
                .map_err(|e| format!("核验已恢复旧版目录摘要失败: {e}"))?;
            if !actual_sha.eq_ignore_ascii_case(&prev.sha256) {
                return Err(format!(
                    "目标目录摘要（{actual_sha}）与待恢复旧版摘要（{}）不匹配，继续保持隔离",
                    prev.sha256
                ));
            }
        } else {
            self.run_rollback_backup(target, backup)?;
            let actual_sha = crate::runtime::native_addon::compute_disk_package_sha256(target)
                .map_err(|e| format!("备份恢复后核验旧版目录摘要失败: {e}"))?;
            if !actual_sha.eq_ignore_ascii_case(&prev.sha256) {
                return Err(format!(
                    "恢复后目录摘要（{actual_sha}）与旧版摘要（{}）不匹配，继续保持隔离",
                    prev.sha256
                ));
            }
        }

        // 目录已确认恢复为旧版，尝试原子提交旧版注册表并清除待恢复条目；若写表失败则进入 DirectoryRestoredPendingRegistry 并维持隔离。
        if let Err(reg_err) = self.mutate_meta_atomic(|meta| {
            meta.plugins.retain(|p| p.id != prev.id);
            meta.plugins.push(prev.clone());
            meta.pending_recoveries.retain(|r| r.plugin_id != pid);
        }) {
            let msg = format!("旧版目录已恢复，但原子提交注册表失败（待下次核验摘要重提交）: {reg_err}");
            self.mark_recovery_directory_restored(item, msg.clone());
            return Err(msg);
        }

        if let Ok(mut map) = self.native_addon_approvals.write() {
            if let Some(ref rec) = prev.native_addon_approval {
                map.insert(prev.id.clone(), rec.clone());
            } else {
                map.remove(&prev.id);
            }
        }
        crate::runtime::native_addon_pool::clear_plugin_quarantine(&pid);
        Ok(())
    }

    /// 启动时先处理所有待恢复条目，再仅按精确 plugin_id 归属与已确认已提交的磁盘摘要清理冗余备份。
    pub(crate) async fn reconcile_pending_recoveries_and_cleanup(&self) {
        if self.is_registry_read_only() {
            return;
        }
        self.retry_retired_sources();
        let intents = self.meta.read().map(|m| m.pending_uninstalls.clone()).unwrap_or_default();
        for (id, name) in &intents {
            let lock = self.plugin_lifecycle_lock(id);
            let _guard = lock.lock().await;
            if self.meta.read().ok().and_then(|m| m.pending_uninstalls.get(id).cloned()).as_ref() != Some(name) {
                continue;
            }
            if let Err(e) = self.resolve_uninstall(id, name) {
                crate::runtime::native_addon_pool::quarantine_plugin(id, e);
            }
        }
        let pending = self
            .meta
            .read()
            .map(|m| m.pending_recoveries.clone())
            .unwrap_or_default();

        for item in pending {
            if self.meta.read().map_or(true, |m| m.pending_uninstalls.contains_key(&item.plugin_id)) {
                continue;
            }
            if let Err(err) = self.recover_single_pending_entry(&item) {
                let reason = format!("启动恢复未完成，继续保持隔离与备份: {err}");
                crate::runtime::native_addon_pool::quarantine_plugin(&item.plugin_id, reason);
            }
        }

        let (protected_backups, pending_ids, committed_shas): (
            HashSet<String>,
            HashSet<String>,
            HashMap<String, (String, String)>,
        ) = self
            .meta
            .read()
            .map(|m| {
                let b_names = m
                    .pending_recoveries
                    .iter()
                    .filter_map(|r| {
                        Path::new(&r.backup_dir)
                            .file_name()
                            .map(|n| n.to_string_lossy().into_owned())
                    })
                    .collect();
                let p_ids = m
                    .pending_recoveries
                    .iter()
                    .map(|r| r.plugin_id.clone())
                    .collect();
                let c_map = m
                    .plugins
                    .iter()
                    .map(|p| (p.id.clone(), (p.directory.clone(), p.sha256.clone())))
                    .collect();
                (b_names, p_ids, c_map)
            })
            .unwrap_or_default();

        let Ok(rd) = fs::read_dir(&self.plugins_dir) else {
            return;
        };
        for item in rd.flatten() {
            let name = item.file_name();
            let s = name.to_string_lossy();
            let p = item.path();
            if !p.is_dir() {
                continue;
            }
            if s.starts_with(".staging-") {
                let _ = fs::remove_dir_all(&p);
            } else if s.starts_with(".backup-") {
                if protected_backups.contains(s.as_ref()) {
                    continue;
                }
                let Some(owner) = parse_backup_owner(&s) else {
                    continue;
                };
                if pending_ids.contains(owner)
                    || crate::runtime::native_addon_pool::plugin_quarantine_reason(owner).is_some()
                {
                    continue;
                }
                // 仅当精确归属插件已存在已提交注册表记录、且磁盘目标目录实算摘要与注册表一致时才回收冗余备份。
                let committed_ok = committed_shas.get(owner).is_some_and(|(dir, sha)| {
                    crate::runtime::native_addon::compute_disk_package_sha256(Path::new(dir))
                        .ok()
                        .is_some_and(|actual| actual.eq_ignore_ascii_case(sha))
                });
                if committed_ok {
                    let _ = fs::remove_dir_all(&p);
                }
            }
        }
    }
}
