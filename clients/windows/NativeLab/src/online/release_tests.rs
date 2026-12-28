// 隔离模拟更高版本、离线、错包缺摘要、无人点击提示、取消、防重与防并发的自动更新回归测试。
use super::*;
use crate::{model::Model, shell::{Cmd, Panel}};
use std::{io::{BufRead, BufReader, Write}, net::TcpListener, sync::{atomic::{AtomicBool, AtomicUsize, Ordering}, Arc, Mutex}, thread};

const DEMO_SHA: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

fn next_version(delta: u16) -> String {
    let [maj, min, pat] = version(VERSION).expect("有效三段版本号");
    match pat.checked_add(delta) {
        Some(p) => format!("{maj}.{min}.{p}"),
        None => format!("{maj}.{}.0", min + 1),
    }
}

fn candidate(suffix: &str) -> Value {
    let name = format!("Coda-Omni-1.2.4-Windows-x64-{suffix}");
    json!({"ok":true,"hasUpdate":true,"currentVersion":"1.2.3","latestVersion":"1.2.4",
        "assetName":name,"assetSize":3,"assetUrl":format!("{ORIGIN}/v1.2.4/{name}"),"assetSha256":DEMO_SHA})
}

fn official_check_response(current: &str, latest: &str, size: u64, sha: &str) -> Value {
    let name = format!("Coda-Omni-{latest}-Windows-x64-Full-Setup.exe");
    json!({"ok":true,"status":"update_available","hasUpdate":true,"currentVersion":current,
        "latestVersion":latest,"assetName":name,"assetSize":size,
        "assetUrl":format!("{ORIGIN}/v{latest}/{name}"),"assetSha256":sha,
        "releaseNotes":format!("## v{latest}\n- 修复并统一 Windows 完整包自动更新")})
}

struct MockBridgeState {
    check_resp: Mutex<Value>,
    check_delay_ms: AtomicUsize,
    check_calls: AtomicUsize,
    download_calls: AtomicUsize,
    bootstrap_calls: AtomicUsize,
    hot_refresh_calls: AtomicUsize,
    last_check_path: Mutex<String>,
    updates_dir: PathBuf,
    download_state: Mutex<String>,
    download_bytes: Vec<u8>,
    download_sha: String,
    download_version: Mutex<String>,
    download_name: Mutex<String>,
    stop: AtomicBool,
}

struct MockBridgeServer {
    port: u16,
    state: Arc<MockBridgeState>,
    handle: Option<thread::JoinHandle<()>>,
}

impl Drop for MockBridgeServer {
    fn drop(&mut self) {
        self.state.stop.store(true, Ordering::Release);
        let _ = std::net::TcpStream::connect(("127.0.0.1", self.port));
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

impl MockBridgeServer {
    fn start(updates_dir: PathBuf, initial_check: Value) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let state = Arc::new(MockBridgeState {
            check_resp: Mutex::new(initial_check), check_delay_ms: AtomicUsize::new(0),
            check_calls: AtomicUsize::new(0), download_calls: AtomicUsize::new(0),
            bootstrap_calls: AtomicUsize::new(0), hot_refresh_calls: AtomicUsize::new(0),
            last_check_path: Mutex::new(String::new()), updates_dir,
            download_state: Mutex::new("ready".into()), download_bytes: b"abc".to_vec(),
            download_sha: DEMO_SHA.into(), download_version: Mutex::new(String::new()),
            download_name: Mutex::new(String::new()), stop: AtomicBool::new(false),
        });
        let st = state.clone();
        let handle = thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                if st.stop.load(Ordering::Acquire) {
                    break;
                }
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut req_line = String::new();
                if reader.read_line(&mut req_line).unwrap_or(0) == 0 {
                    continue;
                }
                let mut content_len = 0usize;
                loop {
                    let mut line = String::new();
                    if reader.read_line(&mut line).unwrap_or(0) == 0
                        || line == "\r\n"
                        || line == "\n"
                    {
                        break;
                    }
                    if let Some((k, v)) = line.split_once(':') {
                        if k.eq_ignore_ascii_case("content-length") {
                            content_len = v.trim().parse().unwrap_or(0);
                        }
                    }
                }
                let mut body = vec![0u8; content_len];
                if content_len > 0 {
                    let _ = reader.read_exact(&mut body);
                }
                let mut parts = req_line.split_whitespace();
                let method = parts.next().unwrap_or("");
                let path = parts.next().unwrap_or("");
                let resp_json = if method == "GET" && path.starts_with("/api/update/check") {
                    let delay = st.check_delay_ms.load(Ordering::Acquire);
                    if delay > 0 {
                        thread::sleep(Duration::from_millis(delay as u64));
                    }
                    st.check_calls.fetch_add(1, Ordering::AcqRel);
                    *st.last_check_path.lock().unwrap() = path.to_string();
                    st.check_resp.lock().unwrap().clone()
                } else if method == "POST" && path == "/api/update/download" {
                    st.download_calls.fetch_add(1, Ordering::AcqRel);
                    let req_body: Value = serde_json::from_slice(&body).unwrap_or_default();
                    let name = req_body["assetName"].as_str().unwrap_or("").to_string();
                    let ver = req_body["version"].as_str().unwrap_or("").to_string();
                    *st.download_name.lock().unwrap() = name.clone();
                    *st.download_version.lock().unwrap() = ver;
                    if *st.download_state.lock().unwrap() == "ready" && !name.is_empty() {
                        let _ = fs::create_dir_all(&st.updates_dir);
                        let _ = fs::write(st.updates_dir.join(&name), &st.download_bytes);
                    }
                    json!({"ok": true, "state": "downloading", "assetName": name})
                } else if method == "GET" && path == "/api/update/status" {
                    let name = st.download_name.lock().unwrap().clone();
                    let ver = st.download_version.lock().unwrap().clone();
                    let state_name = st.download_state.lock().unwrap().clone();
                    let file_path = st.updates_dir.join(&name);
                    json!({"state":state_name,"version":ver,"assetName":name,
                        "downloadedBytes":st.download_bytes.len(),"totalBytes":st.download_bytes.len(),
                        "percent":100.0,"filePath":file_path,"sha256":st.download_sha,"message":"done"})
                } else if method == "POST" && path == "/api/update/hot-refresh" {
                    st.hot_refresh_calls.fetch_add(1, Ordering::AcqRel);
                    json!({"ok": true, "version": VERSION, "activePlatforms": 0})
                } else if path.starts_with("/api/bootstrap") {
                    st.bootstrap_calls.fetch_add(1, Ordering::AcqRel);
                    json!({"configured": false, "availablePlatforms": []})
                } else if path == "/api/plugins" {
                    json!({"sources": []})
                } else {
                    json!({"ok": true})
                };
                let bytes = resp_json.to_string().into_bytes();
                let header = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    bytes.len()
                );
                let mut writer = stream;
                let _ = writer.write_all(header.as_bytes());
                let _ = writer.write_all(&bytes);
                let _ = writer.flush();
            }
        });
        Self {
            port,
            state,
            handle: Some(handle),
        }
    }
}

fn drain_model(m: &mut Model) {
    let start = Instant::now();
    while m.online.busy() {
        assert!(start.elapsed() < Duration::from_secs(10));
        m.update_online();
        thread::sleep(Duration::from_millis(10));
    }
    m.update_online();
}

fn temp_root(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "coda-release-{tag}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn rejects_codadelta_and_accepts_only_full_setup() {
    let query = check_url("0.1.18");
    assert_eq!(
        query,
        "/api/update/check?platform=windows&currentVersion=0.1.18"
    );
    assert!(!query.contains("delta"));
    let full = Offer::parse(&candidate("Full-Setup.exe"), "1.2.3")
        .unwrap()
        .unwrap();
    assert_eq!(full.name, "Coda-Omni-1.2.4-Windows-x64-Full-Setup.exe");
    assert!(Offer::parse(
        &candidate(&format!("from-{}.codadelta", "d".repeat(64))),
        "1.2.3",
    )
    .is_err());
    assert!(Offer::parse(&candidate("from-1.codadelta"), "1.2.3").is_err());
    assert!(Offer::parse(&candidate("Setup.exe"), "1.2.3").is_err());
}

#[test]
fn offline_does_not_claim_up_to_date() {
    let mut result =
        json!({"ok":true,"currentVersion":"1.2.3","latestVersion":"1.2.3","status":"offline"});
    assert!(Offer::parse(&result, "1.2.3").is_err());
    result["status"] = json!("up_to_date");
    assert!(Offer::parse(&result, "1.2.3").unwrap().is_none());
}

#[test]
fn rejects_wrong_version_path_digest_or_project() {
    let data = candidate("Full-Setup.exe");
    assert!(Offer::parse(&data, "1.2.3").unwrap().is_some());
    for key in [
        "assetUrl",
        "assetName",
        "currentVersion",
        "latestVersion",
        "assetSha256",
    ] {
        let mut bad = data.clone();
        bad[key] = json!("../other.exe");
        assert!(Offer::parse(&bad, "1.2.3").is_err());
    }
    let mut no_sha = data.clone();
    no_sha["assetSha256"] = Value::Null;
    assert!(Offer::parse(&no_sha, "1.2.3").is_err());
}

#[test]
fn verifies_download_before_handoff_and_blocks_replacement() {
    let offer = Offer::parse(&candidate("Full-Setup.exe"), "1.2.3")
        .unwrap()
        .unwrap();
    let dir = temp_root("verify");
    let path = dir.join(&offer.name);
    fs::write(&path, b"abc").unwrap();
    let mut status = json!({"assetName":offer.name,"state":"ready","version":offer.version,"sha256":offer.sha,"filePath":path,"downloadedBytes":3});
    let guard = offer.verified(&dir, &status).unwrap();
    assert!(fs::write(&path, b"xyz").is_err());
    drop(guard);
    status["filePath"] = json!(dir.join("unrelated.exe"));
    assert!(offer.verified(&dir, &status).is_err());
    status["filePath"] = json!(path);
    fs::write(&path, b"xyz").unwrap();
    assert!(offer.verified(&dir, &status).is_err());
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn auto_check_prompts_without_click_and_cancel_prevents_download_and_repeat() {
    let (v1, v2) = (next_version(1), next_version(2));
    let root = temp_root("auto-prompt");
    let srv = MockBridgeServer::start(root.join(BRIDGE_DATA).join("updates"), official_check_response(VERSION, &v1, 3, DEMO_SHA));
    let mut m = Model::new();
    m.online.attach_mock_client(srv.port, root.clone(), "e".repeat(64));
    assert!(m.online.plugins.is_empty());

    let now = Instant::now();
    let due = now + APP_STARTUP_CHECK_DELAY + Duration::from_secs(1);
    if LAB {
        // 测试通道（LAB=true）永不排程或触发正式应用自动检查。
        assert!(m.online.release.next_check.is_none());
        assert!(!m.online.check_app_update_if_due(true));
        assert!(!m.online.check_app_update_if_due_at(true, due, true));
        assert_eq!(srv.state.check_calls.load(Ordering::Acquire), 0);
        let _ = fs::remove_dir_all(root);
        return;
    }
    assert!(!m.online.check_app_update_if_due_at(true, now, false));
    assert!(!m.online.check_app_update_if_due_at(false, due, false));
    assert!(!m.online.check_app_update_if_due_at(true, due, true));
    assert!(m.online.check_app_update_if_due_at(true, due, false));
    // 并发检查必须被阻止。
    assert!(!m.online.check_app_update_if_due_at(true, due, false));

    drain_model(&mut m);
    assert_eq!(srv.state.check_calls.load(Ordering::Acquire), 1);
    assert_eq!(srv.state.download_calls.load(Ordering::Acquire), 0);
    assert_eq!(srv.state.bootstrap_calls.load(Ordering::Acquire), 0);
    assert_eq!(*srv.state.last_check_path.lock().unwrap(), format!("/api/update/check?platform=windows&currentVersion={VERSION}"));
    assert_eq!(m.shell.panel, Some(Panel::AppUpdate));
    assert!(m.online.release.has_offer());
    assert!(!m.online.release.exit);
    assert!(m.online.release.prompt_summary().contains(&format!("v{v1}")));

    // 插件配置刷新独立于应用更新，不会清除 offer 或重复检查版本。
    m.command(Cmd::DesktopUpdate(true));
    drain_model(&mut m);
    assert_eq!(srv.state.hot_refresh_calls.load(Ordering::Acquire), 1);
    assert_eq!(srv.state.check_calls.load(Ordering::Acquire), 1);
    assert!(m.online.release.has_offer());
    assert_eq!(m.shell.panel, Some(Panel::AppUpdate));

    // 用户点击「暂不更新」/ 取消后关闭弹窗、不下载、保留手动与主界面「发现新版」一键入口且不重复提示同一版本。
    m.command(Cmd::Dismiss);
    assert!(m.shell.leaving);
    m.shell.panel = None;
    m.shell.leaving = false;
    assert_eq!(srv.state.download_calls.load(Ordering::Acquire), 0);
    assert!(m.online.release.has_offer());
    assert_eq!(m.online.release.action(), "更新并重启");
    // 点击主界面「发现新版」徽标可随时重新唤起确认弹窗，再次取消仍不下载。
    m.command(Cmd::Pop(Panel::AppUpdate));
    assert_eq!(m.shell.panel, Some(Panel::AppUpdate));
    m.command(Cmd::Dismiss);
    m.shell.panel = None;
    m.shell.leaving = false;
    assert_eq!(srv.state.download_calls.load(Ordering::Acquire), 0);

    // 保留旧 offer（v1）跨过 6 小时检查周期：
    // 1) 同版本 v1 到期复查仍保留入口，且 prompted_version 独立去重不重复弹窗。
    let before_6h = Instant::now() + APP_CHECK_INTERVAL - Duration::from_secs(10);
    assert!(!m.online.check_app_update_if_due_at(true, before_6h, false));
    let after_6h_same = Instant::now() + APP_CHECK_INTERVAL + Duration::from_secs(1);
    assert!(m.online.check_app_update_if_due_at(true, after_6h_same, false));
    drain_model(&mut m);
    assert_eq!(srv.state.check_calls.load(Ordering::Acquire), 2);
    assert_eq!(m.shell.panel, None);
    assert!(m.online.release.has_offer());
    assert!(m.online.release.prompt_summary().contains(&format!("v{v1}")));

    // 2) 即使 Bridge 重连后再次到点自动检查同一 v1，也不会重复弹窗。
    m.online.simulate_disconnect();
    m.online.attach_mock_client(srv.port, root.clone(), "e".repeat(64));
    let due2 = Instant::now() + APP_STARTUP_CHECK_DELAY + Duration::from_secs(1);
    assert!(m.online.check_app_update_if_due_at(true, due2, false));
    drain_model(&mut m);
    assert_eq!(srv.state.check_calls.load(Ordering::Acquire), 3);
    assert_eq!(m.shell.panel, None);
    assert!(m.online.release.has_offer());

    // 3) 保留旧 offer（不手动清空）跨过 6 小时，远端发布更高版本 v2：更新 offer 并仅弹一次。
    *srv.state.check_resp.lock().unwrap() = official_check_response(VERSION, &v2, 3, DEMO_SHA);
    let after_6h_newer = Instant::now() + APP_CHECK_INTERVAL + Duration::from_secs(1);
    assert!(m.online.check_app_update_if_due_at(true, after_6h_newer, false));
    drain_model(&mut m);
    assert_eq!(srv.state.check_calls.load(Ordering::Acquire), 4);
    assert_eq!(m.shell.panel, Some(Panel::AppUpdate));
    assert!(m.online.release.prompt_summary().contains(&format!("v{v2}")));
    // 取消 v2 后再次跨 6 小时复查同版本 v2，不会重复弹窗。
    m.command(Cmd::Dismiss);
    m.shell.panel = None;
    m.shell.leaving = false;
    let after_6h_same20 = Instant::now() + APP_CHECK_INTERVAL + Duration::from_secs(1);
    assert!(m.online.check_app_update_if_due_at(true, after_6h_same20, false));
    drain_model(&mut m);
    assert_eq!(srv.state.check_calls.load(Ordering::Acquire), 5);
    assert_eq!(m.shell.panel, None);
    assert!(m.online.release.has_offer());

    // 4) 保留旧 offer 跨过 6 小时，远端撤回版本（返回 up_to_date / 无更新）：清除 offer 与角标。
    *srv.state.check_resp.lock().unwrap() = json!({
        "ok": true, "status": "up_to_date", "hasUpdate": false,
        "currentVersion": VERSION, "latestVersion": VERSION
    });
    let after_6h_retract = Instant::now() + APP_CHECK_INTERVAL + Duration::from_secs(1);
    assert!(m.online.check_app_update_if_due_at(true, after_6h_retract, false));
    drain_model(&mut m);
    assert_eq!(srv.state.check_calls.load(Ordering::Acquire), 6);
    assert_eq!(m.shell.panel, None);
    assert!(!m.online.release.has_offer());
    assert_eq!(m.online.release.action(), "检查更新");
    assert!(m.online.release.message.is_empty());

    let _ = fs::remove_dir_all(root);
}

#[test]
fn confirm_downloads_verified_full_and_recovers_on_launch_or_download_failure() {
    if LAB {
        return;
    }
    let v1 = next_version(1);
    let setup_name = format!("Coda-Omni-{v1}-Windows-x64-Full-Setup.exe");
    let root = temp_root("confirm-dl");
    let updates_dir = root.join(BRIDGE_DATA).join("updates");
    let srv = MockBridgeServer::start(
        updates_dir.clone(),
        official_check_response(VERSION, &v1, 3, DEMO_SHA),
    );
    let mut m = Model::new();
    m.online.attach_mock_client(srv.port, root.clone(), "e".repeat(64));
    let due = Instant::now() + APP_STARTUP_CHECK_DELAY + Duration::from_secs(1);
    assert!(m.online.check_app_update_if_due_at(true, due, false));
    drain_model(&mut m);
    assert_eq!(m.shell.panel, Some(Panel::AppUpdate));
    assert_eq!(srv.state.download_calls.load(Ordering::Acquire), 0);

    // 1) 用户确认更新后才发起完整包下载，且连续双击不会并发下载。
    m.command(Cmd::DesktopUpdate(false));
    assert!(m.shell.leaving);
    m.shell.panel = None;
    m.shell.leaving = false;
    m.command(Cmd::DesktopUpdate(false));
    drain_model(&mut m);
    assert_eq!(srv.state.download_calls.load(Ordering::Acquire), 1);
    let downloaded = updates_dir.join(&setup_name);
    assert_eq!(fs::read(&downloaded).unwrap(), b"abc");
    // 测试二进制同目录不含真实 coda-manifest.json，因此在校验通过后、启动安装器前安全停止：
    // 必须返回明确的缺失清单提示、恢复 offer 入口便于重试，且重排 30 分钟退避复查（不会立即重复请求）。
    assert!(!m.online.release.exit);
    assert_eq!(m.online.release.message, NO_MANIFEST);
    assert!(m.online.release.has_offer());
    assert_eq!(m.online.release.action(), "更新并重启");
    let soon = Instant::now() + Duration::from_secs(60);
    assert!(!m.online.check_app_update_if_due_at(true, soon, false));
    let after_backoff = Instant::now() + APP_RETRY_INTERVAL + Duration::from_secs(1);
    assert!(m.online.check_app_update_if_due_at(true, after_backoff, false));
    drain_model(&mut m);
    assert_eq!(srv.state.check_calls.load(Ordering::Acquire), 2);
    assert_eq!(m.shell.panel, None);

    // 2) 下载阶段中断（state=error）：恢复入口且重排 30 分钟退避。
    *srv.state.download_state.lock().unwrap() = "error".into();
    m.command(Cmd::DesktopUpdate(false));
    drain_model(&mut m);
    assert_eq!(srv.state.download_calls.load(Ordering::Acquire), 2);
    assert_eq!(m.online.release.message, "下载中断，请重新检查更新");
    assert!(m.online.release.has_offer());
    assert_eq!(m.online.release.action(), "更新并重启");
    assert!(!m.online.check_app_update_if_due_at(true, Instant::now() + Duration::from_secs(60), false));
    let after_err_backoff = Instant::now() + APP_RETRY_INTERVAL + Duration::from_secs(1);
    assert!(m.online.check_app_update_if_due_at(true, after_err_backoff, false));
    drain_model(&mut m);
    assert_eq!(srv.state.check_calls.load(Ordering::Acquire), 3);

    // 3) 校验/清单不一致（BAD，例如文件摘要不匹配）：退回「检查更新」提供重查，并重排 30 分钟退避。
    *srv.state.download_state.lock().unwrap() = "ready".into();
    let bad_file = updates_dir.join(&setup_name);
    // 篡改服务返回的校验文件大小以触发 BAD。
    *srv.state.check_resp.lock().unwrap() = official_check_response(VERSION, &v1, 999, DEMO_SHA);
    m.online.release.offer = None;
    m.command(Cmd::DesktopUpdate(false));
    drain_model(&mut m);
    assert!(m.online.release.has_offer());
    m.command(Cmd::DesktopUpdate(false));
    drain_model(&mut m);
    assert_eq!(m.online.release.message, BAD);
    assert!(!m.online.release.has_offer());
    assert_eq!(m.online.release.action(), "检查更新");
    assert!(bad_file.is_file());
    assert!(!m.online.check_app_update_if_due_at(true, Instant::now() + Duration::from_secs(60), false));
    let after_bad_backoff = Instant::now() + APP_RETRY_INTERVAL + Duration::from_secs(1);
    assert!(m.online.check_app_update_if_due_at(true, after_bad_backoff, false));
    drain_model(&mut m);

    let _ = fs::remove_dir_all(root);
}

#[test]
fn offline_and_bad_asset_auto_check_stay_silent_while_manual_reports_and_dedups() {
    if LAB {
        return;
    }
    let v1 = next_version(1);
    let root = temp_root("offline-bad");
    let updates_dir = root.join(BRIDGE_DATA).join("updates");
    let offline = json!({"ok":true,"status":"offline","currentVersion":VERSION,"latestVersion":VERSION,"hasUpdate":false});
    let srv = MockBridgeServer::start(updates_dir, offline);
    let mut m = Model::new();
    m.online.attach_mock_client(srv.port, root.clone(), "e".repeat(64));
    let due = Instant::now() + APP_STARTUP_CHECK_DELAY + Duration::from_secs(1);

    // 1. 离线自动检查完全静默，不弹窗、不弹 Toast、不污染文案，并进入重试冷却。
    assert!(m.online.check_app_update_if_due_at(true, due, false));
    drain_model(&mut m);
    assert_eq!(m.shell.panel, None);
    assert!(m.shell.toast.is_empty() && m.shell.ttl == 0.0);
    assert!(m.online.release.message.is_empty());
    assert!(!m.online.check_app_update_if_due_at(true, due + Duration::from_secs(10), false));

    // 2. 手动检查离线时给出明确反馈。
    m.command(Cmd::DesktopUpdate(false));
    drain_model(&mut m);
    assert_eq!(m.online.release.message, "暂时无法连接更新服务，请检查网络后重试");

    // 3. 错包/缺摘要响应：自动检查静默忽略，手动检查报清单不一致且不下载。
    *srv.state.check_resp.lock().unwrap() = json!({
        "ok":true,"status":"update_available","hasUpdate":true,"currentVersion":VERSION,
        "latestVersion":v1,"assetName":"","assetUrl":"","assetSize":0,"assetSha256":null
    });
    m.online.release.message.clear();
    let due_retry = Instant::now() + APP_RETRY_INTERVAL + Duration::from_secs(1);
    assert!(m.online.check_app_update_if_due_at(true, due_retry, false));
    drain_model(&mut m);
    assert_eq!(m.shell.panel, None);
    assert!(m.online.release.message.is_empty());
    assert!(!m.online.release.has_offer());

    m.command(Cmd::DesktopUpdate(false));
    drain_model(&mut m);
    assert_eq!(m.online.release.message, BAD);
    assert!(!m.online.release.has_offer());
    assert_eq!(srv.state.download_calls.load(Ordering::Acquire), 0);

    // 4. 自动检查在途时用户点击手动检查：合并为同一次请求，不并发重复请求。
    let before = srv.state.check_calls.load(Ordering::Acquire);
    srv.state.check_delay_ms.store(120, Ordering::Release);
    *srv.state.check_resp.lock().unwrap() = official_check_response(VERSION, &v1, 3, DEMO_SHA);
    let due_merge = Instant::now() + APP_RETRY_INTERVAL + Duration::from_secs(1);
    assert!(m.online.check_app_update_if_due_at(true, due_merge, false));
    m.command(Cmd::DesktopUpdate(false));
    assert!(m.online.release.busy);
    drain_model(&mut m);
    assert_eq!(srv.state.check_calls.load(Ordering::Acquire), before + 1);
    assert!(m.online.release.has_offer());
    assert_eq!(m.shell.panel, None);
    let _ = fs::remove_dir_all(root);
}

#[test]
fn open_panel_receiving_newer_version_does_not_reprompt_and_retract_clears_badge() {
    if LAB {
        return;
    }
    let (v1, v2) = (next_version(1), next_version(2));
    let root = temp_root("open-panel-b");
    let srv = MockBridgeServer::start(
        root.join(BRIDGE_DATA).join("updates"),
        official_check_response(VERSION, &v1, 3, DEMO_SHA),
    );
    let mut m = Model::new();
    m.online.attach_mock_client(srv.port, root.clone(), "e".repeat(64));
    let due = Instant::now() + APP_STARTUP_CHECK_DELAY + Duration::from_secs(1);
    assert!(m.online.check_app_update_if_due_at(true, due, false));
    drain_model(&mut m);
    assert_eq!(m.shell.panel, Some(Panel::AppUpdate));
    assert!(m.online.release.prompt_summary().contains(&format!("v{v1}")));

    // 旧面板开着展示 v1 时到期收到更高版本 v2：原地更新并同步消费 v2 待提示。
    *srv.state.check_resp.lock().unwrap() = official_check_response(VERSION, &v2, 3, DEMO_SHA);
    let after_6h = Instant::now() + APP_CHECK_INTERVAL + Duration::from_secs(1);
    assert!(m.online.check_app_update_if_due_at(true, after_6h, false));
    drain_model(&mut m);
    assert_eq!(m.shell.panel, Some(Panel::AppUpdate));
    assert!(m.online.release.prompt_summary().contains(&format!("v{v2}")));
    assert!(!m.online.release.pending_prompt);
    assert_eq!(m.online.release.prompted_version.as_deref(), Some(v2.as_str()));

    // 关闭弹窗后再 tick 不得重弹 v2。
    m.command(Cmd::Dismiss);
    m.shell.panel = None;
    m.shell.leaving = false;
    m.update_online();
    m.update_online();
    assert_eq!(m.shell.panel, None);
    assert!(m.online.release.has_offer());

    // 暂时离线保留旧角标；远端撤包（标签仍在但无有效 Full）清除过期角标且静默。
    *srv.state.check_resp.lock().unwrap() =
        json!({"ok":true,"status":"offline","currentVersion":VERSION,"latestVersion":VERSION,"hasUpdate":false});
    assert!(m.online.check_app_update_if_due_at(true, Instant::now() + APP_CHECK_INTERVAL + Duration::from_secs(1), false));
    drain_model(&mut m);
    assert!(m.online.release.has_offer());
    assert_eq!(m.shell.panel, None);

    *srv.state.check_resp.lock().unwrap() = json!({
        "ok":true,"status":"update_available","hasUpdate":true,"currentVersion":VERSION,
        "latestVersion":v2,"assetName":"","assetUrl":"","assetSize":0,"assetSha256":null
    });
    assert!(m.online.check_app_update_if_due_at(true, Instant::now() + APP_RETRY_INTERVAL + Duration::from_secs(1), false));
    drain_model(&mut m);
    assert!(!m.online.release.has_offer() && m.online.release.action() == "检查更新");
    assert!(m.online.release.message.is_empty() && m.shell.panel.is_none());
    let _ = fs::remove_dir_all(root);
}

#[test]
fn check_install_manifest_distinguishes_missing_dir_and_reparse() {
    let root = temp_root("manifest-meta");
    let (manifest, target) = (root.join("coda-manifest.json"), root.join("real-target"));
    fs::create_dir_all(&target).unwrap();
    assert_eq!(check_install_manifest(&root), Err(NO_MANIFEST));
    fs::write(&manifest, b"{}").unwrap();
    assert_eq!(check_install_manifest(&root), Ok(()));
    fs::remove_file(&manifest).unwrap();
    fs::create_dir(&manifest).unwrap();
    assert_eq!(check_install_manifest(&root), Err(FAILED));
    fs::remove_dir(&manifest).unwrap();
    let out = std::process::Command::new("cmd")
        .args(["/C", "mklink", "/J"]).arg(&manifest).arg(&target).output();
    if out.as_ref().is_ok_and(|o| o.status.success()) {
        assert_eq!(check_install_manifest(&root), Err(FAILED));
        let _ = fs::remove_dir(&manifest);
    }
    let _ = fs::remove_dir_all(root);
}
