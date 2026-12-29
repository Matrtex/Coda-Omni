// 插件原子暂存安装与强制升级切换：按 plugin_id 生命周期锁串行化提交，目录切换前停机释放 JS Actor 与原生扩展句柄，失败自动回滚。

use super::PluginManager;
use crate::domain::models::{
    now_ms, parse_and_validate_manifest, InstalledPluginRecord, NativeAddonApproval,
    PluginEnableMode, PluginMetadataEntry,
};
use crate::http::discovery::{is_newer_semver, parse_semver_segments};
use crate::runtime::zip_util::{
    extract_zip_entries, rollback_backup_dir, sha256_hex, swap_staging_dir_with_backup,
    write_entries_to_staging_dir,
};
use serde_json::Value;
use std::fs;
use std::path::Path;

use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Duration;

pub(crate) const UNINSTALLED_DURING_UPDATE_ERR: &str = "插件已在更新途中被卸载，已中止覆盖";

fn versions_strictly_equal(expected: &str, actual: &str) -> bool {
    parse_semver_segments(expected).is_some()
        && parse_semver_segments(actual).is_some()
        && !is_newer_semver(expected, actual)
        && !is_newer_semver(actual, expected)
}

impl PluginManager {
    #[doc(hidden)]
    pub fn set_shutdown_timeout_for_test(&self, timeout: Duration) {
        self.shutdown_timeout_ms
            .store(timeout.as_millis().max(1) as u64, Ordering::Release);
    }

    #[doc(hidden)]
    pub fn set_before_swap_hook_for_test(&self, hook: Option<Arc<dyn Fn(&str) + Send + Sync>>) {
        if let Ok(mut guard) = self.before_swap_hook.write() {
            *guard = hook;
        }
    }

    #[doc(hidden)]
    pub async fn active_actor_handle_for_test(
        &self,
        plugin_id: &str,
    ) -> Option<Arc<crate::runtime::js_runtime::PluginActorHandle>> {
        let slot = self.actors.read().ok()?.get(plugin_id).cloned()?;
        slot.current_actor().await
    }

    /// 停止并等待指定插件的活跃 JS Actor 与原生扩展子进程/DLL 句柄全部释放；任一超时均 fail-closed 返回 Err。
    pub(super) async fn stop_and_wait_plugin_runtime(
        &self,
        plugin_id: &str,
        purge_blobs: bool,
    ) -> Result<crate::runtime::native_addon_pool::PluginDrainGuard, String> {
        let total = Duration::from_millis(self.shutdown_timeout_ms.load(Ordering::Acquire).max(1));
        let grace = Duration::from_millis((total.as_millis() as u64 / 4).clamp(20, 450));
        let slot = self.actors.write().ok().and_then(|mut m| m.remove(plugin_id));
        if let Ok(mut sources) = self.sources.write() {
            sources.retain(|_, s| s.plugin_id != plugin_id);
        }
        if let Some(slot) = slot {
            if let Some(actor) = slot.take_actor().await {
                actor.shutdown_and_wait(total).await?;
            }
        }
        let drain_guard =
            crate::runtime::native_addon_pool::drain_plugin_workers(plugin_id, grace, total).await?;
        if purge_blobs {
            self.media_blobs.purge_plugin(plugin_id);
        }
        Ok(drain_guard)
    }

    /// 原子校验并安装/升级插件压缩包；任何校验或激活失败均 fail-closed 并回滚旧可用版本，切换前同步停机释放运行时句柄。
    pub(super) async fn install_checked_zip_atomic(
        &self,
        zip_bytes: &[u8],
        expected_sha256: Option<&str>,
        catalog: Option<(&str, Option<&str>)>,
        rebuild_native_approval: bool,
        preserve_mode: bool,
        require_installed: bool,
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

        if require_installed && !verified_pkg_sha {
            return Err("强制更新要求有效的 64 位 SHA-256 摘要，已拒绝安装".to_string());
        }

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

        // 严格双向版本相等校验：拒绝包内版本低于或高于目录声明版本。
        if let Some((id, version)) = catalog {
            if parsed.id != id {
                return Err("插件包标识与目录不符，请刷新目录后重试".into());
            }
            if let Some(expected_ver) = version {
                if !versions_strictly_equal(expected_ver, &parsed.version) {
                    return Err(format!(
                        "插件包版本（{}）与目录声明版本（{}）不一致，已拒绝安装",
                        parsed.version, expected_ver
                    ));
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

        // 进入按 plugin_id 隔离的生命周期临界区：二次复核安装态、最新授权态、最新启停模式与版本单调性。
        let lock = self.plugin_lifecycle_lock(&parsed.id);
        let _lifecycle_guard = lock.lock().await;

        let previous_entry = self
            .meta
            .read()
            .ok()
            .and_then(|m| m.plugins.iter().find(|p| p.id == parsed.id).cloned());
        if require_installed && previous_entry.is_none() {
            let _ = fs::remove_dir_all(&staging_dir);
            return Err(UNINSTALLED_DURING_UPDATE_ERR.to_string());
        }
        let local_ver = self
            .records
            .read()
            .ok()
            .and_then(|recs| recs.get(&parsed.id)?.manifest["version"].as_str().map(str::to_string));
        if let Some(ref local) = local_ver {
            if catalog.is_some() && is_newer_semver(local, &parsed.version) {
                let _ = fs::remove_dir_all(&staging_dir);
                return Err("插件包版本低于已安装版本，已保留本机插件".into());
            }
            if require_installed && !is_newer_semver(&parsed.version, local) {
                let _ = fs::remove_dir_all(&staging_dir);
                return Err("插件包版本未高于本机已安装版本，已跳过覆盖".into());
            }
        }

        let is_upgrade = previous_entry.is_some();

        // 仅在临界区内最新记录仍为 native_addon_approved == true 且强校验包/二进制 SHA-256 时才顺延新三元组授权（待目录替换确认后再落内存）。
        let approval = if rebuild_native_approval
            && verified_pkg_sha
            && previous_entry.as_ref().is_some_and(|p| p.native_addon_approved)
        {
            binary_sha.as_deref().map(|bin_sha| NativeAddonApproval {
                plugin_id: parsed.id.clone(),
                package_sha256: pkg_sha.clone(),
                native_binary_sha256: bin_sha.to_string(),
            })
        } else {
            self.keep_native_approval(&parsed.id, &pkg_sha, binary_sha.as_deref())
        };

        // 临界区内读取此刻最新 enable_mode，绝不覆盖并发停用操作。
        let mode = if preserve_mode {
            previous_entry
                .as_ref()
                .map(|p| p.mode)
                .unwrap_or(PluginEnableMode::Enabled)
        } else {
            PluginEnableMode::Enabled
        };

        // 目录切换前显式停机并确认活跃 JS Actor 与原生扩展隔离 worker/DLL 句柄全部释放；超时或失败则中止替换并保留旧目录。
        let drain_guard = match self.stop_and_wait_plugin_runtime(&parsed.id, false).await {
            Ok(guard) => guard,
            Err(e) => {
                let _ = fs::remove_dir_all(&staging_dir);
                if let Some(ref prev) = previous_entry {
                    let _ = self.load_record_with_options(prev, true, false).await;
                }
                return Err(format!("插件停机确认失败，已中止目录替换并保留旧版插件: {e}"));
            }
        };
        if let Some(hook) = self.before_swap_hook.read().ok().and_then(|h| h.clone()) {
            hook(&parsed.id);
        }
        let had_backup = match swap_staging_dir_with_backup(&staging_dir, &target_dir, &backup_dir) {
            Ok(b) => b,
            Err(e) => {
                let _ = fs::remove_dir_all(&staging_dir);
                drop(drain_guard);
                if let Some(ref prev) = previous_entry {
                    let _ = self.load_record_with_options(prev, true, false).await;
                }
                return Err(e);
            }
        };

        if let Ok(mut map) = self.native_addon_approvals.write() {
            if let Some(ref rec) = approval {
                map.insert(parsed.id.clone(), rec.clone());
            } else {
                map.remove(&parsed.id);
            }
        }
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
        drop(drain_guard);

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
                    let rb_drain = self.stop_and_wait_plugin_runtime(&parsed.id, false).await.ok();
                    rollback_backup_dir(&target_dir, &backup_dir);
                    self.replace_meta_entry(&prev);
                    if let Ok(mut map) = self.native_addon_approvals.write() {
                        if let Some(ref rec) = prev.native_addon_approval {
                            map.insert(prev.id.clone(), rec.clone());
                        } else {
                            map.remove(&prev.id);
                        }
                    }
                    drop(rb_drain);
                    let _ = self.load_record_with_options(&prev, true, false).await;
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
