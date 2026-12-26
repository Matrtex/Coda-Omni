// 离线诊断日志、崩溃捕获与一键脱敏导出：后台有界异步落盘、2MB 轮转，严禁记录任何凭据或阻塞 UI 线程。
#[path = "diag_log_redact.rs"]
mod redact_util;
pub use redact_util::{redact, redact_json_value};

use std::{
    fs::{self, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{self, SyncSender},
        Mutex, OnceLock,
    },
    thread,
    time::{SystemTime, UNIX_EPOCH},
};
use windows::{
    core::{w, HSTRING},
    Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL},
};

const MAX_RUNTIME_LOG_BYTES: u64 = 2 * 1024 * 1024;
const MAX_CRASH_LOG_BYTES: u64 = 512 * 1024;
const MAX_EXPORT_SECTION_BYTES: usize = 256 * 1024;
const CHANNEL_CAPACITY: usize = 256;

#[derive(Default, Clone)]
struct EnvSnapshot {
    dpi: u32,
    refresh_hz: u32,
    gpu_adapter: String,
    plugins: String,
    logged_startup: bool,
}

static LOG_TX: OnceLock<SyncSender<String>> = OnceLock::new();
static CRASH_LOG_PATH: OnceLock<PathBuf> = OnceLock::new();
static CRASH_HOOKS_INSTALLED: AtomicBool = AtomicBool::new(false);
static ENV_STATE: OnceLock<Mutex<EnvSnapshot>> = OnceLock::new();
static EXPORT_NOTICE: OnceLock<Mutex<Option<String>>> = OnceLock::new();

fn env_state() -> &'static Mutex<EnvSnapshot> {
    ENV_STATE.get_or_init(|| Mutex::new(EnvSnapshot::default()))
}

fn export_notice_slot() -> &'static Mutex<Option<String>> {
    EXPORT_NOTICE.get_or_init(|| Mutex::new(None))
}

pub fn logs_dir() -> Option<PathBuf> {
    Some(crate::product::Paths::current()?.local.join("logs"))
}

pub fn utc_parts() -> (i64, u64, u64, u64, u64, u64) {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    let hour = rem / 3600;
    let min = (rem % 3600) / 60;
    let sec = rem % 60;
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + i64::from(month <= 2);
    (year, month, day, hour, min, sec)
}

fn utc_iso() -> String {
    let (y, m, d, hh, mm, ss) = utc_parts();
    format!("{y:04}-{m:02}-{d:02}T{hh:02}:{mm:02}:{ss:02}Z")
}

fn utc_stamp_compact() -> String {
    let (y, m, d, hh, mm, ss) = utc_parts();
    format!("{y:04}{m:02}{d:02}-{hh:02}{mm:02}{ss:02}")
}

fn rotate_if_needed(path: &Path, max_bytes: u64) {
    let Ok(meta) = fs::metadata(path) else {
        return;
    };
    if meta.len() < max_bytes {
        return;
    }
    let backup = PathBuf::from(format!("{}.1", path.to_string_lossy()));
    let _ = fs::remove_file(&backup);
    let _ = fs::rename(path, &backup);
}

fn append_line(path: &Path, max_bytes: u64, line: &str) {
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    rotate_if_needed(path, max_bytes);
    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(file, "{line}");
    }
}

/// 初始化后台异步有界诊断日志写入线程与崩溃/异常捕获钩子（仅调用一次，零 UI 阻塞）。
pub fn init() {
    let Some(dir) = logs_dir() else {
        return;
    };
    let runtime_path = dir.join("runtime.log");
    let crash_path = dir.join("crash.log");
    let _ = CRASH_LOG_PATH.set(crash_path);
    install_crash_hooks();

    if LOG_TX.get().is_none() {
        let (tx, rx) = mpsc::sync_channel::<String>(CHANNEL_CAPACITY);
        if LOG_TX.set(tx).is_ok() {
            let _ = thread::Builder::new()
                .name("coda-diag-log".into())
                .spawn(move || {
                    for line in rx {
                        append_line(&runtime_path, MAX_RUNTIME_LOG_BYTES, &line);
                    }
                });
        }
    }
    log_info(
        "startup",
        &format!(
            "app=Coda-Omni version={} channel={} os={} arch={}",
            crate::product::VERSION,
            if crate::product::LAB { "native-lab" } else { "release" },
            std::env::consts::OS,
            std::env::consts::ARCH,
        ),
    );
}

fn emit(level: &str, tag: &str, msg: &str) {
    let Some(tx) = LOG_TX.get() else {
        return;
    };
    let clean = redact(msg).replace(['\r', '\n'], " ");
    let line = format!("{} [{level}] [{tag}] {clean}", utc_iso());
    let _ = tx.try_send(line);
}

pub fn log_info(tag: &str, msg: &str) {
    emit("INFO", tag, msg);
}

pub fn log_warn(tag: &str, msg: &str) {
    emit("WARN", tag, msg);
}

pub fn log_error(tag: &str, msg: &str) {
    emit("ERROR", tag, msg);
}

pub fn update_env(dpi: u32, refresh_hz: u32, gpu_adapter: &str) {
    let mut should_log = None;
    if let Ok(mut st) = env_state().lock() {
        st.dpi = dpi;
        st.refresh_hz = refresh_hz;
        if !gpu_adapter.is_empty() {
            st.gpu_adapter = gpu_adapter.to_owned();
        }
        if !st.logged_startup && !st.gpu_adapter.is_empty() {
            st.logged_startup = true;
            should_log = Some((st.dpi, st.refresh_hz, st.gpu_adapter.clone()));
        }
    }
    if let Some((dpi, hz, gpu)) = should_log {
        log_info("env", &format!("dpi={dpi} refresh_hz={hz} gpu={gpu}"));
    }
}

pub fn update_plugins(summary: String) {
    let changed = if let Ok(mut st) = env_state().lock() {
        if st.plugins != summary {
            st.plugins = summary.clone();
            true
        } else {
            false
        }
    } else {
        false
    };
    if changed && !summary.is_empty() {
        log_info("plugins", &format!("installed={summary}"));
    }
}

fn env_summary_text() -> String {
    let snap = env_state()
        .lock()
        .map(|g| g.clone())
        .unwrap_or_default();
    format!(
        "App: Coda-Omni v{} ({})\nOS: Windows ({})\nDPI: {} | Refresh: {} Hz\nGPU: {}\nPlugins: {}\nExportedAt: {}",
        crate::product::VERSION,
        if crate::product::LAB { "NativeLab" } else { "Release" },
        std::env::consts::ARCH,
        if snap.dpi > 0 { snap.dpi } else { 96 },
        snap.refresh_hz,
        if snap.gpu_adapter.is_empty() { "unknown" } else { &snap.gpu_adapter },
        if snap.plugins.is_empty() { "none" } else { &snap.plugins },
        utc_iso(),
    )
}

#[repr(C)]
struct ExceptionRecord {
    exception_code: u32,
    exception_flags: u32,
    _next: *const ExceptionRecord,
    exception_address: *const core::ffi::c_void,
    _num_params: u32,
}

#[repr(C)]
struct ExceptionPointers {
    record: *const ExceptionRecord,
    _context: *const core::ffi::c_void,
}

type UnhandledFilterFn = unsafe extern "system" fn(*const ExceptionPointers) -> i32;

#[link(name = "kernel32")]
extern "system" {
    fn SetUnhandledExceptionFilter(filter: Option<UnhandledFilterFn>) -> Option<UnhandledFilterFn>;
    fn GetCurrentThreadId() -> u32;
}

unsafe extern "system" fn unhandled_exception_filter(info: *const ExceptionPointers) -> i32 {
    if let Some(path) = CRASH_LOG_PATH.get() {
        let (code, addr) = if !info.is_null() && !(*info).record.is_null() {
            let rec = &*(*info).record;
            (rec.exception_code, rec.exception_address as usize)
        } else {
            (0, 0)
        };
        let tid = GetCurrentThreadId();
        let entry = format!(
            "{} [EXCEPTION] code=0x{:08x} addr=0x{:x} tid={} version={}",
            utc_iso(),
            code,
            addr,
            tid,
            crate::product::VERSION,
        );
        append_line(path, MAX_CRASH_LOG_BYTES, &entry);
    }
    0 // EXCEPTION_CONTINUE_SEARCH
}

fn install_crash_hooks() {
    if CRASH_HOOKS_INSTALLED.swap(true, Ordering::AcqRel) {
        return;
    }
    let prev = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        if let Some(path) = CRASH_LOG_PATH.get() {
            let thread_name = thread::current().name().unwrap_or("unnamed").to_owned();
            let loc = info
                .location()
                .map(|l| format!("{}:{}:{}", l.file(), l.line(), l.column()))
                .unwrap_or_else(|| "unknown".into());
            let payload = if let Some(s) = info.payload().downcast_ref::<&str>() {
                (*s).to_owned()
            } else if let Some(s) = info.payload().downcast_ref::<String>() {
                s.clone()
            } else {
                "non-string panic payload".into()
            };
            let bt = std::backtrace::Backtrace::force_capture();
            let raw = format!(
                "{} [PANIC] thread={} loc={} msg={}\n{}",
                utc_iso(),
                thread_name,
                loc,
                payload,
                bt
            );
            append_line(path, MAX_CRASH_LOG_BYTES, &redact(&raw));
        }
        prev(info);
    }));
    unsafe {
        SetUnhandledExceptionFilter(Some(unhandled_exception_filter));
    }
}

fn read_tail_redacted(path: &Path, limit: usize) -> String {
    let Ok(bytes) = fs::read(path) else {
        return "(无记录)".into();
    };
    if bytes.is_empty() {
        return "(空)".into();
    }
    let slice = if bytes.len() > limit {
        &bytes[bytes.len() - limit..]
    } else {
        &bytes[..]
    };
    redact(&String::from_utf8_lossy(slice))
}

/// 组装脱敏后的纯文本诊断包（供后台导出线程与单元测试复用）。
pub fn build_diagnostics_bundle(
    env_summary: &str,
    logs_root: &Path,
    legacy_watchdog_path: Option<&Path>,
    bridge_logs: Option<&str>,
) -> String {
    let runtime = read_tail_redacted(&logs_root.join("runtime.log"), MAX_EXPORT_SECTION_BYTES);
    let runtime_prev = read_tail_redacted(&logs_root.join("runtime.log.1"), MAX_EXPORT_SECTION_BYTES / 2);
    let crash = read_tail_redacted(&logs_root.join("crash.log"), MAX_EXPORT_SECTION_BYTES);
    let wd_primary = logs_root.join("hang-watchdog.log");
    let watchdog = if wd_primary.is_file() {
        read_tail_redacted(&wd_primary, MAX_EXPORT_SECTION_BYTES)
    } else if let Some(p) = legacy_watchdog_path.filter(|p| p.is_file()) {
        read_tail_redacted(p, MAX_EXPORT_SECTION_BYTES)
    } else {
        "(无记录)".into()
    };
    let bridge = bridge_logs
        .map(redact)
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "(桥接服务未运行或暂无日志)".into());

    let raw = format!(
        "=== Coda-Omni Offline Diagnostics Bundle ===\n\
        [Environment]\n{env_summary}\n\n\
        [Runtime Log]\n{runtime}\n\n\
        [Runtime Log Previous]\n{runtime_prev}\n\n\
        [Crash Log]\n{crash}\n\n\
        [Hang Watchdog Log]\n{watchdog}\n\n\
        [Bridge Logs Snapshot]\n{bridge}\n"
    );
    redact(&raw)
}

fn default_export_dir(logs_root: &Path) -> PathBuf {
    if let Some(profile) = std::env::var_os("USERPROFILE") {
        let desktop = PathBuf::from(profile).join("Desktop");
        if desktop.is_dir() {
            return desktop;
        }
    }
    logs_root.to_path_buf()
}

/// 在后台线程执行离线诊断包写出并返回用户提示文案。
pub fn export_diagnostics_now(bridge_logs: Option<String>) -> String {
    let Some(paths) = crate::product::Paths::current() else {
        return "无法定位诊断日志目录".into();
    };
    let logs_root = paths.local.join("logs");
    let _ = fs::create_dir_all(&logs_root);
    let legacy_wd = paths.local.join("hang-watchdog.log");
    let bundle = build_diagnostics_bundle(
        &env_summary_text(),
        &logs_root,
        Some(&legacy_wd),
        bridge_logs.as_deref(),
    );
    let out_dir = default_export_dir(&logs_root);
    let file_name = format!("CodaOmni-Diagnostics-{}.txt", utc_stamp_compact());
    let dest = out_dir.join(&file_name);
    match fs::write(&dest, bundle.as_bytes()) {
        Ok(()) => {
            log_info("diag", &format!("exported bundle={file_name}"));
            format!("诊断日志已导出：{}", dest.display())
        }
        Err(_) => "导出诊断日志失败，请检查桌面写入权限".into(),
    }
}

pub fn export_diagnostics_async(bridge_logs: Option<String>) {
    let _ = thread::Builder::new()
        .name("coda-diag-export".into())
        .spawn(move || {
            let notice = export_diagnostics_now(bridge_logs);
            if let Ok(mut slot) = export_notice_slot().lock() {
                *slot = Some(notice);
            }
            crate::window_loop::notify_async_ready();
        });
}

pub fn poll_export_notice() -> Option<String> {
    export_notice_slot().lock().ok()?.take()
}

pub fn open_logs_dir_async() {
    let Some(dir) = logs_dir() else {
        return;
    };
    let _ = thread::Builder::new()
        .name("coda-open-logs".into())
        .spawn(move || {
            let _ = fs::create_dir_all(&dir);
            let wide = HSTRING::from(dir.as_os_str());
            unsafe {
                let _ = ShellExecuteW(None, w!("open"), &wide, None, None, SW_SHOWNORMAL);
            }
        });
}

#[cfg(test)]
#[path = "diag_log_tests.rs"]
mod tests;
