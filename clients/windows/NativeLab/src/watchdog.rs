// UI 线程零开销无锁卡死看门狗：原子打点记录阻塞阶段与最近 Win32 消息，超 3 秒自动落盘诊断日志。
use std::{
    fs::{self, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicIsize, AtomicU32, AtomicU64, Ordering},
        Arc, Condvar, Mutex, OnceLock,
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use windows::Win32::{
    Foundation::HWND,
    UI::WindowsAndMessaging::{IsHungAppWindow, KillTimer, SetTimer},
};

const STALL_THRESHOLDS_MS: [u64; 4] = [3_000, 8_000, 15_000, 30_000];
const MAX_LOG_BYTES: u64 = 256 * 1024;
const CHECK_INTERVAL: Duration = Duration::from_secs(1);

#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    IdleWait = 0,
    Tick = 1,
    PollMedia = 2,
    PollOnline = 3,
    PeekDispatch = 4,
    WndProc = 5,
    HostSync = 6,
    DesktopSync = 7,
    SceneResize = 8,
    SceneCreate = 9,
    PollCovers = 10,
    WaitFrame = 11,
    FrameRender = 12,
    FramePresent = 13,
    DCompCommit = 14,
    PacerWait = 15,
    TrayIpc = 16,
}

impl Phase {
    fn from_u32(v: u32) -> &'static str {
        match v {
            0 => "IdleWait",
            1 => "Tick",
            2 => "PollMedia",
            3 => "PollOnline",
            4 => "PeekDispatch",
            5 => "WndProc",
            6 => "HostSync",
            7 => "DesktopSync",
            8 => "SceneResize",
            9 => "SceneCreate",
            10 => "PollCovers",
            11 => "WaitFrame",
            12 => "FrameRender",
            13 => "FramePresent",
            14 => "DCompCommit",
            15 => "PacerWait",
            16 => "TrayIpc",
            _ => "Unknown",
        }
    }
}

static EPOCH: OnceLock<Instant> = OnceLock::new();
static HEARTBEAT_MS: AtomicU64 = AtomicU64::new(0);
static SLEEPING: AtomicBool = AtomicBool::new(true);
static WNDPROC_DEPTH: AtomicU32 = AtomicU32::new(0);
static MAIN_HWND: AtomicIsize = AtomicIsize::new(0);
static PHASE: AtomicU32 = AtomicU32::new(Phase::IdleWait as u32);
static PHASE_SINCE_MS: AtomicU64 = AtomicU64::new(0);
static LAST_MSG: AtomicU32 = AtomicU32::new(0);
static CONTEXT_BITS: AtomicU32 = AtomicU32::new(0);

/// 追踪当前线程是否正处于 WndProc 回调栈内，防止 WaitMessage 重入阻塞被误判为正常休眠。
pub struct WndProcGuard;

impl WndProcGuard {
    #[inline]
    pub fn enter() -> Self {
        WNDPROC_DEPTH.fetch_add(1, Ordering::AcqRel);
        Self
    }
}

impl Drop for WndProcGuard {
    #[inline]
    fn drop(&mut self) {
        WNDPROC_DEPTH.fetch_sub(1, Ordering::AcqRel);
    }
}

#[inline]
fn now_ms() -> u64 {
    EPOCH.get_or_init(Instant::now).elapsed().as_millis() as u64
}

#[inline]
pub fn heartbeat() {
    HEARTBEAT_MS.store(now_ms(), Ordering::Relaxed);
}

// 系统模态循环会接管消息分派。只有 UI 线程真正分派定时消息才算进度，
// 不在后台续命，也不让已退出的模态循环残留的 WM_TIMER 刷新心跳。
const MODAL_TIMER: usize = 0x434f4441;
thread_local! {
    static MODAL_OWNER: std::cell::Cell<Option<HWND>> = const { std::cell::Cell::new(None) };
}

unsafe extern "system" fn modal_tick(hwnd: HWND, _: u32, id: usize, _: u32) {
    if id == MODAL_TIMER
        && MODAL_OWNER.get() == Some(hwnd)
        && WNDPROC_DEPTH.load(Ordering::Acquire) == 0
    {
        heartbeat();
    }
}

struct ModalTimer(HWND);

impl Drop for ModalTimer {
    fn drop(&mut self) {
        MODAL_OWNER.set(None);
        unsafe {
            let _ = KillTimer(Some(self.0), MODAL_TIMER);
        }
        heartbeat();
    }
}

pub fn with_modal_pump<T>(owner: HWND, show: impl FnOnce() -> T) -> T {
    if owner.is_invalid() || MODAL_OWNER.get().is_some() {
        return show();
    }
    let timer = unsafe { SetTimer(Some(owner), MODAL_TIMER, 500, Some(modal_tick)) };
    if timer == 0 {
        return show();
    }
    MODAL_OWNER.set(Some(owner));
    let _guard = ModalTimer(owner);
    heartbeat();
    show()
}

#[inline]
pub fn set_sleeping(sleeping: bool) {
    if !sleeping {
        heartbeat();
    }
    SLEEPING.store(sleeping, Ordering::Release);
}

#[inline]
pub fn set_phase(phase: Phase) {
    let t = now_ms();
    PHASE.store(phase as u32, Ordering::Relaxed);
    PHASE_SINCE_MS.store(t, Ordering::Relaxed);
}

/// 仅记录最近 Win32 消息号；严禁在 WndProc 入口刷新 HEARTBEAT_MS，避免发送消息掩盖消息泵卡死。
#[inline]
pub fn set_last_msg(msg: u32) {
    LAST_MSG.store(msg, Ordering::Relaxed);
}

#[inline]
pub fn set_context(stage: bool, playing: bool, foreground: bool, iconic: bool) {
    let bits = u32::from(stage)
        | (u32::from(playing) << 1)
        | (u32::from(foreground) << 2)
        | (u32::from(iconic) << 3);
    CONTEXT_BITS.store(bits, Ordering::Relaxed);
}

#[derive(Clone, Copy, Debug)]
struct Snapshot {
    heartbeat_ms: u64,
    sleeping: bool,
    wndproc_depth: u32,
    hung_api: bool,
    phase: u32,
    phase_since_ms: u64,
    last_msg: u32,
    context_bits: u32,
}

fn probe_hung_window() -> bool {
    let raw = MAIN_HWND.load(Ordering::Acquire);
    if raw == 0 {
        return false;
    }
    unsafe { IsHungAppWindow(HWND(raw as *mut _)).as_bool() }
}

fn capture_snapshot() -> Snapshot {
    Snapshot {
        heartbeat_ms: HEARTBEAT_MS.load(Ordering::Relaxed),
        sleeping: SLEEPING.load(Ordering::Acquire),
        wndproc_depth: WNDPROC_DEPTH.load(Ordering::Acquire),
        hung_api: probe_hung_window(),
        phase: PHASE.load(Ordering::Relaxed),
        phase_since_ms: PHASE_SINCE_MS.load(Ordering::Relaxed),
        last_msg: LAST_MSG.load(Ordering::Relaxed),
        context_bits: CONTEXT_BITS.load(Ordering::Relaxed),
    }
}

fn msg_name(msg: u32) -> &'static str {
    match msg {
        0x0002 => "WM_DESTROY",
        0x0005 => "WM_SIZE",
        0x0006 => "WM_ACTIVATE",
        0x0007 => "WM_SETFOCUS",
        0x0008 => "WM_KILLFOCUS",
        0x000F => "WM_PAINT",
        0x0010 => "WM_CLOSE",
        0x0020 => "WM_SETCURSOR",
        0x0046 => "WM_WINDOWPOSCHANGING",
        0x0047 => "WM_WINDOWPOSCHANGED",
        0x007E => "WM_DISPLAYCHANGE",
        0x0083 => "WM_NCCALCSIZE",
        0x0084 => "WM_NCHITTEST",
        0x0100 => "WM_KEYDOWN",
        0x0113 => "WM_TIMER",
        0x0121 => "WM_ENTERIDLE",
        0x0200 => "WM_MOUSEMOVE",
        0x0201 => "WM_LBUTTONDOWN",
        0x0202 => "WM_LBUTTONUP",
        0x020A => "WM_MOUSEWHEEL",
        0x02E0 => "WM_DPICHANGED",
        0x0319 => "WM_APPCOMMAND",
        _ => "MSG",
    }
}

fn format_utc_now() -> String {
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
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + i64::from(m <= 2);
    format!("{year:04}-{m:02}-{d:02}T{hour:02}:{min:02}:{sec:02}Z")
}

#[derive(Default)]
struct WatchdogState {
    active_stall_start_ms: Option<u64>,
    logged_level: usize,
    max_stall_ms: u64,
}

impl WatchdogState {
    fn evaluate(&mut self, now: u64, snap: Snapshot, pid: u32, stamp: &str) -> Option<String> {
        let stage = snap.context_bits & 1;
        let playing = (snap.context_bits >> 1) & 1;
        let fg = (snap.context_bits >> 2) & 1;
        let iconic = (snap.context_bits >> 3) & 1;
        let hung_api = u8::from(snap.hung_api);
        let depth = snap.wndproc_depth;
        let stall_ms = now.saturating_sub(snap.heartbeat_ms);
        let phase_ms = now.saturating_sub(snap.phase_since_ms);
        // 仅当 UI 线程处于 WaitMessage 且不在任何重入 WndProc 栈内时才视为正常休眠。
        let effectively_sleeping = snap.sleeping && depth == 0;
        let stalled = snap.hung_api || (!effectively_sleeping && stall_ms >= STALL_THRESHOLDS_MS[0]);

        if !stalled {
            if let Some(started) = self.active_stall_start_ms.take() {
                let recovered_after = now.saturating_sub(started).max(self.max_stall_ms);
                self.logged_level = 0;
                self.max_stall_ms = 0;
                return Some(format!(
                    "{stamp} pid={pid} RECOVERED after_ms={recovered_after} hung_api={hung_api} depth={depth} phase={} last_msg=0x{:04x}({}) stage={stage} playing={playing} fg={fg} iconic={iconic}",
                    Phase::from_u32(snap.phase),
                    snap.last_msg,
                    msg_name(snap.last_msg),
                ));
            }
            return None;
        }

        if self.active_stall_start_ms.is_none() {
            self.active_stall_start_ms = Some(snap.heartbeat_ms.min(now));
            self.logged_level = 0;
            self.max_stall_ms = stall_ms;
        } else {
            self.max_stall_ms = self.max_stall_ms.max(stall_ms);
        }

        let target_level = STALL_THRESHOLDS_MS
            .iter()
            .filter(|&&th| stall_ms >= th)
            .count()
            .max(usize::from(snap.hung_api));
        if target_level > self.logged_level {
            self.logged_level = target_level;
            return Some(format!(
                "{stamp} pid={pid} HANG stall_ms={stall_ms} hung_api={hung_api} depth={depth} phase={} phase_ms={phase_ms} last_msg=0x{:04x}({}) stage={stage} playing={playing} fg={fg} iconic={iconic}",
                Phase::from_u32(snap.phase),
                snap.last_msg,
                msg_name(snap.last_msg),
            ));
        }
        None
    }
}

fn log_path() -> Option<PathBuf> {
    Some(crate::product::Paths::current()?.local.join("hang-watchdog.log"))
}

fn append_bounded_log(path: &Path, line: &str) {
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(meta) = fs::metadata(path) {
        if meta.len() >= MAX_LOG_BYTES {
            // 超过 256 KB 时保留尾部约一半日志并截断重写，保证诊断文件严格有界。
            if let Ok(bytes) = fs::read(path) {
                let keep_from = bytes.len().saturating_sub((MAX_LOG_BYTES / 2) as usize);
                let aligned = bytes[keep_from..]
                    .iter()
                    .position(|&b| b == b'\n')
                    .map_or(keep_from, |pos| keep_from + pos + 1);
                let _ = fs::write(path, &bytes[aligned.min(bytes.len())..]);
            }
        }
    }
    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(file, "{line}");
    }
}

/// 进程级卡死看门狗守卫：后台每秒轮询一次无锁原子心跳，退出时通过条件变量秒退。
pub struct WatchdogGuard {
    stop: Arc<(Mutex<bool>, Condvar)>,
    handle: Option<JoinHandle<()>>,
}

impl WatchdogGuard {
    pub fn start(hwnd: HWND) -> Self {
        Self::start_with_log(hwnd, log_path())
    }

    fn start_with_log(hwnd: HWND, path: Option<PathBuf>) -> Self {
        MAIN_HWND.store(hwnd.0 as isize, Ordering::Release);
        heartbeat();
        set_sleeping(false);
        let stop = Arc::new((Mutex::new(false), Condvar::new()));
        let bg_stop = stop.clone();
        let pid = std::process::id();
        let handle = thread::Builder::new()
            .name("coda-hang-watchdog".into())
            .spawn(move || {
                let mut state = WatchdogState::default();
                let (lock, cvar) = &*bg_stop;
                let mut stopped = lock.lock().unwrap_or_else(|e| e.into_inner());
                while !*stopped {
                    let (guard, _) = cvar
                        .wait_timeout(stopped, CHECK_INTERVAL)
                        .unwrap_or_else(|e| e.into_inner());
                    stopped = guard;
                    if *stopped {
                        break;
                    }
                    drop(stopped);
                    let snap = capture_snapshot();
                    let now = now_ms();
                    if let Some(line) = state.evaluate(now, snap, pid, &format_utc_now()) {
                        crate::diag_log::log_warn("watchdog", &line);
                        if let Some(p) = path.as_deref() {
                            append_bounded_log(p, &line);
                        }
                    }
                    stopped = lock.lock().unwrap_or_else(|e| e.into_inner());
                }
            })
            .ok();
        Self { stop, handle }
    }
}

impl Drop for WatchdogGuard {
    fn drop(&mut self) {
        MAIN_HWND.store(0, Ordering::Release);
        let (lock, cvar) = &*self.stop;
        *lock.lock().unwrap_or_else(|e| e.into_inner()) = true;
        cvar.notify_all();
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

#[cfg(test)]
#[path = "watchdog_modal_tests.rs"]
mod modal_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn watchdog_rate_limits_hangs_ignores_sleep_and_logs_recovery() {
        let mut st = WatchdogState::default();
        let snap = |hb: u64, sleeping: bool, depth: u32, hung_api: bool, phase: Phase| Snapshot {
            heartbeat_ms: hb,
            sleeping,
            wndproc_depth: depth,
            hung_api,
            phase: phase as u32,
            phase_since_ms: hb,
            last_msg: 0x0006,
            context_bits: 0b0011,
        };

        // 真正休眠（WaitMessage 且 depth == 0 且 IsHungAppWindow == false）绝不误报卡死。
        assert!(st.evaluate(10_000, snap(1_000, true, 0, false, Phase::IdleWait), 42, "T").is_none());
        // 低于 3s 不触发。
        assert!(st.evaluate(3_999, snap(1_000, false, 0, false, Phase::FramePresent), 42, "T").is_none());

        // 3s / 8s / 15s / 30s 四档限频触发，中间秒数静默不刷屏。
        let line1 = st.evaluate(4_000, snap(1_000, false, 0, false, Phase::FramePresent), 42, "T").unwrap();
        assert!(line1.contains("HANG stall_ms=3000 hung_api=0 depth=0 phase=FramePresent"));
        assert!(line1.contains("last_msg=0x0006(WM_ACTIVATE)"));
        assert!(line1.contains("stage=1 playing=1 fg=0 iconic=0"));
        assert!(st.evaluate(7_999, snap(1_000, false, 0, false, Phase::FramePresent), 42, "T").is_none());

        let line2 = st.evaluate(9_000, snap(1_000, false, 0, false, Phase::FramePresent), 42, "T").unwrap();
        assert!(line2.contains("stall_ms=8000"));
        let line3 = st.evaluate(16_000, snap(1_000, false, 0, false, Phase::FramePresent), 42, "T").unwrap();
        assert!(line3.contains("stall_ms=15000"));
        let line4 = st.evaluate(31_000, snap(1_000, false, 0, false, Phase::FramePresent), 42, "T").unwrap();
        assert!(line4.contains("stall_ms=30000"));
        assert!(st.evaluate(45_000, snap(1_000, false, 0, false, Phase::FramePresent), 42, "T").is_none());

        // 心跳恢复后记录 RECOVERED 并重置档位。
        let rec = st.evaluate(46_000, snap(45_900, false, 0, false, Phase::IdleWait), 42, "T").unwrap();
        assert!(rec.contains("RECOVERED after_ms=45000 hung_api=0 depth=0"));
        assert!(st.evaluate(47_000, snap(46_900, false, 0, false, Phase::IdleWait), 42, "T").is_none());
    }

    #[test]
    fn watchdog_detects_reentrant_wndproc_stall_hung_api_and_never_spoofs_heartbeat() {
        // 1. set_last_msg 严禁刷新 HEARTBEAT_MS，防止 SendMessage 重入伪造心跳。
        HEARTBEAT_MS.store(123, Ordering::Relaxed);
        set_last_msg(0x0084);
        assert_eq!(HEARTBEAT_MS.load(Ordering::Relaxed), 123);
        assert_eq!(LAST_MSG.load(Ordering::Relaxed), 0x0084);

        // 2. WndProcGuard RAII 计数精确增减。
        let base = WNDPROC_DEPTH.load(Ordering::Acquire);
        {
            let _g1 = WndProcGuard::enter();
            assert_eq!(WNDPROC_DEPTH.load(Ordering::Acquire), base + 1);
            {
                let _g2 = WndProcGuard::enter();
                assert_eq!(WNDPROC_DEPTH.load(Ordering::Acquire), base + 2);
            }
            assert_eq!(WNDPROC_DEPTH.load(Ordering::Acquire), base + 1);
        }
        assert_eq!(WNDPROC_DEPTH.load(Ordering::Acquire), base);

        // 3. WaitMessage 期间重入 WndProc 阻塞（sleeping=true, depth=1）必须被立即检出。
        let mut st = WatchdogState::default();
        let reentrant = Snapshot {
            heartbeat_ms: 1_000,
            sleeping: true,
            wndproc_depth: 1,
            hung_api: false,
            phase: Phase::WndProc as u32,
            phase_since_ms: 1_000,
            last_msg: 0x0084,
            context_bits: 0,
        };
        let line = st.evaluate(4_200, reentrant, 99, "T").unwrap();
        assert!(line.contains("HANG stall_ms=3200 hung_api=0 depth=1 phase=WndProc"));

        // 4. OS 级 IsHungAppWindow 返回 true 时，即使 sleeping=true 且 stall_ms<3000 也立即落盘。
        let mut st_hung = WatchdogState::default();
        let os_hung = Snapshot {
            heartbeat_ms: 5_000,
            sleeping: true,
            wndproc_depth: 0,
            hung_api: true,
            phase: Phase::IdleWait as u32,
            phase_since_ms: 5_000,
            last_msg: 0x0085,
            context_bits: 0b0010,
        };
        let hung_line = st_hung.evaluate(5_200, os_hung, 99, "T").unwrap();
        assert!(hung_line.contains("HANG stall_ms=200 hung_api=1 depth=0"));
    }

    #[test]
    fn watchdog_log_rotation_caps_file_size() {
        let dir = std::env::temp_dir().join(format!("coda-wd-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let log = dir.join("hang-watchdog.log");
        let payload = "2026-12-26T00:00:00Z pid=1 HANG stall_ms=3000 phase=FramePresent\n";
        let big = payload.repeat((MAX_LOG_BYTES as usize / payload.len()) + 8);
        fs::create_dir_all(&dir).unwrap();
        fs::write(&log, &big).unwrap();
        assert!(fs::metadata(&log).unwrap().len() >= MAX_LOG_BYTES);

        append_bounded_log(&log, "2026-12-26T00:01:00Z pid=1 RECOVERED after_ms=3100");
        let after = fs::read_to_string(&log).unwrap();
        assert!((after.len() as u64) < MAX_LOG_BYTES);
        assert!(after.contains("RECOVERED after_ms=3100"));
        let _ = fs::remove_dir_all(&dir);
    }
}
