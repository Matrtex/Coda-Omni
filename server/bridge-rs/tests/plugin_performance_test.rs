// 本机模拟源验证插件冷热切换、会话驻留、并发响应读取和推荐增量返回。

use axum::routing::get;
use axum::Router;
use coda_bridge::domain::models::PluginEnableMode;
use coda_bridge::http::{create_router, BridgeState};
use serde_json::{json, Value};
use std::io::{Cursor, Write};
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;
use tokio::net::TcpListener;
use tokio::sync::Notify;
use tokio::time::{advance, pause, resume, timeout};
use zip::{write::SimpleFileOptions, ZipWriter};

struct Fixture(PathBuf);

impl Fixture {
    fn new() -> Self {
        Self(std::env::temp_dir().join(format!("coda-plugin-perf-{}", uuid::Uuid::new_v4())))
    }

    fn bridge(&self) -> Arc<BridgeState> {
        BridgeState::new(self.0.clone()).unwrap()
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

async fn serve(router: Router) -> SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(listener, router).await.unwrap();
    });
    addr
}

async fn install(st: &BridgeState, id: &str, script: &str) {
    let manifest = json!({
        "coda": 1, "id": id, "name": id, "version": "1.0.0", "main": "index.js",
        "permissions": ["net"], "hosts": ["127.0.0.1"], "sources": [{"id": id, "name": id}]
    });
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    for (path, contents) in [("plugin.json", manifest.to_string()), ("index.js", script.to_string())] {
        writer.start_file(path, SimpleFileOptions::default()).unwrap();
        writer.write_all(contents.as_bytes()).unwrap();
    }
    let bytes = writer.finish().unwrap().into_inner();
    let record = st.plugin_manager.install_from_zip(&bytes, None).await.unwrap();
    assert!(record.active, "{:?}", record.last_error);
}

async fn idle() {
    tokio::task::yield_now().await;
    pause();
    advance(Duration::from_secs(301)).await;
    tokio::task::yield_now().await;
    resume();
}

#[tokio::test]
async fn lazy_activation_is_shared_and_a_live_session_survives_idle() {
    let fixture = Fixture::new();
    let script = r#"
module.exports.activate = coda => {
  let count = 0;
  let loggedIn = false;
  coda.sources.register({
    id: 'runtime-source',
    capabilities: {
      'search@1': { searchSongs() { return { count: ++count, loggedIn }; } },
      'auth@1': { restoreSession() { loggedIn = true; }, logout() { loggedIn = false; } }
    }
  });
};
"#;
    let first = fixture.bridge();
    install(&first, "dynamic-registration", script).await;
    drop(first);
    let state = fixture.bridge();
    let manager = &state.plugin_manager;
    manager.initialize().await;
    assert_eq!(manager.list_sources()[0].id, "runtime-source");
    assert_eq!(manager.resident_plugin_count(), 0);
    let query = || manager.invoke_capability("runtime-source", "search@1", "searchSongs", &[]);
    let (one, two) = tokio::join!(query(), query());
    let sum = one.unwrap()["count"].as_i64().unwrap() + two.unwrap()["count"].as_i64().unwrap();
    assert_eq!(sum, 3);
    assert_eq!(manager.resident_plugin_count(), 1);
    idle().await;
    assert_eq!(manager.resident_plugin_count(), 0);
    assert_eq!(query().await.unwrap()["count"], 1);
    manager
        .invoke_capability("runtime-source", "auth@1", "restoreSession", &[])
        .await
        .unwrap();
    idle().await;
    assert_eq!(manager.resident_plugin_count(), 1);
    assert_eq!(query().await.unwrap()["loggedIn"], true);
    manager
        .invoke_capability("runtime-source", "auth@1", "logout", &[])
        .await
        .unwrap();
    idle().await;
    assert_eq!(manager.resident_plugin_count(), 0);
    manager
        .set_plugin_mode("dynamic-registration", PluginEnableMode::Disabled)
        .await
        .unwrap();
    assert!(query().await.is_err());
    assert_eq!(manager.resident_plugin_count(), 0);
    manager.uninstall_plugin("dynamic-registration").await.unwrap();
    assert!(manager.list_sources().is_empty());
}

#[tokio::test]
async fn a_changed_script_invalidates_the_registration_snapshot() {
    let fixture = Fixture::new();
    let script = "module.exports.activate = c => c.sources.register({id:'before', capabilities:{}});";
    let first = fixture.bridge();
    install(&first, "dynamic-plugin", script).await;
    drop(first);
    std::fs::write(
        fixture.0.join("plugins/dynamic-plugin/index.js"),
        script.replace("before", "after"),
    )
    .unwrap();
    let state = fixture.bridge();
    state.plugin_manager.initialize().await;
    assert_eq!(state.plugin_manager.list_sources()[0].id, "after");
}

#[tokio::test]
async fn quickjs_responses_remain_readable_after_many_fetches() {
    let addr = serve(Router::new().route("/", get(|| async { r#"{"value":17}"# }))).await;
    let fixture = Fixture::new();
    let state = fixture.bridge();
    let script = r#"
module.exports.activate = coda => coda.sources.register({
  id: 'reader',
  capabilities: {
    'search@1': {
      async searchSongs() {
        let list = await Promise.all(Array.from({length: 16}, () => coda.net.fetch('http://ADDR/')));
        for (let res of list) {
          let bytes = await res.bytes();
          if (bytes[0] !== 123 || (await res.arrayBuffer()).byteLength !== 12) throw Error('错误的响应内容');
          bytes[0] = 42;
          if ((await res.json()).value !== 17 || (await res.text())[0] !== '{') throw Error('文本被改写');
        }
        try { await coda.net.fetch('https://denied.invalid/'); }
        catch (e) { return { count: list.length, code: e.code }; }
      }
    }
  }
});
"#
    .replace("ADDR", &addr.to_string());
    install(&state, "reader", &script).await;
    let result = state
        .plugin_manager
        .invoke_capability("reader", "search@1", "searchSongs", &[])
        .await
        .unwrap();
    assert_eq!(result, json!({"count": 16, "code": "host-denied"}));
}

#[tokio::test]
async fn recommendations_arrive_before_the_slowest_source_and_keep_the_old_api() {
    let release = Arc::new(Notify::new());
    let gate = release.clone();
    let upstream = serve(Router::new().route(
        "/",
        get(move || async move {
            gate.notified().await;
            "ok"
        }),
    ))
    .await;
    let fixture = Fixture::new();
    let state = fixture.bridge();
    let script = r#"
module.exports.activate = coda => coda.sources.register({
  id: 'SOURCE', capabilities: {
    'recommendations@1': {
      async getRecommendations() {
        if ('SOURCE' === 'slow') await coda.net.fetch('http://ADDR/');
        return { songs: [{ id: 'SOURCE-track' }], playlists: [{ id: 'SOURCE-list' }], albums: [] };
      }
    }
  }
});
"#
    .replace("ADDR", &upstream.to_string());
    for id in ["slow", "fast"] {
        install(&state, id, &script.replace("SOURCE", id)).await;
    }
    let addr = serve(create_router(state)).await;
    let client = reqwest::Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(5))
        .build()
        .unwrap();
    let url = format!("http://{addr}/api/recommend");
    let mut stream = client.get(format!("{url}/stream")).send().await.unwrap();
    assert!(stream.headers()["content-type"]
        .to_str()
        .unwrap()
        .starts_with("application/x-ndjson"));
    let mut bytes = Vec::new();
    timeout(Duration::from_secs(3), async {
        while !bytes.contains(&b'\n') {
            bytes.extend_from_slice(&stream.chunk().await.unwrap().unwrap());
        }
    })
    .await
    .unwrap();
    let first: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(first["sourceId"], "fast");
    assert_eq!(first["failed"], false);
    assert_eq!(first["tracks"][0]["sourceId"], "fast");
    release.notify_one();
    let second: Value = stream.json().await.unwrap();
    assert_eq!(second["sourceId"], "slow");
    let legacy: Value = client
        .get(format!("{url}?pluginId=fast"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(legacy["tracks"], first["tracks"]);
    assert_eq!(legacy["playlists"], first["playlists"]);
}

#[tokio::test]
async fn a_slow_recommendation_exhausts_the_shared_deadline() {
    let started = Arc::new(Notify::new());
    let release = Arc::new(Notify::new());
    let ready = started.clone();
    let gate = release.clone();
    let upstream = serve(Router::new().route(
        "/",
        get(move || async move {
            ready.notify_one();
            gate.notified().await;
            "ok"
        }),
    ))
    .await;
    let fixture = Fixture::new();
    let state = fixture.bridge();
    let script = r#"
module.exports.activate = coda => coda.sources.register({
  id: 'slow', capabilities: {
    'recommendations@1': {
      async getRecommendations() { await coda.net.fetch('http://ADDR/'); },
      getRecommendedSongs() { return [{ id: 'late-song' }]; }
    }
  }
});
"#
    .replace("ADDR", &upstream.to_string());
    install(&state, "slow", &script).await;
    let addr = serve(create_router(state)).await;
    let client = reqwest::Client::builder().no_proxy().build().unwrap();
    let pending = tokio::spawn(client.get(format!("http://{addr}/api/recommend/stream")).send());
    timeout(Duration::from_secs(3), started.notified()).await.unwrap();
    pause();
    advance(Duration::from_secs(11)).await;
    resume();
    let result = timeout(Duration::from_secs(2), pending).await;
    release.notify_one();
    let response: Value = result.unwrap().unwrap().unwrap().json().await.unwrap();
    assert_eq!(response["failed"], true);
    assert_eq!(response["tracks"], json!([]));
}

#[tokio::test]
async fn empty_recommendations_are_distinct_from_plugin_errors() {
    let fixture = Fixture::new();
    let state = fixture.bridge();
    let script = r#"
module.exports.activate = coda => coda.sources.register({
  id: 'SOURCE', capabilities: {
    'recommendations@1': {
      getRecommendations() {
        if ('SOURCE' === 'broken') throw Error('平台暂时不可用');
        return { songs: [] };
      }
    }
  }
});
"#;
    for id in ["empty", "broken"] {
        install(&state, id, &script.replace("SOURCE", id)).await;
    }
    let addr = serve(create_router(state)).await;
    let client = reqwest::Client::builder().no_proxy().build().unwrap();
    for id in ["empty", "broken"] {
        let result: Value = client
            .get(format!("http://{addr}/api/recommend/stream?pluginId={id}"))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(result["tracks"], json!([]));
        assert_eq!(result["sourceId"], id);
        assert_eq!(result["failed"], id == "broken");
    }
}
