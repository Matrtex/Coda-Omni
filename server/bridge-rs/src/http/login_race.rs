// 用真实 QuickJS 宿主和可控的返回时机验证登录响应不能跨退出、换包重新建立会话。
use super::*;
use std::{fs, time::Duration};
use tokio::time::timeout;

async fn install(st: &BridgeState, package: &str, source: &str, endpoint: &str) {
    let path = st.data_dir.join(package);
    fs::create_dir_all(&path).unwrap();
    let manifest = json!({"coda":1,"id":package,"name":package,"version":"1.0.0","main":"main.js",
        "permissions":["net"], "hosts":["127.0.0.1"], "sources":[{"id":source,"name":source}]});
    let script = r#"
        module.exports.activate = c => {
            const received = [];
            c.sources.register({id:"SOURCE",capabilities:{"auth@1":{
                async smsLogin(body) { if (body.code==="late") await c.net.fetch("GATE"); return {ok:true,credentials:{cookie:body.code}}; },
                restoreSession(creds) { received.push(creds.cookie); return true; },
                getProfile() { return {nickname:"user",received}; },
                logout() {}
            }}});
        }
    "#.replace("SOURCE",source).replace("GATE",endpoint);
    fs::write(path.join("plugin.json"), manifest.to_string()).unwrap();
    fs::write(path.join("main.js"), script).unwrap();
    assert!(
        st.plugin_manager
            .install_from_directory(&path, true)
            .await
            .unwrap()
            .active
    );
}

async fn sms(st: Arc<BridgeState>, code: &str) -> Response {
    sms_login(
        State(st),
        Path("login-race".into()),
        Json(SmsLoginBody {
            phone: "123".into(),
            country_code: None,
            code: code.into(),
        }),
    )
    .await
}

async fn probe(st: &BridgeState) -> Value {
    st.plugin_manager
        .invoke_capability("login-race", "auth@1", "getProfile", &[])
        .await
        .unwrap()["received"]
        .clone()
}

#[tokio::test]
async fn late_non_web_login_cannot_undo_logout_or_follow_a_new_owner() {
    for change_owner in [false, true] {
        let root = std::env::temp_dir().join(format!("coda-login-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("network-proxy.json"), r#"{"mode":"direct"}"#).unwrap();
        let st = BridgeState::new(root.clone()).unwrap();
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let endpoint = format!("http://{}/delay", listener.local_addr().unwrap());
        let started = Arc::new(tokio::sync::Notify::new());
        let release = Arc::new(tokio::sync::Notify::new());
        let handler = {
            let started = started.clone();
            let release = release.clone();
            move || async move {
                started.notify_one();
                release.notified().await;
                "ok"
            }
        };
        let app = axum::Router::new().route("/delay", axum::routing::get(handler));
        let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        install(&st, "login-first", "login-race", &endpoint).await;
        install(&st, "cleanup-trigger", "trigger-source", &endpoint).await;
        st.auth_store.save(
            "trigger-source",
            [("cookie".into(), "discard".into())].into(),
            None,
            None,
        );
        let sessions = root.join("auth-sessions.json");
        fs::rename(&sessions, root.join("blocked")).unwrap();
        fs::create_dir(&sessions).unwrap();
        assert!(st
            .plugin_manager
            .uninstall_plugin("cleanup-trigger")
            .await
            .is_err());

        // 首次轮询将认证交给真实宿主。暂停消费该响应，直到退出或来源切换已完成。
        let mut pending = Box::pin(sms(st.clone(), "late"));
        tokio::select! {
            r = &mut pending => panic!("登录提前完成 {}",r.status()),
            ready = timeout(Duration::from_secs(5),started.notified()) => ready.unwrap(),
        }
        release.notify_one();
        if change_owner {
            install(&st, "login-replacement", "login-race", &endpoint).await;
        } else {
            let response = logout_auth(State(st.clone()), Path("login-race".into())).await;
            assert_eq!(response.status(), StatusCode::OK);
        }
        let late = timeout(Duration::from_secs(5), pending).await.unwrap();
        assert_eq!(late.status(), StatusCode::CONFLICT);
        assert!(st.auth_store.get("login-race").is_none());
        assert_eq!(probe(&st).await, json!([]));
        fs::remove_dir(&sessions).unwrap();
        fs::rename(root.join("blocked"), &sessions).unwrap();
        st.plugin_manager
            .uninstall_plugin("cleanup-trigger")
            .await
            .unwrap();
        let cold = BridgeState::new(root.clone()).unwrap();
        cold.plugin_manager.initialize().await;
        restore_saved_sessions(&cold).await;
        assert!(cold.auth_store.get("login-race").is_none());
        assert_eq!(probe(&cold).await, json!([]));
        assert_eq!(sms(cold.clone(), "fresh").await.status(), StatusCode::OK);
        let next = BridgeState::new(root.clone()).unwrap();
        next.plugin_manager.initialize().await;
        restore_saved_sessions(&next).await;
        assert_eq!(probe(&next).await, json!(["fresh"]));
        server.abort();
        let _ = fs::remove_dir_all(root);
    }
}

#[tokio::test]
async fn directory_upgrade_also_retires_removed_sources() {
    let root = std::env::temp_dir().join(format!("coda-directory-{}", uuid::Uuid::new_v4()));
    let st = BridgeState::new(root.clone()).unwrap();
    install(&st, "directory-original", "login-race", "").await;
    assert_eq!(sms(st.clone(), "old").await.status(), StatusCode::OK);
    install(&st, "directory-original", "other-source", "").await;
    install(&st, "directory-next", "login-race", "").await;
    let cold = BridgeState::new(root.clone()).unwrap();
    cold.plugin_manager.initialize().await;
    restore_saved_sessions(&cold).await;
    assert_eq!(probe(&cold).await, json!([]));
    let _ = fs::remove_dir_all(root);
}
