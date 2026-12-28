// 插件原生扩展（native-addon）三元组授权自动绑定、首次启动迁移与防篡改 fail-closed 核验模块。

use super::PluginManager;
use crate::domain::models::{
    parse_and_validate_manifest, InstalledPluginRecord, NativeAddonApproval, ParsedManifest,
    PluginInstallProvenance, PluginMetadataEntry, PluginMetadataFile,
};
use std::collections::HashMap;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use url::Url;

pub(super) const NATIVE_ADDON_TAMPER_MSG: &str = "原生扩展校验失败，请重新安装插件";

impl PluginManager {
    pub(super) fn is_trusted_catalog_download_url(&self, parsed: &Url) -> bool {
        if !self.is_allowed_catalog_url(parsed.as_str()) {
            return false;
        }
        parsed.scheme() == "https"
            || (self.allow_loopback_catalog.load(Ordering::Acquire)
                && parsed.scheme() == "http"
                && crate::http::network::is_loopback_url_for_catalog(parsed.as_str()))
    }

    fn save_registry_atomic(path: &Path, meta: &PluginMetadataFile) -> Result<(), String> {
        let text = serde_json::to_string_pretty(meta)
            .map_err(|e| format!("序列化插件注册表失败: {e}"))?;
        let temp = path.with_extension(format!("{}.tmp", uuid::Uuid::new_v4()));
        let write_res = (|| -> std::io::Result<()> {
            let mut file = fs::File::create(&temp)?;
            file.write_all(text.as_bytes())?;
            file.sync_all()
        })();
        if let Err(e) = write_res.and_then(|_| fs::rename(&temp, path)) {
            let _ = fs::remove_file(&temp);
            return Err(format!("写入插件注册表失败: {e}"));
        }
        Ok(())
    }

    /// 单写锁串行化修改并经临时文件 rename 原子落盘；落盘失败时回滚内存快照并向上传播错误。
    pub(super) fn update_registry<R>(
        &self,
        mutate: impl FnOnce(&mut PluginMetadataFile) -> Result<(bool, R), String>,
    ) -> Result<R, String> {
        let mut meta = self.meta.write().map_err(|_| "锁失败".to_string())?;
        let mut next = meta.clone();
        let (changed, out) = mutate(&mut next)?;
        if changed {
            Self::save_registry_atomic(&self.meta_path, &next)?;
            *meta = next;
        }
        Ok(out)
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
                    .filter(|_| p.native_addon_approved && !p.native_addon_revoked)?;
                (rec.plugin_id == p.id
                    && rec.package_sha256.eq_ignore_ascii_case(&p.sha256)
                    && !rec.native_binary_sha256.is_empty())
                .then(|| (p.id.clone(), rec.clone()))
            })
            .collect()
    }

    /// 构造绑定 (plugin_id, package_sha256, native_binary_sha256) 的三元组授权记录。
    pub(super) fn build_native_approval(
        plugin_id: &str,
        package_sha256: &str,
        verified_binary_sha256: Option<&str>,
    ) -> Option<NativeAddonApproval> {
        verified_binary_sha256.map(|bin_sha| NativeAddonApproval {
            plugin_id: plugin_id.to_string(),
            package_sha256: package_sha256.to_string(),
            native_binary_sha256: bin_sha.to_string(),
        })
    }

    /// 在持久化注册表成功落盘后同步内存中的原生扩展授权映射。
    pub(super) fn sync_memory_native_approval(
        &self,
        plugin_id: &str,
        approval: Option<NativeAddonApproval>,
    ) {
        if let Ok(mut map) = self.native_addon_approvals.write() {
            if let Some(rec) = approval {
                map.insert(plugin_id.to_string(), rec);
            } else {
                map.remove(plugin_id);
            }
        }
    }

    /// 本地开发目录重装时仅在包哈希与原生二进制哈希均未变化且未被撤销时沿用既有授权。
    pub(super) fn keep_native_approval(
        &self,
        plugin_id: &str,
        next_package_sha256: &str,
        next_binary_sha256: Option<&str>,
    ) -> Option<NativeAddonApproval> {
        next_binary_sha256.and_then(|bin_sha| {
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
        })
    }

    /// 原子清除指定插件的内存授权映射、持久化注册表授权字段及加载态记录；完整性错误同步持久化 revoked=true 永久排除自动迁移。
    pub(super) fn revoke_native_approval(
        &self,
        plugin_id: &str,
        persist: bool,
        mark_revoked: bool,
        integrity_error: Option<&str>,
    ) {
        if let Ok(mut map) = self.native_addon_approvals.write() {
            map.remove(plugin_id);
        }
        if persist {
            let set_revoked = mark_revoked || integrity_error.is_some();
            if let Err(e) = self.update_registry(|meta| {
                let mut changed = false;
                if let Some(item) = meta.plugins.iter_mut().find(|p| p.id == plugin_id) {
                    if item.native_addon_approved || item.native_addon_approval.is_some() {
                        item.native_addon_approved = false;
                        item.native_addon_approval = None;
                        changed = true;
                    }
                    if set_revoked && !item.native_addon_revoked {
                        item.native_addon_revoked = true;
                        changed = true;
                    }
                }
                Ok((changed, ()))
            }) {
                self.push_log(plugin_id, "error", format!("持久化撤销原生扩展授权失败: {e}"));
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

    /// 加载阶段统一核验磁盘包哈希与原生二进制哈希：仅对历史遗留未标记来源且未撤销的完整插件执行一次性迁移，任何篡改立即持久化撤销并 fail-closed。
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

        // 仅允许无 install_provenance 的历史遗留安装执行一次性启动迁移，落盘并打上 LegacyMigrated 标记；本地导入/URL/已撤销条目绝不自动迁移。
        let migrated = if existing_valid.is_none()
            && has_target_addon
            && !entry.is_dev_folder
            && entry.install_provenance.is_none()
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
                    match self.update_registry(|meta| {
                        let Some(item) = meta.plugins.iter_mut().find(|p| p.id == entry.id) else {
                            return Ok((false, false));
                        };
                        if item.native_addon_revoked || item.install_provenance.is_some() {
                            return Ok((false, false));
                        }
                        item.native_addon_approved = true;
                        item.native_addon_approval = Some(rec.clone());
                        item.native_addon_revoked = false;
                        item.install_provenance = Some(PluginInstallProvenance::LegacyMigrated);
                        Ok((true, true))
                    }) {
                        Ok(true) => Some(rec),
                        Ok(false) => None,
                        Err(e) => {
                            self.push_log(&entry.id, "error", format!("迁移原生扩展授权落盘失败: {e}"));
                            None
                        }
                    }
                }
                _ => None,
            }
        } else {
            None
        };

        let valid_approval = existing_valid.or(migrated);
        if let Some(ref rec) = valid_approval {
            self.sync_memory_native_approval(&entry.id, Some(rec.clone()));
            (true, None)
        } else {
            let mark_revoked = integrity_error.is_some();
            let should_persist = entry.native_addon_approved
                || entry.native_addon_approval.is_some()
                || (mark_revoked && !entry.native_addon_revoked);
            self.revoke_native_approval(
                &entry.id,
                should_persist,
                mark_revoked,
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
                    self.revoke_native_approval(&plugin_id, true, true, Some(NATIVE_ADDON_TAMPER_MSG));
                    return Err(format!("计算磁盘插件包摘要失败，拒绝授权: {e}"));
                }
            };
            if !disk_pkg_sha.eq_ignore_ascii_case(&entry.sha256) {
                self.revoke_native_approval(&plugin_id, true, true, Some(NATIVE_ADDON_TAMPER_MSG));
                return Err("磁盘插件包内容与已安装摘要不匹配，已清除授权并拒绝启用".to_string());
            }
            let raw_manifest = fs::read(dir.join("plugin.json")).map_err(|e| {
                self.revoke_native_approval(&plugin_id, true, true, Some(NATIVE_ADDON_TAMPER_MSG));
                format!("读取 plugin.json 失败: {e}")
            })?;
            let parsed = parse_and_validate_manifest(
                serde_json::from_slice(&raw_manifest).map_err(|_| {
                    self.revoke_native_approval(&plugin_id, true, true, Some(NATIVE_ADDON_TAMPER_MSG));
                    "plugin.json 解析失败".to_string()
                })?,
            )
            .inspect_err(|_| {
                self.revoke_native_approval(&plugin_id, true, true, Some(NATIVE_ADDON_TAMPER_MSG))
            })?;
            let bin_sha = match crate::runtime::native_addon::compute_verified_addon_sha256(
                &dir,
                &parsed.permissions,
                &parsed.native_addons,
            ) {
                Ok(Some(sha)) => sha,
                Ok(None) => {
                    self.revoke_native_approval(&plugin_id, true, false, None);
                    return Err("当前平台未声明可授权的原生扩展二进制模块".to_string());
                }
                Err(e) => {
                    self.revoke_native_approval(&plugin_id, true, true, Some(NATIVE_ADDON_TAMPER_MSG));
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

        self.update_registry(|meta| {
            let Some(item) = meta.plugins.iter_mut().find(|p| p.id == plugin_id) else {
                return Err(format!("插件不存在: {plugin_id}"));
            };
            item.native_addon_approved = approval_record.is_some();
            item.native_addon_approval = approval_record.clone();
            item.native_addon_revoked = !approved;
            Ok((true, ()))
        })?;
        self.sync_memory_native_approval(&plugin_id, approval_record);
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
