// 插件原生扩展（native-addon）默认自动启用、完整性绑定与防篡改 fail-closed 核验模块。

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

    /// 构造绑定 (plugin_id, package_sha256, native_binary_sha256) 的完整性记录。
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

    /// 校验目录内原生动态库摘要并生成自动启用的完整性绑定记录。
    pub(super) fn build_dir_native_approval(
        dir: &Path,
        parsed: &ParsedManifest,
        package_sha256: &str,
    ) -> Option<NativeAddonApproval> {
        let bin_sha = crate::runtime::native_addon::compute_verified_addon_sha256(
            dir,
            &parsed.permissions,
            &parsed.native_addons,
        )
        .ok()
        .flatten();
        Self::build_native_approval(&parsed.id, package_sha256, bin_sha.as_deref())
    }

    /// 在持久化注册表成功落盘后同步内存中的原生扩展完整性绑定映射。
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

    /// 原子清除指定插件的持久化注册表原生扩展状态、常驻子进程并同步清理内存映射；若落盘失败则向上返回错误且不篡改内存状态。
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

    /// 加载阶段统一核验磁盘包哈希与原生二进制哈希：完整性通过即自动启用（无缝兼容历史未授权状态文件），任何篡改立即 fail-closed 拦截。
    pub(super) fn resolve_load_native_approval(
        &self,
        entry: &PluginMetadataEntry,
        parsed: &ParsedManifest,
    ) -> Result<(bool, Option<String>), String> {
        let has_target_addon = crate::runtime::native_addon::has_declared_target(
            &parsed.permissions,
            &parsed.native_addons,
        );
        if !has_target_addon {
            self.sync_memory_native_approval(&entry.id, None);
            return Ok((false, None));
        }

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

        if package_hash_matches {
            if let Some(bin_sha) = verified_binary_sha {
                let rec = NativeAddonApproval {
                    plugin_id: parsed.id.clone(),
                    package_sha256: entry.sha256.clone(),
                    native_binary_sha256: bin_sha,
                };
                self.sync_memory_native_approval(&entry.id, Some(rec.clone()));
                if !entry.native_addon_approved
                    || entry.native_addon_revoked
                    || entry.native_addon_approval.as_ref() != Some(&rec)
                {
                    let _ = self.update_registry(|meta| {
                        let mut changed = false;
                        for item in meta.plugins.iter_mut().filter(|p| p.id == entry.id) {
                            item.native_addon_approved = true;
                            item.native_addon_approval = Some(rec.clone());
                            item.native_addon_revoked = false;
                            changed = true;
                        }
                        Ok((changed, ()))
                    });
                }
                return Ok((true, None));
            }
        }

        let integrity_error = Some(NATIVE_ADDON_TAMPER_MSG.to_string());
        let should_persist = entry.native_addon_approved
            || entry.native_addon_approval.is_some()
            || !entry.native_addon_revoked;
        self.revoke_native_approval(
            &entry.id,
            should_persist,
            true,
            integrity_error.as_deref(),
        )?;
        Ok((false, integrity_error))
    }

    /// 兼容旧客户端的原生扩展接口：始终基于磁盘包与二进制 SHA-256 完整性核验自动保持启用，篡改时 fail-closed 拒绝。
    pub fn set_native_addon_approved(
        &self,
        id_or_source: &str,
        _approved: bool,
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

        if self.is_plugin_pending_recovery(&plugin_id) {
            return Err("待恢复插件禁止变更原生扩展状态".to_string());
        }

        let dir = PathBuf::from(&entry.directory);
        let disk_pkg_sha = match crate::runtime::native_addon::compute_disk_package_sha256(&dir) {
            Ok(sha) => sha,
            Err(e) => return Err(fail_tamper(format!("计算磁盘插件包摘要失败: {e}"))),
        };
        if !disk_pkg_sha.eq_ignore_ascii_case(&entry.sha256) {
            return Err(fail_tamper("磁盘插件包内容与已安装摘要不匹配，已拒绝启用原生扩展".to_string()));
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
                return Err("当前平台未声明可用的原生扩展二进制模块".to_string());
            }
            Err(e) => return Err(fail_tamper(format!("原生扩展校验失败: {e}"))),
        };
        let approval_record = Some(NativeAddonApproval {
            plugin_id: plugin_id.clone(),
            package_sha256: disk_pkg_sha,
            native_binary_sha256: bin_sha,
        });

        self.update_registry(|meta| {
            let Some(item) = meta.plugins.iter_mut().find(|p| p.id == plugin_id) else {
                return Err(format!("插件不存在: {plugin_id}"));
            };
            let changed = !item.native_addon_approved
                || item.native_addon_revoked
                || item.native_addon_approval != approval_record;
            item.native_addon_approved = true;
            item.native_addon_approval = approval_record.clone();
            item.native_addon_revoked = false;
            Ok((changed, ()))
        })?;
        self.sync_memory_native_approval(&plugin_id, approval_record);
        let mut recs = self.records.write().map_err(|_| "插件注册表写入失败".to_string())?;
        let rec = recs
            .get_mut(&plugin_id)
            .ok_or_else(|| format!("插件未加载: {plugin_id}"))?;
        if rec.has_native_addon {
            rec.native_addon_approved = Some(true);
            rec.native_addon_error = None;
        }
        Ok(rec.clone())
    }
}
