// LX 仅开放受限的编解码、计时与网络能力，脚本引导和每次解析都有独立截止时间。
use super::*;
use crate::runtime::host_async::handle_async_op;
use rquickjs::function::Async;
use std::{cell::Cell, collections::BTreeMap, rc::Rc, time::Instant};

const INIT: Duration = Duration::from_secs(4);
const REQUEST: Duration = Duration::from_secs(8);
const BAD_INIT: &str = "LX 初始化失败，请检查 inited、request 与 musicUrl 声明";
const DENIED: &str = r#"{"__err":true,"message":"LX 权限或资源受限"}"#;

fn sync(state: &SandboxState, op: String, args: String) -> String {
    if op == "log" {
        return r#"{"ok":null}"#.into();
    }
    // 在 Rust 侧强制白名单，直接调用垫片内部 RPC 也不能读文件或访问账号。
    if args.len() > 512 * 1024
        || (op == "crypto_rsa" && args.len() > 8192)
        || !(matches!(
            op.as_str(),
            "get_manifest_info"
                | "parse_url"
                | "crypto_hash"
                | "crypto_random"
                | "crypto_sym"
                | "crypto_rsa"
        ) || op.starts_with("codec_"))
    {
        return DENIED.into();
    }
    handle_sync_op(state, &op, &args)
}

fn bind<'js>(
    ctx: &Ctx<'js>,
    state: Arc<SandboxState>,
    budget: Rc<Cell<usize>>,
) -> rquickjs::Result<()> {
    let globals = ctx.globals();
    let st = state.clone();
    globals.set(
        "__host_sync",
        Func::from(move |op: String, args: String| sync(&st, op, args)),
    )?;
    let async_fn = Function::new(
        ctx.clone(),
        Async(move |op: String, args: String| {
            let st = state.clone();
            let allowed = budget.get() > 0
                && args.len() <= 256 * 1024
                && matches!(op.as_str(), "sleep" | "lx_http");
            budget.set(budget.get().saturating_sub(1));
            let input = allowed.then_some((op, args));
            async move {
                Ok::<_, rquickjs::Error>(if let Some((op, args)) = input {
                    handle_async_op(st, op, args, None).await
                } else {
                    DENIED.into()
                })
            }
        }),
    )?;
    globals.set("__host_async", async_fn)?;
    ctx.eval::<(), _>(BASE_POLYFILL_JS)?;
    ctx.eval::<(), _>(LX_SHIM_JS)
}

async fn invoke<'js, A: rquickjs::function::IntoArgs<'js>>(
    ctx: &Ctx<'js>,
    name: &str,
    args: A,
) -> rquickjs::Result<String> {
    let f: Function = ctx.globals().get(name)?;
    let promise: Promise = f.call(args)?;
    promise.into_future::<String>().await
}

pub(super) async fn run(
    rt: AsyncRuntime,
    ctx: AsyncContext,
    state: Arc<SandboxState>,
    code: String,
    boot: oneshot::Sender<Result<(), String>>,
    mut rx: mpsc::Receiver<ActorCommand>,
) {
    rt.set_memory_limit(48 << 20).await;
    rt.set_max_stack_size(512 << 10).await;
    let deadline = Rc::new(Cell::new(Instant::now() + INIT));
    let clock = deadline.clone();
    rt.set_interrupt_handler(Some(Box::new(move || Instant::now() >= clock.get())))
        .await;
    let budget = Rc::new(Cell::new(16));
    let result = tokio::time::timeout(
        INIT,
        ctx.async_with(async |cx| {
            bind(&cx, state.clone(), budget.clone())?;
            invoke(&cx, "__lxBoot", (code,)).await
        }),
    )
    .await;
    let raw = match result {
        Ok(Ok(Ok(s))) if s == "syntax" => {
            let _ = boot.send(Err("LX 脚本语法错误，请检查文件是否完整".into()));
            return;
        }
        Ok(Ok(Ok(s))) if s.len() <= 16384 => s,
        _ => {
            let message = if Instant::now() >= deadline.get() {
                "LX 初始化超时，请检查 inited、request 或脚本循环"
            } else {
                BAD_INIT
            };
            let _ = boot.send(Err(message.into()));
            return;
        }
    };
    let mut platforms: BTreeMap<String, Vec<String>> =
        serde_json::from_str(&raw).unwrap_or_default();
    platforms.retain(|id, tiers| {
        tiers.retain(|q| matches!(q.as_str(), "128k" | "192k" | "320k" | "flac" | "flac24bit"));
        !tiers.is_empty()
            && !id.is_empty()
            && id.len() <= 64
            && id
                .bytes()
                .all(|v| v.is_ascii_alphanumeric() || b"_-.".contains(&v))
    });
    if platforms.is_empty() || platforms.len() > 32 {
        let _ = boot.send(Err(BAD_INIT.into()));
        return;
    }
    *state.lx_platforms.lock().unwrap() = platforms;
    if boot.send(Ok(())).is_err() {
        return;
    }
    while let Some(ActorCommand::ResolveLx {
        source,
        quality,
        music_info_json,
        reply,
    }) = rx.recv().await
    {
        if reply.is_closed() {
            continue;
        }
        deadline.set(Instant::now() + REQUEST);
        budget.set(16);
        let result = tokio::time::timeout(
            REQUEST,
            ctx.async_with(async |cx| {
                invoke(&cx, "__lxResolve", (source, quality, music_info_json)).await
            }),
        )
        .await;
        if result.is_err() || Instant::now() >= deadline.get() {
            let _ = reply.send(Err("LX 解析超时，请重新启用脚本".into()));
            return;
        }
        let url = match result {
            Ok(Ok(Ok(url))) if url.len() <= 2048 => Some(url),
            _ => None,
        };
        let _ = reply.send(Ok(url));
    }
}
