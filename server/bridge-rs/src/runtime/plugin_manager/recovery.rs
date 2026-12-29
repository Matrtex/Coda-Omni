// 插件回滚待恢复记录持久化与启动恢复协调器：重启时优先恢复或继续隔离，仅清理确认无须恢复的暂存与冗余备份。

use super::PluginManager;
use crate::domain::models::PendingRecoveryEntry;
use std::collections::HashSet;
use std::fs;
use std::path::Path;

impl PluginManager {
    /// 持久化待恢复/隔离条目至注册表，确保进程重启后仍保留旧版备份并延续隔离守卫。
    pub(super) fn persist_pending_recovery(&self, entry: PendingRecoveryEntry) {
        crate::runtime::native_addon_pool::quarantine_plugin(&entry.plugin_id, entry.reason.clone());
        let _ = self.mutate_meta_atomic(|meta| {
            meta.pending_recoveries.retain(|r| r.plugin_id != entry.plugin_id);
            meta.pending_recoveries.push(entry.clone());
        });
    }

    pub(super) fn is_plugin_pending_recovery(&self, plugin_id: &str) -> bool {
        self.meta
            .read()
            .ok()
            .is_some_and(|m| m.pending_recoveries.iter().any(|r| r.plugin_id == plugin_id))
    }

    /// 启动时先处理所有待恢复条目（成功则恢复旧版并解除隔离，失败则保留备份并继续隔离），再只清理确认无须恢复的目录。
    pub(crate) fn reconcile_pending_recoveries_and_cleanup(&self) {
        let pending = self
            .meta
            .read()
            .map(|m| m.pending_recoveries.clone())
            .unwrap_or_default();

        for item in pending {
            let target = Path::new(&item.target_dir);
            let backup = Path::new(&item.backup_dir);
            match self.run_rollback_backup(target, backup) {
                Ok(()) => {
                    let prev = item.previous_entry.clone();
                    let pid = item.plugin_id.clone();
                    let commit_res = self.mutate_meta_atomic(|meta| {
                        meta.plugins.retain(|p| p.id != prev.id);
                        meta.plugins.push(prev.clone());
                        meta.pending_recoveries.retain(|r| r.plugin_id != pid);
                    });
                    if let Err(e) = commit_res {
                        let reason = format!("启动恢复旧版目录后写入注册表失败，继续保持隔离: {e}");
                        crate::runtime::native_addon_pool::quarantine_plugin(&pid, reason);
                    } else {
                        if let Ok(mut map) = self.native_addon_approvals.write() {
                            if let Some(ref rec) = prev.native_addon_approval {
                                map.insert(prev.id.clone(), rec.clone());
                            } else {
                                map.remove(&prev.id);
                            }
                        }
                        crate::runtime::native_addon_pool::clear_plugin_quarantine(&pid);
                    }
                }
                Err(rb_err) => {
                    let reason = format!(
                        "启动尝试恢复旧版备份失败，继续保持隔离并保留备份: {} ({rb_err})",
                        item.reason
                    );
                    crate::runtime::native_addon_pool::quarantine_plugin(&item.plugin_id, reason);
                }
            }
        }

        // 仅清理 .staging-* 以及确认不再需要的 .backup-* 目录；凡待恢复或目标目录缺失/损坏的备份一律保留。
        let protected_backups: HashSet<String> = self
            .meta
            .read()
            .map(|m| {
                m.pending_recoveries
                    .iter()
                    .filter_map(|r| Path::new(&r.backup_dir).file_name().map(|n| n.to_string_lossy().into_owned()))
                    .collect()
            })
            .unwrap_or_default();
        let healthy_plugin_ids: HashSet<String> = self
            .meta
            .read()
            .map(|m| {
                m.plugins
                    .iter()
                    .filter(|p| {
                        !m.pending_recoveries.iter().any(|r| r.plugin_id == p.id)
                            && crate::runtime::native_addon_pool::plugin_quarantine_reason(&p.id).is_none()
                            && Path::new(&p.directory).join("plugin.json").is_file()
                    })
                    .map(|p| p.id.clone())
                    .collect()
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
            } else if let Some(rest) = s.strip_prefix(".backup-") {
                if protected_backups.contains(s.as_ref()) {
                    continue;
                }
                // 仅当该备份对应的插件在注册表中已有完整可用的 target/plugin.json 且未处于待恢复/隔离态时才允许清理。
                let owner_is_healthy = healthy_plugin_ids
                    .iter()
                    .any(|pid| rest.starts_with(&format!("{pid}-")));
                if owner_is_healthy {
                    let _ = fs::remove_dir_all(&p);
                }
            }
        }
    }
}
