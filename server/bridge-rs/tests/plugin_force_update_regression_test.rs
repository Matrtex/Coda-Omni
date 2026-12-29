// 插件强制更新评审回归测试：覆盖下载途中并发卸载/撤权/停用 TOCTOU、包版本高于目录声明拒装及目录切换前运行时/原生扩展停机同步。

use axum::extract::State;
use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum::routing::get;
use axum::Router;
use coda_bridge::routes::{create_router, BridgeState};
use coda_bridge::runtime::native_addon::current_target_candidates;
use coda_bridge::runtime::native_addon_pool::{active_native_worker_count, enter_native_worker};
use coda_bridge::runtime::zip_util::sha256_hex;
use serde_json::{json, Value};
use std::io::Write;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, RwLock};
use std::time::Duration;
use tokio::net::TcpListener;
use tokio::sync::Notify;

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

fn make_plugin_zip(id: &str, version: &str, title: &str, addon: Option<(&str, &[u8])>) -> (Vec<u8>, String) {
    let mut manifest = json!({
        "coda": 1,
        "id": id,
        "name": format!("回归插件-{id}"),
        "version": version,
        "main": "main.js",
        "sources": [{ "id": id, "name": format!("回归插件-{id}") }]
    });
    let mut files: Vec<(String, Vec<u8>)> = Vec::new();
    if let Some((rel, bytes)) = addon {
        let target_key = current_target_candidates()[0];
        manifest["permissions"] = json!(["native-addon"]);
        manifest["nativeAddons"] = json!({
            target_key: { "path": rel, "sha256": sha256_hex(bytes) }
        });
        files.push((rel.to_string(), bytes.to_vec()));
    }
    let js = format!(
        "module.exports.activate = coda => coda.sources.register({{ id: '{id}', capabilities: {{ 'recommendations@1': {{ async getRecommendations() {{ return {{ songs: [{{ id: 's1', title: '{title}', artists: ['回归'] }}] }}; }} }} }} }});"
    );
    files.push(("plugin.json".to_string(), manifest.to_string().into_bytes()));
    files.push(("main.js".to_string(), js.into_bytes()));
    let refs: Vec<(&str, &[u8])> = files.iter().map(|(k, v)| (k.as_str(), v.as_slice())).collect();
    let zip_bytes = build_zip(&refs);
    let sha = sha256_hex(&zip_bytes);
    (zip_bytes, sha)
}

struct GateHub {
    catalog: RwLock<Value>,
    pkg_bytes: RwLock<Vec<u8>>,
    hold_download: AtomicBool,
    download_started: Notify,
    release_download: Notify,
}

async fn start_gate_hub(initial_catalog: Value, initial_zip: Vec<u8>) -> (String, Arc<GateHub>) {
    let hub = Arc::new(GateHub {
        catalog: RwLock::new(initial_catalog),
        pkg_bytes: RwLock::new(initial_zip),
        hold_download: AtomicBool::new(false),
        download_started: Notify::new(),
        release_download: Notify::new(),
    });
    let app = Router::new()
        .route(
            "/catalog.json",
            get(|State(s): State<Arc<GateHub>>| async move {
                (StatusCode::OK, axum::Json(s.catalog.read().unwrap().clone()))
            }),
        )
        .route(
            "/pkg.codaplugin",
            get(|State(s): State<Arc<GateHub>>| async move {
                if s.hold_download.load(Ordering::Acquire) {
                    s.download_started.notify_waiters();
                    s.release_download.notified().await;
                }
                let bytes = s.pkg_bytes.read().unwrap().clone();
                (StatusCode::OK, bytes).into_response()
            }),
        )
        .with_state(hub.clone());
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { let _ = axum::serve(listener, app).await; });
    (base, hub)
}

#[tokio::test]
async fn concurrent_uninstall_during_download_never_resurrects_plugin() {
    let dir = std::env::temp_dir().join(format!("coda-toctou-uninst-{}", uuid::Uuid::new_v4()));
    let (zip_v1, sha_v1) = make_plugin_zip("race-uninst", "1.0.0", "旧版", None);
    let (zip_v2, sha_v2) = make_plugin_zip("race-uninst", "1.1.0", "新版", None);
    let (hub_base, hub) = start_gate_hub(
        json!({ "name": "目录", "plugins": [{ "id": "race-uninst", "version": "1.0.0", "url": "pkg.codaplugin", "sha256": sha_v1 }] }),
        zip_v1,
    )
    .await;

    let state = BridgeState::new(dir.clone()).unwrap();
    state.plugin_manager.allow_loopback_catalog_for_test();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { let _ = axum::serve(listener, create_router(state)).await; });
    let client = reqwest::Client::builder().no_proxy().build().unwrap();

    client.post(format!("{base}/api/bootstrap/config")).json(&json!({ "repoUrl": format!("{hub_base}/catalog.json") })).send().await.unwrap();
    client.post(format!("{base}/api/bootstrap/connect")).json(&json!({ "ids": ["race-uninst"] })).send().await.unwrap();

    // 切换目录至 v1.1.0 并在下载途中卡住，然后并发执行卸载
    *hub.pkg_bytes.write().unwrap() = zip_v2;
    *hub.catalog.write().unwrap() = json!({
        "name": "目录",
        "plugins": [{ "id": "race-uninst", "version": "1.1.0", "url": "pkg.codaplugin", "sha256": sha_v2 }]
    });
    hub.hold_download.store(true, Ordering::Release);

    let update_client = client.clone();
    let update_url = format!("{base}/api/plugins/force-update");
    let update_task = tokio::spawn(async move {
        update_client
            .post(update_url)
            .json(&json!({ "refresh": true }))
            .send()
            .await
            .unwrap()
            .json::<Value>()
            .await
            .unwrap()
    });

    tokio::time::timeout(Duration::from_secs(5), hub.download_started.notified())
        .await
        .expect("应已进入下载阶段");

    // 下载途中卸载插件
    let del_res = client
        .delete(format!("{base}/api/plugins/race-uninst"))
        .send()
        .await
        .unwrap();
    assert_eq!(del_res.status(), StatusCode::OK);

    // 放行下载完成：临界区复核发现已卸载，绝不可复活插件或遗留目录
    hub.release_download.notify_waiters();
    let status = update_task.await.unwrap();
    assert_ne!(status["state"], "failed");

    let list: Value = client.get(format!("{base}/api/plugins")).send().await.unwrap().json().await.unwrap();
    assert_eq!(list["plugins"].as_array().unwrap().len(), 0, "并发卸载后的插件绝不可被强制更新复活");
    assert!(!dir.join("plugins").join("race-uninst").exists(), "卸载后插件目录不应被重新创建");

    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn concurrent_revoke_and_disable_during_download_are_preserved_on_commit() {
    let dir = std::env::temp_dir().join(format!("coda-toctou-revoke-{}", uuid::Uuid::new_v4()));
    let addon_ext = if cfg!(windows) { "dll" } else if cfg!(target_os = "macos") { "dylib" } else { "so" };
    let addon_rel = format!("native/stub.{addon_ext}");

    let (zip_v1, sha_v1) = make_plugin_zip("race-revoke", "1.0.0", "旧版", Some((&addon_rel, b"bin-v1")));
    let (zip_v2, sha_v2) = make_plugin_zip("race-revoke", "1.1.0", "新版", Some((&addon_rel, b"bin-v2")));
    let (hub_base, hub) = start_gate_hub(
        json!({ "name": "目录", "plugins": [{ "id": "race-revoke", "version": "1.0.0", "url": "pkg.codaplugin", "sha256": sha_v1 }] }),
        zip_v1,
    )
    .await;

    let state = BridgeState::new(dir.clone()).unwrap();
    state.plugin_manager.allow_loopback_catalog_for_test();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { let _ = axum::serve(listener, create_router(state)).await; });
    let client = reqwest::Client::builder().no_proxy().build().unwrap();

    client.post(format!("{base}/api/bootstrap/config")).json(&json!({ "repoUrl": format!("{hub_base}/catalog.json") })).send().await.unwrap();
    client.post(format!("{base}/api/bootstrap/connect")).json(&json!({ "ids": ["race-revoke"] })).send().await.unwrap();
    let app_res: Value = client
        .patch(format!("{base}/api/plugins/race-revoke/native-addon"))
        .json(&json!({ "approved": true }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(app_res["plugin"]["nativeAddonApproved"], true);

    *hub.pkg_bytes.write().unwrap() = zip_v2;
    *hub.catalog.write().unwrap() = json!({
        "name": "目录",
        "plugins": [{ "id": "race-revoke", "version": "1.1.0", "url": "pkg.codaplugin", "sha256": sha_v2 }]
    });
    hub.hold_download.store(true, Ordering::Release);

    let update_client = client.clone();
    let update_url = format!("{base}/api/plugins/force-update");
    let update_task = tokio::spawn(async move {
        update_client
            .post(update_url)
            .json(&json!({ "refresh": true }))
            .send()
            .await
            .unwrap()
            .json::<Value>()
            .await
            .unwrap()
    });

    tokio::time::timeout(Duration::from_secs(5), hub.download_started.notified())
        .await
        .expect("应已进入下载阶段");

    // 下载途中用户撤销原生扩展授权并停用插件
    let rev_res: Value = client
        .patch(format!("{base}/api/plugins/race-revoke/native-addon"))
        .json(&json!({ "approved": false }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(rev_res["plugin"]["nativeAddonApproved"], false);
    let dis_res: Value = client
        .patch(format!("{base}/api/plugins/race-revoke/mode"))
        .json(&json!({ "mode": "disabled" }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(dis_res["plugin"]["mode"], "disabled");

    hub.release_download.notify_waiters();
    let status = update_task.await.unwrap();
    assert_eq!(status["state"], "up_to_date");

    let list: Value = client.get(format!("{base}/api/plugins")).send().await.unwrap().json().await.unwrap();
    let rec = &list["plugins"][0];
    assert_eq!(rec["manifest"]["version"], "1.1.0");
    assert_eq!(rec["nativeAddonApproved"], false, "下载途中被撤销的原生扩展授权绝不可在提交时重授");
    assert_eq!(rec["mode"], "disabled", "下载途中被停用的插件状态绝不可被覆盖恢复为启用");
    assert_eq!(rec["active"], false);

    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn package_version_higher_than_catalog_is_rejected_and_active_runtime_drains_before_swap() {
    let dir = std::env::temp_dir().join(format!("coda-strict-ver-drain-{}", uuid::Uuid::new_v4()));
    let (zip_v1, sha_v1) = make_plugin_zip("strict-sync", "1.0.0", "旧版曲目", None);
    let (zip_mismatch_high, sha_high) = make_plugin_zip("strict-sync", "1.9.0", "越级包", None);
    let (zip_v2, sha_v2) = make_plugin_zip("strict-sync", "1.2.0", "精确新版", None);
    let (hub_base, hub) = start_gate_hub(
        json!({ "name": "目录", "plugins": [{ "id": "strict-sync", "version": "1.0.0", "url": "pkg.codaplugin", "sha256": sha_v1 }] }),
        zip_v1,
    )
    .await;

    let state = BridgeState::new(dir.clone()).unwrap();
    state.plugin_manager.allow_loopback_catalog_for_test();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { let _ = axum::serve(listener, create_router(state)).await; });
    let client = reqwest::Client::builder().no_proxy().build().unwrap();

    client.post(format!("{base}/api/bootstrap/config")).json(&json!({ "repoUrl": format!("{hub_base}/catalog.json") })).send().await.unwrap();
    client.post(format!("{base}/api/bootstrap/connect")).json(&json!({ "ids": ["strict-sync"] })).send().await.unwrap();

    // 1. 包内版本 (1.9.0) 高于目录声明版本 (1.2.0)：双向严格相等必须拒装，保留 v1.0.0
    *hub.pkg_bytes.write().unwrap() = zip_mismatch_high;
    *hub.catalog.write().unwrap() = json!({
        "name": "目录",
        "plugins": [{ "id": "strict-sync", "version": "1.2.0", "url": "pkg.codaplugin", "sha256": sha_high }]
    });
    let rej: Value = client
        .post(format!("{base}/api/plugins/force-update"))
        .json(&json!({ "refresh": true }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(rej["state"], "failed");
    assert!(rej["items"][0]["error"].as_str().unwrap_or("").contains("不一致"));
    let list_after_rej: Value = client.get(format!("{base}/api/plugins")).send().await.unwrap().json().await.unwrap();
    assert_eq!(list_after_rej["plugins"][0]["manifest"]["version"], "1.0.0");

    // 2. 替换前存在活跃 JS Actor 与原生扩展 worker 租约：切换前必须收到停机信号并排空至 0
    let rec_v1: Value = client.get(format!("{base}/api/recommend?pluginId=strict-sync")).send().await.unwrap().json().await.unwrap();
    assert_eq!(rec_v1["tracks"][0]["title"], "旧版曲目");

    let worker_permit = enter_native_worker("strict-sync").expect("登记活跃原生扩展 worker");
    assert_eq!(active_native_worker_count("strict-sync"), 1);
    let saw_cancel = Arc::new(AtomicBool::new(false));
    let saw_cancel_bg = saw_cancel.clone();
    let worker_task = tokio::spawn(async move {
        let permit = worker_permit;
        for _ in 0..200 {
            if permit.is_cancelled() {
                saw_cancel_bg.store(true, Ordering::Release);
                break;
            }
            tokio::time::sleep(Duration::from_millis(15)).await;
        }
        drop(permit);
    });

    *hub.pkg_bytes.write().unwrap() = zip_v2;
    *hub.catalog.write().unwrap() = json!({
        "name": "目录",
        "plugins": [{ "id": "strict-sync", "version": "1.2.0", "url": "pkg.codaplugin", "sha256": sha_v2 }]
    });
    let ok_res: Value = client
        .post(format!("{base}/api/plugins/force-update"))
        .json(&json!({ "refresh": true }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    worker_task.await.unwrap();
    assert_eq!(ok_res["state"], "up_to_date");
    assert!(saw_cancel.load(Ordering::Acquire), "目录切换前活跃原生扩展 worker 必须收到停机信号并释放");
    assert_eq!(active_native_worker_count("strict-sync"), 0);

    let rec_v2: Value = client.get(format!("{base}/api/recommend?pluginId=strict-sync")).send().await.unwrap().json().await.unwrap();
    assert_eq!(rec_v2["tracks"][0]["title"], "精确新版");

    let _ = std::fs::remove_dir_all(&dir);
}
