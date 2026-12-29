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
        let pending = self.meta.read().map_err(|_| "注册表锁失败")?.pending_uninstalls.get(plugin_id).cloned();
        if let Some(name) = pending {
            self.resolve_uninstall(plugin_id, &name)?;
        }
        let entry = self.meta.read().map_err(|_| "注册表锁失败")?.plugins.iter()
            .find(|p| p.id == plugin_id).cloned();
        let Some(entry) = entry else { return Ok(()) };
        let name = format!(".uninstall-{plugin_id}-{}", uuid::Uuid::new_v4());
        let trash = self.plugins_dir.join(&name);
        // 先落盘意图；插件记录是否仍存在是唯一提交标记。
        self.mutate_meta_atomic(|m| {
            m.pending_uninstalls.insert(plugin_id.to_string(), name.clone());
        })?;
        let drain = match self.stop_and_wait_plugin_runtime(plugin_id, false).await {
            Ok(drain) => drain,
            Err(e) => {
                self.finish_uninstall_intent(plugin_id)?;
                return Err(e);
            }
        };
        let original = Path::new(&entry.directory);
        let backups = self.meta.read().map_err(|_| "注册表锁失败")?.pending_recoveries.iter()
            .filter(|r| r.plugin_id == plugin_id).map(|r| r.backup_dir.clone()).collect::<Vec<_>>();
        let result = (|| -> Result<(), String> {
            if !entry.is_dev_folder {
                match fs::symlink_metadata(original) {
                    Ok(_) => fs::rename(original, &trash).map_err(|e| format!("删除插件目录失败: {e}"))?,
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                    Err(e) => return Err(format!("探测插件目录失败: {e}")),
                }
            }
            self.mutate_meta_atomic(|meta| {
                meta.plugins.retain(|p| p.id != plugin_id);
                meta.pending_recoveries.retain(|r| r.plugin_id != plugin_id);
            })
        })();
        if let Err(e) = result {
            if let Err(restore) = self.resolve_uninstall(plugin_id, &name) {
                let msg = format!("{e}，恢复失败，保留卸载副本并隔离: {restore}");
                crate::runtime::native_addon_pool::quarantine_plugin(plugin_id, msg.clone());
                self.mark_record_inactive(plugin_id, msg.clone());
                return Err(msg);
            }
            drop(drain);
            if e.starts_with("删除插件目录失败") || e.starts_with("探测插件目录失败") {
                crate::runtime::native_addon_pool::quarantine_plugin(plugin_id, e.clone());
                self.mark_record_inactive(plugin_id, e.clone());
            } else if !self.is_plugin_pending_recovery(plugin_id) {
                self.reload_previous_strict(&entry).await?;
            }
            return Err(e);
        }
        if let Ok(mut recs) = self.records.write() {
            recs.remove(plugin_id);
        }
        if let Ok(mut set) = self.native_addon_approvals.write() {
            set.remove(plugin_id);
        }
        self.media_blobs.purge_plugin(plugin_id);
        for path in backups {
            if Path::new(&path).parent() == Some(self.plugins_dir.as_path()) {
                let _ = fs::remove_dir_all(path);
            }
        }
        self.resolve_uninstall(plugin_id, &name)?;
        drop(drain);
        Ok(())
    }

    fn finish_uninstall_intent(&self, id: &str) -> Result<(), String> {
        self.mutate_meta_atomic(|m| { m.pending_uninstalls.remove(id); })
    }

    pub(super) fn resolve_uninstall(&self, id: &str, name: &str) -> Result<(), String> {
        let suffix = name.strip_prefix(&format!(".uninstall-{id}-")).ok_or("卸载目录标记不匹配")?;
        if uuid::Uuid::parse_str(suffix).is_err() || Path::new(name).components().count() != 1 {
            return Err("卸载目录无效".into());
        }
        let trash = self.plugins_dir.join(name);
        let saved = self.meta.read().map_err(|_| "注册表锁失败")?.plugins.iter().find(|p| p.id == id).cloned();
        if let Some(old) = saved {
            if !old.is_dev_folder && trash.try_exists().map_err(|e| e.to_string())? {
                let original = Path::new(&old.directory);
                if original.try_exists().map_err(|e| e.to_string())? {
                    return Err("目标目录已存在，保留两份数据等待恢复".into());
                }
                fs::rename(&trash, original).map_err(|e| format!("还原插件目录失败: {e}"))?;
            } else if !old.is_dev_folder && !Path::new(&old.directory).is_dir() {
                return Err("插件目录与卸载副本均不可用，保留恢复记录".into());
            }
        } else {
            // 只有注册表已提交删除，才允许清理注册缓存与移出的目录。
            for result in [fs::remove_file(self.registration_path(id)), fs::remove_dir_all(trash)] {
                if let Err(e) = result {
                    if e.kind() != std::io::ErrorKind::NotFound {
                        return Err(format!("卸载已提交，清理待重试: {e}"));
                    }
                }
            }
        }
        self.finish_uninstall_intent(id)?;
        crate::runtime::native_addon_pool::clear_plugin_quarantine(id);
        Ok(())
    }
}
