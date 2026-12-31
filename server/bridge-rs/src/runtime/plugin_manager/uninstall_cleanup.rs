// 卸载意图同时保存会话来源与旧包清单，正常提交和重启恢复共用同一条幂等清理路径。
use super::reports_revocation;
use super::{parse_and_validate_manifest, PluginManager, PluginMetadataEntry, PluginMetadataFile};
use crate::domain::{
    auth_store::SavedAuthSession, session_scope::Scope, SessionOwner, UninstallCleanup,
};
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
    pub(super) fn permits_session(
        &self,
        source: &str,
        entry: &PluginMetadataEntry,
        saved: &SavedAuthSession,
    ) -> bool {
        let Ok(meta) = self.meta.read() else {
            return false;
        };
        if saved.plugin_id.as_ref().is_some_and(|id| id != &entry.id)
            || saved
                .web_binding
                .as_ref()
                .is_some_and(|(plugin, _)| plugin != &entry.id)
        {
            return false;
        }
        let owner = SessionOwner::from(entry);
        if saved
            .owners
            .as_ref()
            .is_some_and(|owners| !owners.contains(&owner))
        {
            return false;
        }
        // 卸载意图可能早于会话表落盘。只接受预写时已存在且身份未变化的共享者。
        let mut restricted = saved.owners.is_some();
        if meta
            .pending_uninstalls
            .keys()
            .any(|id| !meta.uninstall_cleanup.contains_key(id))
        {
            return false;
        }
        for plan in meta
            .uninstall_cleanup
            .values()
            .chain(meta.retired_sources.iter())
            .chain(
                meta.pending_recoveries
                    .iter()
                    .filter_map(|wal| wal.previous_sources.as_ref()),
            )
        {
            if plan.sources.contains(source) {
                restricted = true;
                if !plan
                    .shared_owners
                    .get(source)
                    .is_some_and(|owners| owners.contains(&owner))
                {
                    return false;
                }
            }
        }
        drop(meta);
        !restricted
            || crate::runtime::native_addon::compute_disk_package_sha256(Path::new(
                &entry.directory,
            ))
            .is_ok_and(|digest| digest.eq_ignore_ascii_case(&entry.sha256))
    }

    pub(crate) fn saved_session_allowed(&self, source: &str, saved: &SavedAuthSession) -> bool {
        self.get_source_runtime(source)
            .and_then(|rt| self.slot(&rt.plugin_id).ok())
            .is_some_and(|slot| self.permits_session(source, &slot.entry, saved))
    }

    // 等待插件唤醒或登录任务结束后再次核对会话，防止旧请求在新账号下发表。
    pub(crate) async fn invoke_post_comment(
        &self,
        source: &str,
        capability: &str,
        args: Value,
        scope: &Scope,
    ) -> Result<Option<Value>, String> {
        let rt = self.get_source_runtime(source).ok_or("comment_unsupported")?;
        let slot = self.slot(&rt.plugin_id)?;
        let (_access, actor) = slot.acquire(self, source, capability, "postComment").await?;
        let saved = self.auth_store.get(source).ok_or("login_required")?;
        if !self.permits_session(source, &slot.entry, &saved) || !scope.current() {
            return Err("login_required".into());
        }
        if !self.get_source_runtime(source).is_some_and(|s| s.post_capability == capability) {
            return Err("comment_unsupported".into());
        }
        let cookies = crate::runtime::cookie_jar::CookieCallScope::live(Some(scope.clone()));
        let session = slot.session_call(self, source, &actor, scope);
        let result = actor
            .invoke_with_session(source, capability, "postComment", &[args], cookies, Some(session))
            .await;
        if reports_revocation(&result) {
            // 执行器已在发送回执前完成撤权，旧实例或旧代次会改报切号。
            return Ok(None);
        }
        result.map(Some)
    }

    // 取得宿主后再核对身份和会话代次。校验与调用使用同一个 actor，避免等待中来源被接管。
    pub(crate) async fn invoke_saved_auth(
        &self,
        source: &str,
        method: &str,
        scope: &Scope,
    ) -> Result<Value, String> {
        let rt = self.get_source_runtime(source).ok_or("音源未启用")?;
        let slot = self.slot(&rt.plugin_id)?;
        let (_access, actor) = slot.acquire(self, source, "auth@1", method).await?;
        let saved = self.auth_store.for_restore(source).ok_or("会话已退出")?;
        if !self.permits_session(source, &slot.entry, &saved) || !scope.current() {
            return Err("插件归属或账号已变更，禁止传递旧会话".into());
        }
        let creds = serde_json::to_value(saved.credentials).map_err(|e| e.to_string())?;
        let cookies = crate::runtime::cookie_jar::CookieCallScope::live(Some(scope.clone()));
        if !matches!(method, "getProfile" | "getMembership") {
            return actor.invoke_capability_with_cookies(source, "auth@1", method, &[creds], cookies).await;
        }
        let session = slot.session_call(self, source, &actor, scope);
        let result = actor
            .invoke_with_session(source, "auth@1", method, &[creds], cookies, Some(session))
            .await;
        if reports_revocation(&result) {
            return Err("login_required".into());
        }
        result
    }

    // 仅用于会话恢复阶段对已保存凭据执行只读身份探活，不依赖当前确认态也不触发撤权。
    pub(crate) async fn invoke_restore_probe(
        &self,
        source: &str,
        method: &str,
        scope: &Scope,
    ) -> Result<Value, String> {
        let rt = self.get_source_runtime(source).ok_or("音源未启用")?;
        let slot = self.slot(&rt.plugin_id)?;
        let (_access, actor) = slot.acquire(self, source, "auth@1", method).await?;
        let saved = self.auth_store.for_restore(source).ok_or("会话已退出")?;
        if !self.permits_session(source, &slot.entry, &saved) || !scope.current() {
            return Err("插件归属或账号已变更，禁止传递旧会话".into());
        }
        let creds = serde_json::to_value(saved.credentials).map_err(|e| e.to_string())?;
        let cookies = crate::runtime::cookie_jar::CookieCallScope::live(Some(scope.clone()));
        actor.invoke_capability_with_cookies(source, "auth@1", method, &[creds], cookies).await
    }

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
            if let Some(plan) = &item.previous_sources {
                ids.extend(plan.sources.iter().cloned());
            }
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

    pub(super) fn source_plan(
        &self,
        meta: &PluginMetadataFile,
        entry: &PluginMetadataEntry,
        uninstall: bool,
    ) -> Result<UninstallCleanup, String> {
        let mut sources = self.source_ids(meta, entry)?;
        if uninstall {
            sources.insert(entry.id.clone());
        }
        let backups = meta
            .pending_recoveries
            .iter()
            .filter(|r| r.plugin_id == entry.id)
            .map(|r| r.backup_dir.clone())
            .collect();
        let mut plan = UninstallCleanup {
            sources,
            backups,
            shared_owners: Default::default(),
        };
        for other in meta.plugins.iter().filter(|p| p.id != entry.id) {
            let registered = self.source_ids(meta, other)?;
            for source in plan.sources.intersection(&registered) {
                plan.shared_owners
                    .entry(source.clone())
                    .or_default()
                    .push(SessionOwner::from(other));
            }
        }
        Ok(plan)
    }

    pub(super) fn cleanup_uninstalled(&self, id: &str, trash: &Path) -> Result<(), String> {
        let meta = self.meta.read().map_err(|_| "注册表锁失败")?;
        let mut plan = meta.uninstall_cleanup.get(id).cloned().unwrap_or_else(|| {
            let mut sources = BTreeSet::from([id.to_owned()]);
            manifest_sources(trash, id, &mut sources);
            UninstallCleanup {
                sources,
                backups: vec![],
                shared_owners: Default::default(),
            }
        });
        self.clean_source_sessions(&meta, &mut plan)?;
        drop(meta);
        self.cleanup_backups(id, &plan)
    }

    // 清除换包日志和提交已消失的来源必须是同一次原子写入。回滚只丢弃日志。
    pub(super) fn commit_upgrade_sources(
        &self,
        id: &str,
        current: &BTreeSet<String>,
    ) -> Result<(), String> {
        self.try_mutate_meta_atomic(|meta| {
            let index = meta
                .pending_recoveries
                .iter()
                .position(|wal| wal.plugin_id == id)
                .ok_or("换包恢复记录丢失")?;
            let plan = meta
                .pending_recoveries
                .remove(index)
                .previous_sources
                .ok_or("旧版来源快照丢失")?;
            Self::retire_missing(meta, plan, current);
            Ok(())
        })
    }

    // 开发目录没有 ZIP 换包日志，在替换注册表条目的同一次写入中保存差集。
    pub(super) fn retire_directory_sources(
        &self,
        meta: &mut PluginMetadataFile,
        parsed: &crate::domain::models::ParsedManifest,
    ) -> Result<(), String> {
        if let Some(old) = meta.plugins.iter().find(|entry| entry.id == parsed.id) {
            let plan = self.source_plan(meta, old, false)?;
            let declared = parsed
                .declared_sources
                .iter()
                .map(|s| s.id.clone())
                .collect();
            Self::retire_missing(meta, plan, &declared);
        }
        Ok(())
    }

    fn retire_missing(
        meta: &mut PluginMetadataFile,
        mut plan: UninstallCleanup,
        current: &BTreeSet<String>,
    ) {
        plan.sources.retain(|source| !current.contains(source));
        plan.shared_owners
            .retain(|source, _| plan.sources.contains(source));
        if !plan.sources.is_empty() {
            meta.retired_sources.push(plan);
        }
    }

    fn clean_retired_sources(&self, source: Option<&str>) -> Result<(), String> {
        self.update_registry(|meta| {
            let mut changed = false;
            for mut plan in std::mem::take(&mut meta.retired_sources) {
                if source.is_none_or(|id| plan.sources.contains(id)) {
                    self.clean_source_sessions(meta, &mut plan)?;
                    changed = true;
                } else {
                    meta.retired_sources.push(plan);
                }
            }
            Ok((changed, ()))
        })
    }

    pub(super) fn retry_retired_sources(&self) {
        if let Err(e) = self.clean_retired_sources(None) {
            self.push_log(
                "system",
                "error",
                format!("升级移除的来源会话保持隔离，清理待重试: {e}"),
            );
        }
    }

    // 派发前可重试已提交的清理。保存时持有返回的读锁，防止复核和写盘之间插入新计划。
    pub(super) fn login_registry(
        &self,
        source: &str,
    ) -> Result<std::sync::RwLockReadGuard<'_, PluginMetadataFile>, &'static str> {
        const RETRY: &str = "旧会话清理未完成，请稍后重试登录";
        self.ensure_registry_writable().map_err(|_| RETRY)?;
        let affects = |plan: &UninstallCleanup| plan.sources.contains(source);
        for attempt in 0..=1 {
            let meta = self.meta.read().map_err(|_| RETRY)?;
            // 换包未决时不能代替安装事务确认删除，缺少来源清单的旧卸载也需等待恢复。
            if meta
                .pending_recoveries
                .iter()
                .any(|wal| wal.previous_sources.as_ref().is_none_or(affects))
                || meta
                    .pending_uninstalls
                    .keys()
                    .any(|id| !meta.uninstall_cleanup.contains_key(id))
            {
                return Err(RETRY);
            }
            let retired = meta.retired_sources.iter().any(affects);
            let mut pending = Vec::new();
            for (id, plan) in &meta.uninstall_cleanup {
                if affects(plan) {
                    let name = meta.pending_uninstalls.get(id).ok_or(RETRY)?;
                    pending.push((id.clone(), name.clone()));
                }
            }
            if !retired && pending.is_empty() {
                return Ok(meta);
            }
            drop(meta);
            if attempt != 0 {
                return Err(RETRY);
            }
            if retired {
                self.clean_retired_sources(Some(source))
                    .map_err(|_| RETRY)?;
            }
            for (id, name) in pending {
                let lock = self.plugin_lifecycle_lock(&id);
                let _guard = lock.try_lock().map_err(|_| RETRY)?;
                let current = self.meta.read().map_err(|_| RETRY)?;
                if current.pending_uninstalls.get(&id) != Some(&name) {
                    continue;
                }
                if current.plugins.iter().any(|p| p.id == id) {
                    return Err(RETRY);
                }
                drop(current);
                self.resolve_uninstall(&id, &name).map_err(|_| RETRY)?;
            }
        }
        Err(RETRY)
    }

    fn clean_source_sessions(
        &self,
        meta: &PluginMetadataFile,
        plan: &mut UninstallCleanup,
    ) -> Result<(), String> {
        // 重试只能收窄卸载前的共享者集合。晚到的同名来源不能继承会话。
        for (source, owners) in &mut plan.shared_owners {
            let mut surviving = Vec::new();
            for owner in owners.iter() {
                if let Some(entry) = meta.plugins.iter().find(|p| p.id == owner.plugin_id) {
                    if *owner == SessionOwner::from(entry)
                        && self.source_ids(meta, entry)?.contains(source)
                    {
                        surviving.push(owner.clone());
                    }
                }
            }
            *owners = surviving;
        }
        self.auth_store.remove_uninstalled(plan)
    }

    fn cleanup_backups(&self, id: &str, plan: &UninstallCleanup) -> Result<(), String> {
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
