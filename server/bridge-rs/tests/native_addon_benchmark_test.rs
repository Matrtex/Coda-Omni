// 本地同结构原生扩展对照基准与并发播放回归测试：对比冷启动/预热/复用耗时、验证连续播放期间刷新资料不中断及取消后 IPC 零残留。

use coda_bridge::routes::{create_router, BridgeState};
use coda_bridge::runtime::native_addon::current_target_candidates;
use coda_bridge::runtime::zip_util::sha256_hex;
use serde_json::{json, Value};
use std::fs;
use std::io::{Cursor, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};
use tokio::net::TcpListener;
use zip::write::SimpleFileOptions;
use zip::ZipWriter;

const BENCH_STUB_RS: &str = r##"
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
pub extern "C" fn coda_addon_abi_version() -> u32 { 1 }

#[no_mangle]
pub extern "C" fn coda_addon_info() -> *mut c_char {
    to_c_ptr(format!(r#"{{"name":"bench-stub","pid":{}}}"#, std::process::id()))
}

#[no_mangle]
pub extern "C" fn coda_addon_invoke(method: *const c_char, req_json: *const c_char) -> *mut c_char {
    let m = unsafe { CStr::from_ptr(method) }.to_string_lossy();
    let req = unsafe { CStr::from_ptr(req_json) }.to_string_lossy();
    match m.as_ref() {
        "write_audio" => {
            if let Some(out) = extract_json_str(&req, "outputPath") {
                let _ = fs::write(&out, b"ID3_LOCAL_BENCH_AUDIO_FRAME");
            }
            to_c_ptr(format!(r#"{{"ok":{{"pid":{},"mimeType":"audio/mpeg"}}}}"#, std::process::id()))
        }
        "slow_gate" => {
            if let Some(flag) = extract_json_str(&req, "started") {
                let _ = fs::write(flag, b"in");
            }
            std::thread::sleep(Duration::from_secs(2));
            to_c_ptr(r#"{"ok":{"done":true}}"#.to_string())
        }
        _ => to_c_ptr(r#"{"error":{"code":"unknown","message":"unsupported"}}"#.to_string()),
    }
}

#[no_mangle]
pub extern "C" fn coda_addon_free(ptr: *mut c_char) {
    if !ptr.is_null() {
        unsafe { let _ = CString::from_raw(ptr); }
    }
}
"##;

fn compile_stub(dir: &Path) -> PathBuf {
    let src = dir.join("bench_stub.rs");
    fs::write(&src, BENCH_STUB_RS).expect("write stub");
    let ext = if cfg!(windows) { "dll" } else if cfg!(target_os = "macos") { "dylib" } else { "so" };
    let out = dir.join(format!("bench_stub.{ext}"));
    let status = Command::new("rustc")
        .arg("--crate-type=cdylib")
        .arg("--edition=2021")
        .arg("-O")
        .arg(&src)
        .arg("-o")
        .arg(&out)
        .status()
        .expect("run rustc");
    assert!(status.success(), "rustc failed");
    out
}

fn build_zip(files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut cursor = Cursor::new(Vec::new());
    {
        let mut zip = ZipWriter::new(&mut cursor);
        let opts = SimpleFileOptions::default();
        for (name, data) in files {
            zip.start_file(*name, opts).unwrap();
            zip.write_all(data).unwrap();
        }
        zip.finish().unwrap();
    }
    cursor.into_inner()
}

fn count_files(dir: &Path) -> usize {
    fs::read_dir(dir)
        .map(|rd| rd.flatten().filter(|e| e.path().is_file()).count())
        .unwrap_or(0)
}

#[tokio::test]
async fn cancel_cleans_ipc_dir_and_benchmark_cold_prewarm_reuse_with_profile_refresh() {
    let tmp = std::env::temp_dir().join(format!("coda-bench-{}", uuid::Uuid::new_v4()));
    fs::create_dir_all(&tmp).unwrap();
    let addon_file = compile_stub(&tmp);
    let addon_bytes = fs::read(&addon_file).unwrap();
    let addon_sha = sha256_hex(&addon_bytes);
    let ext = if cfg!(windows) { "dll" } else if cfg!(target_os = "macos") { "dylib" } else { "so" };
    let addon_rel = format!("native/bench.{ext}");
    let target_key = current_target_candidates()[0];

    let worker_bin = env!("CARGO_BIN_EXE_coda-bridge");
    std::env::set_var("CODA_NATIVE_WORKER_BIN", worker_bin);

    let data_dir = tmp.join("bridge-data");
    let state = BridgeState::new_without_builtins(data_dir.clone()).unwrap();
    let app = create_router(state.clone());
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let client = reqwest::Client::builder().no_proxy().build().unwrap();

    let manifest = json!({
        "coda": 1,
        "id": "bench-native-src",
        "name": "本地对照测试源",
        "version": "1.0.0",
        "main": "main.js",
        "permissions": ["native-addon"],
        "nativeAddons": { target_key: { "path": addon_rel, "sha256": addon_sha } },
        "sources": [{
            "id": "bench-native-src",
            "name": "本地对照测试源",
            "profile": {
                "defaultQuality": "lossless",
                "supportsQualitySwitch": false,
                "playback": { "resolveTimeoutMs": 15000 },
                "qualities": [{ "id": "lossless", "label": "无损", "available": true, "selectable": true }]
            }
        }]
    })
    .to_string();
    let main_js = r#"
        module.exports.activate = coda => {
          let profileCalls = 0;
          coda.sources.register({
            id: 'bench-native-src',
            capabilities: {
              'auth@1': {
                async restoreSession() { return true; },
                async getProfile() {
                  profileCalls += 1;
                  return { nickname: '基准听友', avatarUrl: '', calls: profileCalls };
                },
                async getMembership() { return { isVip: true }; }
              },
              'playback.audio@1': {
                async getAudioSource(song) {
                  if (song.id === 'slow-cancel') {
                    await coda.native.invoke('slow_gate', { started: song.started }, { timeoutMs: 8000 });
                    return { unavailable: true, reason: 'unexpected' };
                  }
                  const blob = await coda.native.invokeToBlob('write_audio', {}, { mimeType: 'audio/mpeg', ext: 'mp3' });
                  return { url: blob.url, mimeType: blob.mimeType, quality: 'lossless', pid: blob.result.pid };
                }
              }
            }
          });
        };
    "#;

    let zip_bytes = build_zip(&[
        ("plugin.json", manifest.as_bytes()),
        ("main.js", main_js.as_bytes()),
        (&addon_rel, &addon_bytes),
    ]);
    let _: Value = client
        .post(format!("{base}/api/plugins/install-zip"))
        .body(zip_bytes)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let _: Value = client
        .patch(format!("{base}/api/plugins/bench-native-src/native-addon"))
        .json(&json!({ "approved": true }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();

    let mut creds = std::collections::HashMap::new();
    creds.insert("cookie".to_string(), "BENCH=1".to_string());
    state.auth_store.save(
        "bench-native-src",
        creds,
        Some(json!({ "nickname": "基准听友", "avatarUrl": "" })),
        Some(json!({ "isVip": true })),
    );

    let ipc_dir = data_dir.join("media-blobs").join("native-ipc");

    // A. 冷启动
    coda_bridge::runtime::native_addon::shutdown_plugin_worker("bench-native-src");
    let t_cold = Instant::now();
    let cold_res: Value = client
        .post(format!("{base}/api/playback/resolve"))
        .json(&json!({ "song": { "id": "track-cold", "sourceId": "bench-native-src", "title": "Cold" }, "quality": "lossless" }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let cold_resolve_ms = t_cold.elapsed().as_secs_f64() * 1000.0;
    assert_eq!(cold_res["status"], "playable", "cold resolve failed: {cold_res}");
    let cold_url = cold_res["audio"]["proxiedUrl"].as_str().expect("cold url");
    let cold_first_audio = client.get(format!("{base}{cold_url}")).send().await.unwrap().bytes().await.unwrap();
    let cold_ttfa_ms = t_cold.elapsed().as_secs_f64() * 1000.0;
    assert_eq!(cold_first_audio.as_ref(), b"ID3_LOCAL_BENCH_AUDIO_FRAME");

    // B. 常驻复用（3 首均值）
    let mut reuse_resolve_samples = Vec::new();
    let mut reuse_ttfa_samples = Vec::new();
    for i in 1..=3 {
        let t_reuse = Instant::now();
        let res: Value = client
            .post(format!("{base}/api/playback/resolve"))
            .json(&json!({ "song": { "id": format!("track-reuse-{i}"), "sourceId": "bench-native-src", "title": format!("Reuse {i}") }, "quality": "lossless" }))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        let r_ms = t_reuse.elapsed().as_secs_f64() * 1000.0;
        assert_eq!(res["status"], "playable", "reuse resolve failed: {res}");
        let url = res["audio"]["proxiedUrl"].as_str().expect("reuse url");
        let audio = client.get(format!("{base}{url}")).send().await.unwrap().bytes().await.unwrap();
        let ttfa_ms = t_reuse.elapsed().as_secs_f64() * 1000.0;
        assert_eq!(audio.as_ref(), b"ID3_LOCAL_BENCH_AUDIO_FRAME");
        assert_eq!(res["audio"]["pid"], cold_res["audio"]["pid"], "复用阶段应命中同一常驻子进程 PID");
        reuse_resolve_samples.push(r_ms);
        reuse_ttfa_samples.push(ttfa_ms);
    }

    // C. 预热后起播（通过禁用再启用触发 lifecycle::spawn_prewarm_if_approved）
    coda_bridge::runtime::native_addon::shutdown_plugin_worker("bench-native-src");
    let dis = client
        .patch(format!("{base}/api/plugins/bench-native-src/mode"))
        .json(&json!({ "mode": "disabled" }))
        .send()
        .await
        .unwrap();
    assert_eq!(dis.status().as_u16(), 200);
    let en = client
        .patch(format!("{base}/api/plugins/bench-native-src/mode"))
        .json(&json!({ "mode": "enabled" }))
        .send()
        .await
        .unwrap();
    assert_eq!(en.status().as_u16(), 200);
    let _ = client.get(format!("{base}/api/auth/summary")).send().await.unwrap();
    tokio::time::sleep(Duration::from_millis(250)).await;
    let t_prewarm = Instant::now();
    let prewarm_res: Value = client
        .post(format!("{base}/api/playback/resolve"))
        .json(&json!({ "song": { "id": "track-prewarm", "sourceId": "bench-native-src", "title": "Prewarm" }, "quality": "lossless" }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let prewarm_resolve_ms = t_prewarm.elapsed().as_secs_f64() * 1000.0;
    assert_eq!(prewarm_res["status"], "playable", "prewarm resolve failed: {prewarm_res}");
    let prewarm_url = prewarm_res["audio"]["proxiedUrl"].as_str().expect("prewarm url");
    let prewarm_audio = client.get(format!("{base}{prewarm_url}")).send().await.unwrap().bytes().await.unwrap();
    let prewarm_ttfa_ms = t_prewarm.elapsed().as_secs_f64() * 1000.0;
    assert_eq!(prewarm_audio.as_ref(), b"ID3_LOCAL_BENCH_AUDIO_FRAME");

    // D. 连续播放期间并发刷新 /api/auth/summary 不中断播放且会话 updatedAt 不变
    let sum_before: Value = client.get(format!("{base}/api/auth/summary")).send().await.unwrap().json().await.unwrap();
    let epoch_before = sum_before["platforms"][0]["auth"]["updatedAt"].as_i64().unwrap();
    for i in 1..=3 {
        let (sum_res, play_res) = tokio::join!(
            client.get(format!("{base}/api/auth/summary")).send(),
            client
                .post(format!("{base}/api/playback/resolve"))
                .json(&json!({ "song": { "id": format!("track-cont-{i}"), "sourceId": "bench-native-src", "title": format!("Cont {i}") }, "quality": "lossless" }))
                .send(),
        );
        let sum_json: Value = sum_res.unwrap().json().await.unwrap();
        let play_resp = play_res.unwrap();
        assert_eq!(play_resp.status().as_u16(), 200, "连续播放期间触发资料刷新不得中断起播");
        assert_eq!(sum_json["platforms"][0]["auth"]["updatedAt"].as_i64().unwrap(), epoch_before);
    }

    // E. 取消在途请求后私有 IPC 目录零残留
    let cancel_flag = tmp.join("cancel-gate.flag");
    let c_cancel = client.clone();
    let b_cancel = base.clone();
    let flag_str = cancel_flag.to_string_lossy().into_owned();
    let in_flight = tokio::spawn(async move {
        let _ = c_cancel
            .post(format!("{b_cancel}/api/playback/resolve"))
            .json(&json!({ "song": { "id": "slow-cancel", "sourceId": "bench-native-src", "title": "Cancel", "started": flag_str }, "quality": "lossless" }))
            .send()
            .await;
    });
    let t_wait = Instant::now();
    while !cancel_flag.exists() && t_wait.elapsed() < Duration::from_secs(3) {
        tokio::time::sleep(Duration::from_millis(15)).await;
    }
    assert!(cancel_flag.exists(), "取消测试调用未进入子进程");
    in_flight.abort();
    tokio::time::sleep(Duration::from_millis(180)).await;
    assert_eq!(count_files(&ipc_dir), 0, "取消在途请求后私有 IPC 目录不得残留临时文件");

    let reuse_resolve_avg = reuse_resolve_samples.iter().sum::<f64>() / reuse_resolve_samples.len() as f64;
    let reuse_ttfa_avg = reuse_ttfa_samples.iter().sum::<f64>() / reuse_ttfa_samples.len() as f64;
    println!(
        "[BENCH_LOCAL_LOOPBACK] cold_resolve_ms={cold_resolve_ms:.2} cold_ttfa_ms={cold_ttfa_ms:.2} | prewarm_resolve_ms={prewarm_resolve_ms:.2} prewarm_ttfa_ms={prewarm_ttfa_ms:.2} | reuse_resolve_avg_ms={reuse_resolve_avg:.2} reuse_ttfa_avg_ms={reuse_ttfa_avg:.2}"
    );

    server.abort();
    let _ = fs::remove_dir_all(&tmp);
}
