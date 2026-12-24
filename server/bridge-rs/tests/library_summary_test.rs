// 通过隔离测试插件验证歌单摘要、完整同步兼容和上游错误传播。

use coda_bridge::routes::{create_router, BridgeState};
use serde_json::{json, Value};
use tokio::net::TcpListener;

#[tokio::test]
async fn playlist_summary_is_lightweight_and_preserves_full_sync() {
    let dir = std::env::temp_dir().join(format!("coda-summary-{}", uuid::Uuid::new_v4()));
    let state = BridgeState::new(dir.clone()).unwrap();
    let plugin = dir.join("fixture");
    std::fs::create_dir_all(&plugin).unwrap();
    let sources = ["modern", "legacy", "broken", "empty", "invalid", "offline", "single"];
    let manifest = json!({
        "coda": 1, "id": "summary-fixture", "name": "摘要测试", "version": "1.0.0", "main": "index.js",
        "sources": sources.map(|id| json!({"id": id, "name": id})),
    });
    let script = r#"
module.exports.activate = function (coda) {
  let fullCalls = 0;
  function full() {
    fullCalls++;
    return {
      playlists: [{ id: 'full', name: '全部', songs: [1], tracks: [1] }],
      likedSongs: [{ id: 'liked' }],
    };
  }
  function register(id, methods) {
    coda.sources.register({ id, capabilities: { 'library@1': { getUserLibrary: full, ...methods } } });
  }
  register('modern', { getUserPlaylists() {
    return { items: [{ id: String(fullCalls), name: '摘要', groupId: 'created', groupName: '自建' }] };
  } });
  register('legacy', {});
  register('broken', { getUserPlaylists() { throw new Error('上游临时不可用'); } });
  register('empty', { getUserPlaylists() { return []; } });
  register('invalid', { getUserPlaylists() { return { error: '上游响应异常' }; } });
  register('offline', {
    getUserLibrary() { throw new Error('上游临时不可用'); },
    getUserPlaylists() { return { error: '歌单加载失败' }; },
    getLikedSongs() { throw new Error('收藏加载失败'); }
  });
  register('single', { getUserLibrary: undefined, getLikedSongs() { return { items: [] }; } });
};
"#;
    std::fs::write(plugin.join("plugin.json"), manifest.to_string()).unwrap();
    std::fs::write(plugin.join("index.js"), script).unwrap();
    let record = state
        .plugin_manager
        .install_from_directory(&plugin, true)
        .await
        .unwrap();
    assert!(record.active, "{:?}", record.last_error);
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}/api/sources", listener.local_addr().unwrap());
    let server =
        tokio::spawn(async move { axum::serve(listener, create_router(state)).await.unwrap() });
    let http = reqwest::Client::builder().no_proxy().build().unwrap();
    let summary = |id| http.get(format!("{base}/{id}/library?summary=true")).send();

    for id in ["broken", "invalid"] {
        assert_eq!(summary(id).await.unwrap().status().as_u16(), 502);
    }
    let empty: Value = summary("empty").await.unwrap().json().await.unwrap();
    assert_eq!(empty["playlists"], json!([]));
    let modern: Value = summary("modern").await.unwrap().json().await.unwrap();
    assert_eq!(modern["playlists"][0]["id"], "0");
    assert_eq!(modern["playlists"][0]["sourceId"], "modern");
    assert_eq!(modern["playlistGroups"][0]["id"], "created");
    assert_eq!(modern["playlistGroups"][0]["count"], 1);
    assert!(modern.get("likedSongs").is_none());
    let legacy: Value = summary("legacy").await.unwrap().json().await.unwrap();
    assert_eq!(legacy["playlists"][0]["id"], "full");
    assert!(legacy["playlists"][0].get("tracks").is_none());
    assert!(legacy["playlists"][0].get("songs").is_none());
    assert!(legacy.get("likedSongs").is_none());
    let full: Value = http
        .get(format!("{base}/modern/library"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(full["playlists"][0]["tracks"], json!([1]));
    assert_eq!(full["likedSongs"][0]["id"], "liked");
    let offline = http.get(format!("{base}/offline/library")).send().await.unwrap();
    assert_eq!(offline.status().as_u16(), 502);
    let single = http.get(format!("{base}/single/library")).send().await.unwrap();
    assert!(single.status().is_success());
    assert_eq!(single.json::<Value>().await.unwrap()["likedSongs"], json!([]));
    server.abort();
    let _ = std::fs::remove_dir_all(&dir);
}
