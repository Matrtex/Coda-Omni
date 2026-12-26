// 覆盖全部 6 项 P0 安全/正确性整改与核心 P1 契约修复的专项测试套件。

use axum::http::{header, HeaderMap, HeaderValue, StatusCode, Uri};
use axum::response::IntoResponse;
use axum::routing::get;
use axum::Router;
use coda_bridge::http::desktop_auth::{is_allowed_standalone_origin, StandaloneToken};
use coda_bridge::http::proxy::{stream_proxy_sized_method, ProxyTicketStore};
use coda_bridge::http::{create_router, BridgeState};
use coda_bridge::runtime::cookie_jar::{
    filter_safe_resolved_addrs, is_safe_external_url, safe_external_redirect_policy,
    SafeExternalDnsResolver,
};
use reqwest::dns::Resolve;
use std::net::SocketAddr;
use std::str::FromStr;
use serde_json::{json, Value};
use std::io::{Cursor, Write};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use tokio::net::TcpListener;
use zip::write::SimpleFileOptions;
use zip::ZipWriter;

fn build_zip(files: &[(&str, &str)]) -> Vec<u8> {
    let mut cursor = Cursor::new(Vec::new());
    {
        let mut zip = ZipWriter::new(&mut cursor);
        let opts = SimpleFileOptions::default();
        for (name, content) in files {
            zip.start_file(*name, opts).unwrap();
            zip.write_all(content.as_bytes()).unwrap();
        }
        zip.finish().unwrap();
    }
    cursor.into_inner()
}

#[tokio::test]
async fn p0_1_ssrf_ipv6_cgnat_domain_and_redirect_protection() {
    // 拦截 IPv4 私有/回环/CGNAT/云元数据与 IPv6 映射/ULA/链路本地/未指定
    for blocked in [
        "http://127.0.0.1:4318/api/health",
        "http://[::1]:4318/api/health",
        "http://[::ffff:127.0.0.1]:4318/secret",
        "http://[::]/secret",
        "http://[fe80::1]/secret",
        "http://[fc00::1]/secret",
        "http://[fd12:3456::1]/secret",
        "http://100.64.0.1/internal",
        "http://169.254.169.254/latest/meta-data/",
        "http://0.0.0.0/",
        "http://localhost./api/health",
        "http://sub.localhost/api/health",
        "file:///C:/Windows/win.ini",
    ] {
        assert!(!is_safe_external_url(blocked), "应拦截不安全地址: {blocked}");
    }

    // 合法公网域名（含 fc/fd 开头）绝不可被误杀
    for allowed in [
        "https://fcdn.example.com/cover.jpg",
        "https://fd.music.cdn/track.flac",
        "https://p1.music.126.net/cover.jpg",
        "https://y.gtimg.cn/music/photo_new/T002R500x500M000abc.jpg",
    ] {
        assert!(is_safe_external_url(allowed), "合法公网域名被误杀: {allowed}");
    }

    // 3xx 重定向跳转至内网 127.0.0.1 必须被逐跳重定向策略拦截
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let app = Router::new().route(
        "/jump",
        get(|| async {
            (
                StatusCode::FOUND,
                [(header::LOCATION, "http://127.0.0.1:4318/api/health")],
            )
        }),
    );
    let srv = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let client = reqwest::Client::builder()
        .no_proxy()
        .resolve("redirect.example.test", addr)
        .redirect(safe_external_redirect_policy())
        .build()
        .unwrap();
    let err = client
        .get(format!("http://redirect.example.test:{}/jump", addr.port()))
        .send()
        .await
        .unwrap_err();
    assert!(err.to_string().contains("SSRF") || err.is_redirect(), "意外错误: {err}");
    srv.abort();

    // install-url 与 plugin-repos/fetch 拒绝内网 SSRF 地址
    let dir = std::env::temp_dir().join(format!("coda-p01-{}", uuid::Uuid::new_v4()));
    let st = BridgeState::new(dir.clone()).unwrap();
    let b_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", b_listener.local_addr().unwrap());
    let b_srv = tokio::spawn(async move { axum::serve(b_listener, create_router(st)).await.unwrap() });
    let http = reqwest::Client::builder().no_proxy().build().unwrap();

    let r1 = http
        .post(format!("{base}/api/plugins/install-url"))
        .json(&json!({ "url": "http://169.254.169.254/plugin.zip" }))
        .send()
        .await
        .unwrap();
    assert_eq!(r1.status(), StatusCode::BAD_REQUEST);

    let r2 = http
        .get(format!("{base}/api/plugin-repos/fetch?url=http%3A%2F%2F%5B%3A%3Affff%3A127.0.0.1%5D%3A4318%2Fcatalog.json"))
        .send()
        .await
        .unwrap();
    assert_eq!(r2.status(), StatusCode::BAD_GATEWAY);

    b_srv.abort();
    let _ = std::fs::remove_dir_all(&dir);

    // DNS 后置 IP 校验：拦截私网/回环/CGNAT/混合公私网解析结果，放行纯公网结果与显式代理主机
    assert!(filter_safe_resolved_addrs(vec![]).is_err());
    assert!(filter_safe_resolved_addrs(vec!["127.0.0.1:0".parse::<SocketAddr>().unwrap()]).is_err());
    assert!(filter_safe_resolved_addrs(vec!["169.254.169.254:0".parse().unwrap()]).is_err());
    assert!(filter_safe_resolved_addrs(vec![
        "93.184.216.34:0".parse().unwrap(),
        "10.0.0.1:0".parse().unwrap()
    ]).is_err());
    assert!(filter_safe_resolved_addrs(vec![
        "93.184.216.34:0".parse().unwrap(),
        "1.1.1.1:0".parse().unwrap()
    ]).is_ok());

    let strict_dns = SafeExternalDnsResolver::new(None);
    let localhost_name = reqwest::dns::Name::from_str("localhost").unwrap();
    let dns_err = strict_dns.resolve(localhost_name).await.err().expect("localhost 必须被后置 DNS SSRF 拦截");
    assert!(dns_err.to_string().contains("SSRF"), "意外 DNS 错误: {dns_err}");

    let proxy_dns = SafeExternalDnsResolver::new(Some("localhost".to_string()));
    let localhost_name2 = reqwest::dns::Name::from_str("localhost").unwrap();
    assert!(proxy_dns.resolve(localhost_name2).await.is_ok(), "显式代理主机 localhost 应被放行");
}

#[tokio::test]
async fn p0_2_standalone_token_cors_and_install_dir_hardening() {
    assert!(is_allowed_standalone_origin("http://localhost:5173"));
    assert!(is_allowed_standalone_origin("http://127.0.0.1:4318"));
    assert!(is_allowed_standalone_origin("capacitor://localhost"));
    assert!(!is_allowed_standalone_origin("https://evil.example"));
    assert!(!is_allowed_standalone_origin("null"));

    let dir = std::env::temp_dir().join(format!("coda-p02-{}", uuid::Uuid::new_v4()));
    let tok = StandaloneToken::parse("standalone-secret-token-123456").unwrap();
    let st = BridgeState::new_with_auth(dir.clone(), None, Some(tok)).unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let srv = tokio::spawn(async move { axum::serve(listener, create_router(st)).await.unwrap() });
    let http = reqwest::Client::builder().no_proxy().build().unwrap();

    // 缺少令牌返回 401
    let unauth = http.get(format!("{base}/api/health")).send().await.unwrap();
    assert_eq!(unauth.status(), StatusCode::UNAUTHORIZED);

    // Bearer 令牌通过
    let authed = http
        .get(format!("{base}/api/health"))
        .header(header::AUTHORIZATION, "Bearer standalone-secret-token-123456")
        .send()
        .await
        .unwrap();
    assert_eq!(authed.status(), StatusCode::OK);

    // 恶意第三方 Origin 即使带令牌也被 403 拦截
    let evil = http
        .get(format!("{base}/api/health"))
        .header(header::AUTHORIZATION, "Bearer standalone-secret-token-123456")
        .header(header::ORIGIN, "https://attacker.example")
        .send()
        .await
        .unwrap();
    assert_eq!(evil.status(), StatusCode::FORBIDDEN);

    // 未设置 CODA_ALLOW_DEV_INSTALL_DIR 时 /api/plugins/install-dir 返回 403
    let inst_dir = http
        .post(format!("{base}/api/plugins/install-dir"))
        .header(header::AUTHORIZATION, "Bearer standalone-secret-token-123456")
        .json(&json!({ "directory": "C:/Windows" }))
        .send()
        .await
        .unwrap();
    assert_eq!(inst_dir.status(), StatusCode::FORBIDDEN);

    srv.abort();
    let _ = std::fs::remove_dir_all(&dir);

    // M-5: 无令牌独立回环模式下必须校验 Host 为 localhost/127.0.0.1/[::1]（含可选端口），阻断 DNS Rebinding
    let dir2 = std::env::temp_dir().join(format!("coda-m5-{}", uuid::Uuid::new_v4()));
    let st2 = BridgeState::new(dir2.clone()).unwrap();
    let l2 = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr2 = l2.local_addr().unwrap();
    let s2 = tokio::spawn(async move { axum::serve(l2, create_router(st2)).await.unwrap() });
    let base2 = format!("http://{addr2}");
    for bad_host in ["evil.rebind.example:4318", "127.0.0.2:4318", "localhost:0"] {
        let resp = http.get(format!("{base2}/api/health")).header(header::HOST, bad_host).send().await.unwrap();
        assert_eq!(resp.status(), StatusCode::FORBIDDEN, "非法 Host 应返回 403: {bad_host}");
    }
    for ok_host in ["localhost", "localhost:4318", "127.0.0.1:4318", "[::1]:4318"] {
        let resp = http.get(format!("{base2}/api/health")).header(header::HOST, ok_host).send().await.unwrap();
        assert_eq!(resp.status(), StatusCode::OK, "合法回环 Host 应返回 200: {ok_host}");
    }
    s2.abort();
    let _ = std::fs::remove_dir_all(&dir2);
}

#[tokio::test]
async fn p0_3_p0_4_p1_1_p1_5_favorites_scope_comments_decouple_and_search_cache() {
    let dir = std::env::temp_dir().join(format!("coda-p034-{}", uuid::Uuid::new_v4()));
    let st = BridgeState::new(dir.clone()).unwrap();
    let plugin = dir.join("fixture");
    std::fs::create_dir_all(&plugin).unwrap();

    let manifest = json!({
        "coda": 1, "id": "scope-fixture", "name": "作用域测试", "version": "1.0.0", "main": "index.js",
        "sources": [
            { "id": "srcA", "name": "平台A" },
            { "id": "srcB", "name": "平台B" }
        ]
    });
    let script = r#"
module.exports.activate = function (coda) {
  let user = 'u1';
  coda.sources.register({
    id: 'srcA',
    capabilities: {
      'auth@1': {
        validate: () => true,
        restoreSession(c) { user = c.cookie || 'u1'; return true; },
        logout() { user = 'guest'; }
      },
      'library@1': {
        getLikedSongs() {
          return [{ id: user + '-1', title: user + '的歌曲', artists: ['歌手'], likedAt: 1715000000000 }];
        }
      },
      'coda.comments@1': {
        getComments() {
          return { items: [{ id: 'c1', content: '评论A', likedCount: 10 }], total: 777, hasMore: true };
        }
      },
      'search@1': {
        searchSongs(kw, limit) {
          return { items: [{ id: 's1', title: kw, artists: ['歌手'] }], total: 99, hasMore: true, limitUsed: limit };
        },
        __bundle(kw) {
          return {
            songs: { items: [{ id: 's1', title: kw, artists: ['歌手'] }] },
            artists: { items: [] },
            albums: { items: [] }
          };
        }
      }
    }
  });
  coda.sources.register({
    id: 'srcB',
    capabilities: {
      'search@1': { searchSongs() { return { items: [] }; } }
    }
  });
};
"#;
    std::fs::write(plugin.join("plugin.json"), manifest.to_string()).unwrap();
    std::fs::write(plugin.join("index.js"), script).unwrap();
    st.plugin_manager.install_from_directory(&plugin, true).await.unwrap();

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let srv = tokio::spawn(async move { axum::serve(listener, create_router(st)).await.unwrap() });
    let http = reqwest::Client::builder().no_proxy().build().unwrap();

    // P0-3 + P1-5: 登录 u1 -> 拉聚合喜爱 -> 大小写 sort & refresh=1 -> 登出并切号 u2，绝不返回 u1 脏缓存
    http.post(format!("{base}/api/sources/srcA/auth/cookie"))
        .json(&json!({ "cookie": "u1" }))
        .send().await.unwrap();
    let fav1: Value = http
        .get(format!("{base}/api/favorites/liked-songs?sort=TITLE_ASC&refresh=1&sources=srcA"))
        .send().await.unwrap().json().await.unwrap();
    assert_eq!(fav1["sort"], "titleAsc");
    assert_eq!(fav1["items"][0]["id"], "u1-1");

    http.post(format!("{base}/api/sources/srcA/auth/cookie"))
        .json(&json!({ "cookie": "u2" }))
        .send().await.unwrap();
    let fav2: Value = http
        .get(format!("{base}/api/favorites/liked-songs?sort=titleasc&sources=srcA"))
        .send().await.unwrap().json().await.unwrap();
    assert_eq!(fav2["items"][0]["id"], "u2-1", "切号后绝不可命中旧账号 fav_sorted 缓存");

    // P0-4: POST /api/comments(countOnly=true) 不得污染 GET /api/tracks/.../comments Schema，且严格区分 allowCrossSourceFallback
    let post_cnt: Value = http
        .post(format!("{base}/api/comments"))
        .json(&json!({ "song": { "sourceId": "srcA", "id": 1001, "title": "歌" }, "countOnly": true }))
        .send().await.unwrap().json().await.unwrap();
    assert_eq!(post_cnt["sourceId"], "srcA");
    assert_eq!(post_cnt["trackId"], "1001");
    assert_eq!(post_cnt["total"], 777);

    let get_cnt: Value = http
        .get(format!("{base}/api/tracks/srcA/1001/comments?countOnly=1"))
        .send().await.unwrap().json().await.unwrap();
    assert_eq!(get_cnt["sourceId"], "srcA");
    assert_eq!(get_cnt["trackId"], "1001");
    assert_eq!(get_cnt["total"], 777);

    // srcB 不支持评论：先开跨源查一次，再关跨源查一次，绝不可被跨源缓存污染
    let cross_cnt: Value = http
        .get(format!("{base}/api/tracks/srcB/s1/comments?countOnly=1&allowCrossSourceFallback=1&title=测试&artist=歌手"))
        .send().await.unwrap().json().await.unwrap();
    assert_eq!(cross_cnt["total"], 777);
    assert_eq!(cross_cnt["matchedSourceId"], "srcA");

    let strict_cnt: Value = http
        .get(format!("{base}/api/tracks/srcB/s1/comments?countOnly=1&allowCrossSourceFallback=0&title=测试&artist=歌手"))
        .send().await.unwrap().json().await.unwrap();
    assert_eq!(strict_cnt["total"], 0);
    assert_eq!(strict_cnt["supported"], false);
    assert!(strict_cnt.get("matchedSourceId").is_none());

    // P1-1: /aggregate/search/stream 绝不剥离 /aggregate/search 的 total/hasMore 字段
    let _stream_text = http
        .post(format!("{base}/api/aggregate/search/stream"))
        .json(&json!({ "keyword": "晴天", "songLimit": 20 }))
        .send().await.unwrap().text().await.unwrap();
    let agg: Value = http
        .post(format!("{base}/api/aggregate/search"))
        .json(&json!({ "keyword": "晴天", "type": "songs", "limit": 20 }))
        .send().await.unwrap().json().await.unwrap();
    let src_a = agg["results"].as_array().unwrap().iter().find(|r| r["sourceId"] == "srcA").unwrap();
    assert_eq!(src_a["total"], 99);
    assert_eq!(src_a["hasMore"], true);

    srv.abort();
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn p0_5_p1_6_image_proxy_404_normalization_head_and_audio_headers() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let get_hits = Arc::new(AtomicUsize::new(0));
    let head_hits = Arc::new(AtomicUsize::new(0));
    let gh = get_hits.clone();
    let hh = head_hits.clone();
    let upstream = Router::new().route(
        "/{*path}",
        get(move |uri: Uri, headers: HeaderMap| {
            let gh = gh.clone();
            async move {
                gh.fetch_add(1, Ordering::Relaxed);
                let p = uri.path();
                if p.contains("/150/") {
                    return (StatusCode::NOT_FOUND, "no 150").into_response();
                }
                if p.contains("/audio-chunked") {
                    assert_eq!(
                        headers.get(header::ACCEPT_ENCODING).and_then(|v| v.to_str().ok()),
                        Some("identity")
                    );
                    let mut res = (StatusCode::OK, "audio-data").into_response();
                    res.headers_mut().insert(header::CONTENT_TYPE, HeaderValue::from_static("audio/mpeg"));
                    res.headers_mut().insert(header::ETAG, HeaderValue::from_static("\"etag-1\""));
                    res.headers_mut().insert(header::ACCEPT_RANGES, HeaderValue::from_static("none"));
                    return res;
                }
                let mut res = (StatusCode::OK, format!("ok:{p}")).into_response();
                res.headers_mut().insert(header::CONTENT_TYPE, HeaderValue::from_static("image/jpeg"));
                res.headers_mut().insert(header::VARY, HeaderValue::from_static("Accept"));
                res
            }
        })
        .head(move |uri: Uri| {
            let hh = hh.clone();
            async move {
                hh.fetch_add(1, Ordering::Relaxed);
                let mut res = StatusCode::OK.into_response();
                res.headers_mut().insert(header::CONTENT_TYPE, HeaderValue::from_static("image/png"));
                res.headers_mut().insert(header::CONTENT_LENGTH, HeaderValue::from_static("1234"));
                let _ = uri;
                res
            }
        }),
    );
    let srv = tokio::spawn(async move { axum::serve(listener, upstream).await.unwrap() });
    let client = reqwest::Client::builder()
        .no_proxy()
        .resolve("img.kugou.com", addr)
        .resolve("cdn.example.test", addr)
        .build()
        .unwrap();
    let tickets = ProxyTicketStore::default();
    let port = addr.port();

    // P0-5: {size} 模板 + 150 档 404 时，回退展开为默认 400（而非字面 {size}）并保留正常缓存头
    let tpl_url = format!("http://img.kugou.com:{port}/stdmusic/{{size}}/cover.jpg");
    let res = stream_proxy_sized_method(&client, &tickets, &HeaderMap::new(), Some(&tpl_url), None, None, Some(150), true, false).await;
    assert_eq!(res.status(), StatusCode::OK);
    let cc = res.headers().get(header::CACHE_CONTROL).and_then(|v| v.to_str().ok()).unwrap_or("");
    assert!(cc.contains("max-age="), "Vary: Accept 公开图片不应被强制 no-store，实际: {cc}");
    let body = axum::body::to_bytes(res.into_body(), 1024 * 1024).await.unwrap();
    assert_eq!(body, "ok:/stdmusic/400/cover.jpg");

    // P0-5: HEAD /api/proxy/image 必须走上游 HEAD 且不拉取正文
    let head_url = format!("http://cdn.example.test:{port}/head.png");
    let before_get = get_hits.load(Ordering::Relaxed);
    let head_res = stream_proxy_sized_method(&client, &tickets, &HeaderMap::new(), Some(&head_url), None, None, None, true, true).await;
    assert_eq!(head_res.status(), StatusCode::OK);
    assert_eq!(head_hits.load(Ordering::Relaxed), 1);
    assert_eq!(get_hits.load(Ordering::Relaxed), before_get);
    let head_body = axum::body::to_bytes(head_res.into_body(), 1024).await.unwrap();
    assert!(head_body.is_empty());

    // P1-6: 音频代理发送 Accept-Encoding: identity、保留 ETag、不覆盖 Accept-Ranges: none、过期票据返回结构化 code
    let audio_url = format!("http://cdn.example.test:{port}/audio-chunked");
    let audio_res = stream_proxy_sized_method(&client, &tickets, &HeaderMap::new(), Some(&audio_url), None, None, None, false, false).await;
    assert_eq!(audio_res.headers().get(header::ETAG).and_then(|v| v.to_str().ok()), Some("\"etag-1\""));
    assert_eq!(audio_res.headers().get(header::ACCEPT_RANGES).and_then(|v| v.to_str().ok()), Some("none"));

    let expired = stream_proxy_sized_method(&client, &tickets, &HeaderMap::new(), None, None, Some("00000000000000000000000000000000"), None, false, false).await;
    assert_eq!(expired.status(), StatusCode::NOT_FOUND);
    let exp_json: Value = serde_json::from_slice(&axum::body::to_bytes(expired.into_body(), 4096).await.unwrap()).unwrap();
    assert_eq!(exp_json["code"], "ticket_expired");

    srv.abort();
}

#[tokio::test]
async fn p0_6_qplug_cookie_rejection_and_proxy_password_redaction() {
    let dir = std::env::temp_dir().join(format!("coda-p06-{}", uuid::Uuid::new_v4()));
    let st = BridgeState::new(dir.clone()).unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let srv = tokio::spawn(async move { axum::serve(listener, create_router(st)).await.unwrap() });
    let http = reqwest::Client::builder().no_proxy().build().unwrap();

    // 1. 安装模拟 .qplug 插件：仅接受 "GOOD_CRED"，拒绝垃圾 Cookie
    let qplug_manifest = json!({
        "id": "mock-qplug",
        "name": "模拟 QPlayer 插件",
        "version": "1.0.0",
        "entry": "index.js",
        "apiVersion": "1.0",
        "networkDomains": []
    }).to_string();
    let qplug_script = r#"
let authed = false;
module.exports = {
  handlers: {
    login(req) {
      if (req.operation === 'methods') return [{ id: 'cred', type: 'credential', label: 'Cookie' }];
      if (req.operation === 'submit') {
        if (req.credential === 'GOOD_CRED') {
          authed = true;
          return { status: 'success', account: { id: 'q1', displayName: 'Q听友' } };
        }
        return { status: 'failed', message: '无效凭据' };
      }
      return { status: 'failed' };
    },
    account() { return authed ? { loggedIn: true, id: 'q1', displayName: 'Q听友' } : { loggedIn: false }; }
  }
};
"#;
    let inst: Value = http
        .post(format!("{base}/api/plugins/install-zip"))
        .body(build_zip(&[("plugin.json", &qplug_manifest), ("index.js", qplug_script)]))
        .send().await.unwrap().json().await.unwrap();
    assert_eq!(inst["plugin"]["active"], true);

    // 垃圾 Cookie 必须被 401 拒绝，绝不可返回 200 loggedIn=true
    let bad = http
        .post(format!("{base}/api/sources/mock-qplug/auth/cookie"))
        .json(&json!({ "cookie": "garbage-invalid-cookie" }))
        .send().await.unwrap();
    assert_eq!(bad.status(), StatusCode::UNAUTHORIZED);

    // P0-6 闭环：提交不含 cookie / qplugCredential 的任意 credentials 对象（或伪造 qplugSession）绝不可绕过校验
    for bypass_payload in [
        json!({ "credentials": { "foo": "bar" } }),
        json!({ "credentials": { "qplugSession": "active" } }),
        json!({ "credentials": { "qplugCredential": "garbage-cred" } }),
    ] {
        let resp = http
            .post(format!("{base}/api/sources/mock-qplug/auth/cookie"))
            .json(&bypass_payload)
            .send().await.unwrap();
        assert!(
            matches!(resp.status(), StatusCode::BAD_REQUEST | StatusCode::UNAUTHORIZED),
            "非法 .qplug 凭据载荷不应通过: {bypass_payload} -> {}",
            resp.status()
        );
    }
    let state_before: Value = http
        .get(format!("{base}/api/sources/mock-qplug/auth/state"))
        .send().await.unwrap().json().await.unwrap();
    assert_eq!(state_before["loggedIn"], false, "被拒凭据绝不可落盘为已登录");
    assert!(state_before["updatedAt"].is_null(), "被拒凭据绝不可写入 auth_store");

    // 合法凭据登录成功
    let good = http
        .post(format!("{base}/api/sources/mock-qplug/auth/cookie"))
        .json(&json!({ "cookie": "GOOD_CRED" }))
        .send().await.unwrap();
    assert_eq!(good.status(), StatusCode::OK);

    // 2. 代理密码脱敏：PUT/GET 响应绝不包含明文 password，且保留原密码
    let put_res: Value = http
        .put(format!("{base}/api/network/proxy"))
        .json(&json!({
            "mode": "custom", "protocol": "http", "host": "127.0.0.1", "port": 7890,
            "username": "alice", "password": "SuperSecretPassword999", "scope": "overseas"
        }))
        .send().await.unwrap().json().await.unwrap();
    let put_text = put_res.to_string();
    assert!(!put_text.contains("SuperSecretPassword999"), "PUT 响应泄露明文代理密码: {put_text}");
    assert_eq!(put_res["config"]["hasPassword"], true);
    assert_eq!(put_res["config"]["password"], "");

    let get_res: Value = http
        .get(format!("{base}/api/network/proxy"))
        .send().await.unwrap().json().await.unwrap();
    let get_text = get_res.to_string();
    assert!(!get_text.contains("SuperSecretPassword999"), "GET 响应泄露明文代理密码: {get_text}");
    assert_eq!(get_res["config"]["hasPassword"], true);
    assert!(get_res["effectiveProxy"].as_str().unwrap().contains("alice:***@"));

    // 仅更新端口并回传空 password 时，应保留原密码不丢失
    let keep_res: Value = http
        .put(format!("{base}/api/network/proxy"))
        .json(&json!({
            "mode": "custom", "protocol": "http", "host": "127.0.0.1", "port": 7891,
            "username": "alice", "password": "", "scope": "overseas"
        }))
        .send().await.unwrap().json().await.unwrap();
    assert_eq!(keep_res["config"]["hasPassword"], true);
    assert_eq!(keep_res["config"]["port"], 7891);

    // M-3: POST /api/network/proxy/test 提交掩码或空密码时应复用已存密码且脱敏回显
    let test_res: Value = http
        .post(format!("{base}/api/network/proxy/test"))
        .json(&json!({
            "mode": "custom", "protocol": "http", "host": "127.0.0.1", "port": 1,
            "username": "alice", "password": "********", "scope": "overseas"
        }))
        .send().await.unwrap().json().await.unwrap();
    let test_text = test_res.to_string();
    assert!(!test_text.contains("SuperSecretPassword999"), "测速响应泄露明文代理密码: {test_text}");
    assert!(test_res["effectiveProxy"].as_str().unwrap_or("").contains("alice:***@"));

    srv.abort();
    let _ = std::fs::remove_dir_all(&dir);
}
