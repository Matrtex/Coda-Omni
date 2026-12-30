// QuickJS 独立隔离沙盒执行器：为每个插件或洛雪脚本启动独立轻量 Actor，支持异步 Promise 与超时保护。

use crate::runtime::cookie_jar::{CookieCallScope, PluginCookieStore};
use crate::runtime::host_async::coda_async_op;
use crate::runtime::host_net::coda_fetch;
use crate::runtime::host_ops::{handle_sync_op, SandboxState};
use crate::runtime::native_addon_pool::{ActorShutdown, PluginActorRegistry};
use crate::runtime::shims::{BASE_POLYFILL_JS, CODA_SHIM_JS, LX_SHIM_JS, QPLUG_SHIM_JS};
use futures_util::stream::{FuturesUnordered, StreamExt};
use rquickjs::prelude::Func;
use rquickjs::{AsyncContext, AsyncRuntime, CatchResultExt, CaughtError, Ctx, Function, Promise};
use serde_json::Value;
use std::cell::RefCell;
use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::{mpsc, oneshot, Notify};

#[path = "lx_actor.rs"]
mod lx_actor;
#[path = "js_session.rs"]
mod session;
pub(crate) use session::SessionCall;

const MEMORY_LIMIT_BYTES: usize = 128 * 1024 * 1024;
const DEFAULT_CALL_TIMEOUT_SECS: u64 = 20;
const MAX_CONCURRENT_READS: usize = 6;
const MAX_BACKGROUND_READS: usize = 4;
const CANCEL_CLEANUP_TIMEOUT_MS: u64 = 500;

fn is_high_priority_read(capability: &str, method: &str) -> bool {
    matches!(
        (capability, method),
        ("playback.audio@1", "getAudioSource" | "getTrackQualities")
            | ("catalog@1", _)
            | ("playlist@1", _)
            | ("album@1", _)
            | ("artist@1", _)
            | ("search@1", _)
            | ("lyrics@1", "getLyrics")
            | ("coda.comments@1", "getComments")
            | ("comments@1", "getSongComments")
    )
}

fn is_concurrent_coda_read(kind: SandboxKind, capability: &str, method: &str) -> bool {
    if kind != SandboxKind::Coda {
        return false;
    }
    if is_high_priority_read(capability, method) {
        return true;
    }
    matches!(
        (capability, method),
        ("playback.audio@1", "prefetchTrack")
            | ("recommendations@1", _)
            | ("explore@1", _)
            | (
                "library@1",
                "__playlistSummary"
                    | "getUserLibrary"
                    | "getUserPlaylists"
                    | "getLikedSongs"
                    | "getLikedSongsPage"
                    | "getUserAlbums"
                    | "getFollowedArtists"
                    | "getRecentSongs"
            )
    )
}

/// 仅在调用方显式断开时触发的单次调用取消令牌；正常返回不会触发取消，杜绝误伤并发调用。
pub(super) struct CallCancel {
    pub(super) warming: bool,
    pub(super) pending: std::sync::Mutex<Option<super::segments::Opened>>,
    cancelled: AtomicBool,
    notify: Notify,
}

impl CallCancel {
    pub(super) fn new() -> Self {
        Self {
            warming: false,
            pending: Default::default(),
            cancelled: AtomicBool::new(false),
            notify: Notify::new(),
        }
    }

    pub(super) fn trigger(&self) {
        if !self.cancelled.swap(true, Ordering::AcqRel) {
            self.notify.notify_waiters();
        }
    }

    pub(super) fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::Acquire)
    }

    pub(super) async fn cancelled(&self) {
        loop {
            let notified = self.notify.notified();
            if self.is_cancelled() {
                return;
            }
            notified.await;
        }
    }
}

#[derive(Clone, Default)]
pub(super) struct CallContext {
    pub(super) cancel: Option<Arc<CallCancel>>,
    pub(super) cookies: CookieCallScope,
}

thread_local! {
    static CURRENT_CALL_CTX: RefCell<CallContext> = RefCell::new(CallContext::default());
}

pub(super) fn current_call_context() -> CallContext {
    CURRENT_CALL_CTX.with(|cell| cell.borrow().clone())
}

pub(super) fn current_cookie_ctx() -> CookieCallScope {
    CURRENT_CALL_CTX.with(|cell| cell.borrow().cookies.clone())
}

pub(super) struct CallContextGuard {
    prev: CallContext,
}

impl CallContextGuard {
    pub(super) fn enter(next: CallContext) -> Self {
        let prev = CURRENT_CALL_CTX.with(|cell| cell.replace(next));
        Self { prev }
    }
}

impl Drop for CallContextGuard {
    fn drop(&mut self) {
        let prev = std::mem::take(&mut self.prev);
        CURRENT_CALL_CTX.with(|cell| { let _ = cell.replace(prev); });
    }
}

pub(super) fn drain_ctx_jobs(ctx: &Ctx<'_>) {
    while let Err(job_err) = ctx.drain_jobs() {
        let _ = job_err.into_value(ctx);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SandboxKind {
    Coda,
    Qplug,
    Lx,
}

enum ActorCommand {
    InvokeCoda {
        source_id: String,
        capability: String,
        method: String,
        args_json: String,
        cookies: CookieCallScope,
        session: Option<SessionCall>,
        reply: oneshot::Sender<Result<Value, String>>,
    },
    InspectAuth {
        source_id: String,
        reply: oneshot::Sender<Result<Value, String>>,
    },
    ResolveLx {
        source: String,
        quality: String,
        music_info_json: String,
        reply: oneshot::Sender<Result<Option<String>, String>>,
    },
}

#[derive(Clone)]
pub struct PluginActorHandle {
    high_tx: mpsc::Sender<ActorCommand>,
    normal_tx: mpsc::Sender<ActorCommand>,
    shutdown: ActorShutdown,
    cookies: Arc<PluginCookieStore>,
}

impl PluginActorHandle {
    pub async fn shutdown_and_wait(&self, timeout: Duration) -> Result<(), String> {
        self.cookies.retire();
        self.shutdown.shutdown_and_wait(timeout).await
    }
    pub fn is_exited(&self) -> bool { self.shutdown.is_exited() }
    pub(crate) fn is_stopped(&self) -> bool { self.shutdown.is_stopped() }
    pub(crate) fn cookies(&self) -> &Arc<PluginCookieStore> { &self.cookies }
    pub(crate) fn request_stop(&self) {
        self.cookies.retire();
        self.shutdown.request_stop();
    }
    pub async fn invoke_capability(
        &self, source_id: &str, capability: &str, method: &str, args: &[Value],
    ) -> Result<Value, String> {
        self.invoke_capability_with_cookies(source_id, capability, method, args, CookieCallScope::default()).await
    }
    pub async fn inspect_auth(&self, source_id: &str) -> Result<Value, String> {
        let (reply_tx, reply_rx) = oneshot::channel();
        self.normal_tx
            .send(ActorCommand::InspectAuth { source_id: source_id.to_string(), reply: reply_tx })
            .await
            .map_err(|_| "插件沙盒 Actor 已关闭".to_string())?;
        tokio::time::timeout(Duration::from_secs(5), reply_rx)
            .await
            .map_err(|_| format!("探测 {source_id} 登录能力超时"))?
            .map_err(|_| "插件沙盒未返回登录能力".to_string())?
    }

    pub async fn resolve_lx(&self, source: &str, quality: &str, music_info: &Value) -> Result<Option<String>, String> {
        let music_info_json = serde_json::to_string(music_info).map_err(|e| e.to_string())?;
        let (reply_tx, reply_rx) = oneshot::channel();
        self.normal_tx
            .send(ActorCommand::ResolveLx {
                source: source.to_string(), quality: quality.to_string(), music_info_json, reply: reply_tx,
            })
            .await
            .map_err(|_| "洛雪沙盒 Actor 已关闭".to_string())?;
        tokio::time::timeout(Duration::from_secs(12), reply_rx)
            .await
            .map_err(|_| "洛雪自定义音源解析超时".to_string())?
            .map_err(|_| "洛雪沙盒未返回结果".to_string())?
    }
}

fn format_js_error(ctx: &Ctx<'_>, err: rquickjs::Error) -> String {
    match Err::<(), _>(err).catch(ctx) {
        Err(CaughtError::Exception(ex)) => ex.message().unwrap_or_else(|| "JS 异常".to_string()),
        Err(CaughtError::Value(v)) => format!("JS 抛出值: {v:?}"),
        Err(CaughtError::Error(e)) => e.to_string(),
        Ok(_) => "未知 JS 错误".to_string(),
    }
}

async fn run_promise_string<'js>(ctx: &Ctx<'js>, promise: Promise<'js>) -> Result<String, String> {
    promise
        .into_future::<String>()
        .await
        .map_err(|e| format_js_error(ctx, e))
}

pub async fn spawn_sandbox_actor(
    kind: SandboxKind, state: Arc<SandboxState>, entry_code: String,
) -> Result<PluginActorHandle, String> {
    spawn_sandbox_actor_with_registry(kind, state, entry_code, None).await
}

/// 启动隔离的 QuickJS Actor 线程并向所属 PluginManager 的退出追踪表登记句柄。
pub async fn spawn_sandbox_actor_with_registry(
    kind: SandboxKind, state: Arc<SandboxState>, entry_code: String, actor_registry: Option<Arc<PluginActorRegistry>>,
) -> Result<PluginActorHandle, String> {
    // 绑定主多线程 Tokio 运行时，避免 reqwest 连接池落入短生命周期的插件 current_thread 运行时。
    state.network.bind_io_handle(tokio::runtime::Handle::current());
    let (high_tx, mut high_rx) = mpsc::channel::<ActorCommand>(32);
    let (normal_tx, mut normal_rx) = mpsc::channel::<ActorCommand>(48);
    let (boot_tx, boot_rx) = oneshot::channel::<Result<(), String>>();
    let (shutdown, exit_guard) = match actor_registry {
        Some(ref reg) if kind != SandboxKind::Lx => reg.register(&state.plugin_id),
        _ => ActorShutdown::pair(),
    };
    let shutdown_worker = shutdown.clone();
    let cookies_handle = state.cookies.clone();
    let cookies_worker = state.cookies.clone();

    std::thread::Builder::new()
        .name(format!("coda-qjs-{}", state.plugin_id))
        .spawn(move || {
            let _exit_guard = exit_guard;
            let Ok(rt_tokio) = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
            else {
                let _ = boot_tx.send(Err("创建沙盒局部运行时失败".to_string()));
                return;
            };

            let local = tokio::task::LocalSet::new();
            rt_tokio.block_on(local.run_until(async move {
                let js_rt = match AsyncRuntime::new() {
                    Ok(r) => r,
                    Err(e) => {
                        let _ = boot_tx.send(Err(format!("初始化 QuickJS 引擎失败: {e}")));
                        return;
                    }
                };
                js_rt.set_memory_limit(MEMORY_LIMIT_BYTES).await;

                let js_ctx = match AsyncContext::full(&js_rt).await {
                    Ok(c) => c,
                    Err(e) => {
                        let _ = boot_tx.send(Err(format!("创建 QuickJS 上下文失败: {e}")));
                        return;
                    }
                };

                if kind == SandboxKind::Lx {
                    lx_actor::run(js_rt, js_ctx, state, entry_code, boot_tx, normal_rx).await;
                    return;
                }
                let state_sync = state.clone();
                let state_async = state.clone();
                let boot_result: Result<(), String> = js_ctx
                    .async_with(async |ctx| {
                        let globals = ctx.globals();
                        globals
                            .set(
                                "__host_sync",
                                Func::from(move |op: String, args_json: String| -> String {
                                    handle_sync_op(&state_sync, &op, &args_json)
                                }),
                            )
                            .map_err(|e| format_js_error(&ctx, e))?;

                        let async_fn = coda_async_op(ctx.clone(), state_async.clone())
                            .map_err(|e| format_js_error(&ctx, e))?;
                        globals
                            .set("__host_async", async_fn)
                            .map_err(|e| format_js_error(&ctx, e))?;

                        ctx.eval::<(), _>(BASE_POLYFILL_JS)
                            .map_err(|e| format_js_error(&ctx, e))?;

                        match kind {
                            SandboxKind::Coda => {
                                let fetch = coda_fetch(ctx.clone(), state.clone())
                                    .map_err(|e| format_js_error(&ctx, e))?;
                                globals.set("__host_fetch", fetch).map_err(|e| format_js_error(&ctx, e))?;
                                ctx.eval::<(), _>(CODA_SHIM_JS)
                                    .map_err(|e| format_js_error(&ctx, e))?;
                                let boot_fn: Function = globals
                                    .get("__codaBoot")
                                    .map_err(|e| format_js_error(&ctx, e))?;
                                let prom: Promise = boot_fn
                                    .call((entry_code,))
                                    .map_err(|e| format_js_error(&ctx, e))?;
                                let _ = run_promise_string(&ctx, prom).await?;
                            }
                            SandboxKind::Qplug => {
                                ctx.eval::<(), _>(QPLUG_SHIM_JS)
                                    .map_err(|e| format_js_error(&ctx, e))?;
                                let boot_fn: Function = globals
                                    .get("__codaBoot")
                                    .map_err(|e| format_js_error(&ctx, e))?;
                                let prom: Promise = boot_fn
                                    .call(())
                                    .map_err(|e| format_js_error(&ctx, e))?;
                                let _ = run_promise_string(&ctx, prom).await?;
                            }
                            SandboxKind::Lx => unreachable!(),
                        }
                        Ok::<(), String>(())
                    })
                    .await
                    .map_err(|e| format!("QuickJS 初始化任务失败: {e:?}"))
                    .and_then(|r| r);

                if let Err(err) = boot_result {
                    let _ = boot_tx.send(Err(err));
                    return;
                }
                let _ = boot_tx.send(Ok(()));

                let mut high_closed = false;
                let mut normal_closed = false;
                let mut pending_exclusive: Option<ActorCommand> = None;

                // 整个 Actor 调度与并发读 Future 共享同一个 async_with，避免多任务覆盖 rquickjs 内部单一 AtomicWaker 导致丢唤醒。
                loop {
                    if shutdown_worker.is_stopped() || (high_closed && normal_closed && pending_exclusive.is_none()) {
                        break;
                    }
                    let outcome = js_ctx
                        .async_with(async |ctx| {
                            let mut in_flight: FuturesUnordered<Pin<Box<dyn Future<Output = bool> + '_>>> =
                                FuturesUnordered::new();
                            let mut active_reads: usize = 0;
                            let mut active_bg: usize = 0;

                            loop {
                                if shutdown_worker.is_stopped() {
                                    cookies_worker.retire();
                                    high_closed = true; normal_closed = true; pending_exclusive = None;
                                    high_rx.close(); normal_rx.close();
                                    break;
                                }
                                if pending_exclusive.is_some() && in_flight.is_empty() {
                                    if let Some(excl) = pending_exclusive.take() {
                                        run_exclusive_command(&ctx, excl).await;
                                    }
                                    continue;
                                }
                                if in_flight.is_empty() && high_closed && normal_closed {
                                    break;
                                }
                                let can_high = !high_closed && pending_exclusive.is_none() && active_reads < MAX_CONCURRENT_READS;
                                let can_normal = !normal_closed && pending_exclusive.is_none()
                                    && active_reads < MAX_CONCURRENT_READS && active_bg < MAX_BACKGROUND_READS;

                                tokio::select! {
                                    biased;
                                    _ = shutdown_worker.notified() => {
                                        cookies_worker.retire();
                                        high_closed = true; normal_closed = true; pending_exclusive = None;
                                        high_rx.close(); normal_rx.close();
                                        break;
                                    }
                                    Some(is_high) = in_flight.next(), if !in_flight.is_empty() => {
                                        active_reads = active_reads.saturating_sub(1);
                                        if !is_high { active_bg = active_bg.saturating_sub(1); }
                                    }
                                    recv = high_rx.recv(), if can_high => match recv {
                                        Some(cmd) => pending_exclusive = dispatch_command(
                                            &ctx, kind, cmd, &mut in_flight, &mut active_reads, &mut active_bg,
                                        ),
                                        None => high_closed = true,
                                    },
                                    recv = normal_rx.recv(), if can_normal => match recv {
                                        Some(cmd) => pending_exclusive = dispatch_command(
                                            &ctx, kind, cmd, &mut in_flight, &mut active_reads, &mut active_bg,
                                        ),
                                        None => normal_closed = true,
                                    },
                                }
                            }
                        })
                        .await;
                    match outcome {
                        Ok(()) => break,
                        Err(job_err) => { js_ctx.with(|ctx| { let _ = job_err.into_value(&ctx); }).await; }
                    }
                }
            }));
        })
        .map_err(|e| format!("启动 QuickJS 线程失败: {e}"))?;

    tokio::time::timeout(Duration::from_secs(8), boot_rx)
        .await
        .map_err(|_| "插件初始化超时（8s）".to_string())?
        .map_err(|_| "插件沙盒线程提前退出".to_string())??;

    Ok(PluginActorHandle { high_tx, normal_tx, shutdown, cookies: cookies_handle })
}

fn dispatch_command<'js>(
    ctx: &Ctx<'js>,
    kind: SandboxKind,
    cmd: ActorCommand,
    in_flight: &mut FuturesUnordered<Pin<Box<dyn Future<Output = bool> + 'js>>>,
    active_reads: &mut usize,
    active_bg: &mut usize,
) -> Option<ActorCommand> {
    match cmd {
        ActorCommand::InvokeCoda {
            source_id, capability, method, args_json, cookies, session, mut reply,
        } => {
            if reply.is_closed() {
                return None;
            }
            if !session::allowed(&source_id, &method, session.as_ref()) {
                let _ = reply.send(Err("account_changed".into()));
                return None;
            }
            if session.is_some() || !is_concurrent_coda_read(kind, &capability, &method) {
                return Some(ActorCommand::InvokeCoda {
                    source_id, capability, method, args_json, cookies, session, reply,
                });
            }
            let is_high = is_high_priority_read(&capability, &method);
            let mut token = CallCancel::new();
            token.warming = capability == "playback.audio@1" && method == "prefetchTrack";
            let cancel = Arc::new(token);
            drain_ctx_jobs(ctx);
            let start_res: Result<Promise<'js>, String> = {
                let _guard = CallContextGuard::enter(CallContext { cancel: Some(cancel.clone()), cookies });
                let started = (|| {
                    let globals = ctx.globals();
                    let inv: Function = globals
                        .get("__codaInvoke")
                        .map_err(|e| format_js_error(ctx, e))?;
                    inv.call((source_id, capability, method, args_json))
                        .map_err(|e| format_js_error(ctx, e))
                })();
                drain_ctx_jobs(ctx);
                started
            };
            let prom = match start_res {
                Ok(p) => p,
                Err(e) => {
                    let _ = reply.send(Err(e));
                    return None;
                }
            };
            let ctx_cl = ctx.clone();
            let prom_fut = prom.into_future::<String>();
            *active_reads += 1;
            if !is_high {
                *active_bg += 1;
            }
            in_flight.push(Box::pin(async move {
                let mut prom_fut = prom_fut;
                tokio::select! {
                    biased;
                    _ = reply.closed() => {
                        cancel.trigger();
                        let _ = tokio::time::timeout(
                            Duration::from_millis(CANCEL_CLEANUP_TIMEOUT_MS),
                            &mut prom_fut,
                        )
                        .await;
                    }
                    raw = &mut prom_fut => {
                        let res = raw
                            .map_err(|e| format_js_error(&ctx_cl, e))
                            .and_then(|s| {
                                let wrapped: Value =
                                    serde_json::from_str(&s).map_err(|e| e.to_string())?;
                                Ok(wrapped.get("ok").cloned().unwrap_or(Value::Null))
                            });
                        let _ = reply.send(res);
                    }
                }
                is_high
            }));
            None
        }
        other => Some(other),
    }
}

async fn call_wrapped_json<'js, A: rquickjs::function::IntoArgs<'js>>(
    ctx: &Ctx<'js>,
    fn_name: &str,
    args: A,
) -> Result<Value, String> {
    let inv: Function = ctx
        .globals()
        .get(fn_name)
        .map_err(|e| format_js_error(ctx, e))?;
    let prom: Promise = inv.call(args).map_err(|e| format_js_error(ctx, e))?;
    let raw = run_promise_string(ctx, prom).await?;
    serde_json::from_str(&raw).map_err(|e| e.to_string())
}

async fn run_exclusive_command<'js>(ctx: &Ctx<'js>, cmd: ActorCommand) {
    drain_ctx_jobs(ctx);
    match cmd {
        ActorCommand::InvokeCoda { source_id, capability, method, args_json, cookies, session, reply } => {
            // 排队后还可能等待并发读排空，进入插件前必须再核验一次。
            if reply.is_closed() && method == "postComment" {
                return;
            }
            if !session::allowed(&source_id, &method, session.as_ref()) {
                let _ = reply.send(Err("account_changed".into()));
                return;
            }
            let _guard = CallContextGuard::enter(CallContext { cancel: None, cookies });
            let res = call_wrapped_json(ctx, "__codaInvoke", (source_id, capability, method, args_json))
                .await
                .map(|w| w.get("ok").cloned().unwrap_or(Value::Null));
            // 在放行下一条命令前完成撤权，不能依赖调用方仍在等待回执。
            if let Some(session) = session.filter(|_| crate::runtime::plugin_manager::reports_revocation(&res)) {
                if !session.revoke().await {
                    let _ = reply.send(Err("account_changed".into()));
                    return;
                }
            }
            let _ = reply.send(res);
        }
        ActorCommand::InspectAuth { source_id, reply } => {
            let _guard = CallContextGuard::enter(CallContext::default());
            let res = call_wrapped_json(ctx, "__codaInspectAuth", (source_id,))
                .await
                .map(|w| w.get("ok").cloned().unwrap_or(w));
            let _ = reply.send(res);
        }
        ActorCommand::ResolveLx { .. } => unreachable!(),
    }
}
