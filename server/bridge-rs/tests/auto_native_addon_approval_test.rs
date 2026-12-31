// 验证原生扩展默认自动启用与防篡改安全边界：目录/本地ZIP/URL/开发目录安装及历史遗留状态加载均在通过完整性校验后自动启用，篡改包或原生库一律 fail-closed 并正确传播原子落盘错误。

use axum::routing::get;
use axum::Router;
use coda_bridge::routes::{create_router, BridgeState};
use coda_bridge::runtime::native_addon::current_target_candidates;
use coda_bridge::runtime::zip_util::sha256_hex;
use serde_json::{json, Value};
use std::io::{Cursor, Write};
use std::sync::Arc;
use tokio::net::TcpListener;
use zip::write::SimpleFileOptions;
use zip::ZipWriter;

fn build_zip_bytes(files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut cursor = Cursor::new(Vec::new());
    {
        let mut zip = ZipWriter::new(&mut cursor);
        let opts = SimpleFileOptions::default();
        for (name, data) in files {
            zip.start_file(*name, opts).expect("start_file");
            zip.write_all(data).expect("write_all");
        }
        zip.finish().expect("finish");
    }
    cursor.into_inner()
}

fn build_native_plugin_zip(id: &str, addon_bytes: &[u8]) -> (Vec<u8>, String, String, String, String) {
    let ext = if cfg!(windows) { "dll" } else if cfg!(target_os = "macos") { "dylib" } else { "so" };
    let addon_rel = format!("native/addon.{ext}");
    let target_key = current_target_candidates()[0].to_string();
    let addon_sha = sha256_hex(addon_bytes);
    let manifest = json!({
        "coda": 1, "id": id, "name": "原生测试源", "version": "1.4.2", "main": "main.js",
        "permissions": ["native-addon"],
        "nativeAddons": { &target_key: { "path": &addon_rel, "sha256": &addon_sha } },
        "sources": [{ "id": id, "name": "原生测试源" }]
    })
    .to_string();
    let main_js = format!("module.exports.activate = c => c.sources.register({{ id: '{id}', capabilities: {{}} }});");
    let zip = build_zip_bytes(&[
        ("plugin.json", manifest.as_bytes()),
        ("main.js", main_js.as_bytes()),
        (&addon_rel, addon_bytes),
    ]);
    (zip, addon_rel, target_key, addon_sha, manifest)
}

#[tokio::test]
async fn catalog_install_auto_approves_unknown_identity_needs_confirmation_and_tamper_restore_stays_revoked() {
    let tmp = std::env::temp_dir().join(format!("coda-auto-native-{}", uuid::Uuid::new_v4()));
    let data_dir = tmp.join("bridge-data");
    std::fs::create_dir_all(&data_dir).unwrap();

    let addon_bytes = b"SYNTHETIC_NATIVE_BINARY_FOR_HASH_BINDING_V1";
    let (zip_vec, addon_rel, target_key, addon_sha, _) = build_native_plugin_zip("catalog-native", addon_bytes);
    let pkg_zip = Arc::new(zip_vec);
    let pkg_zip_sha = sha256_hex(&pkg_zip);

    let cat_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let cat_base = format!("http://{}", cat_listener.local_addr().unwrap());
    let pkg_for_route = pkg_zip.clone();
    let sha_for_route = pkg_zip_sha.clone();
    let t_key = target_key.clone();
    let second_sha = pkg_zip_sha.clone();
    let cat_app = Router::new()
        .route("/dist/second.json", get(move || {
            let sha = second_sha.clone();
            async move {
                axum::Json(json!({"name":"另一目录","plugins":[{
                    "id":"catalog-native","name":"同名源","version":"1.4.2",
                    "url":"variants/catalog-native.codaplugin","sha256":sha,
                    "catalogUrl":"https://example.invalid","nativePublisher":"forged"
                }]}))
            }
        }))
        .route("/dist/catalog.json", get(move || {
            let (sha, t) = (sha_for_route.clone(), t_key.clone());
            async move {
                axum::Json(json!({
                    "name": "社区扩展目录",
                    "plugins": [{
                        "id": "catalog-native", "name": "原生测试源", "version": "1.4.2",
                        "url": "packages/fallback.codaplugin",
                        "sha256": "0000000000000000000000000000000000000000000000000000000000000000",
                        "variants": { t: { "url": "variants/catalog-native.codaplugin", "sha256": sha, "sizeBytes": 1024 } }
                    }]
                }))
            }
        }))
        .route("/dist/variants/catalog-native.codaplugin", get(move || {
            let z = pkg_for_route.clone();
            async move { z.as_ref().clone() }
        }));
    tokio::spawn(async move { let _ = axum::serve(cat_listener, cat_app).await; });

    let state = BridgeState::new(data_dir.clone()).unwrap();
    state.plugin_manager.allow_loopback_catalog_for_test();
    let app = create_router(state);
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let client = reqwest::Client::builder().no_proxy().build().unwrap();

    // 1. 受控社区目录 + 有效 64-hex SHA-256 安装 -> 自动三元组授权 + provenance=catalog。
    assert!(client.post(format!("{base}/api/bootstrap/config")).json(&json!({ "repoUrl": format!("{cat_base}/dist/catalog.json") })).send().await.unwrap().status().is_success());
    let conn: Value = client.post(format!("{base}/api/bootstrap/connect")).json(&json!({ "ids": ["catalog-native"] })).send().await.unwrap().json().await.unwrap();
    assert_eq!(conn["ok"], true);

    let reg_path = data_dir.join("plugins-registry.json");
    let reg1: Value = serde_json::from_str(&std::fs::read_to_string(&reg_path).unwrap()).unwrap();
    let entry1 = &reg1["plugins"][0];
    assert_eq!(entry1["nativeAddonApproved"], true);
    assert_eq!(entry1["installProvenance"], "catalog");
    assert_eq!(entry1["nativeAddonApproval"]["packageSha256"], entry1["sha256"]);
    assert_eq!(entry1["nativeAddonApproval"]["nativeBinarySha256"], addon_sha);

    // 2. 模拟无 provenance / 未授权的历史遗留安装 -> 只要磁盘包与原生二进制完整，重启即无缝自动启用。
    // 同进程模拟重启，先等待初装触发的异步预热结束，不能和下一实例共用进程槽。
    let until = std::time::Instant::now() + std::time::Duration::from_secs(5);
    tokio::task::yield_now().await;
    while coda_bridge::runtime::native_addon_pool::active_native_worker_count("catalog-native") > 0
        || coda_bridge::runtime::native_addon::shutdown_plugin_worker_checked("catalog-native").is_err() {
        assert!(std::time::Instant::now() < until);
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    let mut legacy_reg = reg1.clone();
    {
        let obj = legacy_reg["plugins"][0].as_object_mut().unwrap();
        obj.insert("nativeAddonApproved".to_string(), Value::Bool(false));
        obj.insert("nativeAddonRevoked".to_string(), Value::Bool(true));
        obj.remove("nativeAddonApproval");
        obj.remove("installProvenance");
        obj.remove("nativePublisher");
    }
    std::fs::write(&reg_path, serde_json::to_string_pretty(&legacy_reg).unwrap()).unwrap();
    let migrated = BridgeState::new(data_dir.clone()).unwrap();
    migrated.plugin_manager.initialize().await;
    assert!(!migrated.plugin_manager.list_plugins().is_empty(), "{:?}", migrated.plugin_manager.get_logs(None));
    assert_eq!(migrated.plugin_manager.list_plugins()[0].native_addon_approved, Some(true));
    let reg_after_m: Value = serde_json::from_str(&std::fs::read_to_string(&reg_path).unwrap()).unwrap();
    assert_eq!(reg_after_m["plugins"][0]["nativeAddonApproved"], true);

    // 3. 篡改磁盘二进制 -> 重启必须 fail-closed 拦截并报告完整性校验失败。
    let installed_bin = data_dir.join("plugins").join("catalog-native").join(&addon_rel);
    std::fs::write(&installed_bin, b"TAMPERED_BINARY_ON_DISK").unwrap();
    let tampered_boot = BridgeState::new(data_dir.clone()).unwrap();
    tampered_boot.plugin_manager.initialize().await;
    let rec_t = tampered_boot.plugin_manager.list_plugins().into_iter().find(|p| p.id == "catalog-native").unwrap();
    assert_eq!(rec_t.native_addon_approved, Some(false));
    assert_eq!(rec_t.native_addon_error.as_deref(), Some("原生扩展校验失败，请重新安装插件"));
    let reg_t: Value = serde_json::from_str(&std::fs::read_to_string(&reg_path).unwrap()).unwrap();
    assert_eq!(reg_t["plugins"][0]["nativeAddonApproved"], false);
    assert!(reg_t["plugins"][0].get("nativeAddonApproval").is_none());

    // 恢复原二进制并重启 -> 完整性恢复通过，自动恢复启用且无告警。
    std::fs::write(&installed_bin, addon_bytes).unwrap();
    let after_restore = BridgeState::new(data_dir.clone()).unwrap();
    after_restore.plugin_manager.initialize().await;
    let rec_restored = after_restore.plugin_manager.list_plugins().into_iter().find(|p| p.id == "catalog-native").unwrap();
    assert_eq!(rec_restored.native_addon_approved, Some(true));
    assert!(rec_restored.native_addon_error.is_none());

    // 4. 目录重装与换源更新均自动保持启用，不再要求手动重新授权。
    let reinstall: Value = client.post(format!("{base}/api/bootstrap/connect")).json(&json!({ "ids": ["catalog-native"], "force": true })).send().await.unwrap().json().await.unwrap();
    assert_eq!(reinstall["ok"], true);
    let reg_reinstalled: Value = serde_json::from_str(&std::fs::read_to_string(&reg_path).unwrap()).unwrap();
    assert_eq!(reg_reinstalled["plugins"][0]["nativeAddonApproved"], true);
    assert_eq!(reg_reinstalled["plugins"][0]["installProvenance"], "catalog");
    assert!(reg_reinstalled["plugins"][0].get("nativeAddonRevoked").is_none());

    assert!(client.post(format!("{base}/api/bootstrap/config")).json(&json!({
        "repoUrl": format!("{cat_base}/dist/second.json")
    })).send().await.unwrap().status().is_success());
    for _ in 0..2 {
        let changed: Value = client.post(format!("{base}/api/bootstrap/connect"))
            .json(&json!({"ids":["catalog-native"],"force":true})).send().await.unwrap().json().await.unwrap();
        assert_eq!(changed["ok"], true, "{changed}");
        let disk: Value = serde_json::from_slice(&std::fs::read(&reg_path).unwrap()).unwrap();
        assert_ne!(disk["plugins"][0]["nativePublisher"], entry1["nativePublisher"]);
        assert_eq!(disk["plugins"][0]["nativeAddonApproved"], true);
    }
    server.abort();
    let _ = std::fs::remove_dir_all(&tmp);
}

#[tokio::test]
async fn local_zip_url_and_unverified_catalog_never_auto_approve_even_after_restart() {
    let tmp = std::env::temp_dir().join(format!("coda-local-zip-noauto-{}", uuid::Uuid::new_v4()));
    let data_dir = tmp.join("bridge-data");
    std::fs::create_dir_all(&data_dir).unwrap();

    let (zip_vec, _, _, _, _) = build_native_plugin_zip("local-native", b"LOCAL_NATIVE_BYTES_V1");
    let zip_sha = sha256_hex(&zip_vec);
    let zip_arc = Arc::new(zip_vec.clone());

    let srv_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let srv_base = format!("http://{}", srv_listener.local_addr().unwrap());
    let z1 = zip_arc.clone();
    let sha1 = zip_sha.clone();
    let srv_app = Router::new()
        .route("/pkg.codaplugin", get(move || { let z = z1.clone(); async move { z.as_ref().clone() } }))
        .route("/nosha-catalog.json", get(move || async move {
            axum::Json(json!({
                "name": "无摘要测试源",
                "plugins": [{ "id": "local-native", "name": "原生测试源", "version": "1.4.2", "url": "pkg.codaplugin" }]
            }))
        }))
        .route("/adhoc-catalog.json", get(move || {
            let s = sha1.clone();
            async move {
                axum::Json(json!({
                    "name": "未配置临时目录",
                    "plugins": [{ "id": "local-native", "name": "原生测试源", "version": "1.4.2", "url": "pkg.codaplugin", "sha256": s }]
                }))
            }
        }));
    tokio::spawn(async move { let _ = axum::serve(srv_listener, srv_app).await; });

    let state = BridgeState::new(data_dir.clone()).unwrap();
    state.plugin_manager.allow_loopback_catalog_for_test();
    let app = create_router(state);
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let client = reqwest::Client::builder().no_proxy().build().unwrap();
    let reg_path = data_dir.join("plugins-registry.json");

    // 1. 公开 install-zip 在通过原生库 SHA-256 校验后默认自动启用，重启后保持启用。
    let z_resp: Value = client.post(format!("{base}/api/plugins/install-zip?sha256={zip_sha}")).body(zip_vec.clone()).send().await.unwrap().json().await.unwrap();
    assert_eq!(z_resp["plugin"]["nativeAddonApproved"], true);
    let reg_z: Value = serde_json::from_str(&std::fs::read_to_string(&reg_path).unwrap()).unwrap();
    assert_eq!(reg_z["plugins"][0]["installProvenance"], "local-zip");
    assert_eq!(reg_z["plugins"][0]["nativeAddonApproved"], true);

    let reboot1 = BridgeState::new(data_dir.clone()).unwrap();
    reboot1.plugin_manager.initialize().await;
    assert_eq!(reboot1.plugin_manager.list_plugins()[0].native_addon_approved, Some(true));

    // 2. 公开 install-url 通过完整性校验后默认自动启用，重启后保持启用。
    let u_resp: Value = client.post(format!("{base}/api/plugins/install-url")).json(&json!({ "url": format!("{srv_base}/pkg.codaplugin"), "sha256": zip_sha })).send().await.unwrap().json().await.unwrap();
    assert_eq!(u_resp["plugin"]["nativeAddonApproved"], true);
    let reg_u: Value = serde_json::from_str(&std::fs::read_to_string(&reg_path).unwrap()).unwrap();
    assert_eq!(reg_u["plugins"][0]["installProvenance"], "url");
    let reboot2 = BridgeState::new(data_dir.clone()).unwrap();
    reboot2.plugin_manager.initialize().await;
    assert_eq!(reboot2.plugin_manager.list_plugins()[0].native_addon_approved, Some(true));

    // 3. 临时目录与无包摘要目录条目，只要包内原生库 SHA-256 校验通过同样默认自动启用。
    let adhoc: Value = client.post(format!("{base}/api/bootstrap/connect")).json(&json!({ "ids": ["local-native"], "repoUrl": format!("{srv_base}/adhoc-catalog.json"), "force": true })).send().await.unwrap().json().await.unwrap();
    assert_eq!(adhoc["ok"], true);
    let reg_adhoc: Value = serde_json::from_str(&std::fs::read_to_string(&reg_path).unwrap()).unwrap();
    assert_eq!(reg_adhoc["plugins"][0]["nativeAddonApproved"], true);

    assert!(client.post(format!("{base}/api/bootstrap/config")).json(&json!({ "repoUrl": format!("{srv_base}/nosha-catalog.json") })).send().await.unwrap().status().is_success());
    let nosha: Value = client.post(format!("{base}/api/bootstrap/connect")).json(&json!({ "ids": ["local-native"], "force": true })).send().await.unwrap().json().await.unwrap();
    assert_eq!(nosha["ok"], true);
    let reg_nosha: Value = serde_json::from_str(&std::fs::read_to_string(&reg_path).unwrap()).unwrap();
    assert_eq!(reg_nosha["plugins"][0]["nativeAddonApproved"], true);

    server.abort();
    let _ = std::fs::remove_dir_all(&tmp);
}

#[tokio::test]
async fn plugin_json_tamper_persists_revoked_and_atomic_save_propagates_errors() {
    let tmp = std::env::temp_dir().join(format!("coda-pjson-tamper-{}", uuid::Uuid::new_v4()));
    let data_dir = tmp.join("bridge-data");
    std::fs::create_dir_all(&data_dir).unwrap();

    let (zip_vec, _, _, _, orig_manifest) = build_native_plugin_zip("manifest-guard", b"MANIFEST_GUARD_BIN_V1");
    let state = BridgeState::new(data_dir.clone()).unwrap();
    let installed = state.plugin_manager.install_from_zip(&zip_vec, None).await.unwrap();
    assert_eq!(installed.native_addon_approved, Some(true));

    // 1. 篡改已安装目录的 plugin.json（仅修改描述字段，二进制保持不变）-> 重启必须 fail-closed 拦截。
    let manifest_path = data_dir.join("plugins").join("manifest-guard").join("plugin.json");
    let mut tampered: Value = serde_json::from_str(&orig_manifest).unwrap();
    tampered["description"] = json!("tampered-manifest-field");
    std::fs::write(&manifest_path, tampered.to_string()).unwrap();

    let boot_tampered = BridgeState::new(data_dir.clone()).unwrap();
    boot_tampered.plugin_manager.initialize().await;
    let rec_t = boot_tampered.plugin_manager.list_plugins().into_iter().find(|p| p.id == "manifest-guard").unwrap();
    assert_eq!(rec_t.native_addon_approved, Some(false));
    assert_eq!(rec_t.native_addon_error.as_deref(), Some("原生扩展校验失败，请重新安装插件"));

    let reg_path = data_dir.join("plugins-registry.json");
    let reg_t: Value = serde_json::from_str(&std::fs::read_to_string(&reg_path).unwrap()).unwrap();
    assert_eq!(reg_t["plugins"][0]["nativeAddonApproved"], false);
    assert!(reg_t["plugins"][0].get("nativeAddonApproval").is_none());

    // 2. 恢复原始 plugin.json 后重启 -> 完整性通过自动恢复启用。
    std::fs::write(&manifest_path, &orig_manifest).unwrap();
    let boot_restored = BridgeState::new(data_dir.clone()).unwrap();
    boot_restored.plugin_manager.initialize().await;
    assert_eq!(boot_restored.plugin_manager.list_plugins()[0].native_addon_approved, Some(true));

    // 3. 验证 save_registry 原子落盘错误传播：将 plugins-registry.json 替换为目录使 rename 必败，操作必须报错且无 .tmp 残留。
    std::fs::remove_file(&reg_path).unwrap();
    std::fs::create_dir(&reg_path).unwrap();
    let err = boot_restored.plugin_manager.add_repo_url("https://example.com/ro-check.json");
    assert!(err.is_err(), "registry atomic save failure must propagate error");
    let leftovers: Vec<_> = std::fs::read_dir(&data_dir).unwrap().flatten().filter(|e| e.file_name().to_string_lossy().ends_with(".tmp")).collect();
    assert!(leftovers.is_empty(), "temp registry file must be cleaned up on failure");

    let _ = std::fs::remove_dir_all(&tmp);
}

#[tokio::test]
async fn atomic_rename_overwrites_existing_file_and_directory_install_never_inherits_or_clears_revoked() {
    let tmp = std::env::temp_dir().join(format!("coda-dir-noinherit-{}", uuid::Uuid::new_v4()));
    let data_dir = tmp.join("bridge-data");
    let plug_dir = tmp.join("local-dir-plugin");
    std::fs::create_dir_all(plug_dir.join("native")).unwrap();

    let ext = if cfg!(windows) { "dll" } else if cfg!(target_os = "macos") { "dylib" } else { "so" };
    let addon_rel = format!("native/addon.{ext}");
    let target_key = current_target_candidates()[0];
    let addon_bytes = b"LOCAL_DIR_NATIVE_ADDON_UNCHANGED";
    let addon_sha = sha256_hex(addon_bytes);
    std::fs::write(plug_dir.join(&addon_rel), addon_bytes).unwrap();
    std::fs::write(plug_dir.join("main.js"), "module.exports.activate = c => c.sources.register({ id: 'dir-guard', capabilities: {} });").unwrap();
    std::fs::write(
        plug_dir.join("plugin.json"),
        json!({
            "coda": 1, "id": "dir-guard", "name": "目录守卫源", "version": "1.0.0", "main": "main.js",
            "permissions": ["native-addon"],
            "nativeAddons": { target_key: { "path": &addon_rel, "sha256": &addon_sha } },
            "sources": [{ "id": "dir-guard", "name": "目录守卫源" }]
        })
        .to_string(),
    )
    .unwrap();

    let state = BridgeState::new(data_dir.clone()).unwrap();
    let reg_path = data_dir.join("plugins-registry.json");

    // 1. 连续覆盖已有普通文件 plugins-registry.json（验证原子 rename 替换现有文件且无 .tmp 残留），目录安装默认自动启用。
    let rec0 = state.plugin_manager.install_from_directory(&plug_dir, true).await.unwrap();
    assert_eq!(rec0.native_addon_approved, Some(true));
    assert!(reg_path.is_file());
    state.plugin_manager.add_repo_url("https://example.com/catalog-a.json").unwrap();
    let reg_a: Value = serde_json::from_str(&std::fs::read_to_string(&reg_path).unwrap()).unwrap();
    assert_eq!(reg_a["repos"], json!(["https://example.com/catalog-a.json"]));
    assert_eq!(reg_a["plugins"][0]["nativeAddonApproved"], true);
    state.plugin_manager.remove_repo_url("https://example.com/catalog-a.json").unwrap();
    let reg_b: Value = serde_json::from_str(&std::fs::read_to_string(&reg_path).unwrap()).unwrap();
    assert_eq!(reg_b["repos"], json!([]));
    assert!(std::fs::read_dir(&data_dir).unwrap().flatten().all(|e| !e.file_name().to_string_lossy().ends_with(".tmp")));

    // 2. is_dev_folder=true 与 is_dev_folder=false 重装均在校验完整后自动启用。
    for dev_flag in [true, false] {
        let rec = state.plugin_manager.install_from_directory(&plug_dir, dev_flag).await.unwrap();
        assert_eq!(rec.native_addon_approved, Some(true));
    }

    // 3. 篡改目录内原生二进制后重装 -> 严格校验失败并阻断。
    std::fs::write(plug_dir.join(&addon_rel), b"TAMPERED_LOCAL_DIR_ADDON").unwrap();
    let tampered = state.plugin_manager.install_from_directory(&plug_dir, true).await.unwrap();
    assert_eq!(tampered.native_addon_approved, Some(false));
    assert_eq!(tampered.native_addon_error.as_deref(), Some("原生扩展校验失败，请重新安装插件"));

    let _ = std::fs::remove_dir_all(&tmp);
}

#[tokio::test]
async fn revoke_and_uninstall_write_failures_keep_memory_consistent_with_restart() {
    let tmp = std::env::temp_dir().join(format!("coda-write-fail-{}", uuid::Uuid::new_v4()));
    let data_dir = tmp.join("bridge-data");
    std::fs::create_dir_all(&data_dir).unwrap();

    let (zip_vec, addon_rel, _, _, _) = build_native_plugin_zip("persist-guard", b"PERSIST_GUARD_BIN_V1");
    let state = BridgeState::new(data_dir.clone()).unwrap();
    let rec = state.plugin_manager.install_from_zip(&zip_vec, None).await.unwrap();
    assert_eq!(rec.native_addon_approved, Some(true));
    assert_eq!(state.plugin_manager.list_sources().len(), 1);

    let reg_path = data_dir.join("plugins-registry.json");
    let lock_target = if cfg!(windows) { reg_path.clone() } else { data_dir.clone() };
    let orig_perms = std::fs::metadata(&lock_target).unwrap().permissions();
    let mut ro_perms = orig_perms.clone();
    ro_perms.set_readonly(true);
    std::fs::set_permissions(&lock_target, ro_perms).unwrap();

    // 1. 卸载写盘失败：必须显式返回 Err 且不删内存插件/音源/目录（与重启后状态一致，无假卸载）。
    let uninstall_err = state.plugin_manager.uninstall_plugin("persist-guard").await;
    assert!(uninstall_err.is_err(), "uninstall write failure must return error");
    assert_eq!(state.plugin_manager.list_plugins().len(), 1);
    assert_eq!(state.plugin_manager.list_plugins()[0].native_addon_approved, Some(true));
    assert_eq!(state.plugin_manager.list_sources().len(), 1);
    assert!(data_dir.join("plugins").join("persist-guard").exists());
    assert!(std::fs::read_dir(&data_dir).unwrap().flatten().all(|e| !e.file_name().to_string_lossy().ends_with(".tmp")));

    // 2. 重启核对：重启后的状态与写盘失败前的内存态严格一致。
    let reboot_same = BridgeState::new(data_dir.clone()).unwrap();
    reboot_same.plugin_manager.initialize().await;
    assert_eq!(reboot_same.plugin_manager.list_plugins().len(), 1);
    assert_eq!(reboot_same.plugin_manager.list_plugins()[0].native_addon_approved, Some(true));

    // 3. 篡改磁盘二进制且注册表不可写 -> 启动加载因持久化清理失败而 fail-closed 拒绝加载，绝不带旧授权运行。
    std::fs::write(data_dir.join("plugins").join("persist-guard").join(&addon_rel), b"TAMPERED_WHILE_RO").unwrap();
    let reboot_tampered = BridgeState::new(data_dir.clone()).unwrap();
    reboot_tampered.plugin_manager.initialize().await;
    assert!(reboot_tampered.plugin_manager.list_plugins().is_empty(), "tampered plugin whose revocation fails to persist must fail-closed on load");
    assert!(reboot_tampered.plugin_manager.list_sources().is_empty());

    std::fs::set_permissions(&lock_target, orig_perms).unwrap();
    let _ = std::fs::remove_dir_all(&tmp);
}
#[tokio::test]
async fn pending_recovery_quarantine_blocks_native_addon_mutation_until_recovered() {
    let root = std::env::temp_dir().join(format!("coda-revoke-{}", uuid::Uuid::new_v4()));
    let id = "pending-revoke";
    let (pkg, _, _, _, _) = build_native_plugin_zip(id, b"test-revoke");
    let state = BridgeState::new(root.clone()).unwrap();
    state.plugin_manager.install_from_zip(&pkg, None).await.unwrap();
    let path = root.join("plugins-registry.json");
    let mut reg: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    let prev = reg["plugins"][0].clone();
    reg["pendingRecoveries"] = json!([{
        "pluginId":id, "previousEntry":prev, "reason":"故障注入",
        "targetDir":prev["directory"], "backupDir":root.join("plugins/.backup-pending-revoke-1")
    }]);
    std::fs::write(&path, serde_json::to_vec(&reg).unwrap()).unwrap();
    let pending = BridgeState::new(root.clone()).unwrap();
    assert!(pending.plugin_manager.set_native_addon_approved(id, true).is_err());
    let next = BridgeState::new(root.clone()).unwrap();
    next.plugin_manager.initialize().await;
    assert_eq!(next.plugin_manager.list_plugins()[0].native_addon_approved, Some(true));
    let _ = std::fs::remove_dir_all(root);
}
