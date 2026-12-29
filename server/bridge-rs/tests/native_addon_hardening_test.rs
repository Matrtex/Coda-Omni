// 原生扩展安全加固与空资料探测回归测试：覆盖同大小同时间戳替换、并发撤权、重启复检、大响应独占文件及空资料单次探测。

use coda_bridge::routes::{create_router, BridgeState};
use coda_bridge::runtime::native_addon::current_target_candidates;
use coda_bridge::runtime::native_addon_worker::{WORKER_ARG, WORKER_RESIDENT_ARG, WORKER_RESULT_PREFIX};
use coda_bridge::runtime::zip_util::sha256_hex;
use serde_json::{json, Value};
use std::fs::{self, File};
use std::io::{BufRead, BufReader, Cursor, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};
use tokio::net::TcpListener;
use zip::write::SimpleFileOptions;
use zip::ZipWriter;

const HARDENING_STUB_RS: &str = r##"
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
    to_c_ptr(format!(r#"{{"name":"hardening-stub","pid":{}}}"#, std::process::id()))
}

#[no_mangle]
pub extern "C" fn coda_addon_invoke(method: *const c_char, req_json: *const c_char) -> *mut c_char {
    let m = unsafe { CStr::from_ptr(method) }.to_string_lossy();
    let req = unsafe { CStr::from_ptr(req_json) }.to_string_lossy();
    match m.as_ref() {
        "ping" => to_c_ptr(format!(r#"{{"ok":{{"pid":{}}}}}"#, std::process::id())),
        "write_audio" => {
            if let Some(out) = extract_json_str(&req, "outputPath") {
                let _ = fs::write(&out, b"ID3_LOCAL_BENCH_AUDIO_FRAME");
            }
            to_c_ptr(format!(r#"{{"ok":{{"pid":{},"mimeType":"audio/mpeg"}}}}"#, std::process::id()))
        }
        "large" => {
            let blob = "B".repeat(300 * 1024);
            to_c_ptr(format!(r#"{{"ok":{{"payload":"{blob}"}}}}"#))
        }
        "slow_gate" => {
            if let Some(flag) = extract_json_str(&req, "started") {
                let _ = fs::write(flag, b"in");
            }
            std::thread::sleep(Duration::from_secs(2));
            to_c_ptr(r#"{"ok":{"done":true}}"#.to_string())
        }
        "crash" => std::process::abort(),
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
    let src = dir.join("hardening_stub.rs");
    fs::write(&src, HARDENING_STUB_RS).expect("write stub");
    let ext = if cfg!(windows) { "dll" } else if cfg!(target_os = "macos") { "dylib" } else { "so" };
    let out = dir.join(format!("hardening_stub.{ext}"));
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
async fn empty_profile_and_membership_probed_once_while_network_error_retries() {
    let tmp = std::env::temp_dir().join(format!("coda-empty-profile-{}", uuid::Uuid::new_v4()));
    fs::create_dir_all(&tmp).unwrap();
    let state = BridgeState::new_without_builtins(tmp.join("bridge-data")).unwrap();
    let app = create_router(state.clone());
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let client = reqwest::Client::builder().no_proxy().build().unwrap();

    let manifest = json!({
        "coda": 1,
        "id": "empty-probe-src",
        "name": "空资料探测源",
        "version": "1.0.0",
        "main": "main.js",
        "sources": [{ "id": "empty-probe-src", "name": "空资料探测源" }]
    })
    .to_string();
    let script = r#"
        module.exports.activate = coda => {
          let probes = 0;
          let failOnce = false;
          coda.sources.register({
            id: 'empty-probe-src',
            capabilities: {
              'auth@1': {
                async restoreSession(creds) {
                  failOnce = !!(creds && creds.cookie === 'FAIL_FIRST');
                },
                async getProfile() {
                  probes += 1;
                  if (failOnce) {
                    failOnce = false;
                    throw new Error('transient network timeout');
                  }
                  return null;
                },
                async getMembership() { return null; }
              },
              'playback.audio@1': {
                async getAudioSource() {
                  return { unavailable: true, reason: 'probes:' + probes };
                }
              }
            }
          });
        };
    "#;
    let zip_bytes = build_zip(&[("plugin.json", manifest.as_bytes()), ("main.js", script.as_bytes())]);
    let _: Value = client
        .post(format!("{base}/api/plugins/install-zip"))
        .body(zip_bytes)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();

    // 场景 1：直接保存一个 profile=None 的登录会话，连续 3 次 GET /api/auth/summary 只能触发 1 次空探测。
    let mut creds = std::collections::HashMap::new();
    creds.insert("cookie".to_string(), "EMPTY_OK".to_string());
    state.auth_store.save("empty-probe-src", creds, None, None);

    let s1: Value = client.get(format!("{base}/api/auth/summary")).send().await.unwrap().json().await.unwrap();
    let s2: Value = client.get(format!("{base}/api/auth/summary")).send().await.unwrap().json().await.unwrap();
    let s3: Value = client.get(format!("{base}/api/auth/summary")).send().await.unwrap().json().await.unwrap();
    assert_eq!(s1["platforms"][0]["auth"]["updatedAt"], s2["platforms"][0]["auth"]["updatedAt"]);
    assert_eq!(s2["platforms"][0]["auth"]["updatedAt"], s3["platforms"][0]["auth"]["updatedAt"]);
    let cnt1: Value = client
        .post(format!("{base}/api/sources/empty-probe-src/invoke"))
        .json(&json!({ "capability": "playback.audio@1", "method": "getAudioSource", "args": [{}, ""] }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(cnt1["result"]["reason"], "probes:1", "成功返回空资料后连续三次 summary 仅应探测一次");

    // 场景 2：网络报错时不得误记已探测，下次 summary 必须重试并在成功返回空后停止重复探测。
    let mut creds_err = std::collections::HashMap::new();
    creds_err.insert("cookie".to_string(), "FAIL_FIRST".to_string());
    let _ = state
        .plugin_manager
        .invoke_capability("empty-probe-src", "auth@1", "restoreSession", &[json!({ "cookie": "FAIL_FIRST" })])
        .await;
    state.auth_store.save("empty-probe-src", creds_err, None, None);

    let _: Value = client.get(format!("{base}/api/auth/summary")).send().await.unwrap().json().await.unwrap();
    let _: Value = client.get(format!("{base}/api/auth/summary")).send().await.unwrap().json().await.unwrap();
    let _: Value = client.get(format!("{base}/api/auth/summary")).send().await.unwrap().json().await.unwrap();
    let cnt2: Value = client
        .post(format!("{base}/api/sources/empty-probe-src/invoke"))
        .json(&json!({ "capability": "playback.audio@1", "method": "getAudioSource", "args": [{}, ""] }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(cnt2["result"]["reason"], "probes:3", "报错那次重试 + 成功空结果那次，第三次不再重查");

    server.abort();
    let _ = fs::remove_dir_all(&tmp);
}

#[tokio::test]
async fn same_size_same_mtime_tamper_after_restart_concurrent_revoke_and_ipc_cleanup() {
    let tmp = std::env::temp_dir().join(format!("coda-harden-{}", uuid::Uuid::new_v4()));
    fs::create_dir_all(&tmp).unwrap();
    let addon_file = compile_stub(&tmp);
    let addon_bytes = fs::read(&addon_file).unwrap();
    let addon_sha = sha256_hex(&addon_bytes);
    let ext = if cfg!(windows) { "dll" } else if cfg!(target_os = "macos") { "dylib" } else { "so" };
    let addon_rel = format!("native/harden.{ext}");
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
        "id": "harden-demo",
        "name": "安全加固测试源",
        "version": "1.0.0",
        "main": "main.js",
        "permissions": ["native-addon"],
        "nativeAddons": { target_key: { "path": addon_rel, "sha256": addon_sha } },
        "sources": [{ "id": "harden-demo", "name": "安全加固测试源" }]
    })
    .to_string();
    let main_js = r#"
        module.exports.activate = coda => coda.sources.register({
          id: 'harden-demo',
          capabilities: {
            'playback.audio@1': {
              async getAudioSource(song) {
                if (song.id === 'ping') {
                  const r = await coda.native.invoke('ping', {});
                  return { unavailable: true, reason: 'pid:' + r.pid };
                }
                if (song.id === 'large') {
                  const r = await coda.native.invoke('large', {});
                  return { unavailable: true, reason: 'len:' + r.payload.length };
                }
                if (song.id === 'slow') {
                  const r = await coda.native.invoke('slow_gate', { started: song.started }, { timeoutMs: 8000 });
                  return { unavailable: true, reason: 'done:' + r.done };
                }
                if (song.id === 'crash') {
                  await coda.native.invoke('crash', {});
                  return { unavailable: true, reason: 'unexpected' };
                }
                return { unavailable: true, reason: 'other' };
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
        .patch(format!("{base}/api/plugins/harden-demo/native-addon"))
        .json(&json!({ "approved": true }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();

    // 1. 大响应走私有 native-ipc 目录且完成后零残留；异常崩溃退出后同样零残留。
    let large_res: Value = client
        .post(format!("{base}/api/sources/harden-demo/invoke"))
        .json(&json!({ "capability": "playback.audio@1", "method": "getAudioSource", "args": [{ "id": "large" }] }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(large_res["result"]["reason"], "len:307200");
    let ipc_dir = data_dir.join("media-blobs").join("native-ipc");
    assert!(ipc_dir.is_dir(), "应使用私有 native-ipc 目录而非公共临时目录");
    assert_eq!(count_files(&ipc_dir), 0, "大响应读取完毕后私有 IPC 目录不得残留临时文件");

    // 2. 并发撤权测试：slow 调用进入子进程后立即撤销授权，在途请求必须被立刻拦截并清理。
    let gate_flag = tmp.join("revoke-gate.flag");
    let c_slow = client.clone();
    let b_slow = base.clone();
    let flag_str = gate_flag.to_string_lossy().into_owned();
    let slow_task = tokio::spawn(async move {
        c_slow
            .post(format!("{b_slow}/api/sources/harden-demo/invoke"))
            .json(&json!({ "capability": "playback.audio@1", "method": "getAudioSource", "args": [{ "id": "slow", "started": flag_str }] }))
            .send()
            .await
            .unwrap()
    });
    let t0 = Instant::now();
    while !gate_flag.exists() && t0.elapsed() < Duration::from_secs(3) {
        tokio::time::sleep(Duration::from_millis(15)).await;
    }
    assert!(gate_flag.exists(), "slow 调用未进入子进程");
    let revoke_resp: Value = client
        .patch(format!("{base}/api/plugins/harden-demo/native-addon"))
        .json(&json!({ "approved": false }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(revoke_resp["plugin"]["nativeAddonApproved"], false);
    let slow_resp = slow_task.await.unwrap();
    assert_eq!(slow_resp.status().as_u16(), 400);
    let slow_body = slow_resp.text().await.unwrap();
    assert!(
        slow_body.contains("授权") || slow_body.contains("异常退出"),
        "并发撤权后在途调用必须立即失败: {slow_body}"
    );
    assert_eq!(count_files(&ipc_dir), 0, "并发撤权/终止后不得残留 IPC 文件");

    // 3. 重新授权 -> 触发崩溃退出 -> 替换同大小同 mtime 字节 -> 重启子进程必须实算 SHA-256 并 fail-closed！
    let _: Value = client
        .patch(format!("{base}/api/plugins/harden-demo/native-addon"))
        .json(&json!({ "approved": true }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let crash_resp = client
        .post(format!("{base}/api/sources/harden-demo/invoke"))
        .json(&json!({ "capability": "playback.audio@1", "method": "getAudioSource", "args": [{ "id": "crash" }] }))
        .send()
        .await
        .unwrap();
    assert_eq!(crash_resp.status().as_u16(), 400);
    assert_eq!(count_files(&ipc_dir), 0, "子进程异常退出后不得残留 IPC 文件");

    let installed_addon = data_dir.join("plugins").join("harden-demo").join(&addon_rel);
    let orig_meta = fs::metadata(&installed_addon).unwrap();
    let orig_mtime = orig_meta.modified().unwrap();
    let mut same_len = fs::read(&installed_addon).unwrap();
    let last_idx = same_len.len() - 1;
    same_len[last_idx] ^= 0x01;
    assert_eq!(same_len.len() as u64, orig_meta.len());
    {
        let mut f = File::create(&installed_addon).unwrap();
        f.write_all(&same_len).unwrap();
        f.flush().unwrap();
        f.set_modified(orig_mtime).unwrap();
    }
    assert_eq!(fs::metadata(&installed_addon).unwrap().len(), orig_meta.len());
    assert_eq!(fs::metadata(&installed_addon).unwrap().modified().unwrap(), orig_mtime);

    let tamper_resp = client
        .post(format!("{base}/api/sources/harden-demo/invoke"))
        .json(&json!({ "capability": "playback.audio@1", "method": "getAudioSource", "args": [{ "id": "ping" }] }))
        .send()
        .await
        .unwrap();
    assert_eq!(tamper_resp.status().as_u16(), 400);
    let tamper_body = tamper_resp.text().await.unwrap();
    assert!(tamper_body.contains("SHA-256"), "同大小同时间戳替换必须在重启加载时被 SHA-256 拦下: {tamper_body}");

    server.abort();
    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn resident_worker_rejects_preexisting_or_symlink_response_file() {
    let tmp = std::env::temp_dir().join(format!("coda-resp-excl-{}", uuid::Uuid::new_v4()));
    fs::create_dir_all(&tmp).unwrap();
    let addon_file = compile_stub(&tmp);
    let worker_bin = env!("CARGO_BIN_EXE_coda-bridge");

    let mut child = Command::new(worker_bin)
        .arg(WORKER_ARG)
        .arg(WORKER_RESIDENT_ARG)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn resident worker");
    let mut stdin = child.stdin.take().unwrap();
    let mut stdout = BufReader::new(child.stdout.take().unwrap());

    writeln!(stdin, "{}", json!({ "addonPath": addon_file.to_string_lossy() })).unwrap();
    stdin.flush().unwrap();
    let read_reply = |reader: &mut BufReader<_>| -> Value {
        loop {
            let mut line = String::new();
            let n = reader.read_line(&mut line).unwrap();
            assert!(n > 0, "worker exited unexpectedly");
            if let Some(rest) = line.trim_end_matches(['\r', '\n']).strip_prefix(WORKER_RESULT_PREFIX) {
                return serde_json::from_str(rest).unwrap();
            }
        }
    };
    let ready = read_reply(&mut stdout);
    assert_eq!(ready["ready"], true);

    // 1. 响应路径已存在：必须拒绝覆盖并返回 worker-io 错误。
    let existing = tmp.join("preexisting.json");
    fs::write(&existing, b"DO_NOT_OVERWRITE").unwrap();
    writeln!(
        stdin,
        "{}",
        json!({ "id": 1, "action": "invoke", "method": "large", "reqJson": "{}", "responsePath": existing.to_string_lossy() })
    )
    .unwrap();
    stdin.flush().unwrap();
    let r1 = read_reply(&mut stdout);
    assert_eq!(r1["error"]["code"], "worker-io", "已存在路径必须独占失败: {r1}");
    assert_eq!(fs::read(&existing).unwrap(), b"DO_NOT_OVERWRITE");

    // 2. 符号链接/重解析点拦截：
    //    (a) 若当前账户支持文件符号链接，验证目标文件符号链接被拒绝；
    //    (b) 在 Windows 下额外通过无需管理员权限的目录联接点 (mklink /J) 验证重解析点父目录被拒绝。
    let target = tmp.join("victim.txt");
    fs::write(&target, b"VICTIM").unwrap();
    let link_path = tmp.join("link.json");
    #[cfg(windows)]
    let link_ok = std::os::windows::fs::symlink_file(&target, &link_path).is_ok();
    #[cfg(unix)]
    let link_ok = std::os::unix::fs::symlink(&target, &link_path).is_ok();
    if link_ok {
        writeln!(
            stdin,
            "{}",
            json!({ "id": 2, "action": "invoke", "method": "large", "reqJson": "{}", "responsePath": link_path.to_string_lossy() })
        )
        .unwrap();
        stdin.flush().unwrap();
        let r2 = read_reply(&mut stdout);
        assert_eq!(r2["error"]["code"], "worker-io", "符号链接响应路径必须被拦截: {r2}");
        assert_eq!(fs::read(&target).unwrap(), b"VICTIM");
    }

    #[cfg(windows)]
    {
        let real_dir = tmp.join("real-target-dir");
        fs::create_dir_all(&real_dir).unwrap();
        let junction_dir = tmp.join("junction-ipc");
        let j_status = Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(&junction_dir)
            .arg(&real_dir)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .expect("run mklink /J");
        assert!(j_status.success(), "Windows mklink /J 应无需管理员权限创建重解析点");
        let via_junction = junction_dir.join("escape.json");
        writeln!(
            stdin,
            "{}",
            json!({ "id": 22, "action": "invoke", "method": "large", "reqJson": "{}", "responsePath": via_junction.to_string_lossy() })
        )
        .unwrap();
        stdin.flush().unwrap();
        let r_j = read_reply(&mut stdout);
        assert_eq!(r_j["error"]["code"], "worker-io", "NTFS 目录联接点(重解析点)必须被拒绝: {r_j}");
        assert!(!real_dir.join("escape.json").exists(), "重解析点目标目录不得被写入");
        let _ = fs::remove_dir(&junction_dir);
    }

    writeln!(stdin, "{}", json!({ "id": 3, "action": "shutdown" })).unwrap();
    let _ = stdin.flush();
    drop(stdin);
    let _ = child.wait();
    let _ = fs::remove_dir_all(&tmp);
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

    // 保存已登录且无头像会话，用于验证连续播放期间触发 /api/auth/summary 不中断播放。
    let mut creds = std::collections::HashMap::new();
    creds.insert("cookie".to_string(), "BENCH=1".to_string());
    state.auth_store.save("bench-native-src", creds, Some(json!({ "nickname": "基准听友", "avatarUrl": "" })), Some(json!({ "isVip": true })));

    let ipc_dir = data_dir.join("media-blobs").join("native-ipc");

    // A. 冷启动（先确保无常驻子进程）-> 首次 resolve_playback + 首字节拉取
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

    // B. 复用常驻子进程（连续多首不同曲目，避开 media_cache 命中）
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

    // C. 预热后再起播：关闭旧 worker -> 重新启用插件触发 lifecycle::spawn_prewarm_if_approved -> 等待预热就绪 -> 首播解析与首声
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
    // 触发一次轻量 auth/summary 激活插件并让后台 spawn_prewarm_if_approved 完成预热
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

    // D. 连续播放期间并发触发 /api/auth/summary 资料刷新：不得导致播放解析返回 409/失败或变动会话 updatedAt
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

    // E. 取消在途请求后私有 native-ipc 目录必须零残留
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
