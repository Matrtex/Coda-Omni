// 登录绑定请求开始时的账号代次和插件宿主，禁止迟到的响应跨退出或换包提交。
use super::{PluginManager, PluginSlot};
use crate::domain::session_scope::Scope;
use crate::runtime::cookie_jar::{CookieCallScope, CookieStage};
use crate::runtime::js_runtime::PluginActorHandle;
use serde_json::Value;
use std::{
    collections::{HashMap, HashSet},
    sync::{
        atomic::{AtomicU8, Ordering},
        Arc, OnceLock,
    },
};
use tokio::sync::{OnceCell, OwnedRwLockWriteGuard};

const OUTCOME_ABORTED: u8 = 0;
const OUTCOME_CHALLENGE: u8 = 1;
const OUTCOME_COMMITTED: u8 = 2;

pub(crate) enum LoginFailure {
    Retry(&'static str),
    Host(String),
}

pub(crate) struct LoginAttempt<'a> {
    manager: &'a PluginManager,
    source: &'a str,
    slot: Arc<PluginSlot>,
    scope: Scope,
    reuse_pending: bool,
    access: OnceCell<OwnedRwLockWriteGuard<()>>,
    session: OnceLock<(Arc<PluginActorHandle>, Arc<CookieStage>)>,
    outcome: AtomicU8,
}

impl PluginManager {
    pub(crate) fn begin_login<'a>(
        &'a self,
        source: &'a str,
    ) -> Result<LoginAttempt<'a>, &'static str> {
        self.open_login(source, false)
    }

    pub(crate) fn resume_login<'a>(
        &'a self,
        source: &'a str,
    ) -> Result<LoginAttempt<'a>, &'static str> {
        self.open_login(source, true)
    }

    fn open_login<'a>(
        &'a self,
        source: &'a str,
        reuse_pending: bool,
    ) -> Result<LoginAttempt<'a>, &'static str> {
        const CHANGED: &str = "账号或插件已变更，请重试登录";
        let _registry = self.login_registry(source)?;
        let scope = self.auth_store.scope(source);
        let rt = self.get_source_runtime(source).ok_or(CHANGED)?;
        let slot = self.slot(&rt.plugin_id).map_err(|_| CHANGED)?;
        Ok(LoginAttempt {
            manager: self,
            source,
            slot,
            scope,
            reuse_pending,
            access: OnceCell::new(),
            session: OnceLock::new(),
            outcome: AtomicU8::new(OUTCOME_ABORTED),
        })
    }

    pub(crate) async fn discard_pending_login_cookies(&self, source: &str) {
        let Some(rt) = self.get_source_runtime(source) else {
            return;
        };
        let Ok(slot) = self.slot(&rt.plugin_id) else {
            return;
        };
        if let Some(actor) = slot.current_actor().await {
            actor.cookies().discard_pending(source);
        }
    }
}

impl LoginAttempt<'_> {
    pub(crate) fn plugin_id(&self) -> &str {
        &self.slot.entry.id
    }

    pub(crate) fn current(&self) -> bool {
        self.scope.current()
    }

    // 二次验证、扫码等待等中间步骤需要沿用插件内的挑战状态。
    pub(crate) fn keep_challenge(&self) {
        self.outcome.store(OUTCOME_CHALLENGE, Ordering::Release);
    }

    fn check(&self) -> Result<(), LoginFailure> {
        drop(
            self.manager
                .login_registry(self.source)
                .map_err(LoginFailure::Retry)?,
        );
        if !self.scope.current() {
            return Err(LoginFailure::Retry("账号或插件已变更，请重试登录"));
        }
        Ok(())
    }

    pub(crate) async fn invoke(&self, method: &str, args: &[Value]) -> Result<Value, LoginFailure> {
        // 同一实例串行登录，普通调用不能看到插件已切换但会话表还未确认的账号。
        self.access
            .get_or_init(|| self.slot.access.clone().write_owned())
            .await;
        self.check()?;
        let actor = self
            .slot
            .acquire_inner(self.manager, self.source, "auth@1", method)
            .await;
        self.check()?;
        let actor = actor.map_err(LoginFailure::Host)?;
        let (original, stage) = self.session.get_or_init(|| {
            let stage = actor
                .cookies()
                .begin_stage(self.source, &self.scope, self.reuse_pending);
            (actor.clone(), stage)
        });
        if !Arc::ptr_eq(original, &actor) || actor.is_stopped() || stage.is_closed() {
            return Err(LoginFailure::Retry("插件实例已变更，请重试登录"));
        }
        let cookies = CookieCallScope::staged(stage.clone(), self.scope.clone());
        let result = actor
            .invoke_capability_with_cookies(self.source, "auth@1", method, args, cookies)
            .await;
        self.check()?;
        result.map_err(LoginFailure::Host)
    }

    pub(crate) async fn profile(
        &self,
        creds: &HashMap<String, String>,
    ) -> Result<(Option<Value>, Option<Value>), &'static str> {
        let args = [serde_json::json!(creds)];
        // 资料能力可选，但不能吞掉登录期间发生的清理或代次变更。
        let optional = |result| match result {
            Ok(Value::Null) | Err(LoginFailure::Host(_)) => Ok(None),
            Ok(value) => Ok(Some(value)),
            Err(LoginFailure::Retry(message)) => Err(message),
        };
        let profile = optional(self.invoke("getProfile", &args).await)?;
        let membership = optional(self.invoke("getMembership", &args).await)?;
        Ok((profile, membership))
    }

    pub(crate) fn commit(
        &self,
        creds: HashMap<String, String>,
        profile: Option<Value>,
        membership: Option<Value>,
        site: Option<String>,
    ) -> Result<(), &'static str> {
        let _registry = self.manager.login_registry(self.source)?;
        let id = &self.slot.entry.id;
        // 发布顺序与 PluginSlot::publish 相同。锁定来源和宿主映射直到会话写锁内复核完毕。
        let actors = self
            .manager
            .actors
            .read()
            .map_err(|_| "宿主不可用，请重试登录")?;
        let sources = self
            .manager
            .sources
            .read()
            .map_err(|_| "来源不可用，请重试登录")?;
        self.manager.auth_store.save_checked(
            self.source,
            creds,
            profile,
            membership,
            Some((id, site)),
            || {
                self.scope.current()
                    && actors
                        .get(id)
                        .is_some_and(|live| Arc::ptr_eq(live, &self.slot))
                    && sources
                        .get(self.source)
                        .is_some_and(|rt| &rt.plugin_id == id)
                    && self
                        .session
                        .get()
                        .is_none_or(|(actor, stage)| !actor.is_stopped() && !stage.is_closed())
            },
            || {
                if let Some((actor, stage)) = self.session.get() {
                    if let Err(err) = actor.cookies().commit_stage(self.source, stage) {
                        self.manager.push_log(
                            id,
                            "warn",
                            format!("保存插件持久化 Cookie 失败: {err}"),
                        );
                    }
                }
            },
        )?;
        self.outcome.store(OUTCOME_COMMITTED, Ordering::Release);
        Ok(())
    }
}

impl Drop for LoginAttempt<'_> {
    fn drop(&mut self) {
        match self.outcome.load(Ordering::Acquire) {
            OUTCOME_COMMITTED => {}
            OUTCOME_CHALLENGE => {
                if let Some((actor, stage)) = self.session.get() {
                    actor
                        .cookies()
                        .park_challenge(self.source, self.scope.clone(), stage.clone());
                }
            }
            _ => {
                // 取消请求也必须隔离。独占锁仍在，后续登录尚未开始；只停用本次真正调用过的实例。
                // 退出会撤销旧代次，重建时只读取当时仍有效的会话，不把请求开始时的账号写回。
                if let Some((actor, stage)) = self.session.get() {
                    stage.close();
                    actor.cookies().discard_pending(self.source);
                    self.slot.rebuild.store(true, Ordering::Release);
                    actor.request_stop();
                }
            }
        }
    }
}

impl PluginSlot {
    // 已持有启动锁，直接向尚未对外开放的新实例恢复同包各来源，避免递归 acquire。
    pub(super) async fn restore_committed(
        &self,
        manager: &PluginManager,
        actor: &PluginActorHandle,
    ) -> Result<HashSet<String>, String> {
        let mut sessions = HashSet::new();
        for id in manager.auth_store.list_ids() {
            let scope = manager.auth_store.scope(&id);
            let Some(saved) = manager.auth_store.get(&id) else {
                continue;
            };
            let eligible = || {
                scope.current()
                    && manager
                        .slot(&self.entry.id)
                        .is_ok_and(|s| std::ptr::eq(s.as_ref(), self))
                    && manager
                        .get_source_runtime(&id)
                        .is_some_and(|rt| rt.plugin_id == self.entry.id)
                    && manager.permits_session(&id, &self.entry, &saved)
            };
            if !eligible() {
                continue;
            }
            let args = [serde_json::json!(saved.credentials)];
            let cookies = CookieCallScope::live(Some(scope.clone()));
            if let Some((_, site)) = &saved.web_binding {
                let auth = actor.inspect_auth(&id).await?;
                if crate::http::auth::web_grant_origin(&auth).as_ref() != Some(site)
                    || !eligible()
                    || !matches!(
                        actor
                            .invoke_capability_with_cookies(
                                &id,
                                "auth@1",
                                "validate",
                                &args,
                                cookies.clone(),
                            )
                            .await,
                        Ok(Value::Bool(true))
                    )
                {
                    manager.auth_store.record_restore(&id, &scope, false);
                    continue;
                }
            }
            if !eligible() {
                return Err("会话已变更，请重试".into());
            }
            let reply = actor
                .invoke_capability_with_cookies(&id, "auth@1", "restoreSession", &args, cookies)
                .await;
            if !eligible() {
                return Err("会话已变更，请重试".into());
            }
            let restored = reply.is_ok_and(|v| v != false && v["ok"] != false);
            manager.auth_store.record_restore(&id, &scope, restored);
            if restored {
                sessions.insert(id);
            }
        }
        Ok(sessions)
    }
}
