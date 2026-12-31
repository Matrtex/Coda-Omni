// 回归验证无头像账号刷新不中断播放、常驻原生扩展复用与缓存、3 符号零 Base64 直写发布、大响应文件回传及切歌取消强杀孤儿进程。

use coda_bridge::routes::{create_router, BridgeState};
use coda_bridge::runtime::native_addon::current_target_candidates;
use coda_bridge::runtime::zip_util::sha256_hex;
use serde_json::{json, Value};
use std::io::{Cursor, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};
use tokio::net::TcpListener;
use zip::write::SimpleFileOptions;
use zip::ZipWriter;

#[path = "support/segments.rs"]
mod segments;

const RESIDENT_STUB_RS: &str = r##"
use std::ffi::{c_char, CStr, CString};
use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

static INFO_COUNT: AtomicU64 = AtomicU64::new(0);
static CALL_COUNT: AtomicU64 = AtomicU64::new(0);

#[repr(C)]
pub struct CodaBuffer {
    pub data: *mut u8,
    pub len: usize,
    pub capacity: usize,
}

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
    let count = INFO_COUNT.fetch_add(1, Ordering::SeqCst) + 1;
    let pid = std::process::id();
    to_c_ptr(format!(r#"{{"name":"resident-stub","pid":{pid},"infoCalls":{count}}}"#))
}

#[no_mangle]
pub extern "C" fn coda_addon_invoke(method: *const c_char, req_json: *const c_char) -> *mut c_char {
    let m = unsafe { CStr::from_ptr(method) }.to_string_lossy();
    let req = unsafe { CStr::from_ptr(req_json) }.to_string_lossy();
    let pid = std::process::id();
    let seq = CALL_COUNT.fetch_add(1, Ordering::SeqCst) + 1;
    match m.as_ref() {
        "ping" => to_c_ptr(format!(r#"{{"ok":{{"pid":{pid},"seq":{seq}}}}}"#)),
        "large" => {
            let blob = "A".repeat(320 * 1024);
            to_c_ptr(format!(r#"{{"ok":{{"pid":{pid},"seq":{seq},"payload":"{blob}"}}}}"#))
        }
        "slow_write" => {
            let started = extract_json_str(&req, "startedMarker").unwrap_or_default();
            let marker = extract_json_str(&req, "wasteMarker").unwrap_or_default();
            if !started.is_empty() {
                let _ = fs::write(&started, b"started");
            }
            std::thread::sleep(Duration::from_secs(3));
            if !marker.is_empty() {
                let _ = fs::write(&marker, b"ORPHAN_WASTE");
            }
            to_c_ptr(format!(r#"{{"ok":{{"pid":{pid},"seq":{seq},"done":true}}}}"#))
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

#[no_mangle]
pub extern "C" fn coda_plugin_abi_version() -> u32 { 1 }

#[no_mangle]
pub unsafe extern "C" fn coda_plugin_call(
    op_utf8: *const c_char,
    req_json_utf8: *const c_char,
    work_dir_utf8: *const c_char,
    out: *mut CodaBuffer,
) -> i32 {
    let op = unsafe { CStr::from_ptr(op_utf8) }.to_string_lossy();
    let req = unsafe { CStr::from_ptr(req_json_utf8) }.to_string_lossy();
    let work_dir = if work_dir_utf8.is_null() {
        String::new()
    } else {
        unsafe { CStr::from_ptr(work_dir_utf8) }.to_string_lossy().into_owned()
    };
    let pid = std::process::id();
    let seq = CALL_COUNT.fetch_add(1, Ordering::SeqCst) + 1;
    let body = match op.as_ref() {
        "info" => r#"{"ok":true,"methods":["stream_open","stream_fetch_segment","stream_close"]}"#.to_string(),
        "stream_open" | "stream_fetch_segment" | "stream_close" => stream(&op, &req, Path::new(&work_dir)),
        "resolve_local" => {
            let name = format!("track-{seq}.m4a");
            let dest = Path::new(&work_dir).join(&name);
            let _ = fs::write(&dest, b"CODA_ZERO_BASE64_LOCAL_AUDIO");
            format!(r#"{{"ok":true,"pid":{pid},"seq":{seq},"relativePath":"{name}","mimeType":"audio/mp4","ext":"m4a"}}"#)
        }
        "slow_cancel_call" => {
            let started = extract_json_str(&req, "startedMarker").unwrap_or_default();
            let marker = extract_json_str(&req, "wasteMarker").unwrap_or_default();
            if !started.is_empty() {
                let _ = fs::write(&started, b"started");
            }
            std::thread::sleep(Duration::from_secs(3));
            if !marker.is_empty() {
                let _ = fs::write(&marker, b"ORPHAN_WASTE");
            }
            format!(r#"{{"ok":true,"pid":{pid},"seq":{seq}}}"#)
        }
        _ => r#"{"ok":false,"code":"unsupported_op","message":"fallback"}"#.to_string(),
    };
    let rc = if body.contains("unsupported_op") { 1 } else { 0 };
    let mut boxed = body.into_bytes().into_boxed_slice();
    let len = boxed.len();
    let data = boxed.as_mut_ptr();
    std::mem::forget(boxed);
    unsafe {
        *out = CodaBuffer { data, len, capacity: len };
    }
    rc
}

#[no_mangle]
pub unsafe extern "C" fn coda_plugin_buffer_free(buf: *mut CodaBuffer) {
    if !buf.is_null() {
        let slot = unsafe { &mut *buf };
        if !slot.data.is_null() {
            let slice = std::ptr::slice_from_raw_parts_mut(slot.data, slot.len);
            drop(unsafe { Box::from_raw(slice) });
        }
        slot.data = std::ptr::null_mut();
        slot.len = 0;
        slot.capacity = 0;
    }
}
"##;

fn compile_stub(dir: &Path) -> PathBuf {
    let src = dir.join("resident_stub.rs");
    std::fs::write(dir.join("segments.mp4"), segments::AUDIO).unwrap();
    std::fs::write(&src, format!("{}\n{}", RESIDENT_STUB_RS, segments::STUB)).expect("write resident_stub.rs");
    let ext = if cfg!(windows) { "dll" } else if cfg!(target_os = "macos") { "dylib" } else { "so" };
    let out = dir.join(format!("resident_stub.{ext}"));
    let status = Command::new("rustc")
        .arg("--crate-type=cdylib")
        .arg("--edition=2021")
        .arg("-O")
        .arg(&src)
        .arg("-o")
        .arg(&out)
        .status()
        .expect("run rustc");
    assert!(status.success(), "rustc failed to build resident stub");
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

#[tokio::test]
async fn avatarless_profile_refresh_keeps_updated_at_and_skips_redundant_fetches() {
    let tmp = std::env::temp_dir().join(format!("coda-auth-stall-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&tmp).unwrap();
    let state = BridgeState::new_without_builtins(tmp.join("bridge-data")).unwrap();
    let app = create_router(state);
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let client = reqwest::Client::builder().no_proxy().build().unwrap();

    let manifest = json!({
        "coda": 1,
        "id": "avatarless-src",
        "name": "无头像测试源",
        "version": "1.0.0",
        "main": "main.js",
        "sources": [{ "id": "avatarless-src", "name": "无头像测试源" }]
    })
    .to_string();
    let script = r#"
        module.exports.activate = coda => {
          let profileFetches = 0;
          coda.sources.register({
            id: 'avatarless-src',
            capabilities: {
              'auth@1': {
                async restoreSession() {},
                async getProfile() {
                  profileFetches += 1;
                  return { nickname: '无头像账号', storefront: 'CN', fetches: profileFetches };
                },
                async getMembership() {
                  return { isVip: true, label: 'VIP' };
                }
              }
            }
          });
        };
    "#;

    let zip_bytes = build_zip(&[("plugin.json", manifest.as_bytes()), ("main.js", script.as_bytes())]);
    let inst: Value = client
        .post(format!("{base}/api/plugins/install-zip"))
        .body(zip_bytes)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(inst["plugin"]["active"], true);

    let login: Value = client
        .post(format!("{base}/api/sources/avatarless-src/auth/cookie"))
        .json(&json!({ "cookie": "TOKEN=abc" }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(login["loggedIn"], true);

    let s1: Value = client.get(format!("{base}/api/auth/summary")).send().await.unwrap().json().await.unwrap();
    let a1 = &s1["platforms"][0]["auth"];
    let epoch1 = a1["updatedAt"].as_i64().unwrap();
    let fetches1 = a1["profile"]["fetches"].as_i64().unwrap();

    tokio::time::sleep(Duration::from_millis(20)).await;
    let s2: Value = client.get(format!("{base}/api/auth/summary")).send().await.unwrap().json().await.unwrap();
    let a2 = &s2["platforms"][0]["auth"];
    let epoch2 = a2["updatedAt"].as_i64().unwrap();
    let fetches2 = a2["profile"]["fetches"].as_i64().unwrap();

    let s3: Value = client.get(format!("{base}/api/auth/summary")).send().await.unwrap().json().await.unwrap();
    let a3 = &s3["platforms"][0]["auth"];
    let epoch3 = a3["updatedAt"].as_i64().unwrap();
    let fetches3 = a3["profile"]["fetches"].as_i64().unwrap();

    // 多次刷新摘要时 updatedAt（会话纪元）绝不变动，且不会反复调用 getProfile。
    assert_eq!(epoch1, epoch2);
    assert_eq!(epoch2, epoch3);
    assert_eq!(fetches1, fetches2);
    assert_eq!(fetches2, fetches3);

    server.abort();
    let _ = std::fs::remove_dir_all(&tmp);
}

#[tokio::test]
async fn resident_native_worker_reuses_process_publishes_local_file_and_kills_on_cancel() {
    let tmp = std::env::temp_dir().join(format!("coda-resident-e2e-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&tmp).unwrap();
    let addon_file = compile_stub(&tmp);
    let addon_bytes = std::fs::read(&addon_file).unwrap();
    let addon_sha = sha256_hex(&addon_bytes);
    let ext = if cfg!(windows) { "dll" } else if cfg!(target_os = "macos") { "dylib" } else { "so" };
    let addon_rel = format!("native/resident.{ext}");
    let target_key = current_target_candidates()[0];

    std::env::set_var("CODA_NATIVE_WORKER_BIN", env!("CARGO_BIN_EXE_coda-bridge"));

    let data_dir = tmp.join("bridge-data");
    let state = BridgeState::new_without_builtins(data_dir.clone()).unwrap();
    let app = create_router(state);
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let client = reqwest::Client::builder().no_proxy().build().unwrap();

    let started_marker = tmp.join("cancel-started.flag");
    let waste_marker = tmp.join("orphan-waste.flag");

    let manifest = json!({
        "coda": 1,
        "id": "resident-demo",
        "name": "常驻原生测试源",
        "version": "1.0.0",
        "main": "main.js",
        "permissions": ["native-addon"],
        "nativeAddons": { target_key: { "path": addon_rel, "sha256": addon_sha } },
        "sources": [{
            "id": "resident-demo",
            "name": "常驻原生测试源",
            "profile": {
                "defaultQuality": "aac-256",
                "supportsQualitySwitch": false,
                "playback": { "resolveTimeoutMs": 20000 },
                "qualities": [{ "id": "aac-256", "label": "AAC 256K", "available": true, "selectable": true }]
            }
        }]
    })
    .to_string();

    let main_js = r#"
        module.exports.activate = coda => coda.sources.register({
          id: 'resident-demo',
          capabilities: {
            'playback.audio@1': {
              async prefetchTrack() {
                await coda.native.call('core', 'slow_cancel_call', {});
                return true;
              },
              async getAudioSource(song, q) {
                if (song.id === 'stall_candidate') {
                  try {
                    await coda.native.call('core', 'stream_open', {song, quality:q}, {timeoutMs:1000});
                    return {unavailable:true, reason:'unexpected-success'};
                  } catch (e) { return {unavailable:true, reason:'timeout'}; }
                }
                if (song.id === 'unpublished') {
                  await coda.native.call('core', 'stream_open', {song, quality: q});
                  return { unavailable:true, reason:'failed' };
                }
                if (song.id === 'segmented' || song.id === 'candidate') {
                  const d = await coda.native.call('core', 'stream_open', {song, quality: q});
                  if (song.id === 'candidate') d.isTrial = true;
                  return await coda.media.publishSegmentedStream(d, 'core');
                }
                if (song.id === 'reuse') {
                  const avail = await coda.native.isAvailable('core');
                  const i1 = await coda.native.info();
                  const i2 = await coda.native.info();
                  const p1 = await coda.native.invoke('ping', {});
                  const p2 = await coda.native.invoke('ping', {});
                  return { unavailable: true, reason: JSON.stringify({ avail, i1, i2, p1, p2 }) };
                }
                if (song.id === 'local') {
                  const r = await coda.native.call('core', 'resolve_local', {}, { timeoutMs: 15000 });
                  const pub = coda.media.publishLocalFile(r.relativePath, { mimeType: r.mimeType, ttlMs: 600000 });
                  return { url: pub.url, mimeType: pub.mimeType, quality: q };
                }
                if (song.id === 'traversal') {
                  try {
                    coda.media.publishLocalFile('../escape.m4a', { mimeType: 'audio/mp4' });
                    return { unavailable: true, reason: 'unexpected-ok' };
                  } catch (e) {
                    return { unavailable: true, reason: 'blocked' };
                  }
                }
                if (song.id === 'large') {
                  const res = await coda.native.invoke('large', {});
                  return { unavailable: true, reason: 'len:' + res.payload.length + ':pid:' + res.pid };
                }
                if (song.id === 'slow_cancel') {
                  await coda.native.call('core', 'slow_cancel_call', {
                    startedMarker: song.startedMarker,
                    wasteMarker: song.wasteMarker
                  }, { timeoutMs: 15000 });
                  return { unavailable: true, reason: 'finished' };
                }
                if (song.id === 'after_cancel') {
                  const r = await coda.native.call('core', 'resolve_local', {}, { timeoutMs: 15000 });
                  const pub = coda.media.publishLocalFile(r.relativePath, { mimeType: r.mimeType });
                  return { url: pub.url, mimeType: pub.mimeType, quality: q };
                }
                return { unavailable: true, reason: 'unknown' };
              }
            }
          }
        });
    "#;

    let zip_bytes = build_zip(&[
        ("plugin.json", manifest.as_bytes()),
        ("main.js", main_js.as_bytes()),
        (&addon_rel, &addon_bytes),
    ]);
    let inst: Value = client
        .post(format!("{base}/api/plugins/install-zip"))
        .body(zip_bytes)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(inst["plugin"]["nativeAddonApproved"], true);

    // 1. 验证默认启用后常驻进程 PID 复用、DLL 静态计数递增与 info 缓存命中。

    let reuse: Value = client
        .post(format!("{base}/api/sources/resident-demo/invoke"))
        .json(&json!({
            "capability": "playback.audio@1",
            "method": "getAudioSource",
            "args": [{ "id": "reuse" }, "aac-256"]
        }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let parsed: Value = serde_json::from_str(reuse["result"]["reason"].as_str().unwrap()).unwrap();
    assert_eq!(parsed["avail"], true);
    let info_calls = parsed["i1"]["infoCalls"].as_u64().unwrap();
    assert!((1..=2).contains(&info_calls), "默认启用自动预热后 infoCalls 应在 1..=2 之间: {info_calls}");
    assert_eq!(parsed["i2"]["infoCalls"], info_calls, "第二次 info() 必须命中宿主缓存");
    assert_eq!(parsed["p1"]["pid"], parsed["p2"]["pid"], "连续调用必须复用同一常驻子进程 PID");
    assert_eq!(parsed["p1"]["pid"], parsed["i1"]["pid"], "info 与 invoke 共享同一常驻子进程");
    // isAvailable 先经三符号 ABI 调用一次 info，之后两次 ping 不得重放。
    assert_eq!(parsed["p1"]["seq"], 2);
    assert_eq!(parsed["p2"]["seq"], 3);

    // 2. 验证 3 符号 coda_plugin_call + publishLocalFile 零 Base64 直写与 Range 206 流式播放。
    let play_local: Value = client
        .post(format!("{base}/api/playback/resolve"))
        .json(&json!({
            "song": { "id": "local", "sourceId": "resident-demo", "title": "本地直写测试" },
            "quality": "aac-256",
            "allowQualityDowngrade": false
        }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(play_local["status"], "playable");
    let proxied = play_local["audio"]["proxiedUrl"].as_str().unwrap();
    let range_res = client
        .get(format!("{base}{proxied}"))
        .header("Range", "bytes=5-15")
        .send()
        .await
        .unwrap();
    assert_eq!(range_res.status().as_u16(), 206);
    assert_eq!(range_res.bytes().await.unwrap().as_ref(), b"ZERO_BASE64");

    // 3. 验证 publishLocalFile 拦截路径穿越。
    let trav: Value = client
        .post(format!("{base}/api/sources/resident-demo/invoke"))
        .json(&json!({
            "capability": "playback.audio@1",
            "method": "getAudioSource",
            "args": [{ "id": "traversal" }, "aac-256"]
        }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(trav["result"]["reason"], "blocked");

    // 4. 验证 >256KiB 大响应自动走临时文件通道且完整无损。
    let large: Value = client
        .post(format!("{base}/api/sources/resident-demo/invoke"))
        .json(&json!({
            "capability": "playback.audio@1",
            "method": "getAudioSource",
            "args": [{ "id": "large" }, "aac-256"]
        }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let large_reason = large["result"]["reason"].as_str().unwrap();
    assert!(large_reason.starts_with("len:327680:pid:"), "unexpected large result: {large_reason}");

    // 5. 验证切歌取消立即强杀在途 worker：废曲标记绝不会落地，且下一首立即在 1.5s 内解析成功。
    let cancel_client = reqwest::Client::builder().no_proxy().build().unwrap();
    let req_fut = cancel_client
        .post(format!("{base}/api/playback/resolve"))
        .json(&json!({
            "song": {
                "id": "slow_cancel",
                "sourceId": "resident-demo",
                "title": "待取消慢曲",
                "startedMarker": started_marker.to_string_lossy(),
                "wasteMarker": waste_marker.to_string_lossy()
            },
            "quality": "aac-256",
            "allowQualityDowngrade": false
        }))
        .send();
    let cancel_handle = tokio::spawn(req_fut);
    let wait_start = Instant::now();
    while !started_marker.exists() && wait_start.elapsed() < Duration::from_secs(3) {
        tokio::time::sleep(Duration::from_millis(15)).await;
    }
    assert!(started_marker.exists(), "慢调用未进入原生扩展子进程");
    cancel_handle.abort();
    drop(cancel_client);

    let next_started = Instant::now();
    let next_play: Value = client
        .post(format!("{base}/api/playback/resolve"))
        .json(&json!({
            "song": { "id": "after_cancel", "sourceId": "resident-demo", "title": "切歌后的新曲" },
            "quality": "aac-256",
            "allowQualityDowngrade": false
        }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(next_play["status"], "playable");
    assert!(
        next_started.elapsed() < Duration::from_millis(1800),
        "取消旧曲后新曲解析耗时过长: {:?}",
        next_started.elapsed()
    );
    // 等待原 3s 休眠窗口过完，确认被强杀的孤儿进程没有写出废文件。
    tokio::time::sleep(Duration::from_millis(3200)).await;
    assert!(!waste_marker.exists(), "被取消的孤儿 worker 不得继续写盘");

    segments::exercise(&client, &base, &data_dir).await;

    // 6. 卸载插件后清理常驻进程，确保目录可干净删除。
    let _ = client
        .delete(format!("{base}/api/plugins/resident-demo"))
        .send()
        .await
        .unwrap();
    server.abort();
    let _ = std::fs::remove_dir_all(&tmp);
}
