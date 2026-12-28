// 验证更新下载网关严格拒绝 .codadelta 与未校验包，并兼容旧客户端携带的 delta 查询参数。

use coda_bridge::http::{create_router, BridgeState};
use reqwest::StatusCode;
use serde_json::{json, Value};
use tokio::net::TcpListener;

#[tokio::test]
async fn update_download_rejects_codadelta_and_unverified_assets() {
    let dir = std::env::temp_dir().join(format!("coda-update-full-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    let st = BridgeState::new(dir.clone()).unwrap();

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let srv = tokio::spawn(async move { axum::serve(listener, create_router(st)).await.unwrap() });
    let http = reqwest::Client::builder().no_proxy().build().unwrap();

    let delta_name = format!(
        "Coda-Omni-0.1.19-Windows-x64-from-{}.codadelta",
        "a".repeat(64)
    );
    let delta_resp = http
        .post(format!("{base}/api/update/download"))
        .json(&json!({
            "url": format!("https://github.com/Matrtex/Coda-Omni/releases/download/v0.1.19/{delta_name}"),
            "assetName": delta_name,
            "version": "0.1.19"
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(delta_resp.status(), StatusCode::FORBIDDEN);

    let unverified_full = http
        .post(format!("{base}/api/update/download"))
        .json(&json!({
            "url": "https://github.com/Matrtex/Coda-Omni/releases/download/v0.1.19/Coda-Omni-0.1.19-Windows-x64-Full-Setup.exe",
            "assetName": "Coda-Omni-0.1.19-Windows-x64-Full-Setup.exe",
            "version": "0.1.19"
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(unverified_full.status(), StatusCode::FORBIDDEN);

    let status: Value = http
        .get(format!("{base}/api/update/status"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(status["state"], "idle");
    assert!(!dir.join("updates").exists());

    srv.abort();
    let _ = std::fs::remove_dir_all(&dir);
}
