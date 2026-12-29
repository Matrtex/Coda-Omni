// 本地受控 HTTP 服务验证 Cookie 文件替换受阻时的持久化一致性与显式取消扫码的在途失效保障。
use axum::{
    extract::{Path as AxumPath, State},
    http::{header, HeaderMap},
    routing::get,
    Router,
};
use coda_bridge::http::{create_router, BridgeState};
use reqwest::{Client, StatusCode};
use serde_json::{json, Value};
use std::{
    fs,
    path::PathBuf,
    sync::{
        atomic::{AtomicUsize, Ordering},
        Arc,
    },
    time::Duration,
};
use tokio::{net::TcpListener, sync::Notify, task::JoinHandle, time::timeout};

#[derive(Default)]
struct Gate {
    started: Notify,
    resume: Notify,
}

struct Provider {
    base: String,
    gate: Arc<Gate>,
    server: JoinHandle<()>,
}

impl Provider {
    async fn start() -> Self {
        let gate = Arc::<Gate>::default();
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let app = Router::new()
            .route(
                "/set/{user}",
                get(|AxumPath(user): AxumPath<String>| async move {
                    [(header::SET_COOKIE, format!("sid={user}; Path=/"))]
                }),
            )
            .route(
                "/qr-init/{key}",
                get(|AxumPath(key): AxumPath<String>| async move {
                    [(header::SET_COOKIE, format!("qr={key}; Path=/"))]
                }),
            )
            .route(
                "/qr-cancel",
                get(|| async move { [(header::SET_COOKIE, "sid=CANCEL_LEAK; Path=/".to_string())] }),
            )
            .route(
                "/gate",
                get(|State(g): State<Arc<Gate>>| async move {
                    g.started.notify_one();
                    g.resume.notified().await;
                    "released"
                }),
            )
            .fallback(get(|headers: HeaderMap| async move {
                headers
                    .get(header::COOKIE)
                    .map(|v| v.to_str().unwrap().to_owned())
                    .unwrap_or_default()
            }))
            .with_state(gate.clone());
        let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        Self { base, gate, server }
    }
}

impl Drop for Provider {
    fn drop(&mut self) {
        self.gate.resume.notify_waiters();
        self.server.abort();
    }
}

struct Fixture {
    st: Arc<BridgeState>,
    base: String,
    http: Client,
    server: JoinHandle<()>,
    dir: PathBuf,
}

impl Drop for Fixture {
    fn drop(&mut self) {
        self.server.abort();
        let _ = fs::remove_dir_all(&self.dir);
    }
}

impl Fixture {
    async fn launch(provider: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("coda-cookie-dur-{}", uuid::Uuid::new_v4()));
        fs::create_dir(&dir).unwrap();
        fs::write(dir.join("network-proxy.json"), r#"{"mode":"direct"}"#).unwrap();
        let st = BridgeState::new(dir.clone()).unwrap();
        let path = dir.join("pack-cookie");
        fs::create_dir(&path).unwrap();
        let manifest = json!({
            "coda": 1, "id": "pack-cookie", "name": "pack-cookie", "version": "1.0.0",
            "main": "index.js", "permissions": ["net"], "hosts": ["127.0.0.1"],
            "sources": [{"id": "first", "name": "first"}, {"id": "second", "name": "second"}]
        });
        let script = r#"
module.exports.activate = c => {
  const endpoint = 'PROVIDER';
  const echo = async p => (await c.net.fetch(endpoint + p)).text();
  for (const id of ['first', 'second']) {
    let user = 'guest';
    let qrSeq = 0;
    const keys = ['qr-confirm', 'qr-wait', 'qr-idle', 'qr-next'];
    c.sources.register({ id, capabilities: {
      'auth@1': {
        async validate(creds) {
          if (id === 'first') {
            await c.net.fetch(endpoint + '/set/' + creds.cookie);
            if (c.net.cookies.get('sid').value !== creds.cookie) return false;
          }
          return !!creds.cookie;
        },
        async createQr(channel) {
          const key = channel || keys[qrSeq++] || ('qr-' + qrSeq);
          await c.net.fetch(endpoint + '/qr-init/' + key);
          return { key, url: 'https://example.invalid/' + key };
        },
        async checkLogin(key) {
          if (key === 'qr-confirm') {
            await c.net.fetch(endpoint + '/set/B');
            await c.net.fetch(endpoint + '/gate');
            return { status: 'confirmed', credentials: { cookie: 'B' } };
          }
          if (key === 'qr-wait') {
            await c.net.fetch(endpoint + '/set/B');
            await c.net.fetch(endpoint + '/gate');
            return { status: 'waiting' };
          }
          if (key === 'qr-next') {
            await c.net.fetch(endpoint + '/set/C');
            return { status: 'confirmed', credentials: { cookie: 'C' } };
          }
          return { status: 'waiting' };
        },
        async cancelQr() {
          await c.net.fetch(endpoint + '/qr-cancel');
          return true;
        },
        restoreSession(creds) { user = creds.cookie; return true; },
        logout() { user = 'guest'; },
        async getProfile() {
          return { id: user, nickname: user, header: id === 'first' ? await echo('/profile') : user };
        }
      },
      'playback.audio@1': {
        async getAudioSource(song) {
          const snapshot = id === 'first' ? await echo('/audio/' + song.id) : user;
          return { url: 'https://example.invalid/audio', snapshot };
        }
      }
    }});
  }
};
"#
        .replace("PROVIDER", provider);
        fs::write(path.join("plugin.json"), manifest.to_string()).unwrap();
        fs::write(path.join("index.js"), script).unwrap();
        let rec = st.plugin_manager.install_from_directory(&path, true).await.unwrap();
        assert!(rec.active, "{:?}", rec.last_error);

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let app = create_router(st.clone());
        let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        Self {
            st,
            base,
            http: Client::builder().no_proxy().timeout(Duration::from_secs(6)).build().unwrap(),
            server,
            dir,
        }
    }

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

    async fn cookie_login(&self, id: &str, user: &str) -> StatusCode {
        self.http
            .post(format!("{}/api/sources/{id}/auth/cookie", self.base))
            .json(&json!({ "cookie": user }))
            .send()
            .await
            .unwrap()
            .status()
    }

    async fn resolve_snapshot(&self, id: &str, song: &str) -> String {
        let resp = self
            .http
            .post(format!("{}/api/playback/resolve", self.base))
            .json(&json!({
                "song": { "sourceId": id, "id": song },
                "quality": "lossless",
                "allowCrossSourceFallback": false
            }))
            .send()
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
        let root: Value = resp.json().await.unwrap();
        root["audio"]["snapshot"].as_str().unwrap().to_string()
    }

    async fn first_profile_header(&self) -> (String, String) {
        let profile = self
            .st
            .plugin_manager
            .invoke_capability("first", "auth@1", "getProfile", &[])
            .await
            .unwrap();
        (
            profile["nickname"].as_str().unwrap().to_string(),
            profile["header"].as_str().unwrap().to_string(),
        )
    }

    async fn assert_first_sid(&self, song: &str, expected_user: &str) {
        let (nick, header) = self.first_profile_header().await;
        assert_eq!(nick, expected_user);
        assert_eq!(header, format!("sid={expected_user}"));
        assert_eq!(
            self.resolve_snapshot("first", song).await,
            format!("sid={expected_user}")
        );
        assert_eq!(self.resolve_snapshot("second", song).await, "sibling");
    }
}

#[tokio::test]
async fn cookie_file_blocked_during_commit_stays_consistent_live_and_after_restart() {
    let provider = Provider::start().await;
    let mut f = Fixture::launch(&provider.base).await;
    assert_eq!(f.cookie_login("second", "sibling").await, StatusCode::OK);
    assert_eq!(f.cookie_login("first", "A").await, StatusCode::OK);
    f.assert_first_sid("initial", "A").await;

    let cookies_path = f.dir.join("plugin-cookies").join("pack-cookie.json");
    assert!(cookies_path.is_file());
    let disk_before = fs::read_to_string(&cookies_path).unwrap();
    assert!(disk_before.contains("\"value\": \"A\""));

    // 仅阻止 Cookie 文件替换，auth-sessions.json 主表保持完全可写。
    #[cfg(windows)]
    let lock = {
        use std::os::windows::fs::OpenOptionsExt;
        fs::OpenOptions::new()
            .read(true)
            .share_mode(1)
            .open(&cookies_path)
            .unwrap()
    };
    #[cfg(not(windows))]
    {
        fs::rename(&cookies_path, f.dir.join("cookies-blocked.json")).unwrap();
        fs::create_dir(&cookies_path).unwrap();
    }

    assert_eq!(f.cookie_login("first", "C").await, StatusCode::OK);
    let sessions_raw = fs::read_to_string(f.dir.join("auth-sessions.json")).unwrap();
    assert!(sessions_raw.contains("pendingCookies"), "{sessions_raw}");
    f.assert_first_sid("uncached-live", "C").await;

    // 即使在 Cookie 文件仍不可替换时冷启动，也必须先重放待提交记录，不得退回旧磁盘 Cookie A。
    f.restart().await;
    f.assert_first_sid("uncached-cold-blocked", "C").await;

    // 解除阻止（此时磁盘 Cookie 文件仍为旧版 A），再次冷启动应自动重放并刷盘收敛为 C。
    #[cfg(windows)]
    drop(lock);
    #[cfg(not(windows))]
    {
        fs::remove_dir(&cookies_path).unwrap();
        fs::rename(f.dir.join("cookies-blocked.json"), &cookies_path).unwrap();
    }
    f.restart().await;
    f.assert_first_sid("uncached-cold-recovered", "C").await;

    let disk_after = fs::read_to_string(&cookies_path).unwrap();
    assert!(disk_after.contains("\"value\": \"C\"") && !disk_after.contains("\"value\": \"A\""));
    let sessions_after = fs::read_to_string(f.dir.join("auth-sessions.json")).unwrap();
    assert!(!sessions_after.contains("pendingCookies"), "{sessions_after}");

    // 清理待提交记录后的下一次冷启动仍稳定使用 C。
    f.restart().await;
    f.assert_first_sid("uncached-cold-final", "C").await;
}

#[tokio::test]
async fn explicit_qr_cancel_invalidates_inflight_confirm_and_waiting_polls_without_blocking_next_login() {
    let provider = Provider::start().await;
    let mut f = Fixture::launch(&provider.base).await;
    assert_eq!(f.cookie_login("second", "sibling").await, StatusCode::OK);
    assert_eq!(f.cookie_login("first", "A").await, StatusCode::OK);
    f.assert_first_sid("qr-init", "A").await;

    // 场景 1 & 2：分别验证“暂停轮询 -> 显式取消 -> 放行确认响应 B”与“放行等待响应”均不提交也不复活。
    let seq = AtomicUsize::new(0);
    for (channel, expected_key) in [("qr-confirm", "qr-confirm"), ("qr-wait", "qr-wait")] {
        let round = seq.fetch_add(1, Ordering::Relaxed);
        let created: Value = f
            .http
            .post(format!("{}/api/sources/first/auth/qr/create", f.base))
            .json(&json!({ "channel": channel }))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(created["key"], expected_key);

        let poll_client = f.http.clone();
        let poll_url = format!("{}/api/sources/first/auth/qr/poll", f.base);
        let key_owned = expected_key.to_string();
        let poll_task = tokio::spawn(async move {
            poll_client
                .post(poll_url)
                .json(&json!({ "key": key_owned }))
                .send()
                .await
                .unwrap()
        });
        timeout(Duration::from_secs(3), provider.gate.started.notified())
            .await
            .unwrap();

        let cancel_resp = timeout(
            Duration::from_secs(2),
            f.http
                .post(format!("{}/api/sources/first/auth/qr/cancel", f.base))
                .json(&json!({ "key": expected_key }))
                .send(),
        )
        .await
        .expect("在途轮询期间取消扫码不得阻塞")
        .unwrap();
        assert_eq!(cancel_resp.status(), StatusCode::OK);

        provider.gate.resume.notify_one();
        let poll_resp = timeout(Duration::from_secs(3), poll_task)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(poll_resp.status(), StatusCode::CONFLICT);
        assert!(poll_resp.text().await.unwrap().contains("取消"));

        // 已取消的扫码再次轮询必须继续拒绝，绝不可复活。
        let retry_poll = f
            .http
            .post(format!("{}/api/sources/first/auth/qr/poll", f.base))
            .json(&json!({ "key": expected_key }))
            .send()
            .await
            .unwrap();
        assert_eq!(retry_poll.status(), StatusCode::CONFLICT);

        assert_eq!(f.st.auth_store.get("first").unwrap().credentials["cookie"], "A");
        f.assert_first_sid(&format!("after-cancel-live-{round}"), "A").await;
        f.restart().await;
        f.assert_first_sid(&format!("after-cancel-cold-{round}"), "A").await;
    }

    // 场景 3：空闲态取消扫码时，cancelQr 回调产生的 Set-Cookie 也必须丢弃。
    let idle_qr: Value = f
        .http
        .post(format!("{}/api/sources/first/auth/qr/create", f.base))
        .json(&json!({ "channel": "qr-idle" }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(idle_qr["key"], "qr-idle");
    let idle_cancel = f
        .http
        .post(format!("{}/api/sources/first/auth/qr/cancel", f.base))
        .json(&json!({ "key": "qr-idle" }))
        .send()
        .await
        .unwrap();
    assert_eq!(idle_cancel.status(), StatusCode::OK);
    f.assert_first_sid("after-idle-cancel-live", "A").await;
    f.restart().await;
    f.assert_first_sid("after-idle-cancel-cold", "A").await;

    // 场景 4：取消旧扫码后，后续新的扫码登录必须正常完成并持久化新 Cookie C。
    let next_qr: Value = f
        .http
        .post(format!("{}/api/sources/first/auth/qr/create", f.base))
        .json(&json!({ "channel": "qr-next" }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(next_qr["key"], "qr-next");
    let confirm = f
        .http
        .post(format!("{}/api/sources/first/auth/qr/poll", f.base))
        .json(&json!({ "key": "qr-next" }))
        .send()
        .await
        .unwrap();
    assert_eq!(confirm.status(), StatusCode::OK);
    let (nick, header) = f.first_profile_header().await;
    assert_eq!(nick, "C");
    assert!(
        header.contains("sid=C") && header.contains("qr=qr-next") && !header.contains("CANCEL_LEAK"),
        "{header}"
    );
    f.restart().await;
    let (cold_nick, cold_header) = f.first_profile_header().await;
    assert_eq!(cold_nick, "C");
    assert!(
        cold_header.contains("sid=C")
            && cold_header.contains("qr=qr-next")
            && !cold_header.contains("CANCEL_LEAK"),
        "{cold_header}"
    );
}
