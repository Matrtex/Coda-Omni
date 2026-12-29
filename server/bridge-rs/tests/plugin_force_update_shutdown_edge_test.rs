// Rust Bridge 停机超时重试、回滚失败隔离与未回收原生子进程回归测试：使用同步信号固定旧调用运行态，验证目录与状态零损坏。

use axum::extract::State;
use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum::routing::get;
use axum::Router;
use coda_bridge::domain::models::PluginEnableMode;
use coda_bridge::routes::{create_router, BridgeState};
use coda_bridge::runtime::native_addon_pool::{
    active_native_worker_count, enter_native_worker, plugin_quarantine_reason,
};
use coda_bridge::runtime::zip_util::sha256_hex;
use serde_json::{json, Value};
use std::io::Write;
use std::sync::atomic::{AtomicBool, Ordering};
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

fn make_zip(id: &str, version: &str, js: &str) -> (Vec<u8>, String) {
    let manifest = json!({
        "coda": 1, "id": id, "name": format!("边界插件-{id}"), "version": version, "main": "main.js",
        "sources": [{ "id": id, "name": format!("边界插件-{id}") }]
    });
    let bytes = build_zip(&[
        ("plugin.json", manifest.to_string().as_bytes()),
        ("main.js", js.as_bytes()),
    ]);
    let sha = sha256_hex(&bytes);
    (bytes, sha)
}

struct MockHub {
    catalog: RwLock<Value>,
    pkg: RwLock<Vec<u8>>,
}

async fn start_hub(catalog: Value, pkg: Vec<u8>) -> (String, Arc<MockHub>) {
    let hub = Arc::new(MockHub { catalog: RwLock::new(catalog), pkg: RwLock::new(pkg) });
    let app = Router::new()
        .route("/catalog.json", get(|State(s): State<Arc<MockHub>>| async move {
            (StatusCode::OK, axum::Json(s.catalog.read().unwrap().clone()))
        }))
        .route("/pkg.codaplugin", get(|State(s): State<Arc<MockHub>>| async move {
            (StatusCode::OK, s.pkg.read().unwrap().clone()).into_response()
        }))
        .with_state(hub.clone());
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { let _ = axum::serve(listener, app).await; });
    (base, hub)
}

#[tokio::test]
async fn pinned_in_flight_actor_blocks_retry_updates_disable_uninstall_and_restart_until_exit() {
    let dir = std::env::temp_dir().join(format!("coda-pinned-actor-{}", uuid::Uuid::new_v4()));
    let js_v1 = r#"module.exports.activate = coda => coda.sources.register({
        id: 'pinned-actor',
        capabilities: {
            'recommendations@1': { async getRecommendations() { return { songs: [{ id: '1', title: '旧版内容', artists: ['测'] }] }; } },
            'auth@1': {
                async getProfile() {
                    coda.log.info('__CALL_ENTERED__');
                    while (true) {
                        try {
                            const r = JSON.parse(__host_sync('read_module', JSON.stringify({ path: 'release.flag' })));
                            if (r && r.ok && r.ok.code === 'GO') break;
                        } catch (_) {}
                        await new Promise(r => setTimeout(r, 20));
                    }
                    return { nickname: 'released' };
                }
            }
        }
    });"#;
    let js_v2 = r#"module.exports.activate = coda => coda.sources.register({
        id: 'pinned-actor',
        capabilities: { 'recommendations@1': { async getRecommendations() { return { songs: [{ id: '2', title: '新版内容', artists: ['测'] }] }; } } }
    });"#;
    let (zip_v1, sha_v1) = make_zip("pinned-actor", "1.0.0", js_v1);
    let (zip_v2, sha_v2) = make_zip("pinned-actor", "1.2.0", js_v2);
    let (hub_base, hub) = start_hub(
        json!({ "name": "目录", "plugins": [{ "id": "pinned-actor", "version": "1.0.0", "url": "pkg.codaplugin", "sha256": sha_v1 }] }),
        zip_v1,
    )
    .await;

    let state = BridgeState::new(dir.clone()).unwrap();
    state.plugin_manager.allow_loopback_catalog_for_test();
    state.plugin_manager.set_shutdown_timeout_for_test(Duration::from_millis(160));
    let st = state.clone();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { let _ = axum::serve(listener, create_router(state)).await; });
    let client = reqwest::Client::builder().no_proxy().build().unwrap();

    client.post(format!("{base}/api/bootstrap/config")).json(&json!({ "repoUrl": format!("{hub_base}/catalog.json") })).send().await.unwrap();
    client.post(format!("{base}/api/bootstrap/connect")).json(&json!({ "ids": ["pinned-actor"] })).send().await.unwrap();

    // 1. 发起真实 JS Actor 独占调用并通过日志同步信号确认已进入运行态
    let st_bg = st.clone();
    let busy_call = tokio::spawn(async move {
        st_bg.plugin_manager.invoke_capability("pinned-actor", "auth@1", "getProfile", &[]).await
    });
    let mut entered = false;
    for _ in 0..100 {
        if st.plugin_manager.get_logs(Some("pinned-actor")).iter().any(|l| l.message.contains("__CALL_ENTERED__")) {
            entered = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(15)).await;
    }
    assert!(entered, "应收到旧调用进入同步信号");
    let live_actor = st.plugin_manager.active_actor_handle_for_test("pinned-actor").await.expect("应存在真实 Actor");
    assert!(!live_actor.is_exited());

    let swap_called = Arc::new(AtomicBool::new(false));
    let swap_called_c = swap_called.clone();
    st.plugin_manager.set_before_swap_hook_for_test(Some(Arc::new(move |_| {
        swap_called_c.store(true, Ordering::Release);
    })));

    // 2. 切换目录至 v1.2.0 并连续触发第 1 次、第 2 次更新：旧 Actor 仍未退出，两次均必须 fail-closed 保留旧目录与旧内容
    *hub.pkg.write().unwrap() = zip_v2;
    *hub.catalog.write().unwrap() = json!({
        "name": "目录",
        "plugins": [{ "id": "pinned-actor", "version": "1.2.0", "url": "pkg.codaplugin", "sha256": sha_v2 }]
    });
    for round in 1..=2 {
        let res: Value = client
            .post(format!("{base}/api/plugins/force-update"))
            .json(&json!({ "refresh": true }))
            .send().await.unwrap().json().await.unwrap();
        assert_eq!(res["state"], "failed", "第 {round} 次更新在旧 Actor 未退出时必须失败");
        assert!(!swap_called.load(Ordering::Acquire), "第 {round} 次更新绝不可切换目录");
        let disk_manifest: Value = serde_json::from_str(&std::fs::read_to_string(dir.join("plugins/pinned-actor/plugin.json")).unwrap()).unwrap();
        assert_eq!(disk_manifest["version"], "1.0.0", "第 {round} 次更新后磁盘仍必须保留 v1.0.0");
        assert!(std::fs::read_to_string(dir.join("plugins/pinned-actor/main.js")).unwrap().contains("旧版内容"));
        assert_eq!(st.plugin_manager.active_actor_count_for_test("pinned-actor"), 1, "未退出旧 Actor 必须持续保留在追踪表中");
    }

    // 3. 旧 Actor 未退出前：停用、卸载、重启均必须传递错误，不删目录、不改写注册表
    assert!(st.plugin_manager.set_plugin_mode("pinned-actor", PluginEnableMode::Disabled).await.is_err());
    assert!(st.plugin_manager.set_plugin_mode("pinned-actor", PluginEnableMode::Enabled).await.is_err());
    let del_resp = client.delete(format!("{base}/api/plugins/pinned-actor")).send().await.unwrap();
    assert_eq!(del_resp.status(), StatusCode::CONFLICT, "停机超时期间卸载必须返回冲突错误而非吞错");
    assert!(dir.join("plugins/pinned-actor/plugin.json").exists(), "卸载失败不得删除插件目录");
    assert_eq!(st.plugin_manager.list_plugins().len(), 1, "卸载失败不得移除已安装元数据");

    // 4. 释放同步信号：等待旧 Actor 确认退出后，第 3 次更新顺利切换并生效 v1.2.0
    std::fs::write(dir.join("plugins/pinned-actor/release.flag"), "GO").unwrap();
    assert!(busy_call.await.unwrap().is_ok());
    for _ in 0..80 {
        if live_actor.is_exited() && st.plugin_manager.active_actor_count_for_test("pinned-actor") == 0 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(15)).await;
    }
    assert!(live_actor.is_exited());
    assert_eq!(st.plugin_manager.active_actor_count_for_test("pinned-actor"), 0);

    let res3: Value = client
        .post(format!("{base}/api/plugins/force-update"))
        .json(&json!({ "refresh": true }))
        .send().await.unwrap().json().await.unwrap();
    assert_eq!(res3["state"], "up_to_date");
    assert!(swap_called.load(Ordering::Acquire));
    let rec: Value = client.get(format!("{base}/api/recommend?pluginId=pinned-actor")).send().await.unwrap().json().await.unwrap();
    assert_eq!(rec["tracks"][0]["title"], "新版内容");

    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn rollback_failure_preserves_backup_blocks_ingress_and_skips_old_metadata_rewrite() {
    let dir = std::env::temp_dir().join(format!("coda-rb-fail-{}", uuid::Uuid::new_v4()));
    let js_v1 = r#"module.exports.activate = coda => coda.sources.register({
        id: 'rb-fail',
        capabilities: { 'recommendations@1': { async getRecommendations() { return { songs: [{ id: '1', title: '旧版', artists: ['测'] }] }; } } }
    });"#;
    let js_v2_broken = "module.exports.activate = () => { throw new Error('v2 故意激活失败'); };";
    let (zip_v1, sha_v1) = make_zip("rb-fail", "1.0.0", js_v1);
    let (zip_v2, sha_v2) = make_zip("rb-fail", "1.2.0", js_v2_broken);
    let (hub_base, hub) = start_hub(
        json!({ "name": "目录", "plugins": [{ "id": "rb-fail", "version": "1.0.0", "url": "pkg.codaplugin", "sha256": sha_v1 }] }),
        zip_v1,
    )
    .await;

    let state = BridgeState::new(dir.clone()).unwrap();
    state.plugin_manager.allow_loopback_catalog_for_test();
    let st = state.clone();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { let _ = axum::serve(listener, create_router(state)).await; });
    let client = reqwest::Client::builder().no_proxy().build().unwrap();

    client.post(format!("{base}/api/bootstrap/config")).json(&json!({ "repoUrl": format!("{hub_base}/catalog.json") })).send().await.unwrap();
    client.post(format!("{base}/api/bootstrap/connect")).json(&json!({ "ids": ["rb-fail"] })).send().await.unwrap();

    let reg_before: Value = serde_json::from_str(&std::fs::read_to_string(dir.join("plugins-registry.json")).unwrap()).unwrap();
    let old_sha_in_reg = reg_before["plugins"][0]["sha256"].as_str().unwrap().to_string();

    // 注入回滚目录恢复失败
    st.plugin_manager.set_rollback_hook_for_test(Some(Arc::new(|_target, _backup| {
        Err("模拟备份目录恢复失败（磁盘锁死）".to_string())
    })));
    *hub.pkg.write().unwrap() = zip_v2;
    *hub.catalog.write().unwrap() = json!({
        "name": "目录",
        "plugins": [{ "id": "rb-fail", "version": "1.2.0", "url": "pkg.codaplugin", "sha256": sha_v2 }]
    });

    let res: Value = client
        .post(format!("{base}/api/plugins/force-update"))
        .json(&json!({ "refresh": true }))
        .send().await.unwrap().json().await.unwrap();
    assert_eq!(res["state"], "failed");
    assert!(res["items"][0]["error"].as_str().unwrap_or("").contains("恢复旧版备份目录失败"));

    // 1. 备份目录必须完好保留在磁盘，且内容为旧版 v1.0.0
    let backup_dir = std::fs::read_dir(dir.join("plugins"))
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .find(|p| p.file_name().unwrap().to_string_lossy().starts_with(".backup-rb-fail-"))
        .expect("回滚失败时必须保留 .backup 目录");
    let backup_manifest: Value = serde_json::from_str(&std::fs::read_to_string(backup_dir.join("plugin.json")).unwrap()).unwrap();
    assert_eq!(backup_manifest["version"], "1.0.0");

    // 2. 不得回写旧元数据（注册表 sha256 不应被伪装恢复成旧版）
    let reg_after: Value = serde_json::from_str(&std::fs::read_to_string(dir.join("plugins-registry.json")).unwrap()).unwrap();
    assert_ne!(reg_after["plugins"][0]["sha256"].as_str().unwrap(), old_sha_in_reg);

    // 3. 隔离守卫必须生效：禁止新任务进入与重启
    assert!(plugin_quarantine_reason("rb-fail").is_some(), "回滚失败必须进入隔离保护态");
    assert!(st.plugin_manager.set_plugin_mode("rb-fail", PluginEnableMode::Enabled).await.is_err());
    assert!(enter_native_worker("rb-fail").is_err());

    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn unreaped_native_worker_retains_count_and_aborts_force_update() {
    let dir = std::env::temp_dir().join(format!("coda-unreaped-{}", uuid::Uuid::new_v4()));
    let js_v1 = r#"module.exports.activate = coda => coda.sources.register({
        id: 'unreaped-plug',
        capabilities: { 'recommendations@1': { async getRecommendations() { return { songs: [{ id: '1', title: '旧版', artists: ['测'] }] }; } } }
    });"#;
    let (zip_v1, sha_v1) = make_zip("unreaped-plug", "1.0.0", js_v1);
    let (zip_v2, sha_v2) = make_zip("unreaped-plug", "1.2.0", js_v1);
    let (hub_base, hub) = start_hub(
        json!({ "name": "目录", "plugins": [{ "id": "unreaped-plug", "version": "1.0.0", "url": "pkg.codaplugin", "sha256": sha_v1 }] }),
        zip_v1,
    )
    .await;

    let state = BridgeState::new(dir.clone()).unwrap();
    state.plugin_manager.allow_loopback_catalog_for_test();
    let st = state.clone();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { let _ = axum::serve(listener, create_router(state)).await; });
    let client = reqwest::Client::builder().no_proxy().build().unwrap();

    client.post(format!("{base}/api/bootstrap/config")).json(&json!({ "repoUrl": format!("{hub_base}/catalog.json") })).send().await.unwrap();
    client.post(format!("{base}/api/bootstrap/connect")).json(&json!({ "ids": ["unreaped-plug"] })).send().await.unwrap();

    let swap_called = Arc::new(AtomicBool::new(false));
    let swap_called_c = swap_called.clone();
    st.plugin_manager.set_before_swap_hook_for_test(Some(Arc::new(move |_| {
        swap_called_c.store(true, Ordering::Release);
    })));

    // 模拟子进程 kill/wait 未确认回收：计数不得注销，且新任务与目录切换均 fail-closed 中止
    let permit = enter_native_worker("unreaped-plug").expect("登记原生 worker");
    permit.mark_unreaped("模拟 wait() 返回 ECHILD 未知状态".to_string());
    assert_eq!(active_native_worker_count("unreaped-plug"), 1, "未确认回收时绝不可注销任务计数");
    assert!(enter_native_worker("unreaped-plug").is_err(), "存在未回收子进程时禁止进入新任务");

    *hub.pkg.write().unwrap() = zip_v2;
    *hub.catalog.write().unwrap() = json!({
        "name": "目录",
        "plugins": [{ "id": "unreaped-plug", "version": "1.2.0", "url": "pkg.codaplugin", "sha256": sha_v2 }]
    });
    let res: Value = client
        .post(format!("{base}/api/plugins/force-update"))
        .json(&json!({ "refresh": true }))
        .send().await.unwrap().json().await.unwrap();
    assert_eq!(res["state"], "failed");
    assert!(res["items"][0]["error"].as_str().unwrap_or("").contains("回收"));
    assert!(!swap_called.load(Ordering::Acquire), "子进程回收状态未知时绝不可切换目录");
    let disk_manifest: Value = serde_json::from_str(&std::fs::read_to_string(dir.join("plugins/unreaped-plug/plugin.json")).unwrap()).unwrap();
    assert_eq!(disk_manifest["version"], "1.0.0");

    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn rollback_failure_persists_recovery_across_restart_keeps_backup_and_recovers_when_unblocked() {
    let dir = std::env::temp_dir().join(format!("coda-rb-restart-{}", uuid::Uuid::new_v4()));
    let js_v1 = r#"module.exports.activate = coda => coda.sources.register({
        id: 'rb-restart',
        capabilities: { 'recommendations@1': { async getRecommendations() { return { songs: [{ id: '1', title: '重启恢复旧版', artists: ['测'] }] }; } } }
    });"#;
    let js_v2_broken = "module.exports.activate = () => { throw new Error('v2 激活失败'); };";
    let (zip_v1, sha_v1) = make_zip("rb-restart", "1.0.0", js_v1);
    let (zip_v2, sha_v2) = make_zip("rb-restart", "1.2.0", js_v2_broken);
    let (hub_base, hub) = start_hub(
        json!({ "name": "目录", "plugins": [{ "id": "rb-restart", "version": "1.0.0", "url": "pkg.codaplugin", "sha256": sha_v1 }] }),
        zip_v1,
    )
    .await;

    let state1 = BridgeState::new(dir.clone()).unwrap();
    state1.plugin_manager.allow_loopback_catalog_for_test();
    let st1 = state1.clone();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let srv = tokio::spawn(async move { let _ = axum::serve(listener, create_router(state1)).await; });
    let client = reqwest::Client::builder().no_proxy().build().unwrap();

    client.post(format!("{base}/api/bootstrap/config")).json(&json!({ "repoUrl": format!("{hub_base}/catalog.json") })).send().await.unwrap();
    client.post(format!("{base}/api/bootstrap/connect")).json(&json!({ "ids": ["rb-restart"] })).send().await.unwrap();

    // 注入回滚目录恢复失败
    st1.plugin_manager.set_rollback_hook_for_test(Some(Arc::new(|_, _| Err("磁盘仍锁死".to_string()))));
    *hub.pkg.write().unwrap() = zip_v2;
    *hub.catalog.write().unwrap() = json!({
        "name": "目录",
        "plugins": [{ "id": "rb-restart", "version": "1.2.0", "url": "pkg.codaplugin", "sha256": sha_v2 }]
    });
    let res: Value = client.post(format!("{base}/api/plugins/force-update")).json(&json!({ "refresh": true })).send().await.unwrap().json().await.unwrap();
    assert_eq!(res["state"], "failed");
    srv.abort();
    drop(st1);

    // 验证待恢复条目已落盘至 plugins-registry.json
    let reg_after_fail: Value = serde_json::from_str(&std::fs::read_to_string(dir.join("plugins-registry.json")).unwrap()).unwrap();
    assert_eq!(reg_after_fail["pendingRecoveries"].as_array().unwrap().len(), 1);

    // 模拟第 1 次重启（磁盘仍恢复失败）：绝不可删除唯一旧版备份，且重启后继续保持隔离态
    let state2 = BridgeState::new(dir.clone()).unwrap();
    state2.plugin_manager.set_rollback_hook_for_test(Some(Arc::new(|_, _| Err("重启时磁盘仍锁死".to_string()))));
    state2.plugin_manager.initialize().await;
    let backup_still_there = std::fs::read_dir(dir.join("plugins"))
        .unwrap()
        .flatten()
        .any(|e| e.file_name().to_string_lossy().starts_with(".backup-rb-restart-"));
    assert!(backup_still_there, "重启清理绝不可删除待恢复的唯一旧版备份");
    assert!(plugin_quarantine_reason("rb-restart").is_some(), "恢复未成功前重启后必须继续隔离");
    assert!(state2.plugin_manager.set_plugin_mode("rb-restart", PluginEnableMode::Enabled).await.is_err());
    drop(state2);

    // 模拟第 2 次重启（锁解除）：启动阶段自动将备份恢复回目标目录、清除隔离并正常加载旧版 v1.0.0
    let state3 = BridgeState::new(dir.clone()).unwrap();
    state3.plugin_manager.initialize().await;
    assert!(plugin_quarantine_reason("rb-restart").is_none(), "自动恢复成功后应解除隔离");
    let reg_recovered: Value = serde_json::from_str(&std::fs::read_to_string(dir.join("plugins-registry.json")).unwrap()).unwrap();
    assert!(reg_recovered.get("pendingRecoveries").is_none() || reg_recovered["pendingRecoveries"].as_array().unwrap().is_empty());
    let disk_manifest: Value = serde_json::from_str(&std::fs::read_to_string(dir.join("plugins/rb-restart/plugin.json")).unwrap()).unwrap();
    assert_eq!(disk_manifest["version"], "1.0.0");
    let rec = state3.plugin_manager.invoke_capability("rb-restart", "recommendations@1", "getRecommendations", &[]).await.unwrap();
    assert_eq!(rec["songs"][0]["title"], "重启恢复旧版");

    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn registry_write_failure_uninstall_delete_failure_and_old_reload_failure_propagate_errors() {
    let dir = std::env::temp_dir().join(format!("coda-io-err-{}", uuid::Uuid::new_v4()));
    let js_v1 = r#"module.exports.activate = coda => coda.sources.register({
        id: 'io-err-plug',
        capabilities: { 'recommendations@1': { async getRecommendations() { return { songs: [{ id: '1', title: '旧版', artists: ['测'] }] }; } } }
    });"#;
    let js_v2_broken = "module.exports.activate = () => { throw new Error('v2 故意失败'); };";
    let (zip_v1, sha_v1) = make_zip("io-err-plug", "1.0.0", js_v1);
    let (zip_v2, sha_v2) = make_zip("io-err-plug", "1.2.0", js_v2_broken);
    let (hub_base, hub) = start_hub(
        json!({ "name": "目录", "plugins": [{ "id": "io-err-plug", "version": "1.0.0", "url": "pkg.codaplugin", "sha256": sha_v1 }] }),
        zip_v1,
    )
    .await;

    let state = BridgeState::new(dir.clone()).unwrap();
    state.plugin_manager.allow_loopback_catalog_for_test();
    let st = state.clone();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { let _ = axum::serve(listener, create_router(state)).await; });
    let client = reqwest::Client::builder().no_proxy().build().unwrap();

    client.post(format!("{base}/api/bootstrap/config")).json(&json!({ "repoUrl": format!("{hub_base}/catalog.json") })).send().await.unwrap();
    client.post(format!("{base}/api/bootstrap/connect")).json(&json!({ "ids": ["io-err-plug"] })).send().await.unwrap();

    // 1. 注册表写盘拒写：将 plugins-registry.json 替换为目录使原子 rename 必败，set_plugin_mode 必须返回 Err 且内存状态不被篡改
    let reg_path = dir.join("plugins-registry.json");
    let reg_backup = std::fs::read(&reg_path).unwrap();
    std::fs::remove_file(&reg_path).unwrap();
    std::fs::create_dir(&reg_path).unwrap();
    let write_err = st.plugin_manager.set_plugin_mode("io-err-plug", PluginEnableMode::Disabled).await;
    assert!(write_err.is_err(), "注册表落盘失败绝不可吞错误报成功");
    assert_eq!(st.plugin_manager.list_plugins()[0].mode, PluginEnableMode::Enabled, "写盘失败不得污染内存状态");
    std::fs::remove_dir(&reg_path).unwrap();
    std::fs::write(&reg_path, &reg_backup).unwrap();

    // 2. 回滚后旧版重载失败必须显式传递错误（不能假装回滚成功恢复可用）
    st.plugin_manager.set_rollback_hook_for_test(Some(Arc::new(|target, backup| {
        coda_bridge::runtime::zip_util::rollback_backup_dir(target, backup)?;
        // 破坏刚恢复的旧版 main.js，模拟旧版重载失败
        std::fs::write(target.join("main.js"), "module.exports.activate = () => { throw new Error('旧版也无法激活'); };")
            .map_err(|e| e.to_string())
    })));
    *hub.pkg.write().unwrap() = zip_v2;
    *hub.catalog.write().unwrap() = json!({
        "name": "目录",
        "plugins": [{ "id": "io-err-plug", "version": "1.2.0", "url": "pkg.codaplugin", "sha256": sha_v2 }]
    });
    let rb_reload_res: Value = client.post(format!("{base}/api/plugins/force-update")).json(&json!({ "refresh": true })).send().await.unwrap().json().await.unwrap();
    assert_eq!(rb_reload_res["state"], "failed");
    assert!(
        rb_reload_res["items"][0]["error"].as_str().unwrap_or("").contains("旧版重载失败"),
        "回滚后旧版重载失败必须显式传递错误: {rb_reload_res}"
    );
    st.plugin_manager.set_rollback_hook_for_test(None);

    // 3. 卸载时目录删除失败与注册表拒写均不得误报成功
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        let held = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .share_mode(0)
            .open(dir.join("plugins/io-err-plug/main.js"))
            .unwrap();
        let del_err = st.plugin_manager.uninstall_plugin("io-err-plug").await;
        assert!(del_err.is_err(), "卸载删除插件目录失败必须返回 Err");
        assert_eq!(st.plugin_manager.list_plugins().len(), 1, "目录删除失败不得移除内存记录");
        drop(held);
    }
    std::fs::remove_file(&reg_path).unwrap();
    std::fs::create_dir(&reg_path).unwrap();
    let uninst_reg_err = st.plugin_manager.uninstall_plugin("io-err-plug").await;
    assert!(uninst_reg_err.is_err(), "卸载提交注册表写盘失败必须返回 Err");
    assert_eq!(st.plugin_manager.list_plugins().len(), 1, "卸载写盘失败不得误删内存记录");
    std::fs::remove_dir(&reg_path).unwrap();
    std::fs::write(&reg_path, &reg_backup).unwrap();
    st.plugin_manager.uninstall_plugin("io-err-plug").await.unwrap();
    assert!(st.plugin_manager.list_plugins().is_empty());

    let _ = std::fs::remove_dir_all(&dir);
}
