// 集成测试：验证无令牌回环模式拒绝缺失 Host（403）及 `/api/logs` 全链路 URL/凭据脱敏。

use axum::http::StatusCode;
use coda_bridge::http::{create_router, BridgeState};
use serde_json::{json, Value};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

#[tokio::test]
async fn unauthenticated_loopback_rejects_missing_host_header_with_403() {
    let dir = std::env::temp_dir().join(format!("coda-missing-host-{}", uuid::Uuid::new_v4()));
    let st = BridgeState::new(dir.clone()).unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let srv = tokio::spawn(async move { axum::serve(listener, create_router(st)).await.unwrap() });

    // 发送不含 Host 头的 HTTP/1.0 原始请求，必须被无令牌回环守卫以 403 拒绝。
    let mut stream = TcpStream::connect(addr).await.unwrap();
    stream
        .write_all(b"GET /api/health HTTP/1.0\r\nConnection: close\r\n\r\n")
        .await
        .unwrap();
    let mut raw_resp = Vec::new();
    stream.read_to_end(&mut raw_resp).await.unwrap();
    let resp_text = String::from_utf8_lossy(&raw_resp);
    assert!(
        resp_text.starts_with("HTTP/1.0 403") || resp_text.starts_with("HTTP/1.1 403"),
        "缺失 Host 请求必须返回 403 Forbidden，实际响应:\n{resp_text}"
    );

    // 携带合法回环 Host 头时放行 200 OK。
    let mut ok_stream = TcpStream::connect(addr).await.unwrap();
    ok_stream
        .write_all(format!("GET /api/health HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nConnection: close\r\n\r\n", addr.port()).as_bytes())
        .await
        .unwrap();
    let mut ok_resp = Vec::new();
    ok_stream.read_to_end(&mut ok_resp).await.unwrap();
    let ok_text = String::from_utf8_lossy(&ok_resp);
    assert!(
        ok_text.starts_with("HTTP/1.1 200"),
        "合法回环 Host 请求应返回 200 OK，实际响应:\n{ok_text}"
    );

    srv.abort();
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn api_logs_strips_url_queries_and_redacts_plugin_synthetic_credentials() {
    let dir = std::env::temp_dir().join(format!("coda-logs-sanitize-{}", uuid::Uuid::new_v4()));
    let st = BridgeState::new(dir.clone()).unwrap();
    let plugin_dir = dir.join("log-fixture");
    std::fs::create_dir_all(&plugin_dir).unwrap();

    let manifest = json!({
        "coda": 1,
        "id": "log-fixture",
        "name": "日志脱敏夹具",
        "version": "1.0.0",
        "main": "index.js",
        "permissions": ["net"],
        "hosts": ["allowed.example.test"],
        "sources": [{ "id": "logsrc", "name": "日志测试源" }]
    });
    let script = r#"
module.exports.activate = function (coda) {
  coda.sources.register({
    id: 'logsrc',
    capabilities: {
      'search@1': {
        async searchSongs() {
          console.log('camel', JSON.stringify({
            accessToken: 'SYN_BRIDGE_AT',
            refreshToken: 'SYN_BRIDGE_RT',
            mediaUserToken: 'SYN_BRIDGE_MUT',
            csrfToken: 'SYN_BRIDGE_CSRF',
            qplugCredential: 'SYN_BRIDGE_QPLUG',
            title: '安全曲目'
          }));
          coda.log.warn('Cookie: MUSIC_U=SYN_BRIDGE_COOKIE; qm_keyst=SYN_BRIDGE_QM');
          coda.log.error('Bearer SYN_BRIDGE_BEARER url=https://u:SYN_BRIDGE_PW@cdn.example.test/a.flac?sig=SYN_BRIDGE_SIG&mystery=SYN_BRIDGE_MYSTERY');
          try {
            await coda.net.fetch('https://blocked.example.test/stream?vkey=SYN_DENIED_VKEY&token=SYN_DENIED_TOK&ptsigx=SYN_DENIED_PT');
          } catch (_) {}
          return { items: [], total: 0, hasMore: false };
        }
      }
    }
  });
};
"#;
    std::fs::write(plugin_dir.join("plugin.json"), manifest.to_string()).unwrap();
    std::fs::write(plugin_dir.join("index.js"), script).unwrap();
    st.plugin_manager
        .install_from_directory(&plugin_dir, true)
        .await
        .unwrap();

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let srv = tokio::spawn(async move { axum::serve(listener, create_router(st)).await.unwrap() });
    let http = reqwest::Client::builder().no_proxy().build().unwrap();

    let search = http
        .post(format!("{base}/api/aggregate/search"))
        .json(&json!({ "keyword": "test", "sourceIds": ["logsrc"] }))
        .send()
        .await
        .unwrap();
    assert_eq!(search.status(), StatusCode::OK);

    let logs_resp = http
        .get(format!("{base}/api/logs?pluginId=log-fixture"))
        .send()
        .await
        .unwrap();
    assert_eq!(logs_resp.status(), StatusCode::OK);
    let body: Value = logs_resp.json().await.unwrap();
    let serialized = serde_json::to_string_pretty(&body).unwrap();

    assert!(
        body["logs"].as_array().is_some_and(|arr| arr.len() >= 4),
        "应记录插件日志与 host-denied 日志:\n{serialized}"
    );
    for secret in [
        "SYN_BRIDGE_AT",
        "SYN_BRIDGE_RT",
        "SYN_BRIDGE_MUT",
        "SYN_BRIDGE_CSRF",
        "SYN_BRIDGE_QPLUG",
        "SYN_BRIDGE_COOKIE",
        "SYN_BRIDGE_QM",
        "SYN_BRIDGE_BEARER",
        "SYN_BRIDGE_PW",
        "SYN_BRIDGE_SIG",
        "SYN_BRIDGE_MYSTERY",
        "SYN_DENIED_VKEY",
        "SYN_DENIED_TOK",
        "SYN_DENIED_PT",
    ] {
        assert!(
            !serialized.contains(secret),
            "/api/logs 绝不可泄露敏感标记 {secret}:\n{serialized}"
        );
    }
    assert!(
        serialized.contains("https://blocked.example.test/stream"),
        "host-denied 日志应保留无查询串的定位路径:\n{serialized}"
    );
    assert!(serialized.contains("安全曲目"), "普通非敏感字段应保留");

    srv.abort();
    let _ = std::fs::remove_dir_all(&dir);
}
