// 插件原生扩展（native-addon）三元组授权自动绑定、首次启动迁移与防篡改 fail-closed 核验模块。

use super::PluginManager;
use crate::domain::models::{
    parse_and_validate_manifest, InstalledPluginRecord, NativeAddonApproval, ParsedManifest,
    PluginMetadataEntry, PluginMetadataFile,
};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

pub(super) const NATIVE_ADDON_TAMPER_MSG: &str = "原生扩展校验失败，请重新安装插件";

impl PluginManager {
    pub(super) fn initial_native_approvals(
        meta: &PluginMetadataFile,
    ) -> HashMap<String, NativeAddonApproval> {
        meta.plugins
            .iter()
            .filter_map(|p| {
                let rec = p
                    .native_addon_approval
                    .as_ref()
                    .filter(|_| p.native_addon_approved && !p.native_addon_revoked)?;
                (rec.plugin_id == p.id
                    && rec.package_sha256.eq_ignore_ascii_case(&p.sha256)
                    && !rec.native_binary_sha256.is_empty())
                .then(|| (p.id.clone(), rec.clone()))
            })
            .collect()
    }

    /// 目录安装/更新及本地包导入完成且通过二进制哈希校验后，自动绑定三元组授权并同步内存状态。
    pub(super) fn auto_bind_native_approval(
        &self,
        plugin_id: &str,
        package_sha256: &str,
        verified_binary_sha256: Option<&str>,
    ) -> Option<NativeAddonApproval> {
        let approval = verified_binary_sha256.map(|bin_sha| NativeAddonApproval {
            plugin_id: plugin_id.to_string(),
            package_sha256: package_sha256.to_string(),
            native_binary_sha256: bin_sha.to_string(),
        });
        if let Ok(mut map) = self.native_addon_approvals.write() {
            if let Some(ref rec) = approval {
                map.insert(plugin_id.to_string(), rec.clone());
            } else {
                map.remove(plugin_id);
            }
        }
        approval
    }

    /// 本地开发目录重装时仅在包哈希与原生二进制哈希均未变化时沿用既有授权，变更即 fail-closed 撤销。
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
                .filter(|old| old.native_addon_approved && !old.native_addon_revoked)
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
    pub(super) fn revoke_native_approval(
        &self,
        plugin_id: &str,
        persist: bool,
        integrity_error: Option<&str>,
    ) {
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
                    if let Some(err) = integrity_error {
                        rec.native_addon_error = Some(err.to_string());
                    }
                }
            }
        }
    }

    /// 加载阶段统一核验磁盘包哈希与原生二进制哈希，支持首次启动自动迁移补齐授权，任何篡改立即撤销并 fail-closed。
    pub(super) fn resolve_load_native_approval(
        &self,
        entry: &PluginMetadataEntry,
        parsed: &ParsedManifest,
    ) -> (bool, Option<String>) {
        let has_target_addon = crate::runtime::native_addon::has_declared_target(
            &parsed.permissions,
            &parsed.native_addons,
        );
        let dir_path = Path::new(&entry.directory);
        let disk_package_sha =
            crate::runtime::native_addon::compute_disk_package_sha256(dir_path).ok();
        let package_hash_matches = disk_package_sha
            .as_deref()
            .is_some_and(|s| s.eq_ignore_ascii_case(&entry.sha256));
        let verified_binary_res = crate::runtime::native_addon::compute_verified_addon_sha256(
            dir_path,
            &parsed.permissions,
            &parsed.native_addons,
        );
        let verified_binary_sha = verified_binary_res.as_ref().ok().and_then(|o| o.clone());
        let integrity_error = (has_target_addon
            && (!package_hash_matches || verified_binary_res.is_err()))
        .then(|| NATIVE_ADDON_TAMPER_MSG.to_string());

        let existing_valid = entry
            .native_addon_approval
            .as_ref()
            .filter(|_| entry.native_addon_approved && !entry.native_addon_revoked && package_hash_matches)
            .filter(|rec| {
                verified_binary_sha.as_deref().is_some_and(|bin_sha| {
                    rec.plugin_id == parsed.id
                        && rec.package_sha256.eq_ignore_ascii_case(&entry.sha256)
                        && rec.native_binary_sha256.eq_ignore_ascii_case(bin_sha)
                })
            })
            .cloned();

        // 首次启动迁移：对已通过安装、未被用户显式撤销且磁盘包与原生二进制双哈希完整的插件自动补齐三元组授权。
        let migrated = if existing_valid.is_none()
            && has_target_addon
            && !entry.is_dev_folder
            && !entry.native_addon_revoked
            && !entry.native_addon_approved
            && entry.native_addon_approval.is_none()
            && package_hash_matches
        {
            match (&disk_package_sha, &verified_binary_sha) {
                (Some(pkg_sha), Some(bin_sha)) => {
                    let rec = NativeAddonApproval {
                        plugin_id: parsed.id.clone(),
                        package_sha256: pkg_sha.clone(),
                        native_binary_sha256: bin_sha.clone(),
                    };
                    if let Ok(mut meta) = self.meta.write() {
                        if let Some(item) = meta.plugins.iter_mut().find(|p| p.id == entry.id) {
                            item.native_addon_approved = true;
                            item.native_addon_approval = Some(rec.clone());
                            item.native_addon_revoked = false;
                        }
                    }
                    self.save_registry();
                    Some(rec)
                }
                _ => None,
            }
        } else {
            None
        };

        let valid_approval = existing_valid.or(migrated);
        if let Some(ref rec) = valid_approval {
            if let Ok(mut map) = self.native_addon_approvals.write() {
                map.insert(entry.id.clone(), rec.clone());
            }
            (true, None)
        } else {
            self.revoke_native_approval(
                &entry.id,
                entry.native_addon_approved || entry.native_addon_approval.is_some(),
                integrity_error.as_deref(),
            );
            (false, integrity_error)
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
                    self.revoke_native_approval(&plugin_id, true, Some(NATIVE_ADDON_TAMPER_MSG));
                    return Err(format!("计算磁盘插件包摘要失败，拒绝授权: {e}"));
                }
            };
            if !disk_pkg_sha.eq_ignore_ascii_case(&entry.sha256) {
                self.revoke_native_approval(&plugin_id, true, Some(NATIVE_ADDON_TAMPER_MSG));
                return Err("磁盘插件包内容与已安装摘要不匹配，已清除授权并拒绝启用".to_string());
            }
            let raw_manifest = fs::read(dir.join("plugin.json")).map_err(|e| {
                self.revoke_native_approval(&plugin_id, true, Some(NATIVE_ADDON_TAMPER_MSG));
                format!("读取 plugin.json 失败: {e}")
            })?;
            let parsed = parse_and_validate_manifest(
                serde_json::from_slice(&raw_manifest).map_err(|_| {
                    self.revoke_native_approval(&plugin_id, true, Some(NATIVE_ADDON_TAMPER_MSG));
                    "plugin.json 解析失败".to_string()
                })?,
            )
            .inspect_err(|_| {
                self.revoke_native_approval(&plugin_id, true, Some(NATIVE_ADDON_TAMPER_MSG))
            })?;
            let bin_sha = match crate::runtime::native_addon::compute_verified_addon_sha256(
                &dir,
                &parsed.permissions,
                &parsed.native_addons,
            ) {
                Ok(Some(sha)) => sha,
                Ok(None) => {
                    self.revoke_native_approval(&plugin_id, true, None);
                    return Err("当前平台未声明可授权的原生扩展二进制模块".to_string());
                }
                Err(e) => {
                    self.revoke_native_approval(&plugin_id, true, Some(NATIVE_ADDON_TAMPER_MSG));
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
            item.native_addon_revoked = !approved;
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
            if approved {
                rec.native_addon_error = None;
            }
        }
        Ok(rec.clone())
    }
}
