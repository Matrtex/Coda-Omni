// Rust Bridge 切换前 WAL 持久化、待恢复期间禁止覆盖、目录已恢复待提交注册表阶段与相近 plugin_id 备份归属独立重启回归测试。

use axum::extract::State;
use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum::routing::get;
use axum::Router;
use coda_bridge::domain::models::PluginEnableMode;
use coda_bridge::routes::{create_router, BridgeState};
use coda_bridge::runtime::native_addon_pool::{clear_plugin_quarantine, plugin_quarantine_reason};
use coda_bridge::runtime::zip_util::{rollback_backup_dir, sha256_hex};
use serde_json::{json, Value};
use std::io::Write;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, RwLock};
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
        "coda": 1, "id": id, "name": format!("WAL插件-{id}"), "version": version, "main": "main.js",
        "sources": [{ "id": id, "name": format!("WAL插件-{id}") }]
    });
    let bytes = build_zip(&[
        ("plugin.json", manifest.to_string().as_bytes()),
        ("main.js", js.as_bytes()),
    ]);
    let sha = sha256_hex(&bytes);
    (bytes, sha)
}

struct MultiHub {
    catalog: RwLock<Value>,
    pkgs: RwLock<std::collections::HashMap<String, Vec<u8>>>,
}

async fn start_multi_hub(
    catalog: Value,
    pkgs: std::collections::HashMap<String, Vec<u8>>,
) -> (String, Arc<MultiHub>) {
    let hub = Arc::new(MultiHub {
        catalog: RwLock::new(catalog),
        pkgs: RwLock::new(pkgs),
    });
    let app = Router::new()
        .route(
            "/catalog.json",
            get(|State(s): State<Arc<MultiHub>>| async move {
                (StatusCode::OK, axum::Json(s.catalog.read().unwrap().clone()))
            }),
        )
        .route(
            "/pkg/{id}",
            get(
                |State(s): State<Arc<MultiHub>>, axum::extract::Path(id): axum::extract::Path<String>| async move {
                    let bytes = s.pkgs.read().unwrap().get(&id).cloned().unwrap_or_default();
                    (StatusCode::OK, bytes).into_response()
                },
            ),
        )
        .with_state(hub.clone());
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { let _ = axum::serve(listener, app).await; });
    (base, hub)
}

#[tokio::test]
async fn pre_swap_wal_write_failure_aborts_rename_and_pending_recovery_blocks_manual_overwrite() {
    let dir = std::env::temp_dir().join(format!("coda-wal-pre-{}", uuid::Uuid::new_v4()));
    let js_v1 = r#"module.exports.activate = coda => coda.sources.register({
        id: 'wal-pre',
        capabilities: { 'recommendations@1': { async getRecommendations() { return { songs: [{ id: '1', title: '旧版WAL', artists: ['测'] }] }; } } }
    });"#;
    let js_v2_ok = r#"module.exports.activate = coda => coda.sources.register({
        id: 'wal-pre',
        capabilities: { 'recommendations@1': { async getRecommendations() { return { songs: [{ id: '2', title: '新版WAL', artists: ['测'] }] }; } } }
    });"#;
    let js_v2_bad = "module.exports.activate = () => { throw new Error('v2 故意失败'); };";
    let (zip_v1, sha_v1) = make_zip("wal-pre", "1.0.0", js_v1);
    let (zip_v2_ok, sha_v2_ok) = make_zip("wal-pre", "1.2.0", js_v2_ok);
    let (zip_v2_bad, sha_v2_bad) = make_zip("wal-pre", "1.2.0", js_v2_bad);

    let mut map = std::collections::HashMap::new();
    map.insert("wal-pre".to_string(), zip_v1);
    let (hub_base, hub) = start_multi_hub(
        json!({ "name": "目录", "plugins": [{ "id": "wal-pre", "version": "1.0.0", "url": "pkg/wal-pre", "sha256": sha_v1 }] }),
        map,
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
    client.post(format!("{base}/api/bootstrap/connect")).json(&json!({ "ids": ["wal-pre"] })).send().await.unwrap();

    // 1. 切换前待恢复记录拒写：绝不可执行目录改名，磁盘保持 v1.0.0 且零残留备份
    let swap_called = Arc::new(AtomicBool::new(false));
    let swap_called_c = swap_called.clone();
    st.plugin_manager.set_before_swap_hook_for_test(Some(Arc::new(move |_| {
        swap_called_c.store(true, Ordering::Release);
    })));
    let reg_path = dir.join("plugins-registry.json");
    let reg_backup = std::fs::read(&reg_path).unwrap();
    std::fs::remove_file(&reg_path).unwrap();
    std::fs::create_dir(&reg_path).unwrap();

    hub.pkgs.write().unwrap().insert("wal-pre".to_string(), zip_v2_ok.clone());
    *hub.catalog.write().unwrap() = json!({
        "name": "目录",
        "plugins": [{ "id": "wal-pre", "version": "1.2.0", "url": "pkg/wal-pre", "sha256": sha_v2_ok }]
    });
    let pre_fail: Value = client.post(format!("{base}/api/plugins/force-update")).json(&json!({ "refresh": true })).send().await.unwrap().json().await.unwrap();
    assert_eq!(pre_fail["state"], "failed");
    assert!(pre_fail["items"][0]["error"].as_str().unwrap_or("").contains("持久化待恢复记录失败"));
    assert!(!swap_called.load(Ordering::Acquire), "切换前写待恢复记录失败绝不可执行目录改名");
    let disk_m: Value = serde_json::from_str(&std::fs::read_to_string(dir.join("plugins/wal-pre/plugin.json")).unwrap()).unwrap();
    assert_eq!(disk_m["version"], "1.0.0");

    // 恢复注册表并制造回滚失败进入待恢复态
    std::fs::remove_dir(&reg_path).unwrap();
    std::fs::write(&reg_path, &reg_backup).unwrap();
    st.plugin_manager.set_rollback_hook_for_test(Some(Arc::new(|_, _| Err("模拟回滚锁死".to_string()))));
    hub.pkgs.write().unwrap().insert("wal-pre".to_string(), zip_v2_bad);
    *hub.catalog.write().unwrap() = json!({
        "name": "目录",
        "plugins": [{ "id": "wal-pre", "version": "1.2.0", "url": "pkg/wal-pre", "sha256": sha_v2_bad }]
    });
    let rb_fail: Value = client.post(format!("{base}/api/plugins/force-update")).json(&json!({ "refresh": true })).send().await.unwrap().json().await.unwrap();
    assert_eq!(rb_fail["state"], "failed");

    // 2. 待恢复期间禁止普通手动覆盖安装（防止重启后把用户手动装入的修复版回滚覆盖掉）
    let manual_err = st.plugin_manager.install_from_zip(&zip_v2_ok, Some(&sha_v2_ok)).await;
    assert!(manual_err.is_err(), "待恢复期间必须拒绝普通安装覆盖");
    assert!(manual_err.unwrap_err().contains("待恢复"));

    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn backup_restored_but_registry_write_failed_recovers_on_independent_restart() {
    let dir = std::env::temp_dir().join(format!("coda-wal-stage2-{}", uuid::Uuid::new_v4()));
    let js_v1 = r#"module.exports.activate = coda => coda.sources.register({
        id: 'wal-stage2',
        capabilities: { 'recommendations@1': { async getRecommendations() { return { songs: [{ id: '1', title: '旧版阶段二恢复', artists: ['测'] }] }; } } }
    });"#;
    let js_v2_bad = "module.exports.activate = () => { throw new Error('v2 失败'); };";
    let (zip_v1, sha_v1) = make_zip("wal-stage2", "1.0.0", js_v1);
    let (zip_v2_bad, sha_v2_bad) = make_zip("wal-stage2", "1.2.0", js_v2_bad);

    let mut map = std::collections::HashMap::new();
    map.insert("wal-stage2".to_string(), zip_v1);
    let (hub_base, hub) = start_multi_hub(
        json!({ "name": "目录", "plugins": [{ "id": "wal-stage2", "version": "1.0.0", "url": "pkg/wal-stage2", "sha256": sha_v1 }] }),
        map,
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
    client.post(format!("{base}/api/bootstrap/connect")).json(&json!({ "ids": ["wal-stage2"] })).send().await.unwrap();

    // 在回滚还原备份目录成功瞬间破坏注册表写入权限（替换为目录），触发「目录已恢复、注册表待提交」阶段
    let reg_path = dir.join("plugins-registry.json");
    let reg_saved: Arc<RwLock<Vec<u8>>> = Arc::new(RwLock::new(Vec::new()));
    let reg_path_c = reg_path.clone();
    let reg_saved_c = reg_saved.clone();
    st1.plugin_manager.set_rollback_hook_for_test(Some(Arc::new(move |target, backup| {
        rollback_backup_dir(target, backup)?;
        *reg_saved_c.write().unwrap() = std::fs::read(&reg_path_c).unwrap();
        std::fs::remove_file(&reg_path_c).unwrap();
        std::fs::create_dir(&reg_path_c).unwrap();
        Ok(())
    })));
    hub.pkgs.write().unwrap().insert("wal-stage2".to_string(), zip_v2_bad);
    *hub.catalog.write().unwrap() = json!({
        "name": "目录",
        "plugins": [{ "id": "wal-stage2", "version": "1.2.0", "url": "pkg/wal-stage2", "sha256": sha_v2_bad }]
    });
    let res: Value = client.post(format!("{base}/api/plugins/force-update")).json(&json!({ "refresh": true })).send().await.unwrap().json().await.unwrap();
    assert_eq!(res["state"], "failed");
    assert!(res["items"][0]["error"].as_str().unwrap_or("").contains("写回旧注册表失败"));
    assert!(plugin_quarantine_reason("wal-stage2").is_some(), "写回旧注册表失败前必须维持隔离");
    srv.abort();
    drop(st1);

    // 清空内存隔离态模拟独立冷重启（先恢复注册表文件可写）：即使备份已改名消失，仍通过核验磁盘旧版摘要重提交注册表并解除隔离
    clear_plugin_quarantine("wal-stage2");
    std::fs::remove_dir(&reg_path).unwrap();
    std::fs::write(&reg_path, reg_saved.read().unwrap().as_slice()).unwrap();

    let state2 = BridgeState::new(dir.clone()).unwrap();
    state2.plugin_manager.initialize().await;
    assert!(plugin_quarantine_reason("wal-stage2").is_none(), "核验旧版目录摘要重提交注册表后应解除隔离");
    let reg_after: Value = serde_json::from_str(&std::fs::read_to_string(&reg_path).unwrap()).unwrap();
    assert!(reg_after.get("pendingRecoveries").is_none() || reg_after["pendingRecoveries"].as_array().unwrap().is_empty());
    let rec = state2.plugin_manager.invoke_capability("wal-stage2", "recommendations@1", "getRecommendations", &[]).await.unwrap();
    assert_eq!(rec["songs"][0]["title"], "旧版阶段二恢复");

    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn similar_plugin_id_backup_ownership_and_uncommitted_target_preserve_backup_across_independent_restart() {
    let dir = std::env::temp_dir().join(format!("coda-wal-owner-{}", uuid::Uuid::new_v4()));
    let make_ok_js = |id: &str, title: &str| {
        format!(
            "module.exports.activate = coda => coda.sources.register({{ id: '{id}', capabilities: {{ 'recommendations@1': {{ async getRecommendations() {{ return {{ songs: [{{ id: '1', title: '{title}', artists: ['测'] }}] }}; }} }} }} }});"
        )
    };
    let (foo_v1, foo_sha) = make_zip("foo", "1.0.0", &make_ok_js("foo", "前缀插件"));
    let (foobar_v1, foobar_sha) = make_zip("foo-bar", "1.0.0", &make_ok_js("foo-bar", "同前缀兄弟旧版"));
    let (foobar_v2_bad, foobar_bad_sha) = make_zip("foo-bar", "1.2.0", "module.exports.activate = () => { throw new Error('v2 失败'); };");

    let mut map = std::collections::HashMap::new();
    map.insert("foo".to_string(), foo_v1);
    map.insert("foo-bar".to_string(), foobar_v1);
    let (hub_base, hub) = start_multi_hub(
        json!({
            "name": "目录",
            "plugins": [
                { "id": "foo", "version": "1.0.0", "url": "pkg/foo", "sha256": foo_sha },
                { "id": "foo-bar", "version": "1.0.0", "url": "pkg/foo-bar", "sha256": foobar_sha }
            ]
        }),
        map,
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
    client.post(format!("{base}/api/bootstrap/connect")).json(&json!({ "ids": ["foo", "foo-bar"] })).send().await.unwrap();

    // 让 foo-bar 更新失败且回滚失败，留下 .backup-foo-bar-<uuid>；foo 保持完全健康
    st1.plugin_manager.set_rollback_hook_for_test(Some(Arc::new(|_, _| Err("foo-bar 锁死".to_string()))));
    hub.pkgs.write().unwrap().insert("foo-bar".to_string(), foobar_v2_bad);
    *hub.catalog.write().unwrap() = json!({
        "name": "目录",
        "plugins": [
            { "id": "foo", "version": "1.0.0", "url": "pkg/foo", "sha256": foo_sha },
            { "id": "foo-bar", "version": "1.2.0", "url": "pkg/foo-bar", "sha256": foobar_bad_sha }
        ]
    });
    let fail_res: Value = client.post(format!("{base}/api/plugins/force-update")).json(&json!({ "refresh": true })).send().await.unwrap().json().await.unwrap();
    assert_eq!(fail_res["state"], "failed");
    srv.abort();
    drop(st1);

    // 额外放置一条未登记在 pendingRecoveries 但归属 foo-bar 的孤立备份，验证绝不会被健康的前缀插件 foo 误删
    let extra_backup = dir.join("plugins").join(format!(".backup-foo-bar-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&extra_backup).unwrap();
    std::fs::write(extra_backup.join("sentinel.txt"), "keep").unwrap();

    // 清空内存隔离态模拟独立冷重启（回滚仍失败）：foo 正常加载，foo-bar 备份全部完好且仍隔离
    clear_plugin_quarantine("foo-bar");
    let state2 = BridgeState::new(dir.clone()).unwrap();
    state2.plugin_manager.set_rollback_hook_for_test(Some(Arc::new(|_, _| Err("重启仍锁死".to_string()))));
    state2.plugin_manager.initialize().await;

    let foo_rec = state2.plugin_manager.invoke_capability("foo", "recommendations@1", "getRecommendations", &[]).await.unwrap();
    assert_eq!(foo_rec["songs"][0]["title"], "前缀插件");
    assert!(extra_backup.exists(), "健康的前缀插件 foo 绝不可误删 foo-bar 的备份目录");
    assert!(plugin_quarantine_reason("foo-bar").is_some(), "foo-bar 重启后必须继续保持隔离");
    assert!(state2.plugin_manager.set_plugin_mode("foo-bar", PluginEnableMode::Enabled).await.is_err());
    drop(state2);

    // 再次冷重启且锁解除：foo-bar 从备份自动恢复，且已提交摘要核验通过后冗余备份被回收
    clear_plugin_quarantine("foo-bar");
    let state3 = BridgeState::new(dir.clone()).unwrap();
    state3.plugin_manager.initialize().await;
    assert!(plugin_quarantine_reason("foo-bar").is_none());
    let fb_rec = state3.plugin_manager.invoke_capability("foo-bar", "recommendations@1", "getRecommendations", &[]).await.unwrap();
    assert_eq!(fb_rec["songs"][0]["title"], "同前缀兄弟旧版");
    assert!(!extra_backup.exists(), "foo-bar 确认已提交且磁盘摘要一致后，冗余备份可安全回收");

    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn final_wal_clear_write_failure_revokes_sources_stops_actor_and_rejects_real_calls() {
    let dir = std::env::temp_dir().join(format!("coda-final-wal-{}", uuid::Uuid::new_v4()));
    let make_ok_js = |title: &str| {
        format!(
            "module.exports.activate = coda => coda.sources.register({{ id: 'final-wal', capabilities: {{ 'recommendations@1': {{ async getRecommendations() {{ return {{ songs: [{{ id: '1', title: '{title}', artists: ['测'] }}] }}; }} }} }} }});"
        )
    };
    let (v1, sha1) = make_zip("final-wal", "1.0.0", &make_ok_js("旧版"));
    let (v2, sha2) = make_zip("final-wal", "1.2.0", &make_ok_js("未提交新版"));
    let mut map = std::collections::HashMap::new();
    map.insert("final-wal".to_string(), v1);
    let (hub_base, hub) = start_multi_hub(
        json!({ "name": "目录", "plugins": [{ "id": "final-wal", "version": "1.0.0", "url": "pkg/final-wal", "sha256": sha1 }] }),
        map,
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
    client.post(format!("{base}/api/bootstrap/connect")).json(&json!({ "ids": ["final-wal"] })).send().await.unwrap();

    // 仅拦截最后一次清除 WAL 的写表（pending_recoveries 为空时报错），前两次写表正常放行
    st.plugin_manager.set_registry_write_hook_for_test(Some(Arc::new(|snapshot| {
        if snapshot.pending_recoveries.is_empty() {
            return Err("模拟最终清除 WAL 写表失败".to_string());
        }
        Ok(())
    })));
    hub.pkgs.write().unwrap().insert("final-wal".to_string(), v2);
    *hub.catalog.write().unwrap() = json!({
        "name": "目录",
        "plugins": [{ "id": "final-wal", "version": "1.2.0", "url": "pkg/final-wal", "sha256": sha2 }]
    });
    let res: Value = client.post(format!("{base}/api/plugins/force-update")).json(&json!({ "refresh": true })).send().await.unwrap().json().await.unwrap();
    assert_eq!(res["state"], "failed");
    assert!(res["items"][0]["error"].as_str().unwrap_or("").contains("清除待恢复记录失败"));
    assert!(plugin_quarantine_reason("final-wal").is_some(), "最终写表失败必须标记隔离");
    assert_eq!(st.plugin_manager.active_actor_count_for_test("final-wal"), 0, "最终写表失败必须停止新版 Actor");
    assert!(st.plugin_manager.list_sources().is_empty(), "最终写表失败必须撤销来源注册");

    // 真实调用接口（直调与 HTTP 路由）均必须拒绝请求，绝不可继续调用未提交新版
    assert!(
        st.plugin_manager.invoke_capability("final-wal", "recommendations@1", "getRecommendations", &[]).await.is_err(),
        "最终写表失败后直调能力接口必须被拒绝"
    );
    let http_invoke = client
        .post(format!("{base}/api/sources/final-wal/invoke"))
        .json(&json!({ "capability": "recommendations@1", "method": "getRecommendations", "args": [] }))
        .send()
        .await
        .unwrap();
    assert!(!http_invoke.status().is_success(), "最终写表失败后 HTTP 真实调用接口必须被拒绝");

    clear_plugin_quarantine("final-wal");
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn cold_start_registry_read_failure_enters_readonly_mode_and_preserves_wal_and_backup_on_reinstall() {
    let dir = std::env::temp_dir().join(format!("coda-ro-cold-{}", uuid::Uuid::new_v4()));
    let js_v1 = r#"module.exports.activate = coda => coda.sources.register({
        id: 'ro-wal',
        capabilities: { 'recommendations@1': { async getRecommendations() { return { songs: [{ id: '1', title: '旧版只读保护', artists: ['测'] }] }; } } }
    });"#;
    let js_v2_bad = "module.exports.activate = () => { throw new Error('v2 失败'); };";
    let (v1, sha1) = make_zip("ro-wal", "1.0.0", js_v1);
    let (v2_bad, sha2_bad) = make_zip("ro-wal", "1.2.0", js_v2_bad);
    let mut map = std::collections::HashMap::new();
    map.insert("ro-wal".to_string(), v1.clone());
    let (hub_base, hub) = start_multi_hub(
        json!({ "name": "目录", "plugins": [{ "id": "ro-wal", "version": "1.0.0", "url": "pkg/ro-wal", "sha256": sha1 }] }),
        map,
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
    client.post(format!("{base}/api/bootstrap/connect")).json(&json!({ "ids": ["ro-wal"] })).send().await.unwrap();

    // 制造带待恢复 WAL 与备份目录的状态
    st1.plugin_manager.set_rollback_hook_for_test(Some(Arc::new(|_, _| Err("回滚锁死".to_string()))));
    hub.pkgs.write().unwrap().insert("ro-wal".to_string(), v2_bad);
    *hub.catalog.write().unwrap() = json!({
        "name": "目录",
        "plugins": [{ "id": "ro-wal", "version": "1.2.0", "url": "pkg/ro-wal", "sha256": sha2_bad }]
    });
    let _: Value = client.post(format!("{base}/api/plugins/force-update")).json(&json!({ "refresh": true })).send().await.unwrap().json().await.unwrap();
    srv.abort();
    drop(st1);
    clear_plugin_quarantine("ro-wal");

    let reg_path = dir.join("plugins-registry.json");
    let orig_reg_bytes = std::fs::read(&reg_path).unwrap();
    let orig_backup = std::fs::read_dir(dir.join("plugins"))
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .find(|p| p.file_name().unwrap().to_string_lossy().starts_with(".backup-ro-wal-"))
        .expect("应存在旧版备份目录");

    // 独占锁定 plugins-registry.json 触发冷启动读表失败，解除占用后尝试重装必须被只读保护态拦截且原表与备份完好无损
    #[cfg(windows)]
    let held = {
        use std::os::windows::fs::OpenOptionsExt;
        std::fs::OpenOptions::new().read(true).write(true).share_mode(0).open(&reg_path).unwrap()
    };
    #[cfg(not(windows))]
    let held = {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&reg_path, std::fs::Permissions::from_mode(0o000)).unwrap();
        ()
    };

    let state2 = BridgeState::new(dir.clone()).unwrap();
    state2.plugin_manager.initialize().await;

    #[cfg(windows)]
    drop(held);
    #[cfg(not(windows))]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = held;
        std::fs::set_permissions(&reg_path, std::fs::Permissions::from_mode(0o644)).unwrap();
    }

    let reinstall_err = state2.plugin_manager.install_from_zip(&v1, Some(&sha1)).await;
    assert!(reinstall_err.is_err(), "冷启动读表失败进入只读保护态后，重装必须被阻止");
    assert!(reinstall_err.unwrap_err().contains("只读保护态"));
    assert_eq!(std::fs::read(&reg_path).unwrap(), orig_reg_bytes, "原注册表与 WAL 绝不可被空表覆盖");
    assert!(orig_backup.exists(), "冷启动读表失败时绝不可删除旧版备份");

    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn disable_during_pending_recovery_stays_disabled_and_uninvocable_after_restart() {
    let dir = std::env::temp_dir().join(format!("coda-dis-wal-{}", uuid::Uuid::new_v4()));
    let js_v1 = r#"module.exports.activate = coda => coda.sources.register({
        id: 'dis-wal',
        capabilities: { 'recommendations@1': { async getRecommendations() { return { songs: [{ id: '1', title: '不应重新启用', artists: ['测'] }] }; } } }
    });"#;
    let js_v2_bad = "module.exports.activate = () => { throw new Error('v2 失败'); };";
    let (v1, sha1) = make_zip("dis-wal", "1.0.0", js_v1);
    let (v2_bad, sha2_bad) = make_zip("dis-wal", "1.2.0", js_v2_bad);
    let mut map = std::collections::HashMap::new();
    map.insert("dis-wal".to_string(), v1);
    let (hub_base, hub) = start_multi_hub(
        json!({ "name": "目录", "plugins": [{ "id": "dis-wal", "version": "1.0.0", "url": "pkg/dis-wal", "sha256": sha1 }] }),
        map,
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
    client.post(format!("{base}/api/bootstrap/connect")).json(&json!({ "ids": ["dis-wal"] })).send().await.unwrap();

    // 1. 回滚失败进入待恢复态，随后用户显式停用该插件成功
    st1.plugin_manager.set_rollback_hook_for_test(Some(Arc::new(|_, _| Err("回滚锁死".to_string()))));
    hub.pkgs.write().unwrap().insert("dis-wal".to_string(), v2_bad);
    *hub.catalog.write().unwrap() = json!({
        "name": "目录",
        "plugins": [{ "id": "dis-wal", "version": "1.2.0", "url": "pkg/dis-wal", "sha256": sha2_bad }]
    });
    let fail_res: Value = client.post(format!("{base}/api/plugins/force-update")).json(&json!({ "refresh": true })).send().await.unwrap().json().await.unwrap();
    assert_eq!(fail_res["state"], "failed");

    let dis_rec = st1.plugin_manager.set_plugin_mode("dis-wal", PluginEnableMode::Disabled).await.unwrap();
    assert_eq!(dis_rec.mode, PluginEnableMode::Disabled);
    srv.abort();
    drop(st1);

    // 2. 独立冷重启并自动完成旧版备份恢复：必须保持 Disabled 且不可调用
    clear_plugin_quarantine("dis-wal");
    let state2 = BridgeState::new(dir.clone()).unwrap();
    state2.plugin_manager.initialize().await;
    let list = state2.plugin_manager.list_plugins();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].mode, PluginEnableMode::Disabled, "重启恢复旧目录后必须保持已停用状态");
    assert_eq!(list[0].active, false);
    assert!(state2.plugin_manager.list_sources().is_empty());
    assert!(
        state2.plugin_manager.invoke_capability("dis-wal", "recommendations@1", "getRecommendations", &[]).await.is_err(),
        "重启恢复后的已停用插件绝不可调用"
    );

    let _ = std::fs::remove_dir_all(&dir);
}
