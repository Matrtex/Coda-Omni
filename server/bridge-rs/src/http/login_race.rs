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
            const received = [], dispatched = [], comments = [];
            c.sources.register({id:"SOURCE",capabilities:{"auth@1":{
                webLoginAuthorizeUrl: "https://auth.example.com/grant",
                async validate(creds) {
                    dispatched.push(creds.cookie);
                    if (creds.cookie==="pending-validate") await c.net.fetch("GATE");
                    return true;
                },
                async smsLogin(body) { dispatched.push(body.code); if (body.code==="late") await c.net.fetch("GATE"); return {ok:true,credentials:{cookie:body.code}}; },
                async restoreSession(creds) {
                    received.push(creds.cookie);
                    if (creds.cookie==="pending-restore") await c.net.fetch("GATE");
                    return true;
                },
                async getProfile(creds) {
                    if (creds && creds.cookie === "profile-revoked") {
                        await c.net.fetch("GATE");
                        return {status:401};
                    }
                    return {nickname:"user",received,dispatched};
                },
                logout() {}
            }, "comments@1":{
                postComment({content}) { comments.push(content); return {id:"ok",content}; },
                async getSongComments(block) {
                    if (block) await c.net.fetch("GATE");
                    return comments;
                }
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

async fn web_login(st: Arc<BridgeState>, cookie: &str) -> Response {
    cookie_login(
        State(st),
        Path("login-race".into()),
        Json(CookieLoginBody {
            cookie: Some(cookie.into()),
            credentials: None,
            method_id: None,
            authorization_url: Some("https://auth.example.com/grant".into()),
            plugin_id: Some("replacement".into()),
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

async fn delay_gate() -> (
    String,
    Arc<tokio::sync::Notify>,
    Arc<tokio::sync::Notify>,
    tokio::task::JoinHandle<()>,
) {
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
    (endpoint, started, release, server)
}

#[tokio::test]
async fn late_non_web_login_cannot_undo_logout_or_follow_a_new_owner() {
    for change_owner in [false, true] {
        let root = std::env::temp_dir().join(format!("coda-login-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("network-proxy.json"), r#"{"mode":"direct"}"#).unwrap();
        let st = BridgeState::new(root.clone()).unwrap();
        let (endpoint, started, release, server) = delay_gate().await;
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

fn block_table(root: &std::path::Path) {
    let file = root.join("auth-sessions.json");
    fs::rename(&file, root.join("blocked")).unwrap();
    fs::create_dir(file).unwrap();
}

fn restore_table(root: &std::path::Path) {
    let file = root.join("auth-sessions.json");
    fs::remove_dir(&file).unwrap();
    fs::rename(root.join("blocked"), file).unwrap();
}

async fn assert_retry(response: Response, reason: &str) {
    assert_eq!(response.status(), StatusCode::CONFLICT);
    let bytes = axum::body::to_bytes(response.into_body(), 4096)
        .await
        .unwrap();
    let message = std::str::from_utf8(&bytes).unwrap();
    assert!(
        message.contains(reason) && message.contains("重试"),
        "{message}"
    );
}

async fn assert_fresh_after_restart(root: &std::path::Path) -> Arc<BridgeState> {
    let cold = BridgeState::new(root.to_owned()).unwrap();
    cold.plugin_manager.initialize().await;
    restore_saved_sessions(&cold).await;
    assert_eq!(
        cold.auth_store.get("login-race").unwrap().credentials["cookie"],
        "fresh"
    );
    assert_eq!(probe(&cold).await, json!(["fresh"]));
    cold
}

#[tokio::test]
async fn new_login_clears_old_plan_before_dispatch_with_or_without_a_sharer() {
    for (shared, upgrade) in [(false, false), (true, false), (false, true), (true, true)] {
        let root = std::env::temp_dir().join(format!("coda-plan-{}", uuid::Uuid::new_v4()));
        let st = BridgeState::new(root.clone()).unwrap();
        install(&st, "old-owner", "login-race", "").await;
        if shared {
            install(&st, "original-sharer", "login-race", "").await;
        }
        assert!(st.auth_store.save(
            "login-race",
            [("cookie".into(), "original".into())].into(),
            None,
            None
        ));
        block_table(&root);
        if upgrade {
            install(&st, "old-owner", "other-source", "").await;
        } else {
            assert!(st
                .plugin_manager
                .uninstall_plugin("old-owner")
                .await
                .is_err());
        }
        install(&st, "replacement", "login-race", "").await;
        assert_retry(sms(st.clone(), "blocked").await, "清理").await;
        assert_retry(web_login(st.clone(), "blocked-web").await, "清理").await;
        let profile = st
            .plugin_manager
            .invoke_capability("login-race", "auth@1", "getProfile", &[])
            .await
            .unwrap();
        assert_eq!(profile["dispatched"], json!([]));
        assert_eq!(profile["received"], json!([]));
        restore_table(&root);
        // 不先手动清理。重新登录须自己完成旧计划，之后再次重试不得删除或转移新会话。
        assert_eq!(sms(st.clone(), "fresh").await.status(), StatusCode::OK);
        assert_eq!(probe(&st).await, json!(["fresh"]));
        st.plugin_manager
            .uninstall_plugin("old-owner")
            .await
            .unwrap();
        let cold = assert_fresh_after_restart(&root).await;
        if shared {
            cold.plugin_manager
                .uninstall_plugin("replacement")
                .await
                .unwrap();
            let next = BridgeState::new(root.clone()).unwrap();
            next.plugin_manager.initialize().await;
            restore_saved_sessions(&next).await;
            assert_eq!(probe(&next).await, json!([]));
            assert!(next.auth_store.for_restore("login-race").is_none());
        }
        let _ = fs::remove_dir_all(root);
    }
}

#[tokio::test]
async fn web_grant_also_requires_durable_commit_before_success() {
    let root = std::env::temp_dir().join(format!("coda-web-commit-{}", uuid::Uuid::new_v4()));
    let st = BridgeState::new(root.clone()).unwrap();
    install(&st, "replacement", "login-race", "").await;
    assert_eq!(
        web_login(st.clone(), "original").await.status(),
        StatusCode::OK
    );
    block_table(&root);
    assert_retry(web_login(st.clone(), "unconfirmed").await, "保存").await;
    assert_eq!(
        st.auth_store.get("login-race").unwrap().credentials["cookie"],
        "original"
    );
    restore_table(&root);
    assert_eq!(
        web_login(st.clone(), "fresh").await.status(),
        StatusCode::OK
    );
    let cold = assert_fresh_after_restart(&root).await;
    assert_eq!(
        cold.auth_store.get("login-race").unwrap().web_binding,
        Some(("replacement".into(), "https://auth.example.com".into()))
    );
    let _ = fs::remove_dir_all(root);
}

#[tokio::test]
async fn cleanup_started_during_login_also_blocks_commit() {
    let root = std::env::temp_dir().join(format!("coda-commit-{}", uuid::Uuid::new_v4()));
    let st = BridgeState::new(root.clone()).unwrap();
    install(&st, "old-owner-commit", "login-race", "").await;
    install(&st, "active-owner", "login-race", "").await;
    assert_eq!(sms(st.clone(), "original").await.status(), StatusCode::OK);
    let login = st.plugin_manager.begin_login("login-race").unwrap();
    block_table(&root);
    assert!(st
        .plugin_manager
        .uninstall_plugin("old-owner-commit")
        .await
        .is_err());
    let error = login
        .commit([("cookie".into(), "late".into())].into(), None, None, None)
        .unwrap_err();
    assert!(error.contains("清理") && error.contains("重试"));
    restore_table(&root);
    assert_eq!(sms(st.clone(), "fresh").await.status(), StatusCode::OK);
    assert_fresh_after_restart(&root).await;
    let _ = fs::remove_dir_all(root);
}

#[tokio::test]
async fn relogin_after_table_recovery_folds_logouts_and_survives_immediate_restart() {
    let root = std::env::temp_dir().join(format!("coda-relogin-{}", uuid::Uuid::new_v4()));
    let st = BridgeState::new(root.clone()).unwrap();
    install(&st, "relogin-owner", "login-race", "").await;
    assert_eq!(sms(st.clone(), "original").await.status(), StatusCode::OK);
    for source in ["keep", "other-logout"] {
        assert!(st.auth_store.save(
            source,
            [("cookie".into(), source.into())].into(),
            None,
            None
        ));
    }
    block_table(&root);
    // 冷启动时主表不可读，内存没有 keep，重登必须在锁内重新读表并保留它。
    let st = BridgeState::new(root.clone()).unwrap();
    st.plugin_manager.initialize().await;
    assert!(st.auth_store.list_ids().is_empty());
    for source in ["login-race", "other-logout"] {
        assert_eq!(
            logout_auth(State(st.clone()), Path(source.into()))
                .await
                .status(),
            StatusCode::OK
        );
    }
    let pending = root.join("auth-pending-logouts.json");
    assert_retry(sms(st.clone(), "unconfirmed").await, "保存").await;
    assert!(st.auth_store.get("login-race").is_none());
    assert!(pending.is_file());
    restore_table(&root);
    assert_eq!(sms(st.clone(), "fresh").await.status(), StatusCode::OK);
    let cold = assert_fresh_after_restart(&root).await;
    assert!(!pending.exists());
    assert_eq!(
        cold.auth_store.get("keep").unwrap().credentials["cookie"],
        "keep"
    );
    assert!(cold.auth_store.get("other-logout").is_none());
    let _ = fs::remove_dir_all(root);
}

#[cfg(windows)]
#[tokio::test]
async fn blocked_journal_deletion_or_session_replace_never_publishes_login() {
    use std::os::windows::fs::OpenOptionsExt;
    let root = std::env::temp_dir().join(format!("coda-file-lock-{}", uuid::Uuid::new_v4()));
    let st = BridgeState::new(root.clone()).unwrap();
    install(&st, "locked-owner", "login-race", "").await;
    assert_eq!(sms(st.clone(), "old").await.status(), StatusCode::OK);
    block_table(&root);
    st.auth_store.remove("login-race").unwrap();
    restore_table(&root);
    for name in ["auth-pending-logouts.json", "auth-sessions.json"] {
        let lock = fs::OpenOptions::new()
            .read(true)
            .share_mode(1)
            .open(root.join(name))
            .unwrap();
        assert_retry(sms(st.clone(), "unconfirmed").await, "保存").await;
        assert!(st.auth_store.get("login-race").is_none());
        drop(lock);
        let cold = BridgeState::new(root.clone()).unwrap();
        cold.plugin_manager.initialize().await;
        restore_saved_sessions(&cold).await;
        assert_eq!(probe(&cold).await, json!([]));
    }
    assert_eq!(sms(st.clone(), "fresh").await.status(), StatusCode::OK);
    assert_fresh_after_restart(&root).await;
    let _ = fs::remove_dir_all(root);
}

#[tokio::test]
async fn cleanup_during_validation_or_restore_returns_retry_instead_of_unauthorized() {
    for cookie in ["pending-validate", "pending-restore"] {
        let root = std::env::temp_dir().join(format!("coda-new-plan-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("network-proxy.json"), r#"{"mode":"direct"}"#).unwrap();
        let st = BridgeState::new(root.clone()).unwrap();
        let (endpoint, started, release, server) = delay_gate().await;
        install(&st, "previous-sharer", "login-race", &endpoint).await;
        install(&st, "replacement", "login-race", &endpoint).await;
        assert_eq!(
            web_login(st.clone(), "original").await.status(),
            StatusCode::OK
        );
        let mut pending = Box::pin(web_login(st.clone(), cookie));
        tokio::select! {
            done = &mut pending => panic!("登录提前完成 {}",done.status()),
            ready = timeout(Duration::from_secs(5),started.notified()) => ready.unwrap(),
        }
        block_table(&root);
        assert!(st
            .plugin_manager
            .uninstall_plugin("previous-sharer")
            .await
            .is_err());
        release.notify_one();
        assert_retry(
            timeout(Duration::from_secs(5), pending).await.unwrap(),
            "清理",
        )
        .await;
        restore_table(&root);
        assert_eq!(
            web_login(st.clone(), "fresh").await.status(),
            StatusCode::OK
        );
        assert_eq!(probe(&st).await, json!(["original", "fresh"]));
        server.abort();
        let _ = fs::remove_dir_all(root);
    }
}

#[tokio::test]
async fn cancelled_switch_rebuilds_before_waiting_read_and_does_not_clobber_next_login() {
    let root = std::env::temp_dir().join(format!("coda-switch-{}", uuid::Uuid::new_v4()));
    fs::create_dir_all(&root).unwrap();
    fs::write(root.join("network-proxy.json"), r#"{"mode":"direct"}"#).unwrap();
    let st = BridgeState::new(root.clone()).unwrap();
    let (endpoint, started, release, server) = delay_gate().await;
    install(&st, "replacement", "login-race", &endpoint).await;
    assert_eq!(
        web_login(st.clone(), "original").await.status(),
        StatusCode::OK
    );
    let mut pending = Box::pin(web_login(st.clone(), "pending-restore"));
    tokio::select! {
        done = &mut pending => panic!("登录提前完成 {}",done.status()),
        ready = timeout(Duration::from_secs(5),started.notified()) => ready.unwrap(),
    }
    // 插件已修改内存。挂起调用方，直到读请求和新登录都已经开始等待。
    release.notify_one();
    let mut read = Box::pin(probe(&st));
    let mut next = Box::pin(sms(st.clone(), "fresh"));
    assert!(timeout(Duration::from_millis(30), &mut read).await.is_err());
    assert!(timeout(Duration::from_millis(30), &mut next).await.is_err());
    drop(pending);
    assert_eq!(
        timeout(Duration::from_secs(5), read).await.unwrap(),
        json!(["original"])
    );
    assert_eq!(
        timeout(Duration::from_secs(5), next)
            .await
            .unwrap()
            .status(),
        StatusCode::OK
    );
    assert_eq!(probe(&st).await, json!(["original", "fresh"]));
    assert_fresh_after_restart(&root).await;
    server.abort();
    let _ = fs::remove_dir_all(root);
}

#[tokio::test]
async fn queued_comment_never_reaches_plugin_after_profile_revocation() {
    queued_comment_after_revocation(None).await;
}

#[tokio::test]
async fn queued_comment_blocked_after_profile_caller_timeout() {
    queued_comment_after_revocation(Some(Duration::from_millis(20))).await;
}

#[tokio::test]
async fn queued_comment_blocked_after_profile_caller_drop() {
    queued_comment_after_revocation(Some(Duration::ZERO)).await;
}

async fn queued_comment_after_revocation(cancel_after: Option<Duration>) {
    let root = std::env::temp_dir().join(format!("coda-queued-comment-{}", uuid::Uuid::new_v4()));
    fs::create_dir_all(&root).unwrap();
    fs::write(root.join("network-proxy.json"), r#"{"mode":"direct"}"#).unwrap();
    let st = BridgeState::new(root.clone()).unwrap();
    let (endpoint, started, release, server) = delay_gate().await;
    let id = "queued-comment";
    install(&st, "comment-queue", id, &endpoint).await;
    assert!(st.auth_store.save(id, [("cookie".into(), "profile-revoked".into())].into(), None, None));
    let scope = st.auth_store.scope(id);
    let mut profile = Box::pin(st.plugin_manager.invoke_saved_auth(id, "getProfile", &scope));
    tokio::select! {
        result = &mut profile => panic!("资料请求提前结束 {result:?}"),
        ready = timeout(Duration::from_secs(5), started.notified()) => ready.unwrap(),
    }
    // 已确认资料调用在沙盒内运行。超时分支直接交出 Future 所有权，确保接收端已关闭。
    let profile = match cancel_after {
        Some(Duration::ZERO) => { drop(profile); None }
        Some(duration) => { assert!(timeout(duration, profile).await.is_err()); None }
        None => Some(profile),
    };
    // 宿主正在独占执行资料请求。将评论推进到等待 Actor 回执，再让资料请求返回撤权。
    let mut queued = Box::pin(crate::http::post_comment::post_comment(
        State(st.clone()),
        Path((id.into(), "song".into())),
        Ok(Json(json!({"content":"旧评论"}))),
    ));
    assert!(futures_util::poll!(&mut queued).is_pending());
    assert!(scope.current() && st.auth_store.get(id).is_some());
    release.notify_one();
    if let Some(profile) = profile {
        assert_eq!(timeout(Duration::from_secs(5), profile).await.unwrap().unwrap_err(), "login_required");
    }
    let response = timeout(Duration::from_secs(5), queued).await.unwrap();
    let calls = st.plugin_manager.invoke_capability(id, "comments@1", "getSongComments", &[]).await.unwrap();
    assert_eq!(calls, json!([]), "排队期间撤权后插件发评调用次数必须为零");
    assert_eq!(response.status(), StatusCode::CONFLICT);
    assert!(!scope.current() && st.auth_store.get(id).is_none());
    let cold = crate::domain::auth_store::AuthSessionStore::new(&root);
    assert!(cold.for_restore(id).is_none(), "撤权后的旧凭据不能在重启后恢复");

    // 即使出队时已登录，等待并发读取结束的窗口也可能换成另一个已确认账号。
    assert!(st.auth_store.save(id, [("cookie".into(), "A".into())].into(), None, None));
    let args = [json!(true)];
    let mut read = Box::pin(st.plugin_manager.invoke_capability(id, "comments@1", "getSongComments", &args));
    tokio::select! {
        result = &mut read => panic!("评论读取提前结束 {result:?}"),
        ready = timeout(Duration::from_secs(5), started.notified()) => ready.unwrap(),
    }
    let mut queued = Box::pin(crate::http::post_comment::post_comment(
        State(st.clone()),
        Path((id.into(), "song".into())),
        Ok(Json(json!({"content":"换号前的评论"}))),
    ));
    assert!(futures_util::poll!(&mut queued).is_pending());
    assert!(st.auth_store.save(id, [("cookie".into(), "C".into())].into(), None, None));
    release.notify_one();
    timeout(Duration::from_secs(5), read).await.unwrap().unwrap();
    assert_eq!(timeout(Duration::from_secs(5), queued).await.unwrap().status(), StatusCode::CONFLICT);
    let calls = st.plugin_manager.invoke_capability(id, "comments@1", "getSongComments", &[]).await.unwrap();
    assert_eq!(calls, json!([]), "旧代次的评论不能由新账号发送");
    server.abort();
    let _ = fs::remove_dir_all(root);
}
