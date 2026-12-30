// 原生扩展安全加固与资料/会员分项探测回归测试：覆盖运行期与重启后同大小同时间戳替换、并发撤权、子进程校验/私有副本加载、独占响应文件与分项重试。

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
    let status = Command::new("rustc").args(["--crate-type=cdylib", "--edition=2021", "-O"])
        .arg(&src).arg("-o").arg(&out).status().expect("run rustc");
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

fn tamper_same_size_same_mtime(path: &Path) -> (Vec<u8>, std::time::SystemTime) {
    let orig_meta = fs::metadata(path).unwrap();
    let orig_mtime = orig_meta.modified().unwrap();
    let orig_bytes = fs::read(path).unwrap();
    let mut same_len = orig_bytes.clone();
    let last_idx = same_len.len() - 1;
    same_len[last_idx] ^= 0x01;
    assert_eq!(same_len.len() as u64, orig_meta.len());
    {
        let mut f = File::create(path).unwrap();
        f.write_all(&same_len).unwrap();
        f.flush().unwrap();
        f.set_modified(orig_mtime).unwrap();
    }
    assert_eq!(fs::metadata(path).unwrap().len(), orig_meta.len());
    assert_eq!(fs::metadata(path).unwrap().modified().unwrap(), orig_mtime);
    (orig_bytes, orig_mtime)
}

#[tokio::test]
async fn empty_profile_and_membership_partial_failure_retries_only_failed_side() {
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
          let profileCalls = 0;
          let memberCalls = 0;
          let mode = 'EMPTY_OK';
          let failOnce = false;
          coda.sources.register({
            id: 'empty-probe-src',
            capabilities: {
              'auth@1': {
                async restoreSession(creds) {
                  mode = (creds && creds.cookie) || 'EMPTY_OK';
                  failOnce = (mode === 'FAIL_PROFILE' || mode === 'FAIL_MEMBER_ONLY');
                },
                async getProfile() {
                  profileCalls += 1;
                  if (mode === 'FAIL_PROFILE' && failOnce) {
                    failOnce = false;
                    throw new Error('transient profile timeout');
                  }
                  if (mode === 'FAIL_MEMBER_ONLY') {
                    return { nickname: '已拿到资料', avatarUrl: '' };
                  }
                  return null;
                },
                async getMembership() {
                  memberCalls += 1;
                  if (mode === 'FAIL_MEMBER_ONLY' && failOnce) {
                    failOnce = false;
                    throw new Error('transient membership timeout');
                  }
                  if (mode === 'FAIL_MEMBER_ONLY') {
                    return { isVip: true, label: 'VIP' };
                  }
                  return null;
                }
              },
              'playback.audio@1': {
                async getAudioSource() {
                  return { unavailable: true, reason: `p:${profileCalls},m:${memberCalls}` };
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

    // 场景 1：资料与会员均正常返回空，连续 3 次 summary 仅触发 1 次空探测。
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
    assert_eq!(cnt1["result"]["reason"], "p:1,m:1", "空资料/会员成功返回后连续三次 summary 仅各探测一次");

    // 场景 2：profile 成功但 membership 报错 -> 第二次 summary 仅重试 getMembership，不重查 getProfile！
    let mut creds_part = std::collections::HashMap::new();
    creds_part.insert("cookie".to_string(), "FAIL_MEMBER_ONLY".to_string());
    let _ = state
        .plugin_manager
        .invoke_capability("empty-probe-src", "auth@1", "restoreSession", &[json!({ "cookie": "FAIL_MEMBER_ONLY" })])
        .await;
    state.auth_store.save("empty-probe-src", creds_part, None, None);

    let p1: Value = client.get(format!("{base}/api/auth/summary")).send().await.unwrap().json().await.unwrap();
    assert_eq!(p1["platforms"][0]["auth"]["profile"]["nickname"], "已拿到资料");
    assert!(p1["platforms"][0]["auth"]["membership"].is_null());

    let p2: Value = client.get(format!("{base}/api/auth/summary")).send().await.unwrap().json().await.unwrap();
    assert_eq!(p2["platforms"][0]["auth"]["membership"]["isVip"], true, "第二次 summary 必须重试并补回会员信息");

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
    // 场景1(p:1,m:1) + 场景2第一次(p:+1,m:+1) + 场景2第二次仅重试会员(p:+0,m:+1) + 第三次全跳过(p:+0,m:+0) = p:2,m:3
    assert_eq!(cnt2["result"]["reason"], "p:2,m:3", "profile 成功后第二次 summary 必须仅重试 membership");

    server.abort();
    let _ = fs::remove_dir_all(&tmp);
}

#[tokio::test]
async fn same_size_same_mtime_tamper_live_and_after_restart_concurrent_revoke_and_ipc_cleanup() {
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

    // 1. 大响应走私有 native-ipc 目录且完成后零残留。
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

    // 2. 运行中同大小同时间戳原位替换（常驻子进程存活状态下）：必须通过 ChangeTime/ctime 立即识破并强杀拒载。
    let installed_addon = data_dir.join("plugins").join("harden-demo").join(&addon_rel);
    let (orig_bytes, orig_mtime) = tamper_same_size_same_mtime(&installed_addon);
    let live_tamper = client
        .post(format!("{base}/api/sources/harden-demo/invoke"))
        .json(&json!({ "capability": "playback.audio@1", "method": "getAudioSource", "args": [{ "id": "ping" }] }))
        .send()
        .await
        .unwrap();
    assert_eq!(live_tamper.status().as_u16(), 400);
    let live_body = live_tamper.text().await.unwrap();
    assert!(live_body.contains("SHA-256"), "运行中同大小同时间戳替换必须立刻触发 SHA-256 拒载: {live_body}");

    // 恢复原文件并继续验证并发撤权与崩溃重启后的替换拦截。
    {
        let mut f = File::create(&installed_addon).unwrap();
        f.write_all(&orig_bytes).unwrap();
        f.flush().unwrap();
        f.set_modified(orig_mtime).unwrap();
    }

    // 3. 并发停用测试：slow 调用进入子进程后立即停用插件，在途请求必须被立刻终止并清理 IPC 文件。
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
    let disable_resp: Value = client
        .patch(format!("{base}/api/plugins/harden-demo/mode"))
        .json(&json!({ "mode": "disabled" }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(disable_resp["plugin"]["mode"], "disabled");
    let slow_resp = slow_task.await.unwrap();
    assert_eq!(slow_resp.status().as_u16(), 400);
    let slow_body = slow_resp.text().await.unwrap();
    assert!(
        slow_body.contains("停用")
            || slow_body.contains("异常退出")
            || slow_body.contains("取消")
            || slow_body.contains("中止")
            || slow_body.contains("沙盒未返回结果"),
        "并发停用后在途调用必须立即失败: {slow_body}"
    );
    assert_eq!(count_files(&ipc_dir), 0, "并发停用/终止后不得残留 IPC 文件");

    // 4. 重新启用 -> 崩溃退出 -> 同大小同时间戳替换 -> 重启加载必须 fail-closed。
    let _: Value = client
        .patch(format!("{base}/api/plugins/harden-demo/mode"))
        .json(&json!({ "mode": "enabled" }))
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

    let _ = tamper_same_size_same_mtime(&installed_addon);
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
fn resident_worker_verifies_sha_and_rejects_preexisting_or_reparse_response_file() {
    let tmp = std::env::temp_dir().join(format!("coda-resp-excl-{}", uuid::Uuid::new_v4()));
    let staged = tmp.join("staged");
    fs::create_dir_all(&staged).unwrap();
    let addon_file = compile_stub(&tmp);
    let addon_sha = sha256_hex(&fs::read(&addon_file).unwrap());
    let worker_bin = env!("CARGO_BIN_EXE_coda-bridge");

    let read_reply = |reader: &mut BufReader<std::process::ChildStdout>| -> Value {
        loop {
            let mut line = String::new();
            let n = reader.read_line(&mut line).unwrap();
            assert!(n > 0, "worker exited unexpectedly");
            if let Some(rest) = line.trim_end_matches(['\r', '\n']).strip_prefix(WORKER_RESULT_PREFIX) {
                return serde_json::from_str(rest).unwrap();
            }
        }
    };

    // 0. 子进程侧独立校验 SHA-256：错误摘要必须直接 fail-closed，消除父到子 TOCTOU。
    let mut bad_child = Command::new(worker_bin).args([WORKER_ARG, WORKER_RESIDENT_ARG])
        .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null())
        .spawn().expect("spawn bad worker");
    {
        let mut bad_in = bad_child.stdin.take().unwrap();
        let mut bad_out = BufReader::new(bad_child.stdout.take().unwrap());
        writeln!(bad_in, "{}", json!({ "addonPath": addon_file.to_string_lossy(), "expectedSha256": "0".repeat(64), "stagingDir": staged.to_string_lossy() })).unwrap();
        bad_in.flush().unwrap();
        let bad_ready = read_reply(&mut bad_out);
        assert_eq!(bad_ready["ready"], false);
        assert_eq!(bad_ready["error"]["code"], "integrity-error");
    }
    let _ = bad_child.wait();

    // 正常带正确 SHA-256 与 stagingDir 启动常驻子进程。
    let mut child = Command::new(worker_bin).args([WORKER_ARG, WORKER_RESIDENT_ARG])
        .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null())
        .spawn().expect("spawn resident worker");
    let mut stdin = child.stdin.take().unwrap();
    let mut stdout = BufReader::new(child.stdout.take().unwrap());
    writeln!(stdin, "{}", json!({ "addonPath": addon_file.to_string_lossy(), "expectedSha256": addon_sha, "stagingDir": staged.to_string_lossy() })).unwrap();
    stdin.flush().unwrap();
    let ready = read_reply(&mut stdout);
    assert_eq!(ready["ready"], true, "worker init failed: {ready}");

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

    // 2. 符号链接 / Windows NTFS 目录联接点（重解析点）拦截。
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
    assert_eq!(count_files(&staged), 0, "worker 正常退出后私有 staged 副本应自动清理");
    let _ = fs::remove_dir_all(&tmp);
}
