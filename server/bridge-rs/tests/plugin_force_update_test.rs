// 插件强制更新端到端集成测试：覆盖版本落后自动升级、原生扩展三元组重建、播放 Blob 保护、SHA-256 失败回滚重试与并发去重。

use axum::extract::State;
use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum::routing::get;
use axum::Router;
use coda_bridge::http::discovery::validate_catalog_feed;
use coda_bridge::routes::{create_router, BridgeState};
use coda_bridge::runtime::cookie_jar::is_safe_external_url;
use coda_bridge::runtime::native_addon::current_target_candidates;
use coda_bridge::runtime::zip_util::sha256_hex;
use serde_json::{json, Value};
use std::io::Write;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, RwLock};
use std::time::Duration;
use tokio::net::TcpListener;

fn build_zip(files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut cursor = std::io::Cursor::new(Vec::new());
    {
        let mut zip = zip::ZipWriter::new(&mut cursor);
        let opts = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        for (name, content) in files {
            zip.start_file(*name, opts).unwrap();
            zip.write_all(content).unwrap();
        }
        zip.finish().unwrap();
    }
    cursor.into_inner()
}

fn make_plugin_zip(
    id: &str,
    version: &str,
    title: &str,
    addon: Option<(&str, &[u8])>,
    broken_js: bool,
) -> (Vec<u8>, String) {
    let mut manifest = json!({
        "coda": 1,
        "id": id,
        "name": format!("测试插件-{id}"),
        "version": version,
        "main": "main.js",
        "sources": [{
            "id": id,
            "name": format!("测试插件-{id}")
        }]
    });
    let mut files: Vec<(String, Vec<u8>)> = Vec::new();
    if let Some((rel, bytes)) = addon {
        let target_key = current_target_candidates()[0];
        let bin_sha = sha256_hex(bytes);
        manifest["permissions"] = json!(["native-addon"]);
        manifest["nativeAddons"] = json!({
            target_key: {
                "path": rel,
                "sha256": bin_sha
            }
        });
        files.push((rel.to_string(), bytes.to_vec()));
    }
    let js = if broken_js {
        "this is invalid javascript syntax ((( !!!".to_string()
    } else {
        format!(
            "module.exports.activate = coda => coda.sources.register({{ id: '{id}', capabilities: {{ 'recommendations@1': {{ async getRecommendations() {{ return {{ songs: [{{ id: 's1', title: '{title}', artists: ['测试'] }}] }}; }} }} }} }});"
        )
    };
    files.push(("plugin.json".to_string(), manifest.to_string().into_bytes()));
    files.push(("main.js".to_string(), js.into_bytes()));
    let refs: Vec<(&str, &[u8])> = files.iter().map(|(k, v)| (k.as_str(), v.as_slice())).collect();
    let zip_bytes = build_zip(&refs);
    let sha = sha256_hex(&zip_bytes);
    (zip_bytes, sha)
}

struct MockHubState {
    catalog: RwLock<Value>,
    pkg_bytes: RwLock<Vec<u8>>,
    downloads: AtomicUsize,
    delay_ms: AtomicUsize,
}

async fn start_mock_hub(initial_catalog: Value, initial_zip: Vec<u8>) -> (String, Arc<MockHubState>) {
    let st = Arc::new(MockHubState {
        catalog: RwLock::new(initial_catalog),
        pkg_bytes: RwLock::new(initial_zip),
        downloads: AtomicUsize::new(0),
        delay_ms: AtomicUsize::new(0),
    });
    let app = Router::new()
        .route(
            "/catalog.json",
            get(|State(s): State<Arc<MockHubState>>| async move {
                let val = s.catalog.read().unwrap().clone();
                (StatusCode::OK, axum::Json(val))
            }),
        )
        .route(
            "/pkg.codaplugin",
            get(|State(s): State<Arc<MockHubState>>| async move {
                s.downloads.fetch_add(1, Ordering::SeqCst);
                let ms = s.delay_ms.load(Ordering::SeqCst) as u64;
                if ms > 0 {
                    tokio::time::sleep(Duration::from_millis(ms)).await;
                }
                let bytes = s.pkg_bytes.read().unwrap().clone();
                (StatusCode::OK, bytes).into_response()
            }),
        )
        .with_state(st.clone());
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    (base, st)
}

#[tokio::test]
async fn outdated_plugin_auto_force_updates_preserves_blob_and_rebuilds_native_approval() {
    let dir = std::env::temp_dir().join(format!("coda-force-auto-{}", uuid::Uuid::new_v4()));
    let addon_ext = if cfg!(windows) { "dll" } else if cfg!(target_os = "macos") { "dylib" } else { "so" };
    let addon_rel = format!("native/stub.{addon_ext}");

    let (zip_v1, sha_v1) = make_plugin_zip("auto-up", "1.0.0", "旧版曲目", Some((&addon_rel, b"native-v1-bin")), false);
    let (zip_v2, sha_v2) = make_plugin_zip("auto-up", "1.1.0", "新版曲目", Some((&addon_rel, b"native-v2-bin")), false);

    let (hub_base, hub) = start_mock_hub(
        json!({
            "name": "测试目录",
            "plugins": [{
                "id": "auto-up",
                "name": "自动升级插件",
                "version": "1.0.0",
                "url": "pkg.codaplugin",
                "sha256": sha_v1
            }]
        }),
        zip_v1,
    )
    .await;

    let state = BridgeState::new(dir.clone()).unwrap();
    state.plugin_manager.allow_loopback_catalog_for_test();
    let app = create_router(state.clone());
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { let _ = axum::serve(listener, app).await; });
    let client = reqwest::Client::builder().no_proxy().build().unwrap();

    // 绑定测试目录并安装 v1.0.0
    client
        .post(format!("{base}/api/bootstrap/config"))
        .json(&json!({ "repoUrl": format!("{hub_base}/catalog.json") }))
        .send()
        .await
        .unwrap();
    let conn: Value = client
        .post(format!("{base}/api/bootstrap/connect"))
        .json(&json!({ "ids": ["auto-up"] }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(conn["ok"], true);

    // 授权 v1.0.0 原生扩展并发布一个正在播放的音频 Blob
    let approved: Value = client
        .patch(format!("{base}/api/plugins/auto-up/native-addon"))
        .json(&json!({ "approved": true }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(approved["plugin"]["nativeAddonApproved"], true);

    let handle = state
        .media_blobs
        .create("auto-up", Some("audio/mp4"), Some("m4a"))
        .unwrap();
    state
        .media_blobs
        .append("auto-up", &handle, b"playing-audio-stream")
        .unwrap();
    let blob = state.media_blobs.finish("auto-up", &handle).unwrap();

    // 远端目录升级到 v1.1.0（不带显式 forceUpdate 标志，默认高版本自动触发强制更新）
    *hub.pkg_bytes.write().unwrap() = zip_v2;
    *hub.catalog.write().unwrap() = json!({
        "name": "测试目录",
        "plugins": [{
            "id": "auto-up",
            "name": "自动升级插件",
            "version": "1.1.0",
            "url": "pkg.codaplugin",
            "sha256": sha_v2
        }]
    });

    // 刷新目录即自动派发强制更新
    let boot: Value = client
        .get(format!("{base}/api/bootstrap?refresh=1"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(boot["availablePlatforms"][0]["forceUpdate"], true);

    // 轮询至后台自动升级完成
    let mut final_status = Value::Null;
    for _ in 0..40 {
        final_status = client
            .get(format!("{base}/api/plugins/update-status"))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        if final_status["state"] == "up_to_date" {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert_eq!(final_status["state"], "up_to_date");
    assert_eq!(final_status["blocking"], false);
    assert_eq!(final_status["updatedIds"], json!(["auto-up"]));

    // 校验已升级到 v1.1.0，且原生扩展三元组授权自动重建为 true
    let plugins: Value = client
        .get(format!("{base}/api/plugins"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(plugins["plugins"][0]["manifest"]["version"], "1.1.0");
    assert_eq!(plugins["plugins"][0]["nativeAddonApproved"], true);

    // 正在播放的音频 Blob 未被暴力清理
    assert!(state.media_blobs.resolve_for_plugin("auto-up", &blob.url).is_some());

    // 新版本逻辑已热切换生效
    let rec: Value = client
        .get(format!("{base}/api/recommend?pluginId=auto-up"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(rec["tracks"][0]["title"], "新版曲目");

    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn sha256_mismatch_fails_closed_keeps_old_version_and_recovers_on_retry() {
    let dir = std::env::temp_dir().join(format!("coda-force-fail-{}", uuid::Uuid::new_v4()));
    let (zip_v1, sha_v1) = make_plugin_zip("safe-plug", "1.0.0", "稳定旧版", None, false);
    let (zip_v2, sha_v2) = make_plugin_zip("safe-plug", "1.2.0", "全新正式版", None, false);

    let (hub_base, hub) = start_mock_hub(
        json!({
            "name": "测试目录",
            "plugins": [{
                "id": "safe-plug",
                "name": "安全插件",
                "version": "1.0.0",
                "url": "pkg.codaplugin",
                "sha256": sha_v1
            }]
        }),
        zip_v1,
    )
    .await;

    let state = BridgeState::new(dir.clone()).unwrap();
    state.plugin_manager.allow_loopback_catalog_for_test();
    let app = create_router(state.clone());
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { let _ = axum::serve(listener, app).await; });
    let client = reqwest::Client::builder().no_proxy().build().unwrap();

    client
        .post(format!("{base}/api/bootstrap/config"))
        .json(&json!({ "repoUrl": format!("{hub_base}/catalog.json") }))
        .send()
        .await
        .unwrap();
    client
        .post(format!("{base}/api/bootstrap/connect"))
        .json(&json!({ "ids": ["safe-plug"] }))
        .send()
        .await
        .unwrap();

    // 目录发布强制更新，但摘要故意篡改不匹配（fail-closed）
    *hub.pkg_bytes.write().unwrap() = zip_v2.clone();
    *hub.catalog.write().unwrap() = json!({
        "name": "测试目录",
        "plugins": [{
            "id": "safe-plug",
            "name": "安全插件",
            "version": "1.2.0",
            "minVersion": "1.1.0",
            "required": true,
            "forceUpdate": true,
            "url": "pkg.codaplugin",
            "sha256": "0".repeat(64)
        }]
    });

    let failed: Value = client
        .post(format!("{base}/api/plugins/force-update"))
        .json(&json!({ "refresh": true }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(failed["state"], "failed");
    assert_eq!(failed["blocking"], true);
    assert_eq!(failed["failedCount"], 1);
    assert!(failed["items"][0]["error"].as_str().unwrap_or("").contains("SHA-256"));

    // 旧版 v1.0.0 必须完好保留且可正常调用
    let plugins_after_fail: Value = client
        .get(format!("{base}/api/plugins"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(plugins_after_fail["plugins"][0]["manifest"]["version"], "1.0.0");
    assert_eq!(plugins_after_fail["plugins"][0]["active"], true);

    // 修正目录 SHA-256 后点击重试即可恢复成功
    *hub.catalog.write().unwrap() = json!({
        "name": "测试目录",
        "plugins": [{
            "id": "safe-plug",
            "name": "安全插件",
            "version": "1.2.0",
            "minVersion": "1.1.0",
            "required": true,
            "forceUpdate": true,
            "url": "pkg.codaplugin",
            "sha256": sha_v2
        }]
    });

    let recovered: Value = client
        .post(format!("{base}/api/plugins/force-update"))
        .json(&json!({ "refresh": true }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(recovered["state"], "up_to_date");
    assert_eq!(recovered["blocking"], false);
    assert_eq!(recovered["updatedIds"], json!(["safe-plug"]));

    let plugins_after_retry: Value = client
        .get(format!("{base}/api/plugins"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(plugins_after_retry["plugins"][0]["manifest"]["version"], "1.2.0");

    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn concurrent_force_update_deduplicates_downloads_and_rolls_back_broken_activation() {
    // 1. 校验 minVersion 非法格式 fail-closed
    let bad_min = json!({
        "name": "测试源",
        "plugins": [{ "id": "demo", "version": "1.2.0", "minVersion": "bad.x", "url": "packages/demo.codaplugin" }]
    });
    assert!(validate_catalog_feed("https://example.test/catalog.json", bad_min, is_safe_external_url).is_err());

    let dir = std::env::temp_dir().join(format!("coda-force-dedup-{}", uuid::Uuid::new_v4()));
    let (zip_v1, sha_v1) = make_plugin_zip("dedup-plug", "1.0.0", "稳定一版", None, false);
    let (zip_broken, sha_broken) = make_plugin_zip("dedup-plug", "1.1.0", "坏包", None, true);
    let (zip_v2, sha_v2) = make_plugin_zip("dedup-plug", "1.2.0", "并发升级版", None, false);

    let (hub_base, hub) = start_mock_hub(
        json!({
            "name": "测试目录",
            "plugins": [{
                "id": "dedup-plug",
                "name": "并发去重插件",
                "version": "1.0.0",
                "url": "pkg.codaplugin",
                "sha256": sha_v1
            }]
        }),
        zip_v1,
    )
    .await;

    let state = BridgeState::new(dir.clone()).unwrap();
    state.plugin_manager.allow_loopback_catalog_for_test();
    let app = create_router(state.clone());
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { let _ = axum::serve(listener, app).await; });
    let client = reqwest::Client::builder().no_proxy().build().unwrap();

    client
        .post(format!("{base}/api/bootstrap/config"))
        .json(&json!({ "repoUrl": format!("{hub_base}/catalog.json") }))
        .send()
        .await
        .unwrap();
    client
        .post(format!("{base}/api/bootstrap/connect"))
        .json(&json!({ "ids": ["dedup-plug"] }))
        .send()
        .await
        .unwrap();

    // 2. 新包语法损坏：校验通过但激活失败时自动回滚保留 v1.0.0
    *hub.pkg_bytes.write().unwrap() = zip_broken;
    *hub.catalog.write().unwrap() = json!({
        "name": "测试目录",
        "plugins": [{
            "id": "dedup-plug",
            "name": "并发去重插件",
            "version": "1.1.0",
            "url": "pkg.codaplugin",
            "sha256": sha_broken
        }]
    });
    let broken_res: Value = client
        .post(format!("{base}/api/plugins/force-update"))
        .json(&json!({ "refresh": true }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(broken_res["state"], "failed");
    let after_rollback: Value = client
        .get(format!("{base}/api/plugins"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(after_rollback["plugins"][0]["manifest"]["version"], "1.0.0");
    assert_eq!(after_rollback["plugins"][0]["active"], true);

    // 3. 并发 5 路强制更新同一插件：去重保证仅发起 1 次下载
    *hub.pkg_bytes.write().unwrap() = zip_v2;
    *hub.catalog.write().unwrap() = json!({
        "name": "测试目录",
        "plugins": [{
            "id": "dedup-plug",
            "name": "并发去重插件",
            "version": "1.2.0",
            "url": "pkg.codaplugin",
            "sha256": sha_v2
        }]
    });
    hub.downloads.store(0, Ordering::SeqCst);
    hub.delay_ms.store(180, Ordering::SeqCst);

    let futs = (0..5).map(|_| {
        let c = client.clone();
        let url = format!("{base}/api/plugins/force-update");
        async move {
            c.post(url)
                .json(&json!({ "refresh": true }))
                .send()
                .await
                .unwrap()
                .json::<Value>()
                .await
                .unwrap()
        }
    });
    let results = futures_util::future::join_all(futs).await;
    for res in results {
        assert_eq!(res["state"], "up_to_date");
    }
    assert_eq!(hub.downloads.load(Ordering::SeqCst), 1, "同一插件并发触发强制更新必须去重为单次下载");

    let final_plugins: Value = client
        .get(format!("{base}/api/plugins"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(final_plugins["plugins"][0]["manifest"]["version"], "1.2.0");

    let _ = std::fs::remove_dir_all(&dir);
}
