// 插件启停模式切换、原生扩展授权开关与严格磁盘确认卸载操作，统一走按 plugin_id 隔离的生命周期互斥锁。

use super::PluginManager;
use crate::domain::models::{InstalledPluginRecord, PluginEnableMode};
use std::fs;
use std::path::Path;

impl PluginManager {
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
                // 同步更新该插件待恢复 WAL 中的旧版目标模式，避免重启恢复旧目录后重新启用用户已停用的插件。
                for pending in meta.pending_recoveries.iter_mut().filter(|r| r.plugin_id == plugin_id) {
                    pending.previous_entry.mode = PluginEnableMode::Disabled;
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
        if self.is_plugin_pending_recovery(plugin_id) {
            return Err(format!("插件 {plugin_id} 处于待恢复保护态，禁止重新启用，请先完成恢复"));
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

    /// 唯一公开卸载入口：按 plugin_id 生命周期互斥锁串行化停机确认、暂存移出目录（核验无句柄占用）、原子落盘提交与失败完整回滚。
    pub async fn uninstall_plugin(&self, plugin_id: &str) -> Result<(), String> {
        let lock = self.plugin_lifecycle_lock(plugin_id);
        let _guard = lock.lock().await;
        self.ensure_registry_writable()?;
        let entry = self
            .meta
            .read()
            .ok()
            .and_then(|m| m.plugins.iter().find(|p| p.id == plugin_id).cloned());
        let Some(entry) = entry else {
            return Ok(());
        };
        let drain = self.stop_and_wait_plugin_runtime(plugin_id, false).await?;
        let mut staged_trash: Option<(std::path::PathBuf, std::path::PathBuf)> = None;
        if !entry.is_dev_folder {
            let p = Path::new(&entry.directory);
            match fs::symlink_metadata(p) {
                Ok(_) => {
                    let trash = self
                        .plugins_dir
                        .join(format!(".uninstall-{}-{}", plugin_id, uuid::Uuid::new_v4()));
                    match fs::rename(p, &trash) {
                        Ok(()) => staged_trash = Some((p.to_path_buf(), trash)),
                        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                        Err(e) => {
                            let msg = format!("删除插件目录失败（已阻止新任务进入并保留记录）: {e}");
                            crate::runtime::native_addon_pool::quarantine_plugin(plugin_id, msg.clone());
                            return Err(msg);
                        }
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => {
                    let msg = format!("探测插件目录失败（已阻止新任务进入并保留记录）: {e}");
                    crate::runtime::native_addon_pool::quarantine_plugin(plugin_id, msg.clone());
                    return Err(msg);
                }
            }
        }
        let pending_backups: Vec<String> = self
            .meta
            .read()
            .ok()
            .map(|m| {
                m.pending_recoveries
                    .iter()
                    .filter(|r| r.plugin_id == plugin_id)
                    .map(|r| r.backup_dir.clone())
                    .collect()
            })
            .unwrap_or_default();
        if let Err(commit_err) = self.uninstall_plugin_commit_metadata(plugin_id) {
            if let Some((orig, trash)) = staged_trash {
                let _ = fs::rename(&trash, &orig);
            }
            drop(drain);
            if !self.is_plugin_pending_recovery(plugin_id)
                && crate::runtime::native_addon_pool::plugin_quarantine_reason(plugin_id).is_none()
            {
                let _ = self.load_record_with_options(&entry, true, false).await;
            }
            return Err(commit_err);
        }
        if let Some((_, trash)) = staged_trash {
            let _ = fs::remove_dir_all(&trash);
        }
        for b in pending_backups {
            let _ = fs::remove_dir_all(b);
        }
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
}
