// 验证 Windows 桌面严格模式会话凭据校验、Origin/Host 拦截、无宽松 CORS、音频票据例外与非桌面兼容。

use axum::body::Body;
use axum::http::{header, HeaderMap, HeaderValue, Method, StatusCode, Uri};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::Router;
use coda_bridge::http::desktop_auth::{DesktopSession, SESSION_ENV, SESSION_HEADER};
use coda_bridge::http::{create_router, BridgeState};
use reqwest::Client;
use serde_json::{json, Value};
use std::fs;
use std::io::{BufRead, BufReader};
use std::net::TcpListener as StdTcpListener;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::net::TcpListener;
use tokio::task::JoinHandle;

const TEST_SESSION: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
const WRONG_SESSION: &str = "fedcba9876543210fedcba9876543210fedcba9876543210fedcba9876543210";
const AUDIO_BYTES: &[u8] = b"0123456789";
const PNG_BYTES: &[u8] = b"\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR";

struct Harness {
    st: Arc<BridgeState>,
    base: String,
    http: Client,
    upstream_headers: Arc<Mutex<Vec<HeaderMap>>>,
    _server: JoinHandle<()>,
    _upstream: JoinHandle<()>,
    dir: PathBuf,
}

impl Drop for Harness {
    fn drop(&mut self) {
        self._server.abort();
        self._upstream.abort();
        let _ = fs::remove_dir_all(&self.dir);
    }
}

impl Harness {
    async fn launch(strict: bool) -> Self {
        let dir = std::env::temp_dir().join(format!("coda-desktop-auth-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();

        let upstream_headers = Arc::new(Mutex::new(Vec::new()));
        let recorded = upstream_headers.clone();
        let upstream_app = Router::new().fallback(get(move |uri: Uri, headers: HeaderMap| {
            recorded.lock().unwrap().push(headers.clone());
            async move {
                if uri.path().ends_with("/cover.png") {
                    let mut res = (StatusCode::OK, PNG_BYTES.to_vec()).into_response();
                    res.headers_mut()
                        .insert(header::CONTENT_TYPE, HeaderValue::from_static("image/png"));
                    res.headers_mut()
                        .insert(header::CACHE_CONTROL, HeaderValue::from_static("public, max-age=300"));
                    return res;
                }
                if let Some(range) = headers.get(header::RANGE).and_then(|v| v.to_str().ok()) {
                    if range == "bytes=2-5" {
                        let mut res =
                            (StatusCode::PARTIAL_CONTENT, AUDIO_BYTES[2..=5].to_vec()).into_response();
                        res.headers_mut()
                            .insert(header::CONTENT_TYPE, HeaderValue::from_static("audio/mpeg"));
                        res.headers_mut()
                            .insert(header::CONTENT_RANGE, HeaderValue::from_static("bytes 2-5/10"));
                        res.headers_mut()
                            .insert(header::ACCEPT_RANGES, HeaderValue::from_static("bytes"));
                        return res;
                    }
                }
                let mut res = Response::new(Body::from(AUDIO_BYTES.to_vec()));
                res.headers_mut()
                    .insert(header::CONTENT_TYPE, HeaderValue::from_static("audio/mpeg"));
                res.headers_mut().insert(
                    header::CONTENT_LENGTH,
                    HeaderValue::from_str(&AUDIO_BYTES.len().to_string()).unwrap(),
                );
                res.headers_mut()
                    .insert(header::ACCEPT_RANGES, HeaderValue::from_static("bytes"));
                res
            }
        }));
        let upstream_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let upstream_port = upstream_listener.local_addr().unwrap().port();
        let _upstream = tokio::spawn(async move {
            axum::serve(upstream_listener, upstream_app).await.unwrap();
        });

        let proxy_cfg = json!({
            "mode": "custom",
            "protocol": "http",
            "host": "127.0.0.1",
            "port": upstream_port,
            "scope": "global",
        });
        fs::write(dir.join("network-proxy.json"), proxy_cfg.to_string()).unwrap();

        let session = strict.then(|| DesktopSession::parse(TEST_SESSION).unwrap());
        let st = BridgeState::new_with_desktop_session(dir.clone(), session).unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let app = create_router(st.clone());
        let _server = tokio::spawn(async move {
            axum::serve(listener, app).await.unwrap();
        });

        let http = Client::builder()
            .no_proxy()
            .timeout(Duration::from_secs(5))
            .build()
            .unwrap();
        Self {
            st,
            base,
            http,
            upstream_headers,
            _server,
            _upstream,
            dir,
        }
    }

    async fn issue_ticket(&self, source_id: &str) -> String {
        let plugin_dir = self.dir.join(format!("pack-{source_id}"));
        fs::create_dir_all(&plugin_dir).unwrap();
        let manifest = json!({
            "coda": 1,
            "id": format!("pack-{source_id}"),
            "name": source_id,
            "version": "1.0.0",
            "main": "index.js",
            "sources": [{ "id": source_id, "name": source_id }]
        });
        let script = format!(
            r#"
module.exports.activate = c => {{
  let user = 'guest';
  c.sources.register({{
    id: '{source_id}',
    capabilities: {{
      'auth@1': {{
        validate: creds => !!creds.cookie,
        restoreSession(creds) {{ user = creds.cookie; return true; }},
        logout() {{ user = 'guest'; }},
        getProfile() {{ return {{ id: user, nickname: user }}; }}
      }},
      'playback.audio@1': {{
        async getAudioSource() {{
          return {{ url: 'http://audio.invalid:8080/track.bin', headers: {{ 'x-test-upstream': '1' }} }};
        }}
      }}
    }}
  }});
}};
"#
        );
        fs::write(plugin_dir.join("plugin.json"), manifest.to_string()).unwrap();
        fs::write(plugin_dir.join("index.js"), script).unwrap();
        let record = self
            .st
            .plugin_manager
            .install_from_directory(&plugin_dir, true)
            .await
            .unwrap();
        assert!(record.active, "{:?}", record.last_error);

        let res = self
            .http
            .post(format!("{}/api/playback/resolve", self.base))
            .header(SESSION_HEADER, TEST_SESSION)
            .json(&json!({
                "song": { "sourceId": source_id, "id": "synthetic-track" },
                "quality": "lossless",
                "allowCrossSourceFallback": false
            }))
            .send()
            .await
            .unwrap();
        let status = res.status();
        let text = res.text().await.unwrap();
        assert_eq!(status, StatusCode::OK, "resolve 失败: {text}");
        let payload: Value = serde_json::from_str(&text).unwrap();
        let proxied = payload["audio"]["proxiedUrl"].as_str().unwrap();
        let ticket = proxied
            .strip_prefix("/api/proxy/audio?ticket=")
            .expect("proxiedUrl 应为纯 ticket 路径");
        assert_eq!(ticket.len(), 32);
        ticket.to_string()
    }
}

fn assert_no_cors(headers: &reqwest::header::HeaderMap) {
    assert!(!headers.contains_key("access-control-allow-origin"));
    assert!(!headers.contains_key("access-control-allow-methods"));
    assert!(!headers.contains_key("access-control-allow-headers"));
}

#[test]
fn desktop_session_validation_and_redaction() {
    let parsed = DesktopSession::parse(TEST_SESSION).expect("valid 64 lower hex");
    assert!(!format!("{parsed:?}").contains(TEST_SESSION));
    assert!(format!("{parsed:?}").contains("REDACTED"));

    let uppercase = TEST_SESSION.to_ascii_uppercase();
    for bad in ["", "abc", &TEST_SESSION[..63], &format!("{TEST_SESSION}0"), &uppercase, "g".repeat(64).as_str()] {
        let err = DesktopSession::parse(bad).unwrap_err();
        if !bad.is_empty() {
            assert!(!err.contains(bad), "错误消息不应回显凭据内容");
        }
    }

    assert!(DesktopSession::validate_bind_host("127.0.0.1").is_ok());
    for host in ["0.0.0.0", "localhost", "::1", "::", "127.0.0.2", ""] {
        assert!(DesktopSession::validate_bind_host(host).is_err(), "不应允许绑定 {host}");
    }
}

#[tokio::test]
async fn binary_startup_rejects_invalid_session_and_non_loopback_host() {
    let bin = env!("CARGO_BIN_EXE_coda-bridge");
    let bad_session = "ABCDEF0123456789ABCDEF0123456789ABCDEF0123456789ABCDEF0123456789";

    for (session_val, host_val) in [(bad_session, "127.0.0.1"), ("", "127.0.0.1"), (TEST_SESSION, "0.0.0.0"), (TEST_SESSION, "localhost")] {
        let dir = std::env::temp_dir().join(format!("coda-bin-reject-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        let out = Command::new(bin)
            .env_clear()
            .env(SESSION_ENV, session_val)
            .env("CODA_BRIDGE_HOST", host_val)
            .env("CODA_BRIDGE_PORT", "0")
            .env("CODA_DATA_DIR", &dir)
            .output()
            .unwrap();
        let _ = fs::remove_dir_all(&dir);
        assert!(!out.status.success(), "异常配置应当拒绝启动: host={host_val}");
        let combined = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
        assert!(!combined.contains(TEST_SESSION));
        assert!(!combined.contains(bad_session));
    }

    let reserve = StdTcpListener::bind("127.0.0.1:0").unwrap();
    let port = reserve.local_addr().unwrap().port();
    drop(reserve);
    let dir = std::env::temp_dir().join(format!("coda-bin-ok-{}", uuid::Uuid::new_v4()));
    fs::create_dir_all(&dir).unwrap();
    let mut cmd = Command::new(bin);
    cmd.env_clear();
    for key in ["SystemRoot", "WINDIR", "TEMP", "TMP"] {
        if let Some(val) = std::env::var_os(key) {
            cmd.env(key, val);
        }
    }
    let mut child = cmd
        .env(SESSION_ENV, TEST_SESSION)
        .env("CODA_BRIDGE_HOST", "127.0.0.1")
        .env("CODA_BRIDGE_PORT", port.to_string())
        .env("CODA_BRIDGE_READY_SIGNAL", "1")
        .env("CODA_DATA_DIR", &dir)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();

    let stdout = child.stdout.take().unwrap();
    let mut reader = BufReader::new(stdout);
    let mut first_line = String::new();
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(10) {
        first_line.clear();
        if reader.read_line(&mut first_line).unwrap_or(0) > 0 && first_line.trim() == "CODA_BRIDGE_READY" {
            break;
        }
        if let Ok(Some(_)) = child.try_wait() {
            break;
        }
    }
    if first_line.trim() != "CODA_BRIDGE_READY" {
        let _ = child.kill();
        let out = child.wait_with_output().unwrap();
        let _ = fs::remove_dir_all(&dir);
        panic!(
            "子进程未就绪: line={first_line:?}, status={:?}, stderr={}",
            out.status,
            String::from_utf8_lossy(&out.stderr)
        );
    }

    let client = Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(3))
        .build()
        .unwrap();
    let url = format!("http://127.0.0.1:{port}/api/health");
    let unauth = client.get(&url).send().await.unwrap();
    assert_eq!(unauth.status(), StatusCode::UNAUTHORIZED);
    assert_no_cors(unauth.headers());
    let ok = client.get(&url).header(SESSION_HEADER, TEST_SESSION).send().await.unwrap();
    assert_eq!(ok.status(), StatusCode::OK);
    assert_no_cors(ok.headers());
    let _ = child.kill();
    let out = child.wait_with_output().unwrap();
    let _ = fs::remove_dir_all(&dir);
    let combined = format!("{first_line}{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    assert!(!combined.contains(TEST_SESSION), "启动日志不应回显凭据");
}

#[tokio::test]
async fn strict_mode_blocks_routes_origin_host_and_cors() {
    let h = Harness::launch(true).await;

    for (method, path) in [
        (Method::GET, "/api/health"),
        (Method::GET, "/api/plugins"),
        (Method::GET, "/api/plugins/demo-pack/icon"),
        (Method::GET, "/api/auth/summary"),
        (Method::GET, "/api/update/status"),
        (Method::GET, "/api/sync"),
        (Method::GET, "/api/logs"),
        (Method::GET, "/api/proxy/image?url=http://audio.test:8080/cover.png"),
        (Method::GET, "/api/nonexistent"),
        (Method::OPTIONS, "/api/health"),
        (Method::OPTIONS, "/api/plugins"),
    ] {
        let res = h.http.request(method, format!("{}{path}", h.base)).send().await.unwrap();
        assert_eq!(res.status(), StatusCode::UNAUTHORIZED, "{path} 必须校验会话头");
        assert_no_cors(res.headers());
        assert_eq!(res.headers().get(header::CACHE_CONTROL).and_then(|v| v.to_str().ok()), Some("no-store"));
        let body = res.text().await.unwrap();
        assert!(!body.contains(TEST_SESSION));
    }

    // 错误凭据、重复凭据、大写凭据均返回 401 且不回显。
    let bad = h.http.get(format!("{}/api/health", h.base)).header(SESSION_HEADER, WRONG_SESSION).send().await.unwrap();
    assert_eq!(bad.status(), StatusCode::UNAUTHORIZED);
    assert_no_cors(bad.headers());
    assert!(!bad.text().await.unwrap().contains(WRONG_SESSION));

    let dup = h
        .http
        .get(format!("{}/api/health", h.base))
        .header(SESSION_HEADER, TEST_SESSION)
        .header(SESSION_HEADER, TEST_SESSION)
        .send()
        .await
        .unwrap();
    assert_eq!(dup.status(), StatusCode::UNAUTHORIZED);
    assert_no_cors(dup.headers());

    // 浏览器 Origin（即使携带有效凭据）与非法 Host 一律拒绝。
    for origin in ["https://evil.example", "http://127.0.0.1:4318", "null"] {
        let res = h
            .http
            .get(format!("{}/api/health", h.base))
            .header(SESSION_HEADER, TEST_SESSION)
            .header(header::ORIGIN, origin)
            .send()
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::FORBIDDEN);
        assert_no_cors(res.headers());
    }
    for host in ["evil.example:4318", "localhost:4318", "127.0.0.1:0"] {
        let res = h
            .http
            .get(format!("{}/api/health", h.base))
            .header(SESSION_HEADER, TEST_SESSION)
            .header(header::HOST, host)
            .send()
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::FORBIDDEN);
        assert_no_cors(res.headers());
    }

    // 合法会话头可正常访问控制路由与封面代理（且缓存命中也无 CORS）。
    for path in ["/api/health", "/api/plugins", "/api/auth/summary", "/api/update/status"] {
        let res = h
            .http
            .get(format!("{}{path}", h.base))
            .header(SESSION_HEADER, TEST_SESSION)
            .send()
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        assert_no_cors(res.headers());
    }

    let cover_url = format!("{}/api/proxy/image?url=http%3A%2F%2Faudio.test%3A8080%2Fcover.png", h.base);
    for _ in 0..2 {
        let res = h.http.get(&cover_url).header(SESSION_HEADER, TEST_SESSION).send().await.unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        assert_no_cors(res.headers());
        assert_eq!(res.bytes().await.unwrap().as_ref(), PNG_BYTES);
    }
}

#[tokio::test]
async fn strict_mode_audio_ticket_exception_and_range_streaming() {
    let h = Harness::launch(true).await;
    let ticket = h.issue_ticket("test-source").await;
    let ticket_url = format!("{}/api/proxy/audio?ticket={ticket}", h.base);

    // 唯一无头例外：GET 全量流、GET Range 206 流、HEAD 仅返回头。
    let full = h.http.get(&ticket_url).send().await.unwrap();
    assert_eq!(full.status(), StatusCode::OK);
    assert_no_cors(full.headers());
    assert_eq!(full.headers().get(header::CONTENT_TYPE).and_then(|v| v.to_str().ok()), Some("audio/mpeg"));
    assert_eq!(full.headers().get(header::ACCEPT_RANGES).and_then(|v| v.to_str().ok()), Some("bytes"));
    assert_eq!(full.bytes().await.unwrap().as_ref(), AUDIO_BYTES);

    let ranged = h.http.get(&ticket_url).header(header::RANGE, "bytes=2-5").send().await.unwrap();
    assert_eq!(ranged.status(), StatusCode::PARTIAL_CONTENT);
    assert_no_cors(ranged.headers());
    assert_eq!(ranged.headers().get(header::CONTENT_RANGE).and_then(|v| v.to_str().ok()), Some("bytes 2-5/10"));
    assert_eq!(ranged.bytes().await.unwrap().as_ref(), &AUDIO_BYTES[2..=5]);

    let head = h.http.head(&ticket_url).send().await.unwrap();
    assert_eq!(head.status(), StatusCode::OK);
    assert_no_cors(head.headers());
    assert_eq!(head.headers().get(header::CONTENT_LENGTH).and_then(|v| v.to_str().ok()), Some("10"));
    assert_eq!(head.bytes().await.unwrap().len(), 0);

    // 上游不得收到桌面凭据头。
    assert!(h.upstream_headers.lock().unwrap().iter().all(|hdr| !hdr.contains_key(SESSION_HEADER)));

    // 音频票据例外同样拒绝浏览器 Origin 与非法 Host。
    let with_origin = h.http.get(&ticket_url).header(header::ORIGIN, "https://evil.example").send().await.unwrap();
    assert_eq!(with_origin.status(), StatusCode::FORBIDDEN);
    assert_no_cors(with_origin.headers());

    let with_host = h.http.get(&ticket_url).header(header::HOST, "evil.example:4318").send().await.unwrap();
    assert_eq!(with_host.status(), StatusCode::FORBIDDEN);
    assert_no_cors(with_host.headers());

    // 拒绝非 GET/HEAD、额外参数、任意 URL、大写或未知票据、带错误会话头的票据请求。
    let post = h.http.post(&ticket_url).send().await.unwrap();
    assert_eq!(post.status(), StatusCode::UNAUTHORIZED);
    assert_no_cors(post.headers());

    for bad_query in [
        format!("ticket={ticket}&url=http://audio.test:8080/track.bin"),
        format!("ticket={ticket}&referer=http://audio.test:8080/"),
        format!("ticket={ticket}&extra=1"),
        "url=http://audio.test:8080/track.bin".to_string(),
        format!("ticket={}", ticket.to_ascii_uppercase()),
        format!("ticket={}", "0".repeat(32)),
        format!("ticket={}", &ticket[..31]),
    ] {
        let res = h.http.get(format!("{}/api/proxy/audio?{bad_query}", h.base)).send().await.unwrap();
        assert_eq!(res.status(), StatusCode::UNAUTHORIZED, "无头非法音频请求应被拒: {bad_query}");
        assert_no_cors(res.headers());
    }

    let wrong_hdr = h.http.get(&ticket_url).header(SESSION_HEADER, WRONG_SESSION).send().await.unwrap();
    assert_eq!(wrong_hdr.status(), StatusCode::UNAUTHORIZED);
    assert_no_cors(wrong_hdr.headers());

    // 即使携带合法会话头，严格模式下音频代理也不允许任意 URL 或额外参数。
    for bad_query in [
        "url=http://audio.test:8080/track.bin".to_string(),
        format!("ticket={ticket}&extra=1"),
    ] {
        let res = h
            .http
            .get(format!("{}/api/proxy/audio?{bad_query}", h.base))
            .header(SESSION_HEADER, TEST_SESSION)
            .send()
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::BAD_REQUEST, "严格模式音频代理应拒: {bad_query}");
        assert_no_cors(res.headers());
    }

    // 撤销来源会话后，旧票据立即失效。
    let logout = h
        .http
        .post(format!("{}/api/sources/test-source/auth/logout", h.base))
        .header(SESSION_HEADER, TEST_SESSION)
        .send()
        .await
        .unwrap();
    assert_eq!(logout.status(), StatusCode::OK);
    let revoked_no_hdr = h.http.get(&ticket_url).send().await.unwrap();
    assert_eq!(revoked_no_hdr.status(), StatusCode::UNAUTHORIZED);
    assert_no_cors(revoked_no_hdr.headers());

    let revoked_with_hdr = h.http.get(&ticket_url).header(SESSION_HEADER, TEST_SESSION).send().await.unwrap();
    assert_eq!(revoked_with_hdr.status(), StatusCode::NOT_FOUND);
    assert_no_cors(revoked_with_hdr.headers());
}

#[tokio::test]
async fn legacy_mode_without_session_hardens_cors_and_preserves_loopback() {
    let h = Harness::launch(false).await;
    // 未授权第三方网页 Origin 必须被 403 拦截，绝不再返回 Access-Control-Allow-Origin: *
    let evil = h.http.get(format!("{}/api/health", h.base)).header(header::ORIGIN, "https://example.test").send().await.unwrap();
    assert_eq!(evil.status(), StatusCode::FORBIDDEN);
    assert_no_cors(evil.headers());

    // 合法本机回环 Origin（如本地 Web 调试页）允许访问并精确回显 Origin
    let loopback = h.http.get(format!("{}/api/health", h.base)).header(header::ORIGIN, "http://localhost:5173").send().await.unwrap();
    assert_eq!(loopback.status(), StatusCode::OK);
    assert_eq!(loopback.headers().get("access-control-allow-origin").and_then(|v| v.to_str().ok()), Some("http://localhost:5173"));

    let preflight = h.http.request(Method::OPTIONS, format!("{}/api/health", h.base))
        .header(header::ORIGIN, "http://localhost:5173")
        .header(header::ACCESS_CONTROL_REQUEST_METHOD, "GET")
        .send().await.unwrap();
    assert!(preflight.status().is_success());
    assert_eq!(preflight.headers().get("access-control-allow-origin").and_then(|v| v.to_str().ok()), Some("http://localhost:5173"));

    let audio = h.http.get(format!("{}/api/proxy/audio?url=http%3A%2F%2Faudio.test%3A8080%2Ftrack.bin", h.base)).send().await.unwrap();
    assert_eq!(audio.status(), StatusCode::OK);
    assert_no_cors(audio.headers());
    assert_eq!(audio.bytes().await.unwrap().as_ref(), AUDIO_BYTES);
}

#[tokio::test]
async fn plugin_sandbox_cannot_access_desktop_session_env() {
    let h = Harness::launch(true).await;
    let plugin_dir = h.dir.join("env-probe-pack");
    fs::create_dir_all(&plugin_dir).unwrap();
    let manifest = json!({
        "coda": 1,
        "id": "env-probe-pack",
        "name": "env-probe",
        "version": "1.0.0",
        "main": "index.js",
        "sources": [{ "id": "env-probe", "name": "env-probe" }]
    });
    let script = format!(
        r#"
module.exports.activate = c => {{
  c.sources.register({{
    id: 'env-probe',
    capabilities: {{
      'probe@1': {{
        inspect() {{
          const hasProcess = typeof process !== 'undefined';
          const hasEnv = hasProcess && typeof process.env !== 'undefined';
          const leaked = hasEnv && process.env.{SESSION_ENV} !== undefined;
          return {{ hasProcess, hasEnv, leaked, hasGlobal: typeof globalThis.{SESSION_ENV} !== 'undefined' }};
        }}
      }}
    }}
  }});
}};
"#
    );
    fs::write(plugin_dir.join("plugin.json"), manifest.to_string()).unwrap();
    fs::write(plugin_dir.join("index.js"), script).unwrap();
    let record = h.st.plugin_manager.install_from_directory(&plugin_dir, true).await.unwrap();
    assert!(record.active, "{:?}", record.last_error);

    let res = h
        .http
        .post(format!("{}/api/sources/env-probe/invoke", h.base))
        .header(SESSION_HEADER, TEST_SESSION)
        .json(&json!({ "capability": "probe@1", "method": "inspect", "args": [] }))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let body: Value = res.json().await.unwrap();
    let val = &body["result"];
    assert_eq!(val["hasProcess"], false);
    assert_eq!(val["hasEnv"], false);
    assert_eq!(val["leaked"], false);
    assert_eq!(val["hasGlobal"], false);
}
