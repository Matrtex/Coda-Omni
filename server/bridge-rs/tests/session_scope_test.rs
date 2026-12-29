// 本地虚构插件验证来源代次、同包多源、迟到请求和代理票据的隔离，不连接外部媒体。
use axum::{extract::State, routing::get, Router};
use coda_bridge::http::{create_router, BridgeState};
use reqwest::{Client, StatusCode};
use serde_json::{json, Value};
use std::{collections::HashMap, fs, path::PathBuf, sync::Arc, time::Duration};
use tokio::{net::TcpListener, sync::Notify, task::JoinHandle, time::timeout};

#[derive(Default)]
struct Gate {
    started: Notify,
    resume: Notify,
}

struct Fixture {
    st: Arc<BridgeState>,
    base: String,
    http: Client,
    gate: Arc<Gate>,
    server: JoinHandle<()>,
    dir: PathBuf,
}

impl Drop for Fixture {
    fn drop(&mut self) {
        self.gate.resume.notify_waiters();
        self.server.abort();
        let _ = fs::remove_dir_all(&self.dir);
    }
}

impl Fixture {
    async fn launch() -> Self {
        let dir = std::env::temp_dir().join(format!("coda-scope-{}", uuid::Uuid::new_v4()));
        fs::create_dir(&dir).unwrap();
        fs::write(dir.join("network-proxy.json"), r#"{"mode":"direct"}"#).unwrap();
        let st = BridgeState::new(dir.clone()).unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        for (package, ids) in [
            ("pack-multi", vec!["first", "second"]),
            ("pack-misc", vec!["other"]),
        ] {
            let path = dir.join(package);
            fs::create_dir(&path).unwrap();
            let manifest = json!({
                "coda":1,"id":package,"name":package,"version":"1.0.0","main":"index.js",
                "permissions":["net"], "hosts":["127.0.0.1"],
                "sources":ids.iter().map(|s|json!({"id":s,"name":s})).collect::<Vec<_>>()
            });
            let script = r#"
module.exports.activate = c => {
  for (const id of SOURCES) {
    let serial = 0;
    let user = 'guest';
    c.sources.register({ id, capabilities:{
      'auth@1': {
        validate: creds => !!creds.cookie,
        restoreSession(creds) { user = creds.cookie; return true; },
        logout() { user = 'guest'; },
        getProfile() { return {id:user,nickname:user}; }
      },
      'playback.audio@1': {
        foreignSongs: id === 'second',
        async getAudioSource(song, quality) {
          if (id==='first' && song.id==='matched') return { unavailable:true };
          const turn=++serial;
          const snapshot=user;
          if (song.id==='slow' && turn===1) await c.net.fetch('BASE/gate');
          return { url:'https://example.invalid/test', turn, quality, snapshot };
        }
      }
    }});
  }
};
"#
            .replace("SOURCES", &json!(ids).to_string())
            .replace("BASE", &base);
            fs::write(path.join("plugin.json"), manifest.to_string()).unwrap();
            fs::write(path.join("index.js"), script).unwrap();
            let record = st
                .plugin_manager
                .install_from_directory(&path, true)
                .await
                .unwrap();
            assert!(record.active, "{:?}", record.last_error);
        }
        let gate = Arc::<Gate>::default();
        let app = Router::new()
            .route(
                "/gate",
                get(|State(g): State<Arc<Gate>>| async move {
                    g.started.notify_one();
                    g.resume.notified().await;
                    "released"
                }),
            )
            .with_state(gate.clone())
            .merge(create_router(st.clone()));
        let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        Self {
            st,
            base,
            http: Client::builder()
                .no_proxy()
                .timeout(Duration::from_secs(6))
                .build()
                .unwrap(),
            gate,
            server,
            dir,
        }
    }

    fn request(&self, id: &str, song: &str) -> reqwest::RequestBuilder {
        self.http.post(format!("{}/api/playback/resolve",self.base)).json(&json!({
            "song":{"sourceId":id,"id":song},"quality":"lossless","allowCrossSourceFallback":false
        }))
    }

    async fn resolve(&self, id: &str, song: &str) -> (String, u64, String) {
        let response = self.request(id, song).send().await.unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let root: Value = response.json().await.unwrap();
        let audio = &root["audio"];
        let ticket = audio["proxiedUrl"]
            .as_str()
            .unwrap()
            .strip_prefix("/api/proxy/audio?ticket=")
            .unwrap();
        assert!(self.st.proxy_tickets.resolve(ticket).is_some());
        (
            ticket.into(),
            audio["turn"].as_u64().unwrap(),
            audio["snapshot"].as_str().unwrap().into(),
        )
    }

    #[cfg(windows)]
    async fn assert_account(&self, song: &str) {
        let state: Value = self
            .http
            .get(format!("{}/api/sources/first/auth/state", self.base))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(state["profile"]["nickname"], "mock-a");
        let profile = self
            .st
            .plugin_manager
            .invoke_capability("first", "auth@1", "getProfile", &[])
            .await
            .unwrap();
        assert_eq!(profile["nickname"], "mock-a");
        assert_eq!(self.resolve("first", song).await.2, "mock-a");
        assert_eq!(self.resolve("second", song).await.2, "sibling");
    }

    #[cfg(windows)]
    async fn restart(&mut self) {
        self.server.abort();
        self.st = BridgeState::new(self.dir.clone()).unwrap();
        self.st.plugin_manager.initialize().await;
        coda_bridge::http::auth::restore_saved_sessions(&self.st).await;
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        self.base = format!("http://{}", listener.local_addr().unwrap());
        let app = create_router(self.st.clone());
        self.server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    }

    async fn auth(&self, id: &str, user: Option<&str>) {
        let method = if user.is_some() { "cookie" } else { "logout" };
        let result = self
            .http
            .post(format!("{}/api/sources/{id}/auth/{method}", self.base))
            .json(&json!({"cookie":user}))
            .send()
            .await
            .unwrap();
        assert_eq!(result.status(), StatusCode::OK);
    }
}

#[tokio::test]
async fn login_logout_and_profile_changes_revoke_only_the_affected_source() {
    let f = Fixture::launch().await;
    let (before, n, _) = f.resolve("first", "a").await;
    let (other, m, _) = f.resolve("other", "a").await;
    assert_eq!(f.resolve("first", "a").await.1, n);
    f.auth("first", Some("mock-a")).await;
    assert!(f.st.proxy_tickets.resolve(&before).is_none());
    let (signed, new_n, user) = f.resolve("first", "a").await;
    assert!(new_n > n);
    assert_eq!(user, "mock-a");
    f.st.auth_store
        .update_profile("first", Some(json!({"nickname":"updated"})), None);
    assert!(f.st.proxy_tickets.resolve(&signed).is_some());
    assert_eq!(f.resolve("first", "a").await.1, new_n);
    f.auth("first", Some("mock-b")).await;
    assert!(f.st.proxy_tickets.resolve(&signed).is_none());
    let (second, _, user) = f.resolve("first", "a").await;
    assert_eq!(user, "mock-b");
    f.auth("first", None).await;
    assert!(f.st.proxy_tickets.resolve(&second).is_none());
    assert_eq!(f.resolve("first", "a").await.2, "guest");
    assert!(f.st.proxy_tickets.resolve(&other).is_some());
    assert_eq!(f.resolve("other", "a").await.1, m);
}

#[tokio::test]
async fn removing_multi_source_package_clears_its_sessions_including_disabled_sources() {
    let f = Fixture::launch().await;
    for s in ["first", "second", "other"] {
        f.auth(s, Some("mock")).await;
    }
    let (first, _, _) = f.resolve("first", "a").await;
    let (second, _, _) = f.resolve("second", "a").await;
    let (other, m, _) = f.resolve("other", "a").await;
    let plugin = format!("{}/api/plugins/pack-multi", f.base);
    assert!(f
        .http
        .patch(format!("{plugin}/mode"))
        .json(&json!({"mode":"disabled"}))
        .send()
        .await
        .unwrap()
        .status()
        .is_success());
    assert!(f.st.proxy_tickets.resolve(&first).is_none());
    assert!(f.st.proxy_tickets.resolve(&second).is_none());
    assert!(f.st.auth_store.get("first").is_some());
    assert!(f
        .http
        .delete(plugin)
        .send()
        .await
        .unwrap()
        .status()
        .is_success());
    assert!(f.st.auth_store.get("first").is_none());
    assert!(f.st.auth_store.get("second").is_none());
    assert!(f.st.auth_store.get("other").is_some());
    assert!(f.st.proxy_tickets.resolve(&other).is_some());
    assert_eq!(f.resolve("other", "a").await.1, m);
}

#[tokio::test]
async fn late_provider_reply_cannot_fill_the_new_session_cache_or_get_another_ticket() {
    let f = Fixture::launch().await;
    let request = f.request("first", "slow");
    let reply = tokio::spawn(async move { request.send().await.unwrap() });
    timeout(Duration::from_secs(3), f.gate.started.notified())
        .await
        .unwrap();
    f.st.auth_store.save("first", HashMap::new(), None, None);
    f.gate.resume.notify_one();
    let stale = reply.await.unwrap();
    assert_eq!(stale.status(), StatusCode::CONFLICT);
    let body = stale.text().await.unwrap();
    assert!(!body.contains("proxiedUrl") && !body.contains("example.invalid"));
    assert_eq!(f.resolve("first", "slow").await.1, 2);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn distinct_sources_survive_concurrent_session_replacement() {
    let f = Fixture::launch().await;
    let (ticket, n, _) = f.resolve("other", "a").await;
    let (one, _, _) = f.resolve("first", "a").await;
    let (two, _, _) = f.resolve("second", "a").await;
    let mut jobs = Vec::new();
    for id in ["first", "second"] {
        let st = f.st.clone();
        jobs.push(tokio::task::spawn_blocking(move || {
            for _ in 0..10 {
                st.auth_store.save(id, HashMap::new(), None, None);
                st.auth_store.remove(id).unwrap();
            }
            st.auth_store.save(id, HashMap::new(), None, None);
        }));
    }
    for job in jobs {
        job.await.unwrap();
    }
    assert!(f.st.proxy_tickets.resolve(&one).is_none());
    assert!(f.st.proxy_tickets.resolve(&two).is_none());
    assert!(f.st.proxy_tickets.resolve(&ticket).is_some());
    assert_eq!(f.resolve("other", "a").await.1, n);
    let restored = coda_bridge::domain::auth_store::AuthSessionStore::new(&f.dir);
    assert!(restored.get("first").is_some() && restored.get("second").is_some());
}

#[tokio::test]
async fn foreign_provider_tickets_follow_both_owners_but_ignore_unrelated_accounts() {
    let f = Fixture::launch().await;
    let pair = || {
        f.http.post(format!("{}/api/playback/resolve",f.base)).json(&json!({
        "song":{"sourceId":"first","id":"matched"},"quality":"lossless","allowCrossSourceFallback":true
    }))
    };
    let root: Value = pair().send().await.unwrap().json().await.unwrap();
    let ticket = |audio: Value| {
        audio["proxiedUrl"]
            .as_str()
            .unwrap()
            .strip_prefix("/api/proxy/audio?ticket=")
            .unwrap()
            .to_owned()
    };
    let initial = ticket(root["audio"].clone());
    f.auth("other", Some("mock-other")).await;
    assert!(f.st.proxy_tickets.resolve(&initial).is_some());
    f.auth("second", Some("mock-provider")).await;
    assert!(f.st.proxy_tickets.resolve(&initial).is_none());
    let root: Value = pair().send().await.unwrap().json().await.unwrap();
    let retry = ticket(root["audio"].clone());
    assert_eq!(root["audio"]["snapshot"], "mock-provider");
    f.auth("first", Some("mock-origin")).await;
    assert!(f.st.proxy_tickets.resolve(&retry).is_none());
}

// Windows 只禁止替换主表，读取、临时文件写入和登录校验均保持可用。
#[cfg(windows)]
#[tokio::test]
async fn rejected_switch_never_serves_the_uncommitted_user_even_before_restart() {
    use std::os::windows::fs::OpenOptionsExt;
    let mut f = Fixture::launch().await;
    f.auth("second", Some("sibling")).await;
    f.auth("first", Some("mock-a")).await;
    let original =
        f.st.plugin_manager
            .active_actor_handle_for_test("pack-multi")
            .await
            .unwrap();
    let path = f.dir.join("auth-sessions.json");
    let before = fs::read(&path).unwrap();
    assert!(!f.dir.join("auth-pending-logouts.json").exists());
    let lock = fs::OpenOptions::new()
        .read(true)
        .share_mode(1)
        .open(&path)
        .unwrap();
    let response = f
        .http
        .post(format!("{}/api/sources/first/auth/cookie", f.base))
        .json(&json!({"cookie":"mock-b"}))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::CONFLICT);
    assert!(response.text().await.unwrap().contains("保存失败"));
    assert_eq!(fs::read(&path).unwrap(), before);
    assert!(!f.dir.join("auth-pending-logouts.json").exists());
    f.assert_account("uncached-live").await;
    assert!(original.is_exited());
    drop(lock);
    f.restart().await;
    f.assert_account("uncached-cold").await;
    f.auth("first", Some("mock-c")).await;
    assert_eq!(f.resolve("first", "uncached-next").await.2, "mock-c");
}
