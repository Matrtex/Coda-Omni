// 验证原生扩展自动三元组授权：社区目录 SHA-256 安装自动授权、旧版已装插件首次启动迁移补齐授权、显式撤销持久化尊重与磁盘篡改 fail-closed 告警。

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

#[tokio::test]
async fn catalog_install_auto_approves_triple_migration_upgrades_and_tamper_fails_closed() {
    let tmp = std::env::temp_dir().join(format!("coda-auto-native-{}", uuid::Uuid::new_v4()));
    let data_dir = tmp.join("bridge-data");
    std::fs::create_dir_all(&data_dir).unwrap();

    let ext = if cfg!(windows) { "dll" } else if cfg!(target_os = "macos") { "dylib" } else { "so" };
    let addon_rel = format!("native/addon.{ext}");
    let target_key = current_target_candidates()[0];
    let addon_bytes = b"SYNTHETIC_NATIVE_BINARY_FOR_HASH_BINDING_V1";
    let addon_sha = sha256_hex(addon_bytes);

    let manifest = json!({
        "coda": 1,
        "id": "catalog-native",
        "name": "目录原生测试源",
        "version": "1.4.2",
        "main": "main.js",
        "permissions": ["native-addon"],
        "nativeAddons": {
            target_key: {
                "path": addon_rel,
                "sha256": addon_sha
            }
        },
        "sources": [{ "id": "catalog-native", "name": "目录原生测试源" }]
    })
    .to_string();
    let main_js = "module.exports.activate = c => c.sources.register({ id: 'catalog-native', capabilities: {} });";
    let pkg_zip = Arc::new(build_zip_bytes(&[
        ("plugin.json", manifest.as_bytes()),
        ("main.js", main_js.as_bytes()),
        (&addon_rel, addon_bytes),
    ]));
    let pkg_zip_sha = sha256_hex(&pkg_zip);

    let cat_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let cat_base = format!("http://{}", cat_listener.local_addr().unwrap());
    let pkg_for_route = pkg_zip.clone();
    let sha_for_route = pkg_zip_sha.clone();
    let t_key = target_key.to_string();
    let cat_app = Router::new()
        .route(
            "/dist/catalog.json",
            get(move || {
                let sha = sha_for_route.clone();
                let t = t_key.clone();
                async move {
                    axum::Json(json!({
                        "name": "社区扩展目录",
                        "plugins": [{
                            "id": "catalog-native",
                            "name": "目录原生测试源",
                            "version": "1.4.2",
                            "url": "packages/fallback.codaplugin",
                            "sha256": "0000000000000000000000000000000000000000000000000000000000000000",
                            "variants": {
                                t: {
                                    "url": "variants/catalog-native.codaplugin",
                                    "sha256": sha,
                                    "sizeBytes": 1024
                                }
                            }
                        }]
                    }))
                }
            }),
        )
        .route(
            "/dist/variants/catalog-native.codaplugin",
            get(move || {
                let z = pkg_for_route.clone();
                async move { z.as_ref().clone() }
            }),
        );
    tokio::spawn(async move {
        let _ = axum::serve(cat_listener, cat_app).await;
    });

    let state = BridgeState::new(data_dir.clone()).unwrap();
    state.plugin_manager.allow_loopback_catalog_for_test();
    let app = create_router(state);
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let client = reqwest::Client::builder().no_proxy().build().unwrap();

    // 1. 社区目录安装通过 64-hex SHA-256 校验的变体包 -> 自动写入三元组授权，无需任何手动点击。
    let cfg_res = client
        .post(format!("{base}/api/bootstrap/config"))
        .json(&json!({ "repoUrl": format!("{cat_base}/dist/catalog.json") }))
        .send()
        .await
        .unwrap();
    assert!(cfg_res.status().is_success());
    let conn: Value = client
        .post(format!("{base}/api/bootstrap/connect"))
        .json(&json!({ "ids": ["catalog-native"] }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(conn["ok"], true);

    let list1: Value = client
        .get(format!("{base}/api/plugins"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let p1 = list1["plugins"].as_array().unwrap().iter().find(|p| p["id"] == "catalog-native").unwrap();
    assert_eq!(p1["hasNativeAddon"], true);
    assert_eq!(p1["nativeAddonApproved"], true);
    assert!(p1.get("nativeAddonError").is_none());

    let reg_path = data_dir.join("plugins-registry.json");
    let reg1: Value = serde_json::from_str(&std::fs::read_to_string(&reg_path).unwrap()).unwrap();
    let entry1 = reg1["plugins"].as_array().unwrap().iter().find(|p| p["id"] == "catalog-native").unwrap();
    assert_eq!(entry1["nativeAddonApproved"], true);
    assert_eq!(entry1["nativeAddonApproval"]["pluginId"], "catalog-native");
    assert_eq!(entry1["nativeAddonApproval"]["packageSha256"], entry1["sha256"]);
    assert_eq!(entry1["nativeAddonApproval"]["nativeBinarySha256"], addon_sha);

    // 2. 模拟旧版已安装插件（nativeAddonApproved: false 且无 nativeAddonApproval / nativeAddonRevoked）首次启动迁移。
    let mut legacy_reg = reg1.clone();
    {
        let obj = legacy_reg["plugins"][0].as_object_mut().unwrap();
        obj.insert("nativeAddonApproved".to_string(), Value::Bool(false));
        obj.remove("nativeAddonApproval");
        obj.remove("nativeAddonRevoked");
    }
    std::fs::write(&reg_path, serde_json::to_string_pretty(&legacy_reg).unwrap()).unwrap();

    let migrated = BridgeState::new(data_dir.clone()).unwrap();
    migrated.plugin_manager.initialize().await;
    let rec_m = migrated
        .plugin_manager
        .list_plugins()
        .into_iter()
        .find(|p| p.id == "catalog-native")
        .unwrap();
    assert_eq!(rec_m.native_addon_approved, Some(true));
    assert!(rec_m.native_addon_error.is_none());
    let reg_after_m: Value = serde_json::from_str(&std::fs::read_to_string(&reg_path).unwrap()).unwrap();
    assert_eq!(reg_after_m["plugins"][0]["nativeAddonApproved"], true);
    assert_eq!(reg_after_m["plugins"][0]["nativeAddonApproval"]["nativeBinarySha256"], addon_sha);

    // 3. 显式通过 PATCH 撤销后，重启必须尊重用户撤销决定，不得静默重新启用。
    let revoked = migrated
        .plugin_manager
        .set_native_addon_approved("catalog-native", false)
        .unwrap();
    assert_eq!(revoked.native_addon_approved, Some(false));
    assert!(revoked.native_addon_error.is_none());

    let after_revoke = BridgeState::new(data_dir.clone()).unwrap();
    after_revoke.plugin_manager.initialize().await;
    let rec_r = after_revoke
        .plugin_manager
        .list_plugins()
        .into_iter()
        .find(|p| p.id == "catalog-native")
        .unwrap();
    assert_eq!(rec_r.native_addon_approved, Some(false));
    assert!(rec_r.native_addon_error.is_none());

    // 4. 恢复授权后篡改磁盘原生二进制 -> 重启必须撤销授权、fail-closed 并返回明确重装告警。
    assert_eq!(
        after_revoke
            .plugin_manager
            .set_native_addon_approved("catalog-native", true)
            .unwrap()
            .native_addon_approved,
        Some(true)
    );
    let installed_bin = data_dir.join("plugins").join("catalog-native").join(&addon_rel);
    std::fs::write(&installed_bin, b"TAMPERED_BINARY_ON_DISK").unwrap();

    let tampered_boot = BridgeState::new(data_dir.clone()).unwrap();
    tampered_boot.plugin_manager.initialize().await;
    let rec_t = tampered_boot
        .plugin_manager
        .list_plugins()
        .into_iter()
        .find(|p| p.id == "catalog-native")
        .unwrap();
    assert_eq!(rec_t.native_addon_approved, Some(false));
    assert_eq!(
        rec_t.native_addon_error.as_deref(),
        Some("原生扩展校验失败，请重新安装插件")
    );
    let reg_after_t: Value = serde_json::from_str(&std::fs::read_to_string(&reg_path).unwrap()).unwrap();
    assert_eq!(reg_after_t["plugins"][0]["nativeAddonApproved"], false);
    assert!(reg_after_t["plugins"][0].get("nativeAddonApproval").is_none());

    server.abort();
    let _ = std::fs::remove_dir_all(&tmp);
}
