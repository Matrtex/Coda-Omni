// Coda-Omni Rust 单文件轻量音源桥接服务启动入口（零 Node 依赖，兼容 .codaplugin / .qplug / 洛雪脚本）。

use coda_bridge::http::desktop_auth::DesktopSession;
use coda_bridge::http::{auth, create_router, BridgeState};
use std::path::PathBuf;

fn main() {
    // 在启动多线程运行时前读取并清除凭据环境变量，避免残留给子进程。
    let desktop_session = match DesktopSession::take_from_env() {
        Ok(s) => s,
        Err(err) => {
            eprintln!("[Coda-Omni Bridge Rust] 启动校验失败: {err}");
            std::process::exit(1);
        }
    };

    let host = std::env::var("CODA_BRIDGE_HOST").unwrap_or_else(|_| "127.0.0.1".to_string());
    if desktop_session.is_some() {
        if let Err(err) = DesktopSession::validate_bind_host(&host) {
            eprintln!("[Coda-Omni Bridge Rust] 启动校验失败: {err}");
            std::process::exit(1);
        }
    }

    let runtime = match tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
    {
        Ok(rt) => rt,
        Err(err) => {
            eprintln!("[Coda-Omni Bridge Rust] 运行时初始化失败: {err}");
            std::process::exit(1);
        }
    };

    runtime.block_on(run_server(host, desktop_session));
}

async fn run_server(host: String, desktop_session: Option<DesktopSession>) {
    let port: u16 = std::env::var("CODA_BRIDGE_PORT")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(4318);
    let data_dir = std::env::var("CODA_DATA_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|_| std::env::current_dir().unwrap_or_default().join(".coda-omni-data"));

    let report_port = desktop_session.is_some() && port == 0;
    // 注册入口在读取插件和会话前独占数据目录，同时约束桌面托管与手动启动的服务。
    #[cfg(windows)]
    let _directory_guard = {
        use std::os::windows::fs::OpenOptionsExt;
        std::fs::create_dir_all(&data_dir)
            .and_then(|_| std::fs::File::options()
                .create(true).truncate(false).write(true).share_mode(0)
                .open(data_dir.join("bridge.lock")))
            .unwrap_or_else(|_| {
                eprintln!("[Coda-Omni Bridge Rust] 数据目录不可写或已由另一进程使用");
                std::process::exit(1);
            })
    };

    let state = match BridgeState::new_with_desktop_session(data_dir, desktop_session) {
        Ok(s) => s,
        Err(err) => {
            eprintln!("[Coda-Omni Bridge Rust] 初始化失败: {err}");
            std::process::exit(1);
        }
    };

    state.plugin_manager.initialize().await;
    state.lx_manager.initialize().await;
    auth::restore_saved_sessions(&state).await;

    let app = create_router(state);
    let bind_addr = format!("{host}:{port}");
    let listener = match tokio::net::TcpListener::bind(&bind_addr).await {
        Ok(l) => l,
        Err(err) => {
            eprintln!("[Coda-Omni Bridge Rust] 绑定监听地址 {bind_addr} 失败: {err}");
            std::process::exit(1);
        }
    };

    if std::env::var_os("CODA_BRIDGE_READY_SIGNAL").is_some() {
        if report_port {
            // 桌面端让系统直接分配并持有端口，避免先探测后释放留下抢占窗口。
            let Ok(addr) = listener.local_addr() else {
                std::process::exit(1);
            };
            println!("CODA_BRIDGE_READY {}", addr.port());
        } else {
            println!("CODA_BRIDGE_READY");
        }
    }
    println!("[Coda-Omni Bridge Rust] 已启动：http://{bind_addr}");
    if let Err(err) = axum::serve(listener, app).await {
        eprintln!("[Coda-Omni Bridge Rust] 服务异常退出: {err}");
        std::process::exit(1);
    }
}
