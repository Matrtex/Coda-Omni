// 通过本机请求闸门验证旧曲目取消后让出沙盒，且不会误取消进行中的登录操作。

use axum::{extract::State, routing::get, Router};
use coda_bridge::http::{create_router, BridgeState};
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tokio::net::TcpListener;
use tokio::sync::Notify;
use tokio::task::JoinHandle;
use tokio::time::timeout;

const SOURCE: &str = "switch-fixture";
const LIMIT: Duration = Duration::from_secs(3);

const SCRIPT: &str = r#"
module.exports.activate = coda => {
  const fetch = path => coda.net.fetch('http://ADDR/' + path);
  let restored = false;
  const failures = [];
  async function slowRead() {
    try {
      await fetch('pending');
    } catch (error) {
      failures.push(error.code);
      try { await fetch('backup'); }
      catch (retryError) { failures.push(retryError.code); }
    }
  }
  coda.sources.register({
    id: 'switch-fixture',
    capabilities: {
      'lyrics@1': { getLyrics: slowRead },
      'coda.comments@1': { getComments: slowRead },
      'comments@1': { getSongComments: slowRead },
      'playback.audio@1': {
        getTrackQualities: slowRead,
        async getAudioSource(song, quality) {
          if (song.id === 'old') return slowRead();
          const next = await fetch('next');
          return { url: 'mock:' + (await next.text()), quality, restored, failures };
        }
      },
      'auth@1': {
        async restoreSession() {
          const response = await fetch('pending');
          restored = (await response.text()) === 'restored';
        }
      }
    }
  });
};
"#;

#[derive(Default)]
struct Gate {
    started: Notify,
    release: Notify,
    ended: Notify,
    backup_requests: AtomicUsize,
}

struct Pending(Arc<Gate>);

impl Drop for Pending {
    fn drop(&mut self) {
        self.0.ended.notify_one();
    }
}

async fn pending(State(gate): State<Arc<Gate>>) -> &'static str {
    let _request = Pending(gate.clone());
    gate.started.notify_one();
    gate.release.notified().await;
    "restored"
}

struct Fixture {
    dir: PathBuf,
    state: Arc<BridgeState>,
    gate: Arc<Gate>,
    server: JoinHandle<()>,
    endpoint: String,
}

impl Drop for Fixture {
    fn drop(&mut self) {
        self.gate.release.notify_one();
        self.server.abort();
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

impl Fixture {
    async fn new() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let dir = std::env::temp_dir().join(format!("coda-switch-{}", uuid::Uuid::new_v4()));
        let plugin = dir.join("fixture");
        std::fs::create_dir_all(&plugin).unwrap();
        std::fs::write(dir.join("network-proxy.json"), r#"{"mode":"direct"}"#).unwrap();
        let state = BridgeState::new(dir.clone()).unwrap();
        let manifest = json!({
            "coda": 1, "id": SOURCE, "name": SOURCE, "version": "1.0.0", "main": "index.js",
            "permissions": ["net"], "hosts": ["127.0.0.1"], "sources": [{"id": SOURCE, "name": SOURCE}]
        });
        std::fs::write(plugin.join("plugin.json"), manifest.to_string()).unwrap();
        std::fs::write(
            plugin.join("index.js"),
            SCRIPT.replace("ADDR", &addr.to_string()),
        )
        .unwrap();
        let record = state
            .plugin_manager
            .install_from_directory(&plugin, true)
            .await
            .unwrap();
        assert!(record.active, "{:?}", record.last_error);

        let gate = Arc::new(Gate::default());
        let router = Router::new()
            .route("/pending", get(pending))
            .route(
                "/backup",
                get(|State(gate): State<Arc<Gate>>| async move {
                    gate.backup_requests.fetch_add(1, Ordering::SeqCst);
                    "unexpected"
                }),
            )
            .route("/next", get(|| async { "next" }))
            .with_state(gate.clone())
            .merge(create_router(state.clone()));
        let server = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
        Self {
            dir,
            state,
            gate,
            server,
            endpoint: format!("http://{addr}/api/playback/resolve"),
        }
    }

    async fn cancel_after_fetch_started(&self, capability: &str, method: &str) {
        let mut args = vec![json!({"id": "old", "sourceId": SOURCE})];
        if method == "getAudioSource" {
            args.push(json!("custom"));
        }
        // 在服务端确认旧请求已经抵达后才丢弃调用方，避免只测到入队前取消。
        tokio::select! {
            result = self.state.plugin_manager.invoke_capability(SOURCE, capability, method, &args) => {
                panic!("{method} 提前结束：{result:?}");
            }
            ready = timeout(LIMIT, self.gate.started.notified()) => {
                ready.expect("旧请求未到达闸门");
            }
        }
    }

    async fn next_audio(&self) -> Value {
        let client = reqwest::Client::builder()
            .no_proxy()
            .timeout(LIMIT)
            .build()
            .unwrap();
        let result: Value = client
            .post(&self.endpoint)
            .json(&json!({
                "song": {"id": "next", "sourceId": SOURCE},
                "quality": "custom", "allowQualityDowngrade": false, "allowCrossSourceFallback": false
            }))
            .send()
            .await
            .expect("新歌仍被旧请求阻塞")
            .json()
            .await
            .unwrap();
        assert_eq!(result["status"], "playable", "{result}");
        assert_eq!(result["audio"]["url"], "mock:next");
        assert_eq!(result["audio"]["quality"], "custom");
        result["audio"].clone()
    }
}

#[tokio::test]
async fn cancelled_track_reads_abort_fetch_and_reject_retries_before_next_resolve() {
    for (capability, method) in [
        ("lyrics@1", "getLyrics"),
        ("coda.comments@1", "getComments"),
        ("comments@1", "getSongComments"),
        ("playback.audio@1", "getTrackQualities"),
        ("playback.audio@1", "getAudioSource"),
    ] {
        let fixture = Fixture::new().await;
        fixture.cancel_after_fetch_started(capability, method).await;
        // 闸门仍关闭。旧连接必须被宿主主动释放，备用请求不得到达服务端。
        let audio = fixture.next_audio().await;
        timeout(LIMIT, fixture.gate.ended.notified())
            .await
            .expect("旧连接仍在等待");
        assert_eq!(
            fixture.gate.backup_requests.load(Ordering::SeqCst),
            0,
            "{method}"
        );
        assert_eq!(
            audio["failures"],
            json!(["cancelled", "cancelled"]),
            "{method} 的原始请求与备用请求都应收到取消错误"
        );
    }
}

#[tokio::test]
async fn disconnecting_player_releases_the_plugin_before_old_lyrics_return() {
    let fixture = Fixture::new().await;
    let client = reqwest::Client::builder().no_proxy().build().unwrap();
    let lyrics = client
        .post(
            fixture
                .endpoint
                .replace("/playback/resolve", "/lyrics/resolve"),
        )
        .json(&json!({
            "song": {"id": "old", "sourceId": SOURCE},
            "allowCommunityFallback": false,
        }))
        .send();
    tokio::select! {
        result = lyrics => panic!("旧歌词不应提前完成：{result:?}"),
        ready = timeout(LIMIT, fixture.gate.started.notified()) => ready.expect("歌词未到达闸门"),
    }
    drop(client);
    let audio = fixture.next_audio().await;
    assert_eq!(audio["failures"], json!(["cancelled", "cancelled"]));
    assert_eq!(fixture.gate.backup_requests.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn dropping_auth_caller_preserves_in_progress_session_restore() {
    let fixture = Fixture::new().await;
    fixture
        .cancel_after_fetch_started("auth@1", "restoreSession")
        .await;
    fixture.gate.release.notify_one();
    assert_eq!(fixture.next_audio().await["restored"], true);
}

#[tokio::test]
async fn concurrent_reads_on_same_plugin_do_not_lose_wakeups_or_cross_cancel() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let slow_started = Arc::new(Notify::new());
    let slow_release = Arc::new(Notify::new());
    let s1 = slow_started.clone();
    let r1 = slow_release.clone();

    let router = Router::new()
        .route("/fast", get(|| async { r#"{"ok":true,"from":"fast"}"# }))
        .route(
            "/step1",
            get(move || {
                let s1 = s1.clone();
                let r1 = r1.clone();
                async move {
                    s1.notify_one();
                    r1.notified().await;
                    r#"{"step":1}"#
                }
            }),
        )
        .route("/step2", get(|| async { r#"{"step":2}"# }));
    let server = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });

    let dir = std::env::temp_dir().join(format!("coda-concurrent-{}", uuid::Uuid::new_v4()));
    let plugin = dir.join("fixture");
    std::fs::create_dir_all(&plugin).unwrap();
    std::fs::write(dir.join("network-proxy.json"), r#"{"mode":"direct"}"#).unwrap();
    let state = BridgeState::new(dir.clone()).unwrap();
    let manifest = json!({
        "coda": 1, "id": "concurrent-fixture", "name": "concurrent-fixture",
        "version": "1.0.0", "main": "index.js",
        "permissions": ["net"], "hosts": ["127.0.0.1"],
        "sources": [{"id": "concurrent-fixture", "name": "concurrent-fixture"}]
    });
    let script = format!(
        r#"
module.exports.activate = coda => {{
  const getJson = p => coda.net.fetch('http://{addr}/' + p).then(r => r.json());
  coda.sources.register({{
    id: 'concurrent-fixture',
    capabilities: {{
      'recommendations@1': {{
        async getRecommendations() {{
          const a = await getJson('step1');
          const b = await getJson('step2');
          return {{ songs: [{{ id: 's-' + a.step + '-' + b.step, title: '推荐曲' }}], playlists: [], albums: [] }};
        }}
      }},
      'library@1': {{
        async getUserPlaylists() {{
          await getJson('fast');
          return [{{ id: 'p1', name: '我的歌单' }}];
        }}
      }},
      'lyrics@1': {{
        async getLyrics() {{
          const a = await getJson('step1');
          const b = await getJson('step2');
          return {{ lrc: '[00:00.00]step-' + a.step + '-' + b.step }};
        }}
      }}
    }}
  }});
}};
"#
    );
    std::fs::write(plugin.join("plugin.json"), manifest.to_string()).unwrap();
    std::fs::write(plugin.join("index.js"), script).unwrap();
    let record = state
        .plugin_manager
        .install_from_directory(&plugin, true)
        .await
        .unwrap();
    assert!(record.active, "{:?}", record.last_error);

    // 复现 NetEase 首页 + 侧栏歌单并发：慢速多跳推荐挂起期间，快速歌单先行完成并退出，
    // 慢速推荐在放行后必须立即被唤醒且后续第二跳 fetch 绝不被误取消。
    let rec_state = state.clone();
    let rec_task = tokio::spawn(async move {
        rec_state
            .plugin_manager
            .invoke_capability("concurrent-fixture", "recommendations@1", "getRecommendations", &[])
            .await
    });
    timeout(LIMIT, slow_started.notified())
        .await
        .expect("推荐首跳未发起");

    let playlists = timeout(
        LIMIT,
        state
            .plugin_manager
            .invoke_capability("concurrent-fixture", "library@1", "__playlistSummary", &[]),
    )
    .await
    .expect("歌单摘要不应被慢速推荐阻塞")
    .expect("歌单摘要应成功");
    assert_eq!(playlists[0]["id"], "p1");

    // 歌单完成后再放行推荐首跳，验证无丢唤醒且第二跳成功。
    slow_release.notify_one();
    let rec = timeout(LIMIT, rec_task)
        .await
        .expect("推荐调用丢失唤醒而卡死")
        .unwrap()
        .expect("推荐调用不应被已完成并发任务误取消");
    assert_eq!(rec["songs"][0]["id"], "s-1-2");

    // 同样验证切歌时歌词两跳与另一并发读互不干扰。
    let lrc_state = state.clone();
    let lrc_task = tokio::spawn(async move {
        lrc_state
            .plugin_manager
            .invoke_capability("concurrent-fixture", "lyrics@1", "getLyrics", &[])
            .await
    });
    timeout(LIMIT, slow_started.notified())
        .await
        .expect("歌词首跳未发起");
    let _ = timeout(
        LIMIT,
        state
            .plugin_manager
            .invoke_capability("concurrent-fixture", "library@1", "__playlistSummary", &[]),
    )
    .await
    .unwrap()
    .unwrap();
    slow_release.notify_one();
    let lrc = timeout(LIMIT, lrc_task)
        .await
        .expect("歌词调用丢失唤醒而卡死")
        .unwrap()
        .expect("歌词调用不应被误取消");
    assert_eq!(lrc["lrc"], "[00:00.00]step-1-2");

    server.abort();
    let _ = std::fs::remove_dir_all(&dir);
}
