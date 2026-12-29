// 插件原子暂存安装与强制升级切换：先在独立暂存目录完成 SHA-256 与原生扩展核验，再原子替换并支持激活失败自动回滚。

use super::PluginManager;
use crate::domain::models::{
    now_ms, parse_and_validate_manifest, InstalledPluginRecord, NativeAddonApproval,
    PluginEnableMode, PluginMetadataEntry,
};
use crate::runtime::zip_util::{
    extract_zip_entries, rollback_backup_dir, sha256_hex, swap_staging_dir_with_backup,
    write_entries_to_staging_dir,
};
use serde_json::Value;
use std::fs;
use std::path::Path;

impl PluginManager {
    /// 原子校验并安装/升级插件压缩包；任何校验或激活失败均 fail-closed 并回滚旧可用版本，升级期间保留正在播放的音频 Blob。
    pub(super) async fn install_checked_zip_atomic(
        &self,
        zip_bytes: &[u8],
        expected_sha256: Option<&str>,
        catalog: Option<(&str, Option<&str>)>,
        rebuild_native_approval: bool,
        preserve_mode: bool,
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

        if let Some((id, version)) = catalog {
            use crate::http::discovery::is_newer_semver;
            if parsed.id != id || version.is_some_and(|v| is_newer_semver(v, &parsed.version)) {
                return Err("插件包标识或版本与目录不符，请刷新目录后重试".into());
            }
            let records = self.records.read().map_err(|_| "暂时无法读取已安装插件")?;
            if let Some(local) = records.get(id).and_then(|r| r.manifest["version"].as_str()) {
                if is_newer_semver(local, &parsed.version) {
                    return Err("插件包版本低于已安装版本，已保留本机插件".into());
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

        let previous_entry = self
            .meta
            .read()
            .ok()
            .and_then(|m| m.plugins.iter().find(|p| p.id == parsed.id).cloned());
        let is_upgrade = previous_entry.is_some();

        // 已获原生扩展授权的插件经可信目录强校验 SHA-256 升级后，重建绑定新包与新二进制的三元组授权；
        // 未通过包摘要校验或原本未授权的插件绝不越权自动放行（避免与 #171 冲突）。
        let approval = if rebuild_native_approval
            && verified_pkg_sha
            && previous_entry.as_ref().is_some_and(|p| p.native_addon_approved)
        {
            binary_sha.as_deref().map(|bin_sha| {
                let rec = NativeAddonApproval {
                    plugin_id: parsed.id.clone(),
                    package_sha256: pkg_sha.clone(),
                    native_binary_sha256: bin_sha.to_string(),
                };
                if let Ok(mut map) = self.native_addon_approvals.write() {
                    map.insert(parsed.id.clone(), rec.clone());
                }
                rec
            })
        } else {
            self.keep_native_approval(&parsed.id, &pkg_sha, binary_sha.as_deref())
        };

        let mode = if preserve_mode {
            previous_entry
                .as_ref()
                .map(|p| p.mode)
                .unwrap_or(PluginEnableMode::Enabled)
        } else {
            PluginEnableMode::Enabled
        };

        let had_backup = swap_staging_dir_with_backup(&staging_dir, &target_dir, &backup_dir)?;

        let entry_meta = PluginMetadataEntry {
            id: parsed.id.clone(),
            format: parsed.format,
            mode,
            installed_at: now_ms(),
            sha256: pkg_sha,
            directory: target_dir.to_string_lossy().into_owned(),
            is_dev_folder: false,
            native_addon_approved: approval.is_some(),
            native_addon_approval: approval,
        };
        self.replace_meta_entry(&entry_meta);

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
                    rollback_backup_dir(&target_dir, &backup_dir);
                    self.replace_meta_entry(&prev);
                    if let Ok(mut map) = self.native_addon_approvals.write() {
                        if let Some(ref rec) = prev.native_addon_approval {
                            map.insert(prev.id.clone(), rec.clone());
                        } else {
                            map.remove(&prev.id);
                        }
                    }
                    let _ = self.load_record_with_options(&prev, false, false).await;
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

    fn replace_meta_entry(&self, entry: &PluginMetadataEntry) {
        if let Ok(mut meta) = self.meta.write() {
            meta.plugins.retain(|p| p.id != entry.id);
            meta.plugins.push(entry.clone());
        }
        self.save_registry();
    }

    pub(crate) fn cleanup_stale_staging_dirs(&self) {
        let Ok(rd) = fs::read_dir(&self.plugins_dir) else {
            return;
        };
        for item in rd.flatten() {
            let name = item.file_name();
            let s = name.to_string_lossy();
            if s.starts_with(".staging-") || s.starts_with(".backup-") {
                let p = item.path();
                if Path::new(&p).is_dir() {
                    let _ = fs::remove_dir_all(&p);
                }
            }
        }
    }
}
