// 原生扩展常驻隔离子进程池：复用已加载动态库进程，支持取消即刻强杀、大响应文件回传与空闲回收。

#[path = "native_addon_child.rs"]
mod child;
pub(crate) use child::confirm_exits;
use child::{ChildGuard, send_line};
use super::verify::{clean_display_path, clear_plugin_cache, verify_exact_path_sha256};
use crate::runtime::js_runtime::CallCancel;
use crate::runtime::native_addon_pool::NativeWorkerPermit;
use crate::runtime::native_addon_worker::{WORKER_ARG, WORKER_RESIDENT_ARG, WORKER_RESULT_PREFIX};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::fs;
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

const MAX_WORKER_STDOUT_BYTES: u64 = 16 * 1024 * 1024;
const MAX_WORKER_STDERR_BYTES: u64 = 64 * 1024;
const RESIDENT_IDLE_TTL: Duration = Duration::from_secs(300);
const REAPER_INTERVAL: Duration = Duration::from_secs(30);
const BOOT_TIMEOUT: Duration = Duration::from_secs(10);
const POLL_STEP: Duration = Duration::from_millis(12);

static NEXT_REQ_ID: AtomicU64 = AtomicU64::new(1);

struct ResidentProcess {
    child: ChildGuard,
    stdin: Option<ChildStdin>,
    rx: mpsc::Receiver<String>,
    stderr_buf: Arc<Mutex<Vec<u8>>>,
    verified_sha256: String,
    last_used: Instant,
}

impl ResidentProcess {
    fn kill_and_reap(&mut self) -> Result<(), String> {
        self.stdin = None;
        self.child.stop()
    }

    fn fail(&mut self, error: (&'static str, String)) -> (&'static str, String) {
        match self.kill_and_reap() {
            Ok(()) => error,
            Err(e) => ("native-worker-unreaped", format!("{}，{e}", error.1)),
        }
    }
}

fn kill_and_record(
    proc_guard: &mut Option<ResidentProcess>,
    _permit: &mut NativeWorkerPermit,
    code: &'static str,
    msg: String,
) -> (&'static str, String) {
    if let Some(mut p) = proc_guard.take() {
        if let Err(reap_err) = p.kill_and_reap() {
            return ("native-worker-unreaped", format!("{msg}，且未能确认子进程回收: {reap_err}"));
        }
    }
    (code, msg)
}

struct WorkerSlot {
    plugin_id: String,
    process: Mutex<Option<ResidentProcess>>,
    foreground: AtomicU64,
}

// 不在持有进程锁时等另一条请求。每片交还槽位后，已排队的前台操作先取锁。
struct Foreground<'a>(&'a AtomicU64);

impl Drop for Foreground<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::AcqRel);
    }
}

#[derive(Default)]
struct PoolState {
    slots: Mutex<HashMap<PathBuf, Arc<WorkerSlot>>>,
}

fn pool() -> &'static PoolState {
    static POOL: OnceLock<PoolState> = OnceLock::new();
    POOL.get_or_init(|| {
        let _ = std::thread::Builder::new()
            .name("coda-addon-reaper".to_string())
            .spawn(|| loop {
                std::thread::sleep(REAPER_INTERVAL);
                reap_idle_workers();
            });
        PoolState::default()
    })
}

fn reap_idle_workers() {
    let entries: Vec<Arc<WorkerSlot>> = pool()
        .slots
        .lock()
        .map(|m| m.values().cloned().collect())
        .unwrap_or_default();
    for slot in entries {
        if let Ok(mut guard) = slot.process.try_lock() {
            if guard
                .as_ref()
                .is_some_and(|p| p.last_used.elapsed() >= RESIDENT_IDLE_TTL)
            {
                *guard = None;
            }
        }
    }
}

struct TempFileGuard(PathBuf);

impl Drop for TempFileGuard {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

fn resolve_worker_executable() -> Result<PathBuf, (&'static str, String)> {
    if let Some(override_bin) = std::env::var_os("CODA_NATIVE_WORKER_BIN") {
        let p = PathBuf::from(override_bin);
        if p.is_file() {
            return Ok(p);
        }
    }
    std::env::current_exe()
        .map_err(|e| ("internal", format!("无法定位原生扩展 worker 可执行文件: {e}")))
}

pub(super) fn has_live_worker_for(canon_addon: &Path, expected_sha: &str) -> bool {
    let slot = pool().slots.lock().ok().and_then(|m| m.get(canon_addon).cloned());
    let Some(slot) = slot else {
        return false;
    };
    let Ok(mut guard) = slot.process.try_lock() else {
        return false;
    };
    guard.as_mut().is_some_and(|p| {
        p.verified_sha256.eq_ignore_ascii_case(expected_sha)
            && matches!(p.child.try_wait(), Ok(None))
    })
}

fn stop_slot(slot: &WorkerSlot) -> Result<(), String> {
    // 撤权时在途调用每个轮询周期都会观察授权表并退出，给它有限的时间归还进程槽。
    let deadline = Instant::now() + Duration::from_millis(850);
    let mut proc = loop {
        match slot.process.try_lock() {
            Ok(guard) => break guard,
            Err(std::sync::TryLockError::Poisoned(e)) => break e.into_inner(),
            Err(_) if Instant::now() >= deadline => return Err("原生扩展进程仍在使用".into()),
            Err(_) => std::thread::sleep(POLL_STEP),
        }
    };
    if let Some(mut p) = proc.take() {
        p.kill_and_reap()?;
    }
    Ok(())
}

pub(super) fn kill_worker_by_path(path: &Path) -> Result<(), String> {
    let slot = pool().slots.lock().map_err(|_| "进程池锁失败")?.get(path).cloned();
    if let Some(slot) = slot {
        stop_slot(&slot)?;
        confirm_exits(&slot.plugin_id)?;
    }
    Ok(())
}

pub fn shutdown_plugin_worker_checked(plugin_id: &str) -> Result<(), String> {
    clear_plugin_cache(plugin_id);
    confirm_exits(plugin_id)?;
    let mut map = pool().slots.lock().map_err(|_| "进程池锁失败")?;
    let mut errors = Vec::new();
    for slot in map.values().filter(|s| s.plugin_id == plugin_id) {
        if let Err(e) = stop_slot(slot) { errors.push(e); }
    }
    if !errors.is_empty() { return Err(errors.join("，")); }
    map.retain(|_, s| s.plugin_id != plugin_id || Arc::strong_count(s) > 1);
    confirm_exits(plugin_id)
}

/// 终止并清理指定插件名下的所有常驻原生扩展子进程及摘要/信息缓存（用于卸载、停用、重装与撤销授权）。
pub fn shutdown_plugin_worker(plugin_id: &str) {
    let _ = shutdown_plugin_worker_checked(plugin_id);
}

fn spawn_resident_process(
    plugin_id: &str,
    addon_path: &Path,
    expected_sha256: &str,
    staging_dir: &Path,
    cancel: Option<&CallCancel>,
    permit: &mut NativeWorkerPermit,
) -> Result<ResidentProcess, (&'static str, String)> {
    // 每次首次加载或重启子进程前，必须对实际待加载文件重算完整 SHA-256 与系统文件身份。
    verify_exact_path_sha256(plugin_id, addon_path, expected_sha256)?;
    let worker_bin = resolve_worker_executable()?;
    let mut cmd = Command::new(&worker_bin);
    cmd.arg(WORKER_ARG)
        .arg(WORKER_RESIDENT_ARG)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .env_clear();

    if let Some(dir) = addon_path.parent() {
        cmd.current_dir(dir);
    }

    // 仅传递系统运行必需的最小环境变量，严禁透传宿主凭据、令牌或代理配置。
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
        for key in ["SystemRoot", "WINDIR", "TEMP", "TMP"] {
            if let Some(val) = std::env::var_os(key) {
                cmd.env(key, val);
            }
        }
    }
    #[cfg(unix)]
    {
        for key in ["LANG", "LC_ALL", "TZ", "TMPDIR"] {
            if let Some(val) = std::env::var_os(key) {
                cmd.env(key, val);
            }
        }
    }

    let child = cmd
        .spawn()
        .map_err(|e| ("native-worker-spawn", format!("启动原生扩展隔离进程失败: {e}")))?;

    let mut child = ChildGuard::new(plugin_id, child);
    let (Some(stdin), Some(stdout)) = (child.pipes().stdin.take(), child.pipes().stdout.take()) else {
        child.stop().map_err(|e| ("native-worker-unreaped", e))?;
        return Err(("native-worker-spawn", "无法获取子进程管道".into()));
    };
    let stderr = child.pipes().stderr.take();
    let (tx, rx) = mpsc::sync_channel::<String>(4);
    std::thread::Builder::new().name("coda-native-output".into()).spawn(move || {
        let mut reader = BufReader::new(stdout);
        loop {
            let mut buf = Vec::new();
            let mut limited = reader.by_ref().take(MAX_WORKER_STDOUT_BYTES);
            match limited.read_until(b'\n', &mut buf) {
                Ok(0) => break,
                Ok(_) => {
                    if !buf.ends_with(b"\n") { break; }
                    let Ok(line) = std::str::from_utf8(&buf) else { break };
                    let trimmed = line.trim_end_matches(['\r', '\n']);
                    if let Some(payload) = trimmed.strip_prefix(WORKER_RESULT_PREFIX) {
                        if tx.send(payload.to_string()).is_err() {
                            break;
                        }
                    }
                }
                Err(_) => break,
            }
        }
    }).map_err(|e| match child.stop() {
        Err(stop) => ("native-worker-unreaped", stop),
        Ok(()) => ("native-worker-spawn", e.to_string()),
    })?;

    let stderr_buf = Arc::new(Mutex::new(Vec::new()));
    if let Some(err_pipe) = stderr {
        let sink = stderr_buf.clone();
        std::thread::Builder::new().name("coda-native-error".into()).spawn(move || {
            let mut raw = Vec::new();
            let _ = err_pipe.take(MAX_WORKER_STDERR_BYTES).read_to_end(&mut raw);
            if let Ok(mut guard) = sink.lock() {
                *guard = raw;
            }
        }).map_err(|e| match child.stop() {
            Err(stop) => ("native-worker-unreaped", stop),
            Ok(()) => ("native-worker-spawn", e.to_string()),
        })?;
    }

    let init_line = json!({
        "addonPath": clean_display_path(addon_path),
        "expectedSha256": expected_sha256,
        "stagingDir": clean_display_path(staging_dir),
    })
    .to_string();
    let mut proc = ResidentProcess {
        child,
        stdin: Some(stdin),
        rx,
        stderr_buf,
        verified_sha256: expected_sha256.to_string(),
        last_used: Instant::now(),
    };

    let deadline = Instant::now() + BOOT_TIMEOUT;
    if let Err(e) = send_line(&mut proc.stdin, init_line, deadline, permit, cancel) {
        return Err(proc.fail(e));
    }
    loop {
        if permit.is_cancelled() {
            if let Err(e) = proc.kill_and_reap() { return Err(("native-worker-unreaped", e)); }
            return Err(("native-reloading", "插件正在更新或停用，已中止原生扩展调用".to_string()));
        }
        if cancel.is_some_and(CallCancel::is_cancelled) {
            if let Err(e) = proc.kill_and_reap() { return Err(("native-worker-unreaped", e)); }
            return Err(("cancelled", "当前曲目请求已取消".to_string()));
        }
        let now = Instant::now();
        if now >= deadline {
            if let Err(e) = proc.kill_and_reap() { return Err(("native-worker-unreaped", e)); }
            return Err(("native-timeout", "原生扩展初始化超时，已强制终止子进程".to_string()));
        }
        match proc.rx.recv_timeout((deadline - now).min(POLL_STEP)) {
            Ok(raw) => {
                let env: Value = serde_json::from_str(&raw).map_err(|e| {
                    proc.fail(("invalid-addon-response", format!("解析原生扩展初始化响应失败: {e}")))
                })?;
                if env.get("ready").and_then(Value::as_bool) == Some(true) {
                    proc.last_used = Instant::now();
                    return Ok(proc);
                }
                return Err(proc.fail(extract_error_from_envelope(&env)));
            }
            Err(mpsc::RecvTimeoutError::Timeout) => continue,
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                return Err(format_unexpected_exit(&mut proc));
            }
        }
    }
}

fn format_unexpected_exit(proc: &mut ResidentProcess) -> (&'static str, String) {
    let status = proc.child.try_wait().ok().flatten();
    let code_text = status
        .and_then(|s| s.code())
        .map(|c| format!("exit {c}"))
        .unwrap_or_else(|| "terminated by signal".to_string());
    let stderr_snip: String = proc
        .stderr_buf
        .lock()
        .map(|b| String::from_utf8_lossy(&b).trim().chars().take(240).collect())
        .unwrap_or_default();
    let msg = if stderr_snip.is_empty() {
        format!("原生扩展隔离进程异常退出（{code_text}）")
    } else {
        format!("原生扩展隔离进程异常退出（{code_text}）: {stderr_snip}")
    };
    proc.fail(("native-worker-failed", msg))
}

fn extract_error_from_envelope(envelope: &Value) -> (&'static str, String) {
    let err_msg = envelope
        .get("error")
        .and_then(|e| {
            e.get("message")
                .and_then(Value::as_str)
                .or_else(|| e.as_str())
        })
        .unwrap_or("原生扩展调用失败")
        .to_string();
    let err_code = match envelope
        .get("error")
        .and_then(|e| e.get("code"))
        .and_then(Value::as_str)
        .unwrap_or("native-error")
    {
        "native-load-failed" => "native-load-failed",
        "native-symbol-missing" => "native-symbol-missing",
        "native-abi-mismatch" => "native-abi-mismatch",
        "invalid-addon-response" => "invalid-addon-response",
        "integrity-error" => "integrity-error",
        "permission-denied" => "permission-denied",
        _ => "native-error",
    };
    (err_code, err_msg)
}

fn get_or_create_slot(plugin_id: &str, addon_path: &Path) -> Arc<WorkerSlot> {
    let mut map = pool().slots.lock().unwrap_or_else(|e| e.into_inner());
    map.entry(addon_path.to_path_buf())
        .or_insert_with(|| {
            Arc::new(WorkerSlot {
                plugin_id: plugin_id.to_string(),
                process: Mutex::new(None),
                foreground: AtomicU64::new(0),
            })
        })
        .clone()
}

fn is_reparse_or_symlink(meta: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if (meta.file_attributes() & 0x0400) != 0 {
            return true;
        }
    }
    meta.file_type().is_symlink()
}

fn read_response_file_safe(path: &Path) -> Result<Value, (&'static str, String)> {
    let Some(parent) = path.parent() else {
        return Err(("invalid-addon-response", "原生扩展响应文件缺少父目录".to_string()));
    };
    let parent_meta = fs::symlink_metadata(parent)
        .map_err(|e| ("invalid-addon-response", format!("读取原生扩展响应目录失败: {e}")))?;
    if is_reparse_or_symlink(&parent_meta) || !parent_meta.is_dir() {
        return Err(("invalid-addon-response", "原生扩展响应目录为非法链接、重解析点或非目录".to_string()));
    }
    let meta = fs::symlink_metadata(path)
        .map_err(|e| ("invalid-addon-response", format!("读取原生扩展响应文件失败: {e}")))?;
    if is_reparse_or_symlink(&meta) || !meta.is_file() {
        return Err(("invalid-addon-response", "原生扩展响应文件为非法链接、重解析点或非普通文件".to_string()));
    }
    let file = fs::File::open(path)
        .map_err(|e| ("invalid-addon-response", format!("打开原生扩展响应文件失败: {e}")))?;
    let fmeta = file
        .metadata()
        .map_err(|e| ("invalid-addon-response", format!("读取响应文件元数据失败: {e}")))?;
    if is_reparse_or_symlink(&fmeta) || !fmeta.is_file() {
        return Err(("invalid-addon-response", "原生扩展响应文件句柄为非法链接或非普通文件".to_string()));
    }
    if fmeta.len() > MAX_WORKER_STDOUT_BYTES {
        return Err(("invalid-addon-response", "原生扩展响应文件超过体积上限".to_string()));
    }
    let mut file_bytes = Vec::new();
    file.take(MAX_WORKER_STDOUT_BYTES + 1)
        .read_to_end(&mut file_bytes)
        .map_err(|e| ("invalid-addon-response", format!("读取原生扩展响应文件失败: {e}")))?;
    if file_bytes.len() as u64 > MAX_WORKER_STDOUT_BYTES {
        return Err(("invalid-addon-response", "原生扩展响应文件超过体积上限".to_string()));
    }
    serde_json::from_slice(&file_bytes)
        .map_err(|e| ("invalid-addon-response", format!("解析原生扩展响应文件失败: {e}")))
}

/// 在该插件专属常驻隔离子进程中执行一次调用；收到取消、撤权或超时时立即强杀子进程并清理私有响应文件。
#[allow(clippy::too_many_arguments)]
pub(super) fn call_resident_worker(
    mut permit: NativeWorkerPermit,
    plugin_id: &str,
    addon_path: &Path,
    expected_sha256: &str,
    action: &str,
    method: Option<&str>,
    req_json: Option<&str>,
    work_dir: Option<&Path>,
    ipc_dir: &Path,
    staging_dir: &Path,
    timeout_ms: u64,
    force_rehash: bool,
    cancel: Option<&CallCancel>,
    is_approved: &(dyn Fn() -> bool + Send + Sync),
) -> Result<Value, (&'static str, String)> {
    if permit.is_cancelled() { return Err(("native-reloading", "插件正在更新或停用，已中止原生扩展调用".to_string())); }
    if cancel.is_some_and(CallCancel::is_cancelled) { return Err(("cancelled", "当前曲目请求已取消".to_string())); }
    if !is_approved() { return Err(("native-not-approved", "插件原生扩展授权已撤销".to_string())); }
    let slot = get_or_create_slot(plugin_id, addon_path);
    let foreground = (method != Some("stream_fetch_segment")).then(|| {
        slot.foreground.fetch_add(1, Ordering::AcqRel);
        Foreground(&slot.foreground)
    });
    let deadline = Instant::now() + Duration::from_millis(timeout_ms);
    let req_id = NEXT_REQ_ID.fetch_add(1, Ordering::Relaxed);
    let resp_path = ipc_dir.join(format!("resp-{}.json", uuid::Uuid::new_v4().simple()));
    let _resp_guard = TempFileGuard(resp_path.clone());

    let mut proc_guard = loop {
        if permit.is_cancelled() { return Err(("native-reloading", "插件正在更新或停用，已中止原生扩展调用".to_string())); }
        if cancel.is_some_and(CallCancel::is_cancelled) { return Err(("cancelled", "当前曲目请求已取消".to_string())); }
        if !is_approved() { return Err(("native-not-approved", "插件原生扩展授权已撤销".to_string())); }
        if Instant::now() >= deadline {
            return Err(("native-timeout", format!("原生扩展隔离执行超时（>{timeout_ms}ms），等待槽位超时")));
        }
        if foreground.is_none() && slot.foreground.load(Ordering::Acquire) > 0 {
            std::thread::sleep(POLL_STEP);
            continue;
        }
        match slot.process.try_lock() {
            Ok(g) => break g,
            Err(std::sync::TryLockError::WouldBlock) => std::thread::sleep(POLL_STEP),
            Err(std::sync::TryLockError::Poisoned(p)) => break p.into_inner(),
        }
    };

    if permit.is_cancelled() {
        return Err(kill_and_record(&mut proc_guard, &mut permit, "native-reloading", "插件更新或停用已终止原生扩展子进程".to_string()));
    }
    if !is_approved() {
        return Err(kill_and_record(&mut proc_guard, &mut permit, "native-not-approved", "插件原生扩展授权已撤销".to_string()));
    }
    if force_rehash {
        if let Err((c, m)) = verify_exact_path_sha256(plugin_id, addon_path, expected_sha256) {
            return Err(kill_and_record(&mut proc_guard, &mut permit, c, m));
        }
    }

    let line = json!({
        "id": req_id, "action": action, "method": method, "reqJson": req_json,
        "workDir": work_dir.map(clean_display_path), "responsePath": clean_display_path(&resp_path),
    }).to_string();

    if line.len() as u64 >= super::super::native_addon_worker::MAX_STDIN_BYTES {
        return Err(("invalid-arg", "原生调用 IPC 超出上限".into()));
    }
    {
        let alive = proc_guard.as_mut().is_some_and(|p| {
            p.verified_sha256.eq_ignore_ascii_case(expected_sha256) && matches!(p.child.try_wait(), Ok(None))
        });
        if !alive {
            if let Some(mut old) = proc_guard.take() {
                old.kill_and_reap().map_err(|e| ("native-worker-unreaped", e))?;
            }
            confirm_exits(plugin_id).map_err(|e| ("native-worker-unreaped", e))?;
            if permit.is_cancelled() { return Err(("native-reloading", "插件正在更新或停用，已中止原生扩展调用".to_string())); }
            if !is_approved() { return Err(("native-not-approved", "插件原生扩展授权已撤销".to_string())); }
            *proc_guard = Some(spawn_resident_process(plugin_id, addon_path, expected_sha256, staging_dir, cancel, &mut permit)?);
        }
        let proc = proc_guard.as_mut().unwrap();
        // 管道写失败时请求可能已经送达，不能自动重放。
        if let Err((code, msg)) = send_line(&mut proc.stdin, line, deadline, &permit, cancel) {
            return Err(kill_and_record(&mut proc_guard, &mut permit, code, msg));
        }
    }

    let envelope: Value = loop {
        if permit.is_cancelled() {
            return Err(kill_and_record(&mut proc_guard, &mut permit, "native-reloading", "插件更新或停用已终止原生扩展子进程".to_string()));
        }
        if cancel.is_some_and(CallCancel::is_cancelled) {
            return Err(kill_and_record(&mut proc_guard, &mut permit, "cancelled", "当前曲目请求已取消".to_string()));
        }
        if !is_approved() {
            return Err(kill_and_record(&mut proc_guard, &mut permit, "native-not-approved", "插件原生扩展授权已撤销".to_string()));
        }
        let now = Instant::now();
        if now >= deadline {
            return Err(kill_and_record(&mut proc_guard, &mut permit, "native-timeout", format!("原生扩展隔离执行超时（>{timeout_ms}ms），已强制终止子进程")));
        }
        let proc = proc_guard.as_mut().unwrap();
        match proc.rx.recv_timeout((deadline - now).min(POLL_STEP)) {
            Ok(raw) => {
                let parsed: Value = match serde_json::from_str(&raw) {
                    Ok(v) => v,
                    Err(e) => return Err(kill_and_record(&mut proc_guard, &mut permit, "invalid-addon-response", format!("解析原生扩展响应失败: {e}"))),
                };
                if parsed.get("id").and_then(Value::as_u64) != Some(req_id) {
                    return Err(kill_and_record(&mut proc_guard, &mut permit, "invalid-addon-response", "原生扩展响应编号不匹配".into()));
                }
                let out = if parsed.get("responseFile").and_then(Value::as_bool) == Some(true) {
                    match read_response_file_safe(&resp_path) {
                        Ok(v) => v,
                        Err((code, msg)) => return Err(kill_and_record(&mut proc_guard, &mut permit, code, msg)),
                    }
                } else {
                    parsed
                };
                proc.last_used = Instant::now();
                break out;
            }
            Err(mpsc::RecvTimeoutError::Timeout) => continue,
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                let err = format_unexpected_exit(proc);
                *proc_guard = None;
                return Err(err);
            }
        }
    };

    if !is_approved() {
        return Err(kill_and_record(&mut proc_guard, &mut permit, "native-not-approved", "插件原生扩展授权已撤销".to_string()));
    }
    if let Some(ok_val) = envelope.get("ok") { return Ok(ok_val.clone()); }
    let (code, message) = extract_error_from_envelope(&envelope);
    if code == "invalid-addon-response" { return Err((code, message)); }
    Err(kill_and_record(&mut proc_guard, &mut permit, code, message))
}
