// 插件原生扩展（native-addon）三元组授权自动绑定、旧版授权复核与防篡改 fail-closed 核验模块。

use super::PluginManager;
use crate::domain::models::{
    parse_and_validate_manifest, InstalledPluginRecord, NativeAddonApproval, ParsedManifest,
    PluginMetadataEntry, PluginMetadataFile,
};
use std::collections::HashMap;
use std::fs;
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

    /// 单写锁串行化修改并经临时文件 rename 原子落盘（遵循启动只读保护态）；落盘失败时回滚内存快照并向上传播错误。
    pub(super) fn update_registry<R>(
        &self,
        mutate: impl FnOnce(&mut PluginMetadataFile) -> Result<(bool, R), String>,
    ) -> Result<R, String> {
        self.ensure_registry_writable()?;
        let mut meta = self.meta.write().map_err(|_| "锁失败".to_string())?;
        let mut next = meta.clone();
        let (changed, out) = mutate(&mut next)?;
        if changed {
            self.write_registry_atomic(&next)?;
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

    /// 原子清除指定插件的持久化注册表授权字段、常驻子进程并同步清理内存映射；若落盘失败则向上返回错误且不篡改内存状态，确保重启前后一致。
    pub(super) fn revoke_native_approval(
        &self,
        plugin_id: &str,
        persist: bool,
        mark_revoked: bool,
        integrity_error: Option<&str>,
    ) -> Result<(), String> {
        if persist {
            let set_revoked = mark_revoked || integrity_error.is_some();
            self.update_registry(|meta| {
                let mut changed = false;
                for item in meta.plugins.iter_mut().filter(|p| p.id == plugin_id)
                    .chain(meta.pending_recoveries.iter_mut().filter(|r| r.plugin_id == plugin_id).map(|r| &mut r.previous_entry)) {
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
            })?;
        }
        let shutdown = crate::runtime::native_addon::shutdown_plugin_worker_checked(plugin_id);
        if let Ok(mut map) = self.native_addon_approvals.write() {
            map.remove(plugin_id);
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
        shutdown
    }

    /// 加载阶段统一核验磁盘包哈希与原生二进制哈希：未知来源缺少有效三元组时需重新确认，任何篡改立即持久化撤销并 fail-closed。
    pub(super) fn resolve_load_native_approval(
        &self,
        entry: &PluginMetadataEntry,
        parsed: &ParsedManifest,
    ) -> Result<(bool, Option<String>), String> {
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

        if let Some(ref rec) = existing_valid {
            self.sync_memory_native_approval(&entry.id, Some(rec.clone()));
            Ok((true, None))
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
            )?;
            Ok((false, integrity_error))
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

        let fail_tamper = |reason: String| -> String {
            match self.revoke_native_approval(&plugin_id, true, true, Some(NATIVE_ADDON_TAMPER_MSG)) {
                Ok(()) => reason,
                Err(pe) => format!("{reason}（且持久化撤销失败: {pe}）"),
            }
        };

        if approved && self.is_plugin_pending_recovery(&plugin_id) {
            return Err("待恢复插件禁止新授权".to_string());
        }
        let approval_record = if approved {
            let dir = PathBuf::from(&entry.directory);
            let disk_pkg_sha = match crate::runtime::native_addon::compute_disk_package_sha256(&dir) {
                Ok(sha) => sha,
                Err(e) => return Err(fail_tamper(format!("计算磁盘插件包摘要失败，拒绝授权: {e}"))),
            };
            if !disk_pkg_sha.eq_ignore_ascii_case(&entry.sha256) {
                return Err(fail_tamper("磁盘插件包内容与已安装摘要不匹配，已清除授权并拒绝启用".to_string()));
            }
            let raw_manifest = fs::read(dir.join("plugin.json"))
                .map_err(|e| fail_tamper(format!("读取 plugin.json 失败: {e}")))?;
            let parsed = parse_and_validate_manifest(
                serde_json::from_slice(&raw_manifest)
                    .map_err(|_| fail_tamper("plugin.json 解析失败".to_string()))?,
            )
            .map_err(&fail_tamper)?;
            let bin_sha = match crate::runtime::native_addon::compute_verified_addon_sha256(
                &dir,
                &parsed.permissions,
                &parsed.native_addons,
            ) {
                Ok(Some(sha)) => sha,
                Ok(None) => {
                    self.revoke_native_approval(&plugin_id, true, false, None)?;
                    return Err("当前平台未声明可授权的原生扩展二进制模块".to_string());
                }
                Err(e) => return Err(fail_tamper(format!("原生扩展校验失败，拒绝授权: {e}"))),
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
            if !approved {
                for wal in meta.pending_recoveries.iter_mut().filter(|r| r.plugin_id == plugin_id) {
                    wal.previous_entry.native_addon_approved = false;
                    wal.previous_entry.native_addon_approval = None;
                    wal.previous_entry.native_addon_revoked = true;
                }
            }
            Ok((true, ()))
        })?;
        self.sync_memory_native_approval(&plugin_id, approval_record);
        let shutdown = if approved { Ok(()) } else {
            crate::runtime::native_addon::shutdown_plugin_worker_checked(&plugin_id)
        };
        let pending_revoke = !approved && self.is_plugin_pending_recovery(&plugin_id);
        let mut recs = self.records.write().map_err(|_| "插件注册表写入失败".to_string())?;
        // 启动恢复受阻时没有活跃记录，返回已撤权的隔离快照，不能因此再次启动插件。
        if pending_revoke && !recs.contains_key(&plugin_id) {
            shutdown?;
            return Ok(InstalledPluginRecord {
                id: plugin_id, manifest: serde_json::Value::Null, format: entry.format, mode: entry.mode,
                installed_at: entry.installed_at, sha256: entry.sha256, directory: entry.directory,
                is_dev_folder: Some(entry.is_dev_folder), active: false, registered_sources: vec![],
                last_error: Some("插件待恢复".into()), has_native_addon: true,
                native_addon_approved: Some(false), native_addon_error: None,
            });
        }
        let rec = recs
            .get_mut(&plugin_id)
            .ok_or_else(|| format!("插件未加载: {plugin_id}"))?;
        if rec.has_native_addon {
            rec.native_addon_approved = Some(approved);
            if approved {
                rec.native_addon_error = None;
            }
        }
        shutdown?;
        Ok(rec.clone())
    }
}
