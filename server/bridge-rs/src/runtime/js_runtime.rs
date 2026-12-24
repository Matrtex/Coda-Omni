// QuickJS 独立隔离沙盒执行器：为每个插件或洛雪脚本启动独立轻量 Actor，支持异步 Promise 与超时保护。

use crate::runtime::host_net::{coda_fetch, handle_async_op};
use crate::runtime::host_ops::{handle_sync_op, SandboxState};
use crate::runtime::shims::{BASE_POLYFILL_JS, CODA_SHIM_JS, LX_SHIM_JS, QPLUG_SHIM_JS};
use rquickjs::function::Async;
use rquickjs::prelude::Func;
use rquickjs::{AsyncContext, AsyncRuntime, CatchResultExt, CaughtError, Ctx, Function, Promise};
use serde_json::Value;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::{mpsc, oneshot, watch};

const MEMORY_LIMIT_BYTES: usize = 128 * 1024 * 1024;
const DEFAULT_CALL_TIMEOUT_SECS: u64 = 20;

tokio::task_local! {
    static MEDIA_REQUEST: watch::Receiver<()>;
}

// 只约束当前曲目的网络读取，登录、资料库写入等操作仍按原顺序执行到结束。
pub(super) fn media_request() -> Option<watch::Receiver<()>> {
    MEDIA_REQUEST.try_with(Clone::clone).ok()
}

async fn run_media_call<T>(
    reply: &mut oneshot::Sender<Result<Value, String>>,
    call: impl std::future::Future<Output = T>,
) -> T {
    let (lifetime, cancel) = watch::channel(());
    let scoped = MEDIA_REQUEST.scope(cancel, call);
    tokio::pin!(scoped);
    tokio::select! {
        biased;
        _ = reply.closed() => {
            // 让插件收到请求中止并执行自己的清理，避免丢下旧 Promise 与下一首歌共用上下文。
            drop(lifetime);
            scoped.await
        }
        result = &mut scoped => result,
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
    tx: mpsc::Sender<ActorCommand>,
}

impl PluginActorHandle {
    pub async fn invoke_capability(
        &self,
        source_id: &str,
        capability: &str,
        method: &str,
        args: &[Value],
    ) -> Result<Value, String> {
        let args_json = serde_json::to_string(args).map_err(|e| e.to_string())?;
        let (reply_tx, reply_rx) = oneshot::channel();
        self.tx
            .send(ActorCommand::InvokeCoda {
                source_id: source_id.to_string(),
                capability: capability.to_string(),
                method: method.to_string(),
                args_json,
                reply: reply_tx,
            })
            .await
            .map_err(|_| "插件沙盒 Actor 已关闭".to_string())?;

        tokio::time::timeout(Duration::from_secs(DEFAULT_CALL_TIMEOUT_SECS), reply_rx)
            .await
            .map_err(|_| format!("调用 {source_id}.{capability}.{method} 超时"))?
            .map_err(|_| "插件沙盒未返回结果".to_string())?
    }

    pub async fn inspect_auth(&self, source_id: &str) -> Result<Value, String> {
        let (reply_tx, reply_rx) = oneshot::channel();
        self.tx
            .send(ActorCommand::InspectAuth {
                source_id: source_id.to_string(),
                reply: reply_tx,
            })
            .await
            .map_err(|_| "插件沙盒 Actor 已关闭".to_string())?;

        tokio::time::timeout(Duration::from_secs(5), reply_rx)
            .await
            .map_err(|_| format!("探测 {source_id} 登录能力超时"))?
            .map_err(|_| "插件沙盒未返回登录能力".to_string())?
    }

    pub async fn resolve_lx(
        &self,
        source: &str,
        quality: &str,
        music_info: &Value,
    ) -> Result<Option<String>, String> {
        let music_info_json = serde_json::to_string(music_info).map_err(|e| e.to_string())?;
        let (reply_tx, reply_rx) = oneshot::channel();
        self.tx
            .send(ActorCommand::ResolveLx {
                source: source.to_string(),
                quality: quality.to_string(),
                music_info_json,
                reply: reply_tx,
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
        Err(CaughtError::Exception(ex)) => {
            let msg = ex.message().unwrap_or_else(|| "JS 异常".to_string());
            if let Some(stack) = ex.stack() {
                if !stack.trim().is_empty() {
                    return format!("{msg}");
                }
            }
            msg
        }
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

/// 启动隔离的 QuickJS Actor 线程并执行插件引导脚本。
pub async fn spawn_sandbox_actor(
    kind: SandboxKind,
    state: Arc<SandboxState>,
    entry_code: String,
) -> Result<PluginActorHandle, String> {
    let (cmd_tx, mut cmd_rx) = mpsc::channel::<ActorCommand>(32);
    let (boot_tx, boot_rx) = oneshot::channel::<Result<(), String>>();

    std::thread::Builder::new()
        .name(format!("coda-qjs-{}", state.plugin_id))
        .spawn(move || {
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

                        let async_fn = Function::new(
                            ctx.clone(),
                            Async(move |op: String, args_json: String| {
                                let st = state_async.clone();
                                async move { Ok::<String, rquickjs::Error>(handle_async_op(st, op, args_json).await) }
                            }),
                        )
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
                            SandboxKind::Lx => {
                                ctx.eval::<(), _>(LX_SHIM_JS)
                                    .map_err(|e| format_js_error(&ctx, e))?;
                                let boot_fn: Function = globals
                                    .get("__lxBoot")
                                    .map_err(|e| format_js_error(&ctx, e))?;
                                let prom: Promise = boot_fn
                                    .call((entry_code,))
                                    .map_err(|e| format_js_error(&ctx, e))?;
                                let _ = run_promise_string(&ctx, prom).await?;
                            }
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

                while let Some(cmd) = cmd_rx.recv().await {
                    match cmd {
                        ActorCommand::InvokeCoda {
                            source_id,
                            capability,
                            method,
                            args_json,
                            mut reply,
                        } => {
                            if reply.is_closed() {
                                continue;
                            }
                            let media_read = kind == SandboxKind::Coda && matches!(
                                (capability.as_str(), method.as_str()),
                                ("lyrics@1", "getLyrics")
                                    | ("coda.comments@1", "getComments")
                                    | ("comments@1", "getSongComments")
                                    | ("playback.audio@1", "getTrackQualities" | "getAudioSource")
                            );
                            let call = js_ctx
                                .async_with(async |ctx| {
                                    let globals = ctx.globals();
                                    let inv: Function = globals
                                        .get("__codaInvoke")
                                        .map_err(|e| format_js_error(&ctx, e))?;
                                    let prom: Promise = inv
                                        .call((source_id, capability, method, args_json))
                                        .map_err(|e| format_js_error(&ctx, e))?;
                                    let raw = run_promise_string(&ctx, prom).await?;
                                    let wrapped: Value =
                                        serde_json::from_str(&raw).map_err(|e| e.to_string())?;
                                    Ok::<Value, String>(wrapped.get("ok").cloned().unwrap_or(Value::Null))
                                });
                            let outcome = if media_read {
                                run_media_call(&mut reply, call).await
                            } else {
                                call.await
                            };
                            let res = outcome.map_err(|e| format!("QuickJS 调用调度失败: {e:?}"))
                                .and_then(|r| r);
                            let _ = reply.send(res);
                        }
                        ActorCommand::InspectAuth { source_id, reply } => {
                            let res: Result<Value, String> = js_ctx
                                .async_with(async |ctx| {
                                    let globals = ctx.globals();
                                    let inv: Function = globals
                                        .get("__codaInspectAuth")
                                        .map_err(|e| format_js_error(&ctx, e))?;
                                    let prom: Promise = inv
                                        .call((source_id,))
                                        .map_err(|e| format_js_error(&ctx, e))?;
                                    let raw = run_promise_string(&ctx, prom).await?;
                                    let wrapped: Value =
                                        serde_json::from_str(&raw).map_err(|e| e.to_string())?;
                                    Ok::<Value, String>(
                                        wrapped.get("ok").cloned().unwrap_or(wrapped),
                                    )
                                })
                                .await
                                .map_err(|e| format!("QuickJS 登录探测失败: {e:?}"))
                                .and_then(|r| r);
                            let _ = reply.send(res);
                        }
                        ActorCommand::ResolveLx {
                            source,
                            quality,
                            music_info_json,
                            reply,
                        } => {
                            let res: Result<Option<String>, String> = js_ctx
                                .async_with(async |ctx| {
                                    let globals = ctx.globals();
                                    let inv: Function = globals
                                        .get("__lxResolve")
                                        .map_err(|e| format_js_error(&ctx, e))?;
                                    let prom: Promise = inv
                                        .call((source, quality, music_info_json))
                                        .map_err(|e| format_js_error(&ctx, e))?;
                                    let raw = run_promise_string(&ctx, prom).await?;
                                    let wrapped: Value =
                                        serde_json::from_str(&raw).map_err(|e| e.to_string())?;
                                    Ok::<Option<String>, String>(
                                        wrapped
                                            .get("ok")
                                            .and_then(|v| v.as_str())
                                            .map(|s| s.to_string()),
                                    )
                                })
                                .await
                                .map_err(|e| format!("QuickJS 洛雪解析失败: {e:?}"))
                                .and_then(|r| r);
                            let _ = reply.send(res);
                        }
                    }
                }
            }));
        })
        .map_err(|e| format!("启动 QuickJS 线程失败: {e}"))?;

    tokio::time::timeout(Duration::from_secs(8), boot_rx)
        .await
        .map_err(|_| "插件初始化超时（8s）".to_string())?
        .map_err(|_| "插件沙盒线程提前退出".to_string())??;

    Ok(PluginActorHandle { tx: cmd_tx })
}
