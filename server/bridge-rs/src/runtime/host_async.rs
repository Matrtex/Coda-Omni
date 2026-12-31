// QuickJS 异步宿主调用桥接：透传 CallCancel 取消令牌并在 Promise 回调恢复上下文，确保切歌立即终止在途原生扩展与休眠。

use crate::runtime::host_net::{run_lx_http, run_qplug_http};
use crate::runtime::host_ops::SandboxState;
use crate::runtime::js_runtime::CallCancel;
use serde_json::{json, Value};
use std::sync::Arc;
use std::time::Duration;

fn ok_json(v: Value) -> String {
    json!({ "ok": v }).to_string()
}

fn err_json(code: &str, msg: impl Into<String>) -> String {
    json!({ "__err": true, "code": code, "message": msg.into() }).to_string()
}

/// 将 `__host_async` 绑定为支持 CallCancel 透传与微任务上下文恢复的 QuickJS 函数。
pub(super) fn coda_async_op<'js>(
    ctx: rquickjs::Ctx<'js>,
    state: Arc<SandboxState>,
) -> rquickjs::Result<rquickjs::Function<'js>> {
    use rquickjs::{Ctx, Function, Promise};

    Function::new(
        ctx,
        move |ctx: Ctx<'js>, op: String, args_json: String| -> rquickjs::Result<Promise<'js>> {
            let state = state.clone();
            let call_ctx = super::js_runtime::current_call_context();
            let (promise, resolve, _reject) = Promise::new(&ctx)?;
            let ctx_spawn = ctx.clone();
            ctx.spawn(async move {
                let result = handle_async_op(state, op, args_json, call_ctx.cancel.clone()).await;
                super::js_runtime::drain_ctx_jobs(&ctx_spawn);
                let _guard = super::js_runtime::CallContextGuard::enter(call_ctx);
                let _ = resolve.call::<_, ()>((result,));
                super::js_runtime::drain_ctx_jobs(&ctx_spawn);
            });
            Ok(promise)
        },
    )
}

pub(super) async fn handle_async_op(
    state: Arc<SandboxState>,
    op: String,
    args_json: String,
    cancel: Option<Arc<CallCancel>>,
) -> String {
    let args: Value = serde_json::from_str(&args_json).unwrap_or(Value::Null);
    match dispatch_async(state, &op, args, cancel).await {
        Ok(val) => ok_json(val),
        Err((code, msg)) => err_json(code, msg),
    }
}

async fn dispatch_async(
    state: Arc<SandboxState>,
    op: &str,
    args: Value,
    cancel: Option<Arc<CallCancel>>,
) -> Result<Value, (&'static str, String)> {
    if cancel.as_deref().is_some_and(CallCancel::is_cancelled) {
        return Err(("cancelled", "当前曲目请求已取消".to_string()));
    }
    // 预热可执行 JS 和网络元数据请求，不能让取消令牌进入前台常驻进程。
    if cancel.as_ref().is_some_and(|c| c.warming) {
        if op == "native_is_available" { return Ok(Value::Bool(false)); }
        if op.starts_with("native_") || op == "media_stream_publish" {
            return Err(("unsupported_op", "预热不能占用播放原生进程".into()));
        }
    }
    match op {
        "sleep" => {
            let ms = args.get("ms").and_then(|v| v.as_u64()).unwrap_or(0).min(30_000);
            if let Some(token) = cancel {
                tokio::select! {
                    biased;
                    _ = token.cancelled() => return Err(("cancelled", "当前曲目请求已取消".to_string())),
                    _ = tokio::time::sleep(Duration::from_millis(ms)) => {}
                }
            } else {
                tokio::time::sleep(Duration::from_millis(ms)).await;
            }
            Ok(Value::Null)
        }
        "qplug_http" => run_qplug_http(state, args).await,
        "lx_http" => run_lx_http(state, args).await,
        "native_is_available" => crate::runtime::native_addon::handle_native_is_available(state, args, cancel).await,
        "native_info" => crate::runtime::native_addon::handle_native_info(state, cancel).await,
        "media_stream_publish" => super::segments::publish(state, args, cancel).await,
        "native_call" => super::segments::dispatch(state, args, cancel).await,
        "native_invoke" => {
            crate::runtime::native_addon::handle_native_invoke(state, args, false, cancel).await
        }
        "native_invoke_blob" => {
            crate::runtime::native_addon::handle_native_invoke(state, args, true, cancel).await
        }
        other => Err(("unsupported", format!("未知宿主异步调用: {other}"))),
    }
}
