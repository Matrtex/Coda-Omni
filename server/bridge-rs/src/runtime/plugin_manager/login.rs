// 登录绑定请求开始时的账号代次、扫码取消标记和插件宿主，禁止迟到的响应跨退出、取消或换包提交。
use super::{PluginManager, PluginSlot};
use crate::domain::{auth_store::RestoreOutcome, session_scope::Scope};
use crate::runtime::cookie_jar::{CookieCallScope, CookieStage};
use crate::runtime::js_runtime::PluginActorHandle;
use serde_json::Value;
use std::{
    collections::{HashMap, HashSet},
    sync::{
        atomic::{AtomicBool, AtomicU8, Ordering},
        Arc, Mutex, OnceLock,
    },
    time::{Duration, Instant},
};
use tokio::sync::{OnceCell, OwnedRwLockWriteGuard};

const OUTCOME_ABORTED: u8 = 0;
const OUTCOME_PARKED: u8 = 1;
const OUTCOME_COMMITTED: u8 = 2;
const QR_CANCELLED_MSG: &str = "扫码登录已取消，请重新发起";

struct QrSessionEntry {
    cancelled: Arc<AtomicBool>,
    in_flight: Option<Arc<CookieStage>>,
    touched: Instant,
}

/// 按 `(source, qr_key)` 同时跟踪待续与在途扫码会话的取消状态，确保取消与提交/续期原子互斥。
#[derive(Default)]
pub(super) struct QrSessionTracker {
    entries: Mutex<HashMap<(String, String), QrSessionEntry>>,
}

impl QrSessionTracker {
    fn prune(map: &mut HashMap<(String, String), QrSessionEntry>) {
        if map.len() > 256 {
            let cutoff = Instant::now() - Duration::from_secs(600);
            map.retain(|_, v| v.in_flight.is_some() || v.touched >= cutoff);
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<(String, String), QrSessionEntry>> {
        self.entries.lock().unwrap_or_else(|e| e.into_inner())
    }
}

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
    qr_key: Option<String>,
    qr_cancelled: Option<Arc<AtomicBool>>,
    access: OnceCell<OwnedRwLockWriteGuard<()>>,
    session: OnceLock<(Arc<PluginActorHandle>, Arc<CookieStage>)>,
    outcome: AtomicU8,
}

impl PluginManager {
    pub(crate) fn begin_login<'a>(
        &'a self,
        source: &'a str,
    ) -> Result<LoginAttempt<'a>, &'static str> {
        self.open_login(source, false, None, None)
    }

    pub(crate) fn resume_login<'a>(
        &'a self,
        source: &'a str,
    ) -> Result<LoginAttempt<'a>, &'static str> {
        self.open_login(source, true, None, None)
    }

    pub(crate) fn resume_qr_login<'a>(
        &'a self,
        source: &'a str,
        key: String,
    ) -> Result<LoginAttempt<'a>, &'static str> {
        let qr_cancelled = if key.is_empty() {
            None
        } else {
            let mut map = self.qr_sessions.lock();
            QrSessionTracker::prune(&mut map);
            let k = (source.to_string(), key.clone());
            if let Some(entry) = map.get_mut(&k) {
                if entry.cancelled.load(Ordering::Acquire) {
                    return Err(QR_CANCELLED_MSG);
                }
                entry.touched = Instant::now();
                Some(entry.cancelled.clone())
            } else {
                let flag = Arc::new(AtomicBool::new(false));
                map.insert(
                    k,
                    QrSessionEntry {
                        cancelled: flag.clone(),
                        in_flight: None,
                        touched: Instant::now(),
                    },
                );
                Some(flag)
            }
        };
        let qr_key = (!key.is_empty()).then_some(key);
        self.open_login(source, true, qr_key, qr_cancelled)
    }

    fn open_login<'a>(
        &'a self,
        source: &'a str,
        reuse_pending: bool,
        qr_key: Option<String>,
        qr_cancelled: Option<Arc<AtomicBool>>,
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
            qr_key,
            qr_cancelled,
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

    /// 显式取消扫码：先原子标记该 `(source, key)` 失效并关闭待续/在途暂存，再在隔离暂存下执行取消回调并丢弃其 Cookie 变更。
    pub(crate) async fn cancel_qr_login(&self, source: &str, key: &str) {
        let slot = self
            .get_source_runtime(source)
            .and_then(|rt| self.slot(&rt.plugin_id).ok());
        let actor = match &slot {
            Some(s) => s.current_actor().await,
            None => None,
        };
        {
            let mut map = self.qr_sessions.lock();
            QrSessionTracker::prune(&mut map);
            if !key.is_empty() {
                let entry = map
                    .entry((source.to_string(), key.to_string()))
                    .or_insert_with(|| QrSessionEntry {
                        cancelled: Arc::new(AtomicBool::new(true)),
                        in_flight: None,
                        touched: Instant::now(),
                    });
                entry.cancelled.store(true, Ordering::Release);
                entry.touched = Instant::now();
                if let Some(stage) = entry.in_flight.take() {
                    stage.close();
                }
            }
            if let Some(ref actor) = actor {
                if key.is_empty() {
                    actor.cookies().discard_pending(source);
                } else {
                    actor.cookies().discard_pending_qr(source, key);
                }
            }
        }
        // 若存在在途轮询占用写锁，不再阻塞等待取消回调；轮询退出时会自动丢弃暂存并重建宿主。
        let Some(slot) = slot else { return };
        let Ok(_access) = slot.access.try_read() else { return };
        let Some(actor) = slot.current_actor().await else { return };
        let throwaway = actor.cookies().new_throwaway_stage();
        let scope = self.auth_store.scope(source);
        let cookies = CookieCallScope::staged(throwaway.clone(), scope, None);
        let _ = actor
            .invoke_capability_with_cookies(
                source,
                "auth@1",
                "cancelQr",
                &[Value::String(key.to_string())],
                cookies,
            )
            .await;
        throwaway.close();
    }
}

impl LoginAttempt<'_> {
    pub(crate) fn plugin_id(&self) -> &str {
        &self.slot.entry.id
    }

    pub(crate) fn current(&self) -> bool {
        self.scope.current() && !self.is_qr_cancelled()
    }

    fn is_qr_cancelled(&self) -> bool {
        self.qr_cancelled
            .as_ref()
            .is_some_and(|flag| flag.load(Ordering::Acquire))
    }

    // 二次验证、短信验证码等非扫码中间步骤需要沿用插件内的挑战状态。
    pub(crate) fn keep_challenge(&self) {
        if let Some((actor, stage)) = self.session.get() {
            actor
                .cookies()
                .park_challenge(self.source, self.scope.clone(), None, None, stage.clone());
        }
        self.outcome.store(OUTCOME_PARKED, Ordering::Release);
    }

    // 新建扫码会话成功后登记 `(source, key)` 并挂起暂存 Cookie，使后续取消与轮询共享同一取消标记。
    pub(crate) fn register_qr_challenge(&self, key: String) -> Result<(), &'static str> {
        if key.is_empty() {
            self.keep_challenge();
            return Ok(());
        }
        if !self.scope.current() {
            return Err("账号或插件已变更，请重试登录");
        }
        let mut map = self.manager.qr_sessions.lock();
        QrSessionTracker::prune(&mut map);
        let k = (self.source.to_string(), key.clone());
        if let Some(old) = map.remove(&k) {
            old.cancelled.store(true, Ordering::Release);
            if let Some(stage) = old.in_flight {
                stage.close();
            }
        }
        let flag = Arc::new(AtomicBool::new(false));
        map.insert(
            k,
            QrSessionEntry {
                cancelled: flag.clone(),
                in_flight: None,
                touched: Instant::now(),
            },
        );
        if let Some((actor, stage)) = self.session.get() {
            actor.cookies().park_challenge(
                self.source,
                self.scope.clone(),
                Some(key),
                Some(flag),
                stage.clone(),
            );
        }
        self.outcome.store(OUTCOME_PARKED, Ordering::Release);
        Ok(())
    }

    // 扫码轮询返回等待态时原子复核取消标记；已取消则直接拒绝并不再挂起暂存，杜绝复活已取消扫码。
    pub(crate) fn keep_qr_challenge(&self) -> Result<(), &'static str> {
        let Some(ref key) = self.qr_key else {
            self.keep_challenge();
            return Ok(());
        };
        let mut map = self.manager.qr_sessions.lock();
        if self.is_qr_cancelled() {
            return Err(QR_CANCELLED_MSG);
        }
        let k = (self.source.to_string(), key.clone());
        let entry = map.get_mut(&k).ok_or(QR_CANCELLED_MSG)?;
        if entry.cancelled.load(Ordering::Acquire) {
            return Err(QR_CANCELLED_MSG);
        }
        if !self.scope.current() {
            return Err("账号或插件已变更，请重试登录");
        }
        if let Some((actor, stage)) = self.session.get() {
            if actor.is_stopped() || stage.is_closed() {
                return Err(QR_CANCELLED_MSG);
            }
            if entry
                .in_flight
                .as_ref()
                .is_some_and(|cur| Arc::ptr_eq(cur, stage))
            {
                entry.in_flight = None;
            }
            entry.touched = Instant::now();
            actor.cookies().park_challenge(
                self.source,
                self.scope.clone(),
                Some(key.clone()),
                Some(entry.cancelled.clone()),
                stage.clone(),
            );
        }
        self.outcome.store(OUTCOME_PARKED, Ordering::Release);
        Ok(())
    }

    fn check(&self) -> Result<(), LoginFailure> {
        if self.is_qr_cancelled() {
            return Err(LoginFailure::Retry(QR_CANCELLED_MSG));
        }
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
        let (original, stage) = if let Some(pair) = self.session.get() {
            pair
        } else {
            let stage = if let Some(ref key) = self.qr_key {
                let mut map = self.manager.qr_sessions.lock();
                let k = (self.source.to_string(), key.clone());
                let entry = map
                    .get_mut(&k)
                    .filter(|e| !e.cancelled.load(Ordering::Acquire))
                    .ok_or(LoginFailure::Retry(QR_CANCELLED_MSG))?;
                let stage = actor.cookies().begin_stage(
                    self.source,
                    &self.scope,
                    self.reuse_pending,
                    Some(key.as_str()),
                );
                entry.in_flight = Some(stage.clone());
                entry.touched = Instant::now();
                stage
            } else {
                actor
                    .cookies()
                    .begin_stage(self.source, &self.scope, self.reuse_pending, None)
            };
            self.session.get_or_init(|| (actor.clone(), stage))
        };
        if self.is_qr_cancelled() {
            return Err(LoginFailure::Retry(QR_CANCELLED_MSG));
        }
        if !Arc::ptr_eq(original, &actor) || actor.is_stopped() || stage.is_closed() {
            return Err(LoginFailure::Retry("插件实例已变更，请重试登录"));
        }
        let cookies =
            CookieCallScope::staged(stage.clone(), self.scope.clone(), self.qr_cancelled.clone());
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
        // 资料能力可选，但不能吞掉登录期间发生的清理、取消或代次变更。
        let optional = |result| match result {
            Ok(ref v) if revoked(v) => Err("账号授权已失效，请重新登录"),
            Err(LoginFailure::Host(ref e)) if revoked_error(e) => Err("账号授权已失效，请重新登录"),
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
        // 持有 qr_sessions 锁跨越会话提交，保证扫码取消与最终落盘原子互斥。
        let mut qr_map = self.manager.qr_sessions.lock();
        if self.is_qr_cancelled() {
            return Err(QR_CANCELLED_MSG);
        }
        if let Some(ref key) = self.qr_key {
            if qr_map
                .get(&(self.source.to_string(), key.clone()))
                .is_none_or(|e| e.cancelled.load(Ordering::Acquire))
            {
                return Err(QR_CANCELLED_MSG);
            }
        }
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
        let cookie_delta = self
            .session
            .get()
            .and_then(|(_, stage)| stage.diff_if_open());
        self.manager.auth_store.save_checked(
            self.source,
            creds,
            profile,
            membership,
            Some((id, site)),
            cookie_delta,
            || {
                self.scope.current()
                    && !self.is_qr_cancelled()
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
            |commit_seq| {
                let Some((actor, stage)) = self.session.get() else {
                    return true;
                };
                match actor.cookies().commit_stage(self.source, stage, commit_seq) {
                    Ok(flushed) => flushed,
                    Err(err) => {
                        self.manager.push_log(
                            id,
                            "warn",
                            format!("插件 Cookie 文件暂未替换，已写入待重放提交记录: {err}"),
                        );
                        false
                    }
                }
            },
        )?;
        if let Some(ref key) = self.qr_key {
            qr_map.remove(&(self.source.to_string(), key.clone()));
        }
        self.outcome.store(OUTCOME_COMMITTED, Ordering::Release);
        Ok(())
    }
}

impl Drop for LoginAttempt<'_> {
    fn drop(&mut self) {
        if self.outcome.load(Ordering::Acquire) != OUTCOME_ABORTED {
            return;
        }
        if let (Some(ref key), Some((_, stage))) = (&self.qr_key, self.session.get()) {
            let mut map = self.manager.qr_sessions.lock();
            if let Some(entry) = map.get_mut(&(self.source.to_string(), key.clone())) {
                if entry
                    .in_flight
                    .as_ref()
                    .is_some_and(|cur| Arc::ptr_eq(cur, stage))
                {
                    entry.in_flight = None;
                }
            }
        }
        // 取消或失败请求必须隔离。独占锁仍在，后续登录尚未开始；只停用本次真正调用过的实例。
        if let Some((actor, stage)) = self.session.get() {
            stage.close();
            if let Some(ref key) = self.qr_key {
                actor.cookies().discard_pending_qr(self.source, key);
            } else {
                actor.cookies().discard_pending(self.source);
            }
            self.slot.rebuild.store(true, Ordering::Release);
            actor.request_stop();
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
                    manager.auth_store.record_restore(&id, &scope, RestoreOutcome::Suspended);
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
            let restored = reply.is_ok_and(|v| v != false && v["ok"] != false && v["loggedIn"] != false);
            manager.auth_store.record_restore(&id, &scope, if restored { RestoreOutcome::Restored } else { RestoreOutcome::Suspended });
            if restored {
                sessions.insert(id);
            }
        }
        Ok(sessions)
    }
}

// 只接受明确的会话错误，资料为空、超时、上游失败均不代表撤权。
pub(super) fn revoked(v: &Value) -> bool {
    let fields = [&v["code"], &v["reason"], &v["status"], &v["statusCode"]];
    if fields.iter().any(|f| **f == "account_changed") {
        return false;
    }
    v["loggedIn"] == false
        || v["revoked"] == true
        || fields.into_iter().any(|f| *f == 401 || f.as_str().is_some_and(revoked_error))
}

pub(super) fn revoked_error(e: &str) -> bool {
    matches!(
        e.trim().strip_prefix("Error: ").unwrap_or(e.trim()),
        "login_required" | "session_revoked" | "session_expired" | "invalid_session" | "unauthorized" | "401"
    )
}

pub(crate) fn reports_revocation(result: &Result<Value, String>) -> bool {
    result.as_ref().map_or_else(|e| revoked_error(e), revoked)
}
