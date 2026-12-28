// 验证平台无关的 coda.native 隔离动态库加载器：真实子进程 C ABI 加载、权限与显式授权门禁、SHA-256 防篡改、崩溃/超时隔离及 coda.media 直写 Range 206 流式回放。

use coda_bridge::routes::{create_router, BridgeState};
use coda_bridge::runtime::native_addon::current_target_candidates;
use coda_bridge::runtime::zip_util::sha256_hex;
use serde_json::{json, Value};
use std::io::{Cursor, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use tokio::net::TcpListener;
use zip::write::SimpleFileOptions;
use zip::ZipWriter;

const STUB_ADDON_RS: &str = r##"
use std::ffi::{c_char, CStr, CString};
use std::fs;
use std::time::Duration;

fn to_c_ptr(s: String) -> *mut c_char {
    CString::new(s).unwrap().into_raw()
}

fn extract_json_str(json: &str, key: &str) -> Option<String> {
    let needle = format!("\"{}\":\"", key);
    let start = json.find(&needle)? + needle.len();
    let rest = &json[start..];
    let mut out = String::new();
    let mut chars = rest.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            if let Some(esc) = chars.next() {
                match esc {
                    '\\' => out.push('\\'),
                    '"' => out.push('"'),
                    'n' => out.push('\n'),
                    other => out.push(other),
                }
            }
        } else if c == '"' {
            return Some(out);
        } else {
            out.push(c);
        }
    }
    None
}

#[no_mangle]
pub extern "C" fn coda_addon_abi_version() -> u32 {
    1
}

#[no_mangle]
pub extern "C" fn coda_addon_info() -> *mut c_char {
    to_c_ptr(r#"{"name":"test-stub-addon","version":"1.0.0","methods":["echo","transformAudio","crash","hang"]}"#.to_string())
}

#[no_mangle]
pub extern "C" fn coda_addon_invoke(method: *const c_char, req_json: *const c_char) -> *mut c_char {
    let m = unsafe { CStr::from_ptr(method) }.to_string_lossy();
    let req = unsafe { CStr::from_ptr(req_json) }.to_string_lossy();
    // 故意向 stdout 打印调试日志，验证宿主协议前缀不受第三方库杂讯干扰。
    println!("stub-addon debug stdout noise for method={}", m);
    match m.as_ref() {
        "echo" => {
            let has_in = req.contains("\"inputPath\"");
            let has_out = req.contains("\"outputPath\"");
            to_c_ptr(format!(
                "{{\"ok\":{{\"method\":\"echo\",\"sawInputPath\":{},\"sawOutputPath\":{}}}}}",
                has_in, has_out
            ))
        }
        "transformAudio" => {
            let Some(in_path) = extract_json_str(&req, "inputPath") else {
                return to_c_ptr(r#"{"error":{"code":"bad-input","message":"missing inputPath"}}"#.to_string());
            };
            let Some(out_path) = extract_json_str(&req, "outputPath") else {
                return to_c_ptr(r#"{"error":{"code":"bad-output","message":"missing outputPath"}}"#.to_string());
            };
            let Ok(mut bytes) = fs::read(&in_path) else {
                return to_c_ptr(r#"{"error":{"code":"io","message":"read inputPath failed"}}"#.to_string());
            };
            for b in &mut bytes {
                *b ^= 0x5A;
            }
            if fs::write(&out_path, &bytes).is_err() {
                return to_c_ptr(r#"{"error":{"code":"io","message":"write outputPath failed"}}"#.to_string());
            }
            to_c_ptr(r#"{"ok":{"mimeType":"audio/mp4","transformed":true}}"#.to_string())
        }
        "crash" => {
            std::process::abort();
        }
        "hang" => {
            std::thread::sleep(Duration::from_secs(5));
            to_c_ptr(r#"{"ok":{"slept":true}}"#.to_string())
        }
        _ => to_c_ptr(r#"{"error":{"code":"unknown-method","message":"unsupported"}}"#.to_string()),
    }
}

#[no_mangle]
pub extern "C" fn coda_addon_free(ptr: *mut c_char) {
    if !ptr.is_null() {
        unsafe { let _ = CString::from_raw(ptr); }
    }
}
"##;

fn compile_stub_addon(dir: &Path) -> PathBuf {
    let src = dir.join("stub_addon.rs");
    std::fs::write(&src, STUB_ADDON_RS).expect("write stub_addon.rs");
    let ext = if cfg!(windows) { "dll" } else if cfg!(target_os = "macos") { "dylib" } else { "so" };
    let out = dir.join(format!("stub_addon.{ext}"));
    let status = Command::new("rustc")
        .arg("--crate-type=cdylib")
        .arg("--edition=2021")
        .arg("-O")
        .arg(&src)
        .arg("-o")
        .arg(&out)
        .status()
        .expect("run rustc for stub addon");
    assert!(status.success(), "rustc failed to build stub addon cdylib");
    out
}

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
async fn native_addon_isolated_subprocess_security_blob_and_fault_isolation() {
    let tmp = std::env::temp_dir().join(format!("coda-native-e2e-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&tmp).unwrap();
    let addon_file = compile_stub_addon(&tmp);
    let addon_bytes = std::fs::read(&addon_file).unwrap();
    let addon_sha = sha256_hex(&addon_bytes);
    let addon_ext = if cfg!(windows) { "dll" } else if cfg!(target_os = "macos") { "dylib" } else { "so" };
    let addon_rel = format!("native/addon.{addon_ext}");
    let target_key = current_target_candidates()[0];

    // 指向真实的 coda-bridge 可执行文件，端到端验证 --native-addon-worker 子进程模式。
    let worker_bin = env!("CARGO_BIN_EXE_coda-bridge");
    std::env::set_var("CODA_NATIVE_WORKER_BIN", worker_bin);

    let data_dir = tmp.join("bridge-data");
    let state = BridgeState::new(data_dir.clone()).unwrap();
    let app = create_router(state);
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let client = reqwest::Client::builder().no_proxy().build().unwrap();

    let manifest = json!({
        "coda": 1,
        "id": "native-demo",
        "name": "原生扩展测试源",
        "version": "1.0.0",
        "main": "main.js",
        "permissions": ["native-addon"],
        "nativeAddons": {
            target_key: {
                "path": addon_rel,
                "sha256": addon_sha
            }
        },
        "sources": [{
            "id": "native-demo",
            "name": "原生扩展测试源",
            "profile": {
                "defaultQuality": "aac-256",
                "supportsQualitySwitch": true,
                "playback": { "resolveTimeoutMs": 20000 },
                "qualities": [
                    { "id": "aac-256", "label": "AAC 256K", "available": true, "selectable": true }
                ]
            }
        }]
    })
    .to_string();

    let main_js = r#"
        module.exports.activate = coda => coda.sources.register({
          id: 'native-demo',
          capabilities: {
            'playback.audio@1': {
              async getAudioSource(song, q) {
                if (song.id === 'info') {
                  const info = await coda.native.info();
                  return { unavailable: true, reason: info ? ('info:' + info.name + ':' + info.abiVersion) : 'info:null' };
                }
                if (song.id === 'echo') {
                  const res = await coda.native.invoke('echo', {
                    inputPath: 'C:/should-be-stripped',
                    outputPath: 'C:/should-be-stripped'
                  });
                  return { unavailable: true, reason: 'echo:' + res.sawInputPath + ':' + res.sawOutputPath };
                }
                if (song.id === 'transform') {
                  const plain = coda.codec.utf8.encode('CODA_NATIVE_AUDIO_STREAM');
                  const enc = new Uint8Array(plain.length);
                  for (let i = 0; i < plain.length; i++) enc[i] = plain[i] ^ 0x5A;
                  const inBlob = coda.media.publishAudio(enc, { mimeType: 'audio/mp4', ext: 'm4a' });
                  const outBlob = await coda.native.invokeToBlob('transformAudio', {}, {
                    inputBlobUrl: inBlob.url,
                    mimeType: 'audio/mp4',
                    ext: 'm4a',
                    timeoutMs: 15000
                  });
                  return { url: outBlob.url, mimeType: outBlob.mimeType, quality: q };
                }
                if (song.id === 'crash') {
                  await coda.native.invoke('crash', {});
                  return { unavailable: true, reason: 'unexpected' };
                }
                if (song.id === 'hang') {
                  await coda.native.invoke('hang', {}, { timeoutMs: 1000 });
                  return { unavailable: true, reason: 'unexpected' };
                }
                return { unavailable: true, reason: 'unavailable' };
              }
            }
          }
        });
    "#;

    let zip_bytes = build_zip_bytes(&[
        ("plugin.json", manifest.as_bytes()),
        ("main.js", main_js.as_bytes()),
        (&addon_rel, &addon_bytes),
    ]);

    // 1. 通过安装包导入后自动绑定三元组授权：hasNativeAddon = true, nativeAddonApproved = true，无需二次点按钮。
    let inst: Value = client
        .post(format!("{base}/api/plugins/install-zip"))
        .body(zip_bytes)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(inst["plugin"]["hasNativeAddon"], true);
    assert_eq!(inst["plugin"]["nativeAddonApproved"], true);
    assert!(inst["plugin"].get("nativeAddonError").is_none());

    // 2. 通过 PATCH 显式撤销后 info() 返回 null、invoke() 被拒绝；再次开启即恢复。
    let revoke_early: Value = client
        .patch(format!("{base}/api/plugins/native-demo/native-addon"))
        .json(&json!({ "approved": false }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(revoke_early["plugin"]["nativeAddonApproved"], false);

    let info_unapproved: Value = client
        .post(format!("{base}/api/sources/native-demo/invoke"))
        .json(&json!({
            "capability": "playback.audio@1",
            "method": "getAudioSource",
            "args": [{ "id": "info" }, "aac-256"]
        }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(info_unapproved["result"]["reason"], "info:null");

    let echo_unapproved = client
        .post(format!("{base}/api/sources/native-demo/invoke"))
        .json(&json!({
            "capability": "playback.audio@1",
            "method": "getAudioSource",
            "args": [{ "id": "echo" }, "aac-256"]
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(echo_unapproved.status().as_u16(), 400);
    let unapproved_text = echo_unapproved.text().await.unwrap();
    assert!(unapproved_text.contains("授权"), "unexpected unapproved error: {unapproved_text}");

    // 3. 重新显式授权后，info() 与 invoke() 正常工作且剥离不受信任路径。
    let approve_res: Value = client
        .patch(format!("{base}/api/plugins/native-demo/native-addon"))
        .json(&json!({ "approved": true }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(approve_res["plugin"]["nativeAddonApproved"], true);

    let info_ok: Value = client
        .post(format!("{base}/api/sources/native-demo/invoke"))
        .json(&json!({
            "capability": "playback.audio@1",
            "method": "getAudioSource",
            "args": [{ "id": "info" }, "aac-256"]
        }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(info_ok["result"]["reason"], "info:test-stub-addon:1");

    let echo_ok: Value = client
        .post(format!("{base}/api/sources/native-demo/invoke"))
        .json(&json!({
            "capability": "playback.audio@1",
            "method": "getAudioSource",
            "args": [{ "id": "echo" }, "aac-256"]
        }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(echo_ok["result"]["reason"], "echo:false:false");

    // 4. 完整对接 coda.media + /api/playback/resolve + /api/proxy/audio (HEAD + Range 206 + GET)。
    let play_res: Value = client
        .post(format!("{base}/api/playback/resolve"))
        .json(&json!({
            "song": { "id": "transform", "sourceId": "native-demo", "title": "原生解码测试曲" },
            "quality": "aac-256",
            "allowQualityDowngrade": false
        }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(play_res["status"], "playable");
    let proxied = play_res["audio"]["proxiedUrl"].as_str().unwrap();
    let range_resp = client
        .get(format!("{base}{proxied}"))
        .header("Range", "bytes=5-10")
        .send()
        .await
        .unwrap();
    assert_eq!(range_resp.status().as_u16(), 206);
    assert_eq!(range_resp.bytes().await.unwrap().as_ref(), b"NATIVE");

    let full_resp = client.get(format!("{base}{proxied}")).send().await.unwrap();
    assert_eq!(full_resp.status().as_u16(), 200);
    assert_eq!(full_resp.bytes().await.unwrap().as_ref(), b"CODA_NATIVE_AUDIO_STREAM");

    // 5. 崩溃隔离与超时强杀验证：子进程 abort/超时后主进程保持健康可继续响应。
    let crash_res = client
        .post(format!("{base}/api/sources/native-demo/invoke"))
        .json(&json!({
            "capability": "playback.audio@1",
            "method": "getAudioSource",
            "args": [{ "id": "crash" }, "aac-256"]
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(crash_res.status().as_u16(), 400);
    let crash_text = crash_res.text().await.unwrap();
    assert!(crash_text.contains("异常退出"), "unexpected crash error: {crash_text}");

    let hang_res = client
        .post(format!("{base}/api/sources/native-demo/invoke"))
        .json(&json!({
            "capability": "playback.audio@1",
            "method": "getAudioSource",
            "args": [{ "id": "hang" }, "aac-256"]
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(hang_res.status().as_u16(), 400);
    let hang_text = hang_res.text().await.unwrap();
    assert!(hang_text.contains("超时"), "unexpected timeout error: {hang_text}");

    let health_after: Value = client
        .get(format!("{base}/api/health"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(health_after["ok"], true);
    assert_eq!(health_after["nativeAddonV1"], true);

    // 6. 篡改磁盘动态库后，实时 SHA-256 校验必须立即拦截，且重新授权或重启加载均 fail-closed 并自动清除旧授权。
    let installed_addon = data_dir.join("plugins").join("native-demo").join(&addon_rel);
    let mut tampered = std::fs::read(&installed_addon).unwrap();
    tampered.push(0xFF);
    std::fs::write(&installed_addon, tampered).unwrap();
    let tamper_res = client
        .post(format!("{base}/api/sources/native-demo/invoke"))
        .json(&json!({
            "capability": "playback.audio@1",
            "method": "getAudioSource",
            "args": [{ "id": "echo" }, "aac-256"]
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(tamper_res.status().as_u16(), 400);
    let tamper_body = tamper_res.text().await.unwrap();
    assert!(tamper_body.contains("SHA-256"), "unexpected error: {tamper_body}");

    let reapprove_tampered = client
        .patch(format!("{base}/api/plugins/native-demo/native-addon"))
        .json(&json!({ "approved": true }))
        .send()
        .await
        .unwrap();
    assert_eq!(reapprove_tampered.status().as_u16(), 400);

    // 模拟服务重启：持久化记录仍标记旧授权，但磁盘原生二进制已被篡改 -> 初始化阶段必须自动清除旧授权并 fail-closed。
    let restarted = BridgeState::new(data_dir.clone()).unwrap();
    restarted.plugin_manager.initialize().await;
    let reloaded = restarted
        .plugin_manager
        .list_plugins()
        .into_iter()
        .find(|p| p.id == "native-demo")
        .expect("plugin should reload");
    assert_eq!(reloaded.has_native_addon, true);
    assert_eq!(reloaded.native_addon_approved, Some(false));
    assert_eq!(
        reloaded.native_addon_error.as_deref(),
        Some("原生扩展校验失败，请重新安装插件")
    );

    // 7. 撤销授权后 info() 立即恢复为 null。
    let revoke_res: Value = client
        .patch(format!("{base}/api/plugins/native-demo/native-addon"))
        .json(&json!({ "approved": false }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(revoke_res["plugin"]["nativeAddonApproved"], false);

    let info_revoked: Value = client
        .post(format!("{base}/api/sources/native-demo/invoke"))
        .json(&json!({
            "capability": "playback.audio@1",
            "method": "getAudioSource",
            "args": [{ "id": "info" }, "aac-256"]
        }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(info_revoked["result"]["reason"], "info:null");

    server.abort();
    let _ = std::fs::remove_dir_all(&tmp);
}

#[tokio::test]
async fn dev_directory_reinstall_invalidates_approval_when_native_binary_changes() {
    let tmp = std::env::temp_dir().join(format!("coda-native-dir-{}", uuid::Uuid::new_v4()));
    let plug_dir = tmp.join("dev-plugin");
    std::fs::create_dir_all(plug_dir.join("native")).unwrap();
    let ext = if cfg!(windows) { "dll" } else if cfg!(target_os = "macos") { "dylib" } else { "so" };
    let addon_rel = format!("native/addon.{ext}");
    let target_key = current_target_candidates()[0];

    let bin_v1 = b"NATIVE_BINARY_V1_CONTENT";
    let sha_v1 = sha256_hex(bin_v1);
    std::fs::write(plug_dir.join(&addon_rel), bin_v1).unwrap();
    std::fs::write(
        plug_dir.join("main.js"),
        "module.exports.activate = c => c.sources.register({ id: 'dir-native', capabilities: {} });",
    )
    .unwrap();
    let write_manifest = |sha: &str| {
        let m = json!({
            "coda": 1, "id": "dir-native", "name": "目录原生插件", "version": "1.0.0", "main": "main.js",
            "permissions": ["native-addon"],
            "nativeAddons": { target_key: { "path": addon_rel, "sha256": sha } },
            "sources": [{ "id": "dir-native", "name": "目录原生插件" }]
        });
        std::fs::write(plug_dir.join("plugin.json"), m.to_string()).unwrap();
    };
    write_manifest(&sha_v1);

    let state = BridgeState::new(tmp.join("bridge-data")).unwrap();
    let rec1 = state.plugin_manager.install_from_directory(&plug_dir, true).await.unwrap();
    assert_eq!(rec1.native_addon_approved, Some(false));

    let approved = state.plugin_manager.set_native_addon_approved("dir-native", true).unwrap();
    assert_eq!(approved.native_addon_approved, Some(true));

    // 仅替换磁盘原生二进制（保持 plugin.json 不变）：重装必须实算二进制哈希失败并立即清除旧授权。
    std::fs::write(plug_dir.join(&addon_rel), b"TAMPERED_BINARY_V2").unwrap();
    let rec_tampered = state.plugin_manager.install_from_directory(&plug_dir, true).await.unwrap();
    assert_eq!(rec_tampered.native_addon_approved, Some(false));
    assert!(state.plugin_manager.set_native_addon_approved("dir-native", true).is_err());

    // 更新 plugin.json 为新二进制摘要后重装：二进制摘要已变，仍不得沿用旧授权。
    let sha_v2 = sha256_hex(b"TAMPERED_BINARY_V2");
    write_manifest(&sha_v2);
    let rec_v2 = state.plugin_manager.install_from_directory(&plug_dir, true).await.unwrap();
    assert_eq!(rec_v2.native_addon_approved, Some(false));

    // 授权 v2 后，仅篡改磁盘 plugin.json（例如添加未授权描述或更改配置，保持原生二进制不变）：
    // 1) set_native_addon_approved 必须因磁盘包哈希失配拒绝授权并原子清除持久化记录；
    // 2) 重启 load_record 必须撤销内存与持久化 plugins-registry.json 里的授权记录。
    let data_dir = tmp.join("bridge-data");
    assert_eq!(
        state
            .plugin_manager
            .set_native_addon_approved("dir-native", true)
            .unwrap()
            .native_addon_approved,
        Some(true)
    );
    let manifest_path = plug_dir.join("plugin.json");
    let mut manifest_val: Value =
        serde_json::from_str(&std::fs::read_to_string(&manifest_path).unwrap()).unwrap();
    manifest_val["description"] = json!("tampered-on-disk");
    std::fs::write(&manifest_path, manifest_val.to_string()).unwrap();

    // 模拟重启加载：必须立即清除内存与磁盘持久化授权记录。
    let restarted = BridgeState::new(data_dir.clone()).unwrap();
    restarted.plugin_manager.initialize().await;
    let reloaded = restarted
        .plugin_manager
        .list_plugins()
        .into_iter()
        .find(|p| p.id == "dir-native")
        .unwrap();
    assert_eq!(reloaded.native_addon_approved, Some(false));
    let reg_after_reload: Value = serde_json::from_str(
        &std::fs::read_to_string(data_dir.join("plugins-registry.json")).unwrap(),
    )
    .unwrap();
    let reg_entry = reg_after_reload["plugins"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["id"] == "dir-native")
        .unwrap();
    assert_eq!(reg_entry["nativeAddonApproved"], false);
    assert!(reg_entry.get("nativeAddonApproval").is_none());

    // 在磁盘 plugin.json 失配状态下直接调用 set_native_addon_approved(true) 必须拒绝。
    let approve_err = restarted
        .plugin_manager
        .set_native_addon_approved("dir-native", true);
    assert!(approve_err.is_err(), "tampered plugin.json must fail-closed on approval");

    // 场景 B：未重启时先授权再篡改 plugin.json，直接调用 set_native_addon_approved(true) 必须拒绝并原子清除持久化授权。
    let rec_v3 = restarted.plugin_manager.install_from_directory(&plug_dir, true).await.unwrap();
    assert_eq!(rec_v3.native_addon_approved, Some(false));
    assert_eq!(
        restarted.plugin_manager.set_native_addon_approved("dir-native", true).unwrap().native_addon_approved,
        Some(true)
    );
    manifest_val["description"] = json!("tampered-live-without-restart");
    std::fs::write(&manifest_path, manifest_val.to_string()).unwrap();
    assert!(restarted.plugin_manager.set_native_addon_approved("dir-native", true).is_err());
    let reg_live: Value = serde_json::from_str(
        &std::fs::read_to_string(data_dir.join("plugins-registry.json")).unwrap(),
    )
    .unwrap();
    let reg_live_entry = reg_live["plugins"].as_array().unwrap().iter().find(|p| p["id"] == "dir-native").unwrap();
    assert_eq!(reg_live_entry["nativeAddonApproved"], false);
    assert!(reg_live_entry.get("nativeAddonApproval").is_none());

    let _ = std::fs::remove_dir_all(&tmp);
}
