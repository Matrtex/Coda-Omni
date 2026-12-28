// Coda-Omni 平台账号登录、二维码 PNG 生成、凭据持久化与资料库同步集成测试（覆盖 .codaplugin 与 .qplug）。

use base64::{engine::general_purpose::STANDARD as B64_STD, Engine};
use coda_bridge::routes::{create_router, BridgeState};
use serde_json::{json, Value};
use std::io::{Cursor, Write};
use std::path::PathBuf;
use tokio::net::TcpListener;
use zip::write::SimpleFileOptions;
use zip::ZipWriter;

fn build_zip(files: &[(&str, &str)]) -> Vec<u8> {
    let mut cursor = Cursor::new(Vec::new());
    {
        let mut zip = ZipWriter::new(&mut cursor);
        let opts = SimpleFileOptions::default();
        for (name, content) in files {
            zip.start_file(*name, opts).expect("start_file");
            zip.write_all(content.as_bytes()).expect("write_all");
        }
        zip.finish().expect("finish");
    }
    cursor.into_inner()
}

async fn start_test_bridge(tag: &str) -> (String, PathBuf) {
    let dir = std::env::temp_dir().join(format!(
        "coda-omni-auth-test-{tag}-{}",
        uuid::Uuid::new_v4().simple()
    ));
    std::fs::create_dir_all(&dir).expect("mkdir");
    let state = BridgeState::new_without_builtins(dir.clone()).expect("state");
    state.plugin_manager.allow_loopback_catalog_for_test();
    let app = create_router(state);
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("addr");
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    (format!("http://{addr}"), dir)
}

#[tokio::test]
async fn test_coda_auth_qr_sms_cookie_and_library() {
    let (base, dir) = start_test_bridge("coda-auth").await;
    let client = reqwest::Client::new();

    let manifest = json!({
        "coda": 1,
        "id": "mock-auth-coda",
        "name": "模拟账号平台",
        "version": "1.0.0",
        "main": "index.js",
        "permissions": ["storage"],
        "sources": [{ "id": "mock-auth-coda", "name": "模拟账号平台", "shortName": "模拟平台" }]
    })
    .to_string();

    let script = r#"
module.exports.activate = function (coda) {
  var polls = 0;
  var activeCreds = null;
  coda.sources.register({
    id: 'mock-auth-coda',
    capabilities: {
      'auth@1': {
        webLoginAuthorizeUrl: 'https://auth.example.com/grant',
        qrChannels: [
          { id: 'app', label: '官方 App 扫码' },
          { id: 'wechat', label: '微信扫码' }
        ],
        async createQr(channel) {
          polls = 0;
          return {
            key: 'qr-key-' + (channel || 'app'),
            url: 'https://auth.example.com/scan?ch=' + (channel || 'app'),
            prompt: '请使用手机扫描二维码'
          };
        },
        async checkLogin(key) {
          polls += 1;
          if (polls === 1) return { status: 'waiting', message: '等待扫码' };
          return {
            status: 'confirmed',
            nickname: '星夜听客',
            credentials: { cookie: 'TOKEN=' + key }
          };
        },
        async sendSmsCode(req) {
          return { sent: true, phone: req.phone };
        },
        async smsLogin(req) {
          return {
            ok: true,
            nickname: '短信用户',
            credentials: { cookie: 'SMS=' + req.phone + ':' + req.code }
          };
        },
        async restoreSession(creds) {
          activeCreds = creds;
        },
        async validate(creds) {
          return !!(creds && creds.cookie);
        },
        async getProfile(creds) {
          var c = (creds && creds.cookie) || (activeCreds && activeCreds.cookie) || '';
          if (!c) return null;
          return { nickname: c.indexOf('SMS=') === 0 ? '短信用户' : '星夜听客', userId: 'u-1001', isVip: true };
        },
        async getMembership() {
          return { isVip: true, label: 'VIP 黑胶' };
        },
        async logout() {
          activeCreds = null;
        }
      },
      'library@1': {
        async getUserPlaylists() {
          return [{ id: 'upl-1', title: '深夜自建歌单', trackCount: 2 }];
        },
        async getLikedSongs() {
          return [{ id: 'lk-1', title: '喜欢的曲目', artists: [{ name: '测试歌手' }], durationMs: 204000 }];
        }
      }
    }
  });
};
"#;

    let zip_bytes = build_zip(&[("plugin.json", &manifest), ("index.js", script)]);
    let inst: Value = client
        .post(format!("{base}/api/plugins/install-zip"))
        .body(zip_bytes)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(inst["plugin"]["active"], Value::Bool(true));

    // 1. 探测登录能力与平台汇总接口
    let summary: Value = client
        .get(format!("{base}/api/auth/summary"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let auth = &summary["platforms"][0]["auth"];
    assert_eq!(auth["supported"], Value::Bool(true));
    assert_eq!(auth["qr"], Value::Bool(true));
    assert_eq!(auth["sms"], Value::Bool(true));
    assert_eq!(auth["passwordAccountKind"], "phone");
    assert_eq!(auth["requiresCountryCode"], Value::Bool(true));
    assert_eq!(auth["cookie"], Value::Bool(true));
    assert_eq!(auth["webLogin"], true);
    assert_eq!(auth["hasLibrary"], true);
    assert_eq!(auth["supportsSetLiked"], false);
    assert_eq!(auth["webLoginAuthorizeUrl"], "https://auth.example.com/grant");
    assert!(auth["webLoginUrl"].is_null());
    assert_eq!(auth["qrChannels"].as_array().unwrap().len(), 2);

    // 2. 创建二维码 -> 自动生成有效 PNG 与 SVG
    let qr: Value = client
        .post(format!("{base}/api/sources/mock-auth-coda/auth/qr/create"))
        .json(&json!({ "channel": "wechat" }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(qr["key"], "qr-key-wechat");
    let png_bytes = B64_STD
        .decode(qr["imageBase64"].as_str().expect("imageBase64"))
        .expect("valid base64");
    assert_eq!(&png_bytes[..8], &[137, 80, 78, 71, 13, 10, 26, 10]);
    assert!(qr["qrSvg"].as_str().unwrap().starts_with("<svg"));

    // 3. 轮询二维码 -> waiting -> confirmed -> 持久化并可查询登录态与资料库
    let poll1: Value = client
        .post(format!("{base}/api/sources/mock-auth-coda/auth/qr/poll"))
        .json(&json!({ "key": "qr-key-wechat" }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(poll1["status"], "waiting");

    let poll2: Value = client
        .post(format!("{base}/api/sources/mock-auth-coda/auth/qr/poll"))
        .json(&json!({ "key": "qr-key-wechat" }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(poll2["status"], "confirmed");
    assert_eq!(poll2["profile"]["nickname"], "星夜听客");
    assert_eq!(poll2["membership"]["label"], "VIP 黑胶");

    let lib: Value = client
        .get(format!("{base}/api/sources/mock-auth-coda/library"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(lib["playlists"][0]["title"], "深夜自建歌单");
    assert_eq!(lib["likedSongs"][0]["title"], "喜欢的曲目");

    // 4. 短信验证码与 Cookie 登录及退出
    let sms_send: Value = client
        .post(format!("{base}/api/sources/mock-auth-coda/auth/sms/send"))
        .json(&json!({ "phone": "13800138000", "countryCode": "86" }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(sms_send["ok"], Value::Bool(true));

    let sms_ok: Value = client
        .post(format!("{base}/api/sources/mock-auth-coda/auth/sms/login"))
        .json(&json!({ "phone": "13800138000", "code": "654321" }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(sms_ok["profile"]["nickname"], "短信用户");

    let ck_ok: Value = client
        .post(format!("{base}/api/sources/mock-auth-coda/auth/cookie"))
        .json(&json!({ "cookie": "MUSIC_U=demo_token_123" }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(ck_ok["loggedIn"], Value::Bool(true));
    let state: Value = client
        .get(format!("{base}/api/sources/mock-auth-coda/auth/state"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(state["webLoginAuthorizeUrl"], auth["webLoginAuthorizeUrl"]);
    assert_eq!(state["loggedIn"], true);
    assert!(!state.to_string().contains("demo_token_123"));

    let out: Value = client
        .post(format!("{base}/api/sources/mock-auth-coda/auth/logout"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(out["loggedIn"], Value::Bool(false));

    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn incomplete_web_authorization_cannot_create_a_session() {
    let (base, dir) = start_test_bridge("incomplete-grant").await;
    let client = reqwest::Client::new();
    let manifest = json!({
        "coda": 1,
        "id": "incomplete",
        "name": "校验缺失",
        "version": "1.0.0",
        "main": "index.js",
        "permissions": ["storage"],
        "sources": [{ "id": "incomplete", "name": "校验缺失" }]
    })
    .to_string();
    let script = r#"
module.exports.activate = function (coda) {
  coda.sources.register({
    id: 'incomplete',
    capabilities: {
      'auth@1': { webLoginAuthorizeUrl: 'https://auth.example.com/grant', restoreSession() {} }
    }
  });
};
"#;
    let zip = build_zip(&[("plugin.json", &manifest), ("index.js", script)]);
    let install = client
        .post(format!("{base}/api/plugins/install-zip"))
        .body(zip)
        .send()
        .await
        .unwrap();
    assert!(install.status().is_success());
    let login = client
        .post(format!("{base}/api/sources/incomplete/auth/cookie"))
        .json(&json!({ "cookie": "fixture" }))
        .send()
        .await
        .unwrap();
    assert_eq!(login.status().as_u16(), 400);
    let state: Value = client
        .get(format!("{base}/api/sources/incomplete/auth/state"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(state["loggedIn"], false);
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn test_qplug_login_and_user_playlists_bridge() {
    let (base, dir) = start_test_bridge("qplug-auth").await;
    let client = reqwest::Client::new();

    let manifest = json!({
        "schemaVersion": 1,
        "id": "mock-qplug-auth",
        "name": "模拟 QPlug 账号源",
        "version": "1.0.0",
        "apiVersion": "1.0",
        "entry": "main.js",
        "capabilities": ["login", "account", "userPlaylists", "like"]
    })
    .to_string();

    let script = r#"
var savedCookie = '';
module.exports = {
  handlers: {
    login: async function (args) {
      if (args.operation === 'methods') {
        return [
          { id: 'qr-main', type: 'qr', label: 'App 扫码', instructions: '打开手机客户端扫码' },
          { id: 'ck', type: 'credential', label: 'Cookie 登录' }
        ];
      }
      if (args.operation === 'begin') {
        return { id: 'qp-s1', qrContent: 'https://qplug.example.com/qr/1', message: '扫码登录' };
      }
      if (args.operation === 'poll') {
        savedCookie = 'QP_SID=ok';
        return { status: 'success', account: { loggedIn: true, id: 'qp-u1', displayName: 'QPlug 听友', membershipTier: 1 } };
      }
      if (args.operation === 'submit') {
        savedCookie = args.credential || '';
        return { status: 'success', account: { loggedIn: true, id: 'qp-u1', displayName: 'QPlug 听友' } };
      }
      if (args.operation === 'logout') {
        savedCookie = '';
        return { ok: true };
      }
      return {};
    },
    account: async function () {
      if (!savedCookie) return { loggedIn: false };
      return { loggedIn: true, id: 'qp-u1', displayName: 'QPlug 听友', membershipTier: 1 };
    },
    userPlaylists: async function () {
      return [{ id: 'qpl-1', name: 'QPlug 同步歌单', trackCount: 5 }];
    }
  }
};
"#;

    let zip_bytes = build_zip(&[("plugin.json", &manifest), ("main.js", script)]);
    let inst: Value = client
        .post(format!("{base}/api/plugins/install-zip"))
        .body(zip_bytes)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(inst["plugin"]["active"], Value::Bool(true));

    let qr: Value = client
        .post(format!("{base}/api/sources/mock-qplug-auth/auth/qr/create"))
        .json(&json!({}))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(qr["key"], "qp-s1");
    assert!(qr["imageBase64"].as_str().unwrap().len() > 100);

    let poll: Value = client
        .post(format!("{base}/api/sources/mock-qplug-auth/auth/qr/poll"))
        .json(&json!({ "key": "qp-s1" }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(poll["status"], "confirmed");
    assert_eq!(poll["profile"]["nickname"], "QPlug 听友");

    // QPlug 的 like 声明不能代替实际可调用的统一写入方法。
    let state: Value = client
        .get(format!("{base}/api/sources/mock-qplug-auth/auth/state"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(state["loggedIn"], true);
    assert_eq!(state["hasLibrary"], true);
    assert_eq!(state["supportsSetLiked"], false);

    let lib: Value = client
        .get(format!("{base}/api/sources/mock-qplug-auth/library"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(lib["playlists"][0]["title"], "QPlug 同步歌单");

    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn test_bootstrap_cloud_catalog_and_one_click_connect() {
    use axum::routing::get;
    use axum::Router;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;

    let (base, dir) = start_test_bridge("bootstrap").await;
    let client = reqwest::Client::new();

    // 1. 构造内存云端平台目录 HTTP 服务（模拟 C 端热更平台目录）
    let manifest = json!({
        "coda": 1,
        "id": "cloud-stage",
        "name": "云端音乐平台",
        "version": "1.0.0",
        "main": "index.js",
        "sources": [{ "id": "cloud-stage", "name": "云端音乐平台", "shortName": "云端" }]
    })
    .to_string();
    let script = r#"
module.exports.activate = function (coda) {
  coda.sources.register({
    id: 'cloud-stage',
    capabilities: {
      'recommendations@1': {
        async getRecommendations() {
          return { songs: [{ id: 'g1', title: '访客即听单曲', artists: [{ name: 'Guest Artist' }], durationMs: 192000 }] };
        }
      }
    }
  });
};
"#;
    let pkg_bytes = std::sync::Arc::new(build_zip(&[("plugin.json", &manifest), ("index.js", script)]));
    let pkg_for_route = pkg_bytes.clone();

    let catalog_listener = TcpListener::bind("127.0.0.1:0").await.expect("bind catalog");
    let catalog_addr = catalog_listener.local_addr().expect("catalog addr");
    let catalog_base = format!("http://{catalog_addr}");
    let catalog_base_clone = catalog_base.clone();
    let mode = Arc::new(AtomicUsize::new(0));
    let mode_for_route = mode.clone();
    let downloads = Arc::new(AtomicUsize::new(0));
    let downloads_for_route = downloads.clone();

    let catalog_app = Router::new()
        .route(
            "/catalog.json",
            get(move || {
                let url = format!("{catalog_base_clone}/cloud-stage.codaplugin");
                let state = mode_for_route.load(Ordering::SeqCst);
                async move {
                    if state == 2 {
                        return Err(axum::http::StatusCode::BAD_GATEWAY);
                    }
                    Ok(axum::Json(json!({
                        "name": "C端默认云端目录",
                        "plugins": [{
                            "id": "cloud-stage",
                            "name": "云端音乐平台",
                            "version": match state { 1 => "0.9.0", 3 => "1.1.0", _ => "1.0.0" },
                            "description": "免登录即享访客音源",
                            "url": url
                        }]
                    })))
                }
            }),
        )
        .route(
            "/cloud-stage.codaplugin",
            get(move || {
                downloads_for_route.fetch_add(1, Ordering::SeqCst);
                let bytes = pkg_for_route.clone();
                async move { bytes.as_ref().clone() }
            }),
        );
    tokio::spawn(async move {
        let _ = axum::serve(catalog_listener, catalog_app).await;
    });

    // 2. 配置并自动拉取云端目录
    let cfg_res: Value = client
        .post(format!("{base}/api/bootstrap/config"))
        .json(&json!({ "repoUrl": format!("{catalog_base}/catalog.json") }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(cfg_res["configured"], Value::Bool(true));
    assert_eq!(cfg_res["stale"], false);
    assert_eq!(cfg_res["availablePlatforms"][0]["id"], "cloud-stage");
    assert_eq!(cfg_res["availablePlatforms"][0]["installed"], Value::Bool(false));

    // 3. 一键勾选接入 -> 立刻拉取到访客音源推荐
    let conn_res: Value = client
        .post(format!("{base}/api/bootstrap/connect"))
        .json(&json!({ "ids": ["cloud-stage"] }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(conn_res["connectedCount"], json!(1));

    let rec: Value = client
        .get(format!("{base}/api/recommend"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(rec["tracks"][0]["title"], "访客即听单曲");

    let boot_after: Value = client
        .get(format!("{base}/api/bootstrap"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(boot_after["availablePlatforms"][0]["installed"], Value::Bool(true));
    assert_eq!(boot_after["stale"], false);

    let refresh = || client.get(format!("{base}/api/bootstrap?refresh=true")).send();
    let reinstall = || client.post(format!("{base}/api/bootstrap/connect"))
        .json(&json!({ "ids": ["cloud-stage"], "force": true })).send();
    let same: Value = reinstall().await.unwrap().json().await.unwrap();
    assert_eq!(same["failed"], json!([]));
    assert_eq!(downloads.load(Ordering::SeqCst), 2);
    mode.store(1, Ordering::SeqCst);
    let older: Value = refresh().await.unwrap().json().await.unwrap();
    assert_eq!(older["availablePlatforms"][0]["updateAvailable"], false);
    mode.store(2, Ordering::SeqCst);
    let offline: Value = refresh().await.unwrap().json().await.unwrap();
    assert_eq!(offline["stale"], true);
    assert_eq!(offline["availablePlatforms"], older["availablePlatforms"]);
    let blocked: Value = reinstall().await.unwrap().json().await.unwrap();
    assert_eq!(blocked["failed"][0]["id"], "cloud-stage");
    assert_eq!(blocked["installed"], json!([]));
    assert_eq!(downloads.load(Ordering::SeqCst), 2);
    mode.store(3, Ordering::SeqCst);
    let newer: Value = refresh().await.unwrap().json().await.unwrap();
    assert_eq!(newer["stale"], false);
    assert_eq!(newer["availablePlatforms"][0]["updateAvailable"], true);
    let wrong_package: Value = reinstall().await.unwrap().json().await.unwrap();
    assert_eq!(wrong_package["failed"][0]["id"], "cloud-stage");
    assert_eq!(wrong_package["installed"], json!([]));

    let _ = std::fs::remove_dir_all(&dir);
}
