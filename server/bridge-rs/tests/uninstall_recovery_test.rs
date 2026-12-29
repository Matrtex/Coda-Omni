// 卸载写表中断和恢复路径冲突不得丢失旧目录或提前清除注册缓存。

use coda_bridge::routes::BridgeState;
use coda_bridge::runtime::native_addon_pool::plugin_quarantine_reason;
use coda_bridge::runtime::zip_util::sha256_hex;
use serde_json::{json, Value};
use std::{fs, io::Write, path::PathBuf, process::Command, sync::Arc};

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

#[tokio::test]
async fn uninstall_interrupted_by_process_exit() {
    if let Some(root) = std::env::var_os("CODA_UNINSTALL_CHILD_DIR") {
        let root = PathBuf::from(root);
        let id = "exit-uninstall";
        let st = BridgeState::new(root.clone()).unwrap();
        let (pkg, _) = make_zip(id, "1.0.0", "module.exports.activate = c => c.sources.register({id:'exit-uninstall',capabilities:{}});");
        st.plugin_manager
            .install_from_zip(&pkg, None)
            .await
            .unwrap();
        let cache = root.join(format!(
            "plugin-registration-{}.json",
            sha256_hex(id.as_bytes())
        ));
        fs::write(&cache, b"{}").unwrap();
        st.plugin_manager
            .set_registry_write_hook_for_test(Some(Arc::new(move |meta| {
                if meta.plugins.is_empty() && !meta.pending_uninstalls.is_empty() {
                    assert!(root
                        .join("plugins")
                        .join(&meta.pending_uninstalls[id])
                        .is_dir());
                    assert!(cache.exists());
                    std::process::exit(77);
                }
                Ok(())
            })));
        st.plugin_manager.uninstall_plugin(id).await.unwrap();
        panic!("未到达故障注入点");
    }
    for committed in [false, true] {
        let root = std::env::temp_dir().join(format!("coda-uninstall-{}", uuid::Uuid::new_v4()));
        let status = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "uninstall_interrupted_by_process_exit"])
            .env("CODA_UNINSTALL_CHILD_DIR", &root)
            .status()
            .unwrap();
        assert_eq!(status.code(), Some(77));
        let id = "exit-uninstall";
        let file = root.join("plugins-registry.json");
        let cache = root.join(format!(
            "plugin-registration-{}.json",
            sha256_hex(id.as_bytes())
        ));
        let mut reg: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
        let trash = root
            .join("plugins")
            .join(reg["pendingUninstalls"][id].as_str().unwrap());
        let target = root.join("plugins").join(id);
        assert!(trash.is_dir() && cache.is_file() && !target.exists());
        if committed {
            // 模拟注册表已提交但尚未来得及清理的磁盘快照。
            reg["plugins"] = json!([]);
            fs::write(&file, serde_json::to_vec(&reg).unwrap()).unwrap();
        } else {
            fs::create_dir(&target).unwrap();
            let blocked = BridgeState::new(root.clone()).unwrap();
            blocked.plugin_manager.initialize().await;
            assert!(blocked.plugin_manager.list_plugins().is_empty());
            assert!(plugin_quarantine_reason(id).is_some());
            assert!(trash.join("plugin.json").exists() && cache.exists());
            fs::remove_dir(&target).unwrap();
        }
        let restarted = BridgeState::new(root.clone()).unwrap();
        restarted.plugin_manager.initialize().await;
        assert_eq!(
            restarted.plugin_manager.list_plugins().len(),
            usize::from(!committed)
        );
        assert_eq!(cache.exists(), !committed);
        assert_eq!(target.join("plugin.json").exists(), !committed);
        assert!(!trash.exists());
        let after: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
        assert!(after.get("pendingUninstalls").is_none());
        if !committed {
            restarted.plugin_manager.uninstall_plugin(id).await.unwrap();
            assert!(!cache.exists());
        }
        let _ = fs::remove_dir_all(root);
    }
}
