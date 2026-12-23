// Coda-Omni Rust 单文件轻量音源桥接服务启动入口（零 Node 依赖，兼容 .codaplugin / .qplug / 洛雪脚本）。

use coda_bridge::http::{auth, create_router, BridgeState};
use std::path::PathBuf;

#[tokio::main]
async fn main() {
    let host = std::env::var("CODA_BRIDGE_HOST").unwrap_or_else(|_| "127.0.0.1".to_string());
    let port: u16 = std::env::var("CODA_BRIDGE_PORT")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(4318);
    let data_dir = std::env::var("CODA_DATA_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|_| std::env::current_dir().unwrap_or_default().join(".coda-omni-data"));

    let state = match BridgeState::new(data_dir) {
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
        println!("CODA_BRIDGE_READY");
    }
    println!("[Coda-Omni Bridge Rust] 已启动：http://{bind_addr}");
    if let Err(err) = axum::serve(listener, app).await {
        eprintln!("[Coda-Omni Bridge Rust] 服务异常退出: {err}");
        std::process::exit(1);
    }
}
