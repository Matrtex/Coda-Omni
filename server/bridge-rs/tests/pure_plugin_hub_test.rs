// Coda-Omni 纯插件零内置、动态插件图标、扩展鉴权与启停卸载集成测试。

use coda_bridge::routes::{create_router, BridgeState};
use serde_json::{json, Value};
use std::io::{Cursor, Write};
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

#[tokio::test]
async fn web_grant_requires_validation_restoration_and_current_site() {
    let dir = std::env::temp_dir().join(format!("coda-web-{}", uuid::Uuid::new_v4()));
    let state = BridgeState::new(dir).unwrap();
    let app = create_router(state.clone());
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}/api", listener.local_addr().unwrap());
    let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let client = reqwest::Client::builder().no_proxy().build().unwrap();
    let manifest = json!({
        "coda":1,"id":"sample","name":"测试","version":"1.0.0","main":"main.js",
        "sources":[{"id":"demo","name":"离线测试"}]
    }).to_string();
    let script = r#"
module.exports.activate = coda => coda.sources.register({
  id: 'demo',
  capabilities: {'auth@1': {
    webLoginAuthorizeUrl:'https://login.example.test/approve',
    validate: v => v.cookie === 'demo' || v.cookie === 'reject',
    restoreSession: v => v.cookie === 'demo',
    getProfile: () => ({id:'mock',nickname:'测试用户'}),
    getMembership: () => ({label:'资料库'}),
    logout: () => true
  }}
});
"#;
    let install = |js: &str| client.post(format!("{base}/plugins/install-zip"))
        .body(build_zip(&[("plugin.json", &manifest), ("main.js", js)]));
    let auth = format!("{base}/sources/demo/auth");
    let status = || async {
        client.get(format!("{auth}/state")).send().await.unwrap().json::<Value>().await.unwrap()
    };
    assert!(install(script).send().await.unwrap().status().is_success());
    assert_eq!(status().await["webAuthorizationReady"], true);
    assert_eq!(status().await["loggedIn"], false);
    let grant = |id: &str, value: &str| client.post(format!("{auth}/cookie")).json(&json!({
        "pluginId":id, "authorizationUrl":"https://login.example.test/approve", "cookie":value
    }));
    for (package, value, code) in [("other","demo",409),("sample","bad",401),("sample","reject",401)] {
        assert_eq!(grant(package,value).send().await.unwrap().status().as_u16(), code);
        assert_eq!(status().await["loggedIn"], false);
    }
    assert!(grant("sample","demo").send().await.unwrap().status().is_success());
    assert_eq!(status().await["loggedIn"], true);
    let expired = script.replace("validate: v =>", "validate: v => false &&");
    assert!(install(&expired).send().await.unwrap().status().is_success());
    assert_eq!(status().await["loggedIn"], false);
    assert!(install(script).send().await.unwrap().status().is_success());
    assert_eq!(status().await["loggedIn"], true);
    let moved = script.replace("login.example.test","changed.example.test");
    assert!(install(&moved).send().await.unwrap().status().is_success());
    assert_eq!(status().await["loggedIn"], false);
    assert_eq!(grant("sample","demo").send().await.unwrap().status().as_u16(),409);
    assert!(install(script).send().await.unwrap().status().is_success());
    assert!(client.post(format!("{auth}/logout")).send().await.unwrap().status().is_success());
    assert_eq!(status().await["loggedIn"], false);
    assert!(state.auth_store.list_ids().is_empty());
    server.abort();
}

#[tokio::test]
async fn web_player_rejects_stale_session_and_returns_only_declared_preview() {
    let dir = std::env::temp_dir().join(format!("coda-player-{}", uuid::Uuid::new_v4()));
    let state = BridgeState::new(dir.clone()).unwrap();
    let app = create_router(state.clone());
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}/api", listener.local_addr().unwrap());
    let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let client = reqwest::Client::builder().no_proxy().build().unwrap();
    state.auth_store.save("demo", Default::default(), None, Some(json!({"isVip":true})));
    let manifest = json!({
        "coda":1, "id":"demo", "name":"离线测试", "version":"1.3.0", "main":"main.js",
        "permissions":["ui.web"], "hosts":["player.example.test"],
        "sources":[{"id":"demo", "name":"示例", "profile":{
            "supportsQualitySwitch":false, "defaultQuality":"preview",
            "playback":{"strictSourceOnly":true, "webPlayer":{"openOrigin":"https://player.example.test"}},
            "qualities":[{"id":"full","available":false,"selectable":false},{"id":"preview"}]
        }}]
    }).to_string();
    let script = r#"
module.exports.activate = coda => coda.sources.register({
  id: 'demo',
  capabilities: {
    'auth@1': { restoreSession() { throw Error('旧授权已失效'); }, getProfile() { return {nickname:'旧账号'}; } },
    'playback.audio@1': {
      getTrackQualities() { return {supportsQualitySwitch:false, qualities:[{id:'preview'}]}; },
      getAudioSource(song, quality) {
        if (quality !== 'preview') throw Error('不可用档位不应调用');
        return {url:'https://sample.invalid/clip', isPreview:true, quality};
      }
    }
  }
});
"#;
    let zip = build_zip(&[("plugin.json", &manifest), ("main.js", script)]);
    let installed: Value = client.post(format!("{base}/plugins/install-zip")).body(zip)
        .send().await.unwrap().json().await.unwrap();
    assert_eq!(installed["plugin"]["active"], true);
    let auth: Value = client.get(format!("{base}/sources/demo/auth/state"))
        .send().await.unwrap().json().await.unwrap();
    assert_eq!(auth["loggedIn"], false);
    assert!(auth["profile"].is_null() && auth["membership"].is_null());
    assert!(state.auth_store.get("demo").is_none());
    assert_eq!(state.auth_store.list_ids(), ["demo"]);
    let song = json!({"sourceId":"demo","id":"123","title":"示例"});
    let options: Value = client.post(format!("{base}/playback/qualities")).json(&json!({"song":song}))
        .send().await.unwrap().json().await.unwrap();
    assert_eq!(options["supportsQualitySwitch"], false);
    assert_eq!(options["qualities"].as_array().unwrap().len(), 1);
    for (body, status) in [
        (json!({"song":song,"allowCrossSourceFallback":true}), "trial_only"),
        (json!({"song":song,"quality":"full","allowQualityDowngrade":false,"allowLxFallback":true}), "unavailable"),
    ] {
        let response: Value = client.post(format!("{base}/playback/resolve")).json(&body)
            .send().await.unwrap().json().await.unwrap();
        assert_eq!(response["status"], status);
        if status == "unavailable" {
            assert_eq!(response["reason"], "quality_unsupported");
        } else {
            assert_eq!(response["audio"]["isTrial"], true);
            assert_eq!(response["audio"]["quality"], "preview");
        }
    }
    // 同一进程回退至旧包后，成功恢复应解除暂停，不能要求用户重新登录。
    let legacy = manifest.replace("webPlayer", "unused").replace("1.3.0", "1.2.2");
    let valid = script.replace("throw Error('旧授权已失效');", "return true;");
    let install = |m: &str, js: &str| client.post(format!("{base}/plugins/install-zip"))
        .body(build_zip(&[("plugin.json", m), ("main.js", js)]));
    assert!(install(&legacy, &valid).send().await.unwrap().status().is_success());
    assert!(state.auth_store.get("demo").is_some());
    // 仅首次恢复成功。更新其他包不应再调用本来源的恢复方法。
    let once = script.replace("throw Error('旧授权已失效');",
        "if (globalThis.seen) return false; globalThis.seen = true; return true;");
    assert!(install(&manifest, &once).send().await.unwrap().status().is_success());
    assert!(state.auth_store.get("demo").is_some());
    let other = manifest.replace("demo", "other");
    let independent = script.replace("demo", "other").replace("restoreSession", "credentialLogin");
    state.auth_store.save("other", Default::default(), None, None);
    assert!(install(&other, &independent).send().await.unwrap().status().is_success());
    assert!(state.auth_store.get("demo").is_some() && state.auth_store.get("other").is_some());
    let rejected = script.replace("throw Error('旧授权已失效');", "return {ok:false};");
    assert!(install(&manifest, &rejected).send().await.unwrap().status().is_success());
    assert!(state.auth_store.get("demo").is_none());
    assert!(state.auth_store.get("other").is_some());
    server.abort();
}

#[tokio::test]
async fn test_pure_plugin_mode_zero_builtins_and_toggle_uninstall() {
    let dir = std::env::temp_dir().join(format!(
        "coda-omni-pure-plugin-test-{}",
        uuid::Uuid::new_v4().simple()
    ));
    std::fs::create_dir_all(&dir).expect("mkdir");
    let state = BridgeState::new(dir.clone()).expect("state");
    let app = create_router(state);
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("addr");
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    let base = format!("http://{addr}");
    let client = reqwest::Client::new();

    // 默认纯净启动：零内置商业平台
    let health: Value = client
        .get(format!("{base}/api/health"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(health["builtinPlatformCount"], json!(0));
    assert_eq!(health["pluginOnlyMode"], Value::Bool(true));

    let init_summary: Value = client
        .get(format!("{base}/api/auth/summary"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(init_summary["platforms"].as_array().unwrap().len(), 0);

    // 安装带图标、密码/本机快捷/官方网页登录元信息及校验拒绝能力的插件
    let manifest = json!({
        "coda": 1,
        "id": "demo-ext",
        "name": "示例外部平台",
        "version": "1.0.0",
        "description": "按需下载的示例平台插件",
        "brandColor": "#3B82F6",
        "order": 10,
        "main": "index.js",
        "permissions": ["storage"],
        "sources": [{
            "id": "demo-ext",
            "name": "示例外部平台",
            "shortName": "示例",
            "mark": { "glyph": "D", "image": "assets/icon.svg", "palette": ["#3B82F6", "#60A5FA", "#1E3A8A", "#0F172A"] }
        }]
    })
    .to_string();

    let script = r#"
module.exports.activate = function (coda) {
  coda.sources.register({
    id: 'demo-ext',
    capabilities: {
      'auth@1': {
        webLoginUrl: 'https://auth.example.com/login',
        loginButtonLabel: '官方网页登录',
        async passwordLogin(req) {
          if (req.password !== 'pass123') throw new Error('密码错误');
          return { ok: true, nickname: '密码听友', credentials: { cookie: 'PWD=ok' } };
        },
        async detectLocalAccounts() {
          return { supported: true, protocolAvailable: true, accounts: [{ uin: '10086', maskedUin: '100**86', nickname: '本机听友', avatarUrl: '', sessionToken: 'tok-1' }] };
        },
        async localQuickLogin(req) {
          return { ok: true, nickname: '本机听友', credentials: { cookie: 'LOCAL=' + req.uin } };
        },
        async validate(creds) {
          if (!creds || !creds.cookie || creds.cookie.length < 8) throw new Error('令牌无效');
          if (creds.cookie === 'invalid-token') return false;
          if (creds.cookie === 'null-token') return null;
          return true;
        },
        restoreSession(creds) {
          if (creds.cookie === 'restore-rejected') return { ok: false };
        },
        getProfile(creds) { return creds && creds.cookie ? { id: 'u1', nickname: '校验听友' } : null; }
      }
    }
  });
};
"#;
    let fake_svg = "<svg xmlns=\"http://www.w3.org/2000/svg\"></svg>";
    let zip_bytes = build_zip(&[
        ("plugin.json", &manifest),
        ("index.js", script),
        ("assets/icon.svg", fake_svg),
    ]);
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

    // 插件图标静态路由可正常返回
    let icon_resp = client
        .get(format!("{base}/api/plugins/demo-ext/icon"))
        .send()
        .await
        .unwrap();
    assert_eq!(icon_resp.status().as_u16(), 200);

    // 摘要中自动呈现全部扩展登录能力与动态图标路径
    let summary: Value = client
        .get(format!("{base}/api/auth/summary"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let p0 = &summary["platforms"][0];
    assert_eq!(p0["auth"]["builtIn"], Value::Bool(false));
    assert_eq!(p0["auth"]["password"], Value::Bool(true));
    assert_eq!(p0["auth"]["localQuick"], Value::Bool(true));
    assert_eq!(p0["auth"]["webLogin"], Value::Bool(true));
    assert!(p0["auth"]["webLoginAuthorizeUrl"].is_null());
    assert_eq!(p0["auth"]["webLoginUrl"], "https://auth.example.com/login");
    assert_eq!(p0["source"]["iconUrl"], "/api/plugins/demo-ext/icon");

    // 校验异常、明确拒绝与空结果都不能创建会话。
    for cookie in ["short", "invalid-token", "null-token", "restore-rejected"] {
        let bad_tok = client
            .post(format!("{base}/api/sources/demo-ext/auth/cookie"))
            .json(&json!({ "cookie": cookie }))
            .send()
            .await
            .unwrap();
        assert_eq!(bad_tok.status().as_u16(), 401);
    }
    let auth: Value = client
        .get(format!("{base}/api/sources/demo-ext/auth/state"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(auth["loggedIn"], false);
    assert_eq!(auth["webLoginUrl"], p0["auth"]["webLoginUrl"]);

    // 密码登录与本机快捷检测均走插件沙盒
    let pwd_ok: Value = client
        .post(format!("{base}/api/sources/demo-ext/auth/password"))
        .json(&json!({ "phone": "13800138000", "password": "pass123" }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(pwd_ok["loggedIn"], Value::Bool(true));

    let local_res: Value = client
        .get(format!("{base}/api/sources/demo-ext/auth/local-accounts"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(local_res["accounts"][0]["uin"], "10086");

    // 停用与卸载生效
    let toggle_res: Value = client
        .patch(format!("{base}/api/platforms/demo-ext/toggle"))
        .json(&json!({ "enabled": false }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(toggle_res["enabled"], Value::Bool(false));

    let sources_after_disable: Value = client
        .get(format!("{base}/api/sources"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(sources_after_disable["sources"].as_array().unwrap().len(), 0);

    let del = client
        .delete(format!("{base}/api/plugins/demo-ext"))
        .send()
        .await
        .unwrap();
    assert_eq!(del.status().as_u16(), 200);

    // 验证免责确认持久化、深链解析与 jsDelivr <-> GitHub Raw 双通道推导
    let disc: Value = client
        .post(format!("{base}/api/bootstrap/disclaimer"))
        .json(&json!({ "accepted": true }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(disc["disclaimerAccepted"], Value::Bool(true));

    let jsd = "https://cdn.jsdelivr.net/gh/demo-org/demo-pack@main/dist/packages/a.codaplugin";
    let raw = "https://raw.githubusercontent.com/demo-org/demo-pack/main/dist/packages/a.codaplugin";
    assert_eq!(
        coda_bridge::http::discovery::derive_fallback_download_url(jsd).as_deref(),
        Some(raw)
    );
    assert_eq!(
        coda_bridge::http::discovery::derive_fallback_download_url(raw).as_deref(),
        Some(jsd)
    );
    assert_eq!(
        coda_bridge::http::discovery::normalize_hub_or_deeplink_url(
            "codaomni://hub?url=https%3A%2F%2Fexample.invalid%2F"
        )
        .unwrap(),
        "https://example.invalid/catalog.json"
    );
    assert!(coda_bridge::http::discovery::is_newer_semver("1.1.2", "1.1.1"));
    assert!(coda_bridge::http::discovery::is_newer_semver("v1.10.0", "1.2.9"));
    assert!(!coda_bridge::http::discovery::is_newer_semver("1.0.0", "1.1.2"));
    assert!(!coda_bridge::http::discovery::is_newer_semver("1.1.2", "1.1.2"));

    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn ordinary_restore_distinguishes_rejection_from_transport_failure() {
    let dir = std::env::temp_dir().join(format!("coda-restore-{}", uuid::Uuid::new_v4()));
    let state = BridgeState::new(dir).unwrap();
    let app = create_router(state.clone());
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}/api", listener.local_addr().unwrap());
    let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let client = reqwest::Client::builder().no_proxy().build().unwrap();
    let manifest = json!({
        "coda":1,"id":"sample","name":"恢复测试","version":"1.0.0","main":"main.js",
        "sources":[{"id":"demo","name":"离线测试"}]
    }).to_string();
    let script = r#"
module.exports.activate = coda => coda.sources.register({
  id: 'demo',
  capabilities: {'auth@1': {
    restoreSession(c) { return false; },
    getProfile(c) { return c.cookie ? null : {nickname:'匿名占位'}; },
    getMembership() { return null; },
    checkLogin() { return {status:'confirmed',nickname:'旧昵称',credentials:{cookie:'bad'}}; },
    passwordLogin() { return {ok:true,nickname:'旧昵称',credentials:{cookie:'bad'}}; }
  }}
});
"#;
    let install = |js: &str| client.post(format!("{base}/plugins/install-zip"))
        .body(build_zip(&[("plugin.json", &manifest), ("main.js", js)]));
    let auth = format!("{base}/sources/demo/auth");
    let status = || async {
        client.get(format!("{auth}/state")).send().await.unwrap().json::<Value>().await.unwrap()
    };
    state.auth_store.save("demo", [("cookie".into(), "old".into())].into(),
        Some(json!({"nickname":"缓存","avatarUrl":"cached"})), Some(json!({"isVip":true})));
    let timeout = script.replace("return false;", "throw Error('timeout');");
    assert!(install(&timeout).send().await.unwrap().status().is_success());
    assert_eq!(status().await["loggedIn"], true);

    assert!(install(script).send().await.unwrap().status().is_success());
    let expired = status().await;
    assert_eq!(expired["loggedIn"], false);
    assert!(expired["profile"].is_null() && expired["membership"].is_null());
    assert!(state.auth_store.get("demo").is_none());
    assert_eq!(state.auth_store.list_ids(), ["demo"]);
    let summary: Value = client.get(format!("{base}/auth/summary")).send().await.unwrap().json().await.unwrap();
    assert_eq!(summary["platforms"][0]["auth"]["loggedIn"], false);
    for (path, body) in [("qr/poll", json!({"key":"k"})), ("password", json!({"account":"a","password":"p"}))] {
        let response = client.post(format!("{auth}/{path}")).json(&body).send().await.unwrap();
        assert_eq!(response.status().as_u16(), 401);
        assert_eq!(response.json::<Value>().await.unwrap()["loggedIn"], false);
        assert!(state.auth_store.get("demo").is_none());
    }

    // 超时既不误清有效会话，也不能把已暂停的登录重新激活。
    assert!(install(&timeout).send().await.unwrap().status().is_success());
    assert_eq!(status().await["loggedIn"], false);
    let live = script.replace("c.cookie ? null", "c.cookie ? {userId:'live'}");
    assert!(install(&live).send().await.unwrap().status().is_success());
    let verified = status().await;
    assert_eq!(verified["profile"]["userId"], "live");
    assert!(verified["membership"].is_null());
    let refused = script.replace("return false;", "return {ok:false};");
    assert!(install(&refused).send().await.unwrap().status().is_success());
    assert_eq!(status().await["loggedIn"], false);
    let retry = script.replace("return false;", "return c.cookie === 'old';");
    assert!(install(&retry).send().await.unwrap().status().is_success());
    assert_eq!(status().await["loggedIn"], true);
    server.abort();
}
