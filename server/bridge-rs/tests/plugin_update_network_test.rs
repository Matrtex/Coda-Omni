// 验证插件更新多源镜像回退、目录与 SHA-256 严格校验、系统代理自动刷新以及本地开发源 SSRF 拦截提示。

use coda_bridge::http::discovery::{
    derive_fallback_download_url, derive_fallback_download_urls, is_newer_semver,
    is_valid_sha256_hex, parse_semver_segments, validate_catalog_feed,
};
use coda_bridge::http::network::{
    detect_system_proxy_fresh, is_overseas_host, preflight_proxy_dns_with, NetworkProxyConfig,
    NetworkProxyManager,
};
use coda_bridge::routes::{create_router, BridgeState};
use coda_bridge::runtime::cookie_jar::is_safe_external_url;
use serde_json::{json, Value};
use std::io::Write;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::sync::Mutex as AsyncMutex;

static PROXY_ENV_LOCK: AsyncMutex<()> = AsyncMutex::const_new(());

fn build_zip(files: &[(&str, &str)]) -> Vec<u8> {
    let mut cursor = std::io::Cursor::new(Vec::new());
    {
        let mut zip = zip::ZipWriter::new(&mut cursor);
        let opts = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Stored);
        for (name, content) in files {
            zip.start_file(*name, opts).unwrap();
            zip.write_all(content.as_bytes()).unwrap();
        }
        zip.finish().unwrap();
    }
    cursor.into_inner()
}

#[test]
fn derives_multi_cdn_mirror_urls_and_validates_catalog_fail_closed() {
    let primary = "https://cdn.jsdelivr.net/gh/demo-org/demo-pack@main/dist/catalog.json";
    let mirrors = derive_fallback_download_urls(primary);
    assert_eq!(
        mirrors,
        vec![
            "https://fastly.jsdelivr.net/gh/demo-org/demo-pack@main/dist/catalog.json",
            "https://gcore.jsdelivr.net/gh/demo-org/demo-pack@main/dist/catalog.json",
            "https://raw.githubusercontent.com/demo-org/demo-pack/main/dist/catalog.json",
        ]
    );
    let from_raw = derive_fallback_download_urls(
        "https://raw.githubusercontent.com/demo-org/demo-pack/main/dist/packages/a.codaplugin",
    );
    assert_eq!(
        from_raw,
        vec![
            "https://cdn.jsdelivr.net/gh/demo-org/demo-pack@main/dist/packages/a.codaplugin",
            "https://fastly.jsdelivr.net/gh/demo-org/demo-pack@main/dist/packages/a.codaplugin",
            "https://gcore.jsdelivr.net/gh/demo-org/demo-pack@main/dist/packages/a.codaplugin",
        ]
    );

    assert!(is_valid_sha256_hex(&"a".repeat(64)));
    assert!(!is_valid_sha256_hex("short"));
    assert!(!is_valid_sha256_hex(&"z".repeat(64)));

    // 含 query、userinfo、fragment 或自定义端口的 URL 严禁派生第三方镜像。
    for sensitive in [
        "https://cdn.jsdelivr.net/gh/demo-org/demo-pack@main/dist/a.codaplugin?token=secret",
        "https://user:pass@raw.githubusercontent.com/demo-org/demo-pack/main/dist/a.codaplugin",
        "https://raw.githubusercontent.com/demo-org/demo-pack/main/dist/a.codaplugin#frag",
        "https://cdn.jsdelivr.net:8443/gh/demo-org/demo-pack@main/dist/a.codaplugin",
    ] {
        assert!(derive_fallback_download_urls(sensitive).is_empty(), "{sensitive}");
        assert!(derive_fallback_download_url(sensitive).is_none(), "{sensitive}");
    }

    // 空目录、非法版本段、非法 SHA-256、内网下载地址、非法插件 ID 均必须 fail-closed 拒绝。
    let empty_feed = json!({ "name": "空源", "plugins": [] });
    assert!(validate_catalog_feed(primary, empty_feed, is_safe_external_url).is_err());

    let bad_ver = json!({
        "name": "测试源",
        "plugins": [{ "id": "demo", "version": "1.abc.0", "url": "packages/demo.codaplugin" }]
    });
    assert!(validate_catalog_feed(primary, bad_ver, is_safe_external_url).is_err());
    assert!(parse_semver_segments("1.abc.0").is_none());
    assert!(parse_semver_segments("1..2").is_none());
    assert!(!is_newer_semver("abc", "0.0.0"));
    assert!(!is_newer_semver("1.0.0", "bad"));
    assert!(!is_newer_semver("1..2", "1.0.0"));
    assert!(is_newer_semver("1.4.1", "1.3.1"));

    let bad_sha = json!({
        "name": "测试源",
        "plugins": [{ "id": "demo", "url": "packages/demo.codaplugin", "sha256": "not-a-sha" }]
    });
    assert!(validate_catalog_feed(primary, bad_sha, is_safe_external_url).is_err());

    let ssrf_dl = json!({
        "name": "测试源",
        "plugins": [{ "id": "demo", "url": "http://127.0.0.1:47900/evil.codaplugin" }]
    });
    assert!(validate_catalog_feed(primary, ssrf_dl, is_safe_external_url).is_err());

    let bad_id = json!({
        "name": "测试源",
        "plugins": [{ "id": "../escape", "url": "packages/demo.codaplugin" }]
    });
    assert!(validate_catalog_feed(primary, bad_id, is_safe_external_url).is_err());

    // 合法目录解析相对路径并剔除不安全内网 iconUrl。
    let valid_sha = "0123456789abcdef".repeat(4);
    let ok_feed = json!({
        "name": "社区目录",
        "plugins": [{
            "id": "demo-pack",
            "url": "packages/demo.codaplugin",
            "iconUrl": "http://127.0.0.1:9999/icon.png",
            "sha256": valid_sha
        }]
    });
    let validated = validate_catalog_feed(primary, ok_feed, is_safe_external_url).unwrap();
    let p0 = &validated["plugins"][0];
    assert_eq!(
        p0["url"],
        "https://cdn.jsdelivr.net/gh/demo-org/demo-pack@main/dist/packages/demo.codaplugin"
    );
    assert!(p0.get("iconUrl").is_none());

    // 智能分流域名覆盖 jsDelivr 多节点、GitHub Pages 及尾点归一化，同时拒绝伪造后缀域名。
    assert!(is_overseas_host(primary));
    assert!(is_overseas_host(mirrors[0].as_str()));
    assert!(is_overseas_host(mirrors[1].as_str()));
    assert!(is_overseas_host("https://demo-org.github.io/pack/catalog.json"));
    assert!(is_overseas_host("https://github.com./owner/repo"));
    assert!(is_overseas_host("https://cdn.jsdelivr.net./gh/demo/pack@main/dist/catalog.json"));
    assert!(!is_overseas_host("https://evil-github.com/owner/repo"));
    assert!(!is_overseas_host("https://github.com.evil.test/owner/repo"));
    assert!(!is_overseas_host("https://evil-jsdelivr.net/gh/demo/pack"));
}

#[tokio::test]
async fn local_bootstrap_repo_returns_explicit_blocked_code_and_recovers_on_reset() {
    let dir = std::env::temp_dir().join(format!("coda-local-repo-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("bootstrap.json"),
        r#"{"repoUrl":"http://127.0.0.1:47900/catalog.json","disclaimerAccepted":true}"#,
    )
    .unwrap();

    let state = BridgeState::new(dir.clone()).unwrap();
    let app = create_router(state.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });

    let base = format!("http://{addr}");
    let client = reqwest::Client::builder().no_proxy().build().unwrap();
    let boot: Value = client
        .get(format!("{base}/api/bootstrap?refresh=1"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(boot["stale"], false);
    assert_eq!(boot["repoUrl"], "http://127.0.0.1:47900/catalog.json");
    assert_eq!(boot["errorCode"], "local_repo_blocked");
    assert!(boot["error"].as_str().unwrap_or("").contains("本地或内网地址"));

    // 校验安装端拒绝畸形或错误的 SHA-256 摘要。
    let manifest = json!({
        "coda": 1,
        "id": "sha-demo",
        "name": "摘要测试",
        "version": "1.0.0",
        "main": "index.js",
        "sources": [{ "id": "sha-demo", "name": "摘要测试" }]
    })
    .to_string();
    let zip_bytes = build_zip(&[("plugin.json", &manifest), ("index.js", "module.exports={};")]);
    let bad_fmt = state
        .plugin_manager
        .install_from_zip(&zip_bytes, Some("invalid-sha"))
        .await;
    assert!(bad_fmt.is_err());
    let wrong_hex = "f".repeat(64);
    let bad_match = state
        .plugin_manager
        .install_from_zip(&zip_bytes, Some(&wrong_hex))
        .await;
    assert!(bad_match.is_err());

    // 校验从镜像回退安装时若缺失 SHA-256 必须 fail-closed 拒绝。
    let _guard = PROXY_ENV_LOCK.lock().await;
    let dead_listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let dead_port = dead_listener.local_addr().unwrap().port();
    drop(dead_listener);
    let prev_https = std::env::var("HTTPS_PROXY").ok();
    std::env::set_var("HTTPS_PROXY", format!("http://127.0.0.1:{dead_port}"));
    let _ = detect_system_proxy_fresh();
    state.network.refresh_system_proxy();
    let mirror_no_sha = state
        .plugin_manager
        .install_from_url(
            "https://cdn.jsdelivr.net/gh/demo-org/demo-pack@main/dist/packages/a.codaplugin",
            None,
        )
        .await;
    assert!(
        mirror_no_sha
            .as_ref()
            .err()
            .is_some_and(|e| e.contains("SHA-256")),
        "缺失 SHA-256 的镜像回退必须被拒绝，实际: {mirror_no_sha:?}"
    );
    match prev_https {
        Some(v) => std::env::set_var("HTTPS_PROXY", v),
        None => std::env::remove_var("HTTPS_PROXY"),
    }
    let _ = detect_system_proxy_fresh();

    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn system_proxy_auto_refreshes_when_proxy_toggles_mid_session() {
    let _guard = PROXY_ENV_LOCK.lock().await;
    let prev_https = std::env::var("HTTPS_PROXY").ok();
    let dir = std::env::temp_dir().join(format!("coda-proxy-sync-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();

    // 1. 启动时模拟系统存在一个已关闭的代理端口，确保初始 proxied_client 指向该死端口。
    let dead_listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let dead_port = dead_listener.local_addr().unwrap().port();
    drop(dead_listener);
    std::env::set_var("HTTPS_PROXY", format!("http://127.0.0.1:{dead_port}"));
    let _ = detect_system_proxy_fresh();
    let mgr = NetworkProxyManager::new(&dir).unwrap();

    // 2. 启动一个可正常响应的本地代理模拟中途切换/开启新代理。
    let live_listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let live_port = live_listener.local_addr().unwrap().port();
    let proxy_task = tokio::spawn(async move {
        let (mut socket, _) = live_listener.accept().await.unwrap();
        let mut buf = [0u8; 1024];
        let _ = socket.read(&mut buf).await;
        let resp = "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok";
        let _ = socket.write_all(resp.as_bytes()).await;
    });

    // 3. 中途切换系统代理（不打开代理设置页），get_with_proxy_retry 遇到死代理连接失败后应立即刷新、执行预检并重试成功。
    std::env::set_var("HTTPS_PROXY", format!("http://127.0.0.1:{live_port}"));
    let res = mgr
        .get_with_proxy_retry(
            "http://cdn.jsdelivr.net/gh/demo/pack@main/dist/catalog.json",
            &[],
            Duration::from_secs(5),
        )
        .await
        .expect("系统代理切换后应自动刷新缓存并重试成功");
    assert_eq!(res.status().as_u16(), 200);
    assert_eq!(res.text().await.unwrap(), "ok");
    assert!(mgr.will_use_proxy(false, "https://cdn.jsdelivr.net/gh/demo/pack@main/dist/catalog.json"));

    // 4. 代理刷新重试路径对非法本地/私网目标同样执行安全预检并拒绝。
    let blocked_retry = mgr
        .get_with_proxy_retry("http://192.168.1.9/secret", &[], Duration::from_secs(2))
        .await
        .unwrap_err();
    assert!(blocked_retry.contains("SSRF"));

    let _ = proxy_task.await;
    match prev_https {
        Some(v) => std::env::set_var("HTTPS_PROXY", v),
        None => std::env::remove_var("HTTPS_PROXY"),
    }
    let _ = detect_system_proxy_fresh();
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn insecure_local_tls_and_ssrf_redirects_remain_blocked() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        for target in ["https://example.invalid/steal", "http://169.254.169.254/latest/meta-data/"] {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut buf = [0u8; 512];
            let _ = socket.read(&mut buf).await;
            let resp = format!(
                "HTTP/1.1 302 Found\r\nLocation: {target}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
            );
            let _ = socket.write_all(resp.as_bytes()).await;
        }
    });

    let dir = std::env::temp_dir().join(format!("coda-net-redir-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    let mgr = NetworkProxyManager::new(&dir).unwrap();
    let url = format!("http://127.0.0.1:{}/jump", addr.port());

    let local_tls = mgr.build_specialized_client(false, &url, true, true).unwrap();
    let res = local_tls.get(&url).send().await.unwrap();
    assert_eq!(res.status().as_u16(), 302);

    let ext = mgr.build_specialized_client(false, &url, true, false).unwrap();
    let err = ext.get(&url).send().await.unwrap_err();
    assert!(err.to_string().contains("SSRF") || err.is_redirect(), "意外错误: {err}");

    let _ = server.await;
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn global_proxy_blocks_private_ip_ssrf_in_fetch_and_retry_without_hitting_proxy() {
    let dir = std::env::temp_dir().join(format!("coda-global-ssrf-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();

    // 启动计数模拟代理：如果私网请求被错误转发给上游代理，计数将 > 0。
    let proxy_hits = Arc::new(AtomicUsize::new(0));
    let proxy_hits_clone = proxy_hits.clone();
    let proxy_listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let proxy_port = proxy_listener.local_addr().unwrap().port();
    let proxy_task = tokio::spawn(async move {
        while let Ok((mut sock, _)) = proxy_listener.accept().await {
            proxy_hits_clone.fetch_add(1, Ordering::SeqCst);
            let mut buf = [0u8; 512];
            let _ = sock.read(&mut buf).await;
            let _ = sock
                .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 4\r\nConnection: close\r\n\r\nleak")
                .await;
        }
    });

    let state = BridgeState::new(dir.clone()).unwrap();
    state
        .network
        .update_config(NetworkProxyConfig {
            mode: "custom".into(),
            protocol: "http".into(),
            host: "127.0.0.1".into(),
            port: proxy_port,
            scope: "global".into(),
            ..Default::default()
        })
        .unwrap();

    // 1. get_with_proxy_retry 对非回环私网/云元数据目标必须直接 fail-closed，绝不转发代理。
    for target in [
        "http://192.168.1.10/secret",
        "http://10.0.0.1/admin",
        "http://169.254.169.254/latest/meta-data/",
        "http://metadata.internal/token",
    ] {
        let err = state
            .network
            .get_with_proxy_retry(target, &[], Duration::from_secs(2))
            .await
            .unwrap_err();
        assert!(err.contains("SSRF"), "私网地址 {target} 未被拦截: {err}");
    }

    // 2. 插件沙盒 coda.fetch 即使 hosts 声明了通配符或私网 IP，在 global/overseas 代理下也必须被拦截。
    let manifest = json!({
        "coda": 1,
        "id": "ssrf-probe",
        "name": "私网探测",
        "version": "1.0.0",
        "overseas": true,
        "main": "index.js",
        "permissions": ["net"],
        "hosts": ["*"],
        "sources": [{ "id": "ssrf-probe", "name": "私网探测" }]
    })
    .to_string();
    let script = r#"
module.exports.activate = function (coda) {
  coda.sources.register({
    id: 'ssrf-probe',
    capabilities: {
      'search@1': {
        async searchSongs() {
          await coda.net.fetch('http://192.168.1.10:8080/secret');
          return { items: [] };
        }
      }
    }
  });
};
"#;
    let zip_bytes = build_zip(&[("plugin.json", &manifest), ("index.js", script)]);
    let rec = state.plugin_manager.install_from_zip(&zip_bytes, None).await.unwrap();
    assert!(rec.active);
    let fetch_res = state
        .plugin_manager
        .invoke_capability("ssrf-probe", "search@1", "searchSongs", &[json!({ "keyword": "x" })])
        .await;
    assert!(
        fetch_res.as_ref().err().is_some_and(|e| e.contains("SSRF")),
        "global 代理下插件访问私网必须被 SSRF 拦截: {fetch_res:?}"
    );
    assert_eq!(proxy_hits.load(Ordering::SeqCst), 0, "私网请求绝不可触达上游代理");

    // 3. 代理路径 DNS 预检：公网域名若解析为空或解析到私网/回环/IPv4-mapped IPv6，必须 fail-closed 拒绝；公网 IP 放行。
    let empty_err = preflight_proxy_dns_with("https://empty.example.test/api", |_, _| async {
        Ok(Vec::new())
    })
    .await
    .unwrap_err();
    assert!(empty_err.contains("SSRF"), "空解析结果必须 fail-closed: {empty_err}");

    for bad_addr in ["192.168.1.10:80", "127.0.0.1:443", "[::ffff:10.0.0.1]:443"] {
        let addr: std::net::SocketAddr = bad_addr.parse().unwrap();
        let err = preflight_proxy_dns_with("https://rebind.example.test/api", move |_, _| async move {
            Ok(vec![addr])
        })
        .await
        .unwrap_err();
        assert!(err.contains("SSRF"), "解析到 {bad_addr} 必须被 DNS 预检阻断: {err}");
    }
    let pub_addr: std::net::SocketAddr = "93.184.216.34:443".parse().unwrap();
    preflight_proxy_dns_with("https://public.example.test/api", move |_, _| async move {
        Ok(vec![pub_addr])
    })
    .await
    .expect("公网解析结果应通过 DNS 预检");

    // 4. 受控 loopback（plugin.json 显式声明 127.0.0.1，非 insecureLocalTls）即使在 global 代理下也应通过专用直连客户端可达且不走代理。
    let local_server = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let local_port = local_server.local_addr().unwrap().port();
    let local_task = tokio::spawn(async move {
        let (mut sock, _) = local_server.accept().await.unwrap();
        let mut buf = [0u8; 512];
        let _ = sock.read(&mut buf).await;
        let _ = sock
            .write_all(b"HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: 9\r\nConnection: close\r\n\r\nloop-pong")
            .await;
    });
    let lb_manifest = json!({
        "coda": 1,
        "id": "lb-ok",
        "name": "受控回环",
        "version": "1.0.0",
        "main": "index.js",
        "permissions": ["net"],
        "hosts": ["127.0.0.1"],
        "sources": [{ "id": "lb-ok", "name": "受控回环" }]
    })
    .to_string();
    let lb_script = format!(
        r#"
module.exports.activate = function (coda) {{
  coda.sources.register({{
    id: 'lb-ok',
    capabilities: {{
      'search@1': {{
        async searchSongs() {{
          const res = await coda.net.fetch('http://127.0.0.1:{local_port}/ping');
          return {{ items: [{{ id: '1', title: await res.text() }}] }};
        }}
      }}
    }}
  }});
}};
"#
    );
    let lb_zip = build_zip(&[("plugin.json", &lb_manifest), ("index.js", &lb_script)]);
    let lb_rec = state.plugin_manager.install_from_zip(&lb_zip, None).await.unwrap();
    assert!(lb_rec.active);
    let lb_res = state
        .plugin_manager
        .invoke_capability("lb-ok", "search@1", "searchSongs", &[json!({ "keyword": "x" })])
        .await
        .expect("显式声明 127.0.0.1 的受控回环在 global 代理模式下仍应直连可达");
    assert_eq!(lb_res["items"][0]["title"], "loop-pong");
    assert_eq!(proxy_hits.load(Ordering::SeqCst), 0, "受控回环直连绝不可触达上游代理");
    let _ = local_task.await;

    // 5. 受控 loopback 直连客户端遇到 30x 跳转至内网/元数据地址时，仍由 safe_external_redirect_policy 阻断。
    let redir_lb = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let redir_port = redir_lb.local_addr().unwrap().port();
    let redir_task = tokio::spawn(async move {
        let (mut sock, _) = redir_lb.accept().await.unwrap();
        let mut buf = [0u8; 512];
        let _ = sock.read(&mut buf).await;
        let _ = sock
            .write_all(b"HTTP/1.1 302 Found\r\nLocation: http://169.254.169.254/latest/meta-data/\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
            .await;
    });
    let lb_client = state.network.controlled_loopback_client(true).unwrap();
    let redir_err = lb_client
        .get(format!("http://127.0.0.1:{redir_port}/jump"))
        .send()
        .await
        .unwrap_err();
    assert!(
        redir_err.to_string().contains("SSRF") || redir_err.is_redirect(),
        "受控回环客户端必须阻断 30x 私网跳转: {redir_err}"
    );
    let _ = redir_task.await;

    proxy_task.abort();
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn concurrent_system_proxy_refresh_coalesces_cleanly() {
    let _guard = PROXY_ENV_LOCK.lock().await;
    let prev_https = std::env::var("HTTPS_PROXY").ok();
    let dir = std::env::temp_dir().join(format!("coda-proxy-conc-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();

    let dead = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let dead_port = dead.local_addr().unwrap().port();
    drop(dead);
    std::env::set_var("HTTPS_PROXY", format!("http://127.0.0.1:{dead_port}"));
    let _ = detect_system_proxy_fresh();
    let mgr = Arc::new(NetworkProxyManager::new(&dir).unwrap());

    let live = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let live_port = live.local_addr().unwrap().port();
    let server = tokio::spawn(async move {
        for _ in 0..8 {
            if let Ok((mut sock, _)) = live.accept().await {
                tokio::spawn(async move {
                    let mut buf = [0u8; 512];
                    let _ = sock.read(&mut buf).await;
                    let _ = sock
                        .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok")
                        .await;
                });
            }
        }
    });

    std::env::set_var("HTTPS_PROXY", format!("http://127.0.0.1:{live_port}"));
    let mut handles = Vec::new();
    for _ in 0..8 {
        let m = mgr.clone();
        handles.push(tokio::spawn(async move {
            let r = m
                .get_with_proxy_retry(
                    "http://cdn.jsdelivr.net/gh/demo/pack@main/dist/catalog.json",
                    &[],
                    Duration::from_secs(5),
                )
                .await
                .unwrap();
            assert_eq!(r.status().as_u16(), 200);
        }));
    }
    for h in handles {
        h.await.unwrap();
    }

    server.abort();
    match prev_https {
        Some(v) => std::env::set_var("HTTPS_PROXY", v),
        None => std::env::remove_var("HTTPS_PROXY"),
    }
    let _ = detect_system_proxy_fresh();
    let _ = std::fs::remove_dir_all(&dir);
}
