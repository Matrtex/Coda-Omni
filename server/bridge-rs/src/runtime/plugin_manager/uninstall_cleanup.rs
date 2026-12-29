// 卸载意图同时保存会话来源与旧包清单，正常提交和重启恢复共用同一条幂等清理路径。
use super::{parse_and_validate_manifest, PluginManager, PluginMetadataEntry, PluginMetadataFile};
use crate::domain::UninstallCleanup;
use serde_json::Value;
use std::{collections::BTreeSet, fs, path::Path};

fn manifest_sources(path: &Path, id: &str, sources: &mut BTreeSet<String>) {
    if let Some(parsed) = fs::read(path.join("plugin.json"))
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .and_then(|raw| parse_and_validate_manifest(raw).ok())
        .filter(|parsed| parsed.id == id)
    {
        sources.extend(parsed.declared_sources.into_iter().map(|source| source.id));
    }
}

impl PluginManager {
    pub(crate) fn has_uninstall_target(&self, id: &str) -> bool {
        self.meta.read().is_ok_and(|m| {
            m.pending_uninstalls.contains_key(id) || m.plugins.iter().any(|p| p.id == id)
        })
    }

    fn source_ids(
        &self,
        meta: &PluginMetadataFile,
        entry: &PluginMetadataEntry,
    ) -> Result<BTreeSet<String>, String> {
        let id = &entry.id;
        let mut ids = BTreeSet::new();
        if let Some(record) = self.records.read().map_err(|_| "插件记录锁失败")?.get(id) {
            ids.extend(record.registered_sources.iter().map(|s| s.id.clone()));
            if let Some(items) = record.manifest["sources"].as_array() {
                ids.extend(
                    items
                        .iter()
                        .filter_map(|s| s["id"].as_str().map(str::to_owned)),
                );
            }
        }
        // 冷恢复先于宿主激活，声明来源与匹配当前包的动态注册缓存均须复核。
        manifest_sources(Path::new(&entry.directory), id, &mut ids);
        if let Some(reg) = fs::read(self.registration_path(id))
            .ok()
            .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
            .filter(|reg| reg["package"] == entry.sha256)
        {
            if let Some(items) = reg["sources"].as_array() {
                ids.extend(
                    items
                        .iter()
                        .filter_map(|s| s["id"].as_str().map(str::to_owned)),
                );
            }
        }
        for item in meta
            .pending_recoveries
            .iter()
            .filter(|r| &r.plugin_id == id)
        {
            manifest_sources(Path::new(&item.backup_dir), id, &mut ids);
        }
        if let Some(name) = meta.pending_uninstalls.get(id) {
            if let Some(plan) = meta.uninstall_cleanup.get(id) {
                ids.extend(plan.sources.iter().cloned());
            } else if Path::new(name).components().count() == 1 {
                manifest_sources(&self.plugins_dir.join(name), id, &mut ids);
            }
        }
        Ok(ids)
    }

    pub(super) fn uninstall_plan(
        &self,
        entry: &PluginMetadataEntry,
    ) -> Result<UninstallCleanup, String> {
        let meta = self.meta.read().map_err(|_| "注册表锁失败")?;
        let mut sources = self.source_ids(&meta, entry)?;
        sources.insert(entry.id.clone());
        let backups = meta
            .pending_recoveries
            .iter()
            .filter(|r| r.plugin_id == entry.id)
            .map(|r| r.backup_dir.clone())
            .collect();
        Ok(UninstallCleanup { sources, backups })
    }

    pub(super) fn cleanup_uninstalled(&self, id: &str, trash: &Path) -> Result<(), String> {
        let meta = self.meta.read().map_err(|_| "注册表锁失败")?;
        let mut plan = meta.uninstall_cleanup.get(id).cloned().unwrap_or_else(|| {
            let mut sources = BTreeSet::from([id.to_owned()]);
            manifest_sources(trash, id, &mut sources);
            UninstallCleanup {
                sources,
                backups: vec![],
            }
        });
        for other in &meta.plugins {
            for source in self.source_ids(&meta, other)? {
                plan.sources.remove(&source);
            }
        }
        self.auth_store.remove_uninstalled(&plan.sources)?;
        drop(meta);
        for path in &plan.backups {
            let path = Path::new(path);
            if path.parent() != Some(self.plugins_dir.as_path())
                || path
                    .file_name()
                    .and_then(|s| s.to_str())
                    .and_then(super::recovery::parse_backup_owner)
                    != Some(id)
            {
                return Err("卸载备份归属不明，保留清理记录".into());
            }
            if let Err(e) = fs::remove_dir_all(path) {
                if e.kind() != std::io::ErrorKind::NotFound {
                    return Err(format!("卸载备份清理待重试: {e}"));
                }
            }
        }
        Ok(())
    }
}
