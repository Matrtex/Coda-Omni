// 系统托盘全量 IPC 合并后台线程：将 NIM_ADD / NIM_MODIFY / NIM_DELETE 全部剥离 UI 线程，避免 Explorer 卡顿拖死主循环。

use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Condvar, Mutex,
    },
    thread,
    time::{Duration, Instant},
};
use windows::Win32::{
    Foundation::HWND,
    UI::{Shell::*, WindowsAndMessaging::*},
};

pub(super) const RETRY_BACKOFF: Duration = Duration::from_secs(5);
const ATTACH_WAIT_TIMEOUT: Duration = Duration::from_millis(250);
const DELETE_WAIT_TIMEOUT: Duration = Duration::from_millis(300);

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum TrayOp {
    Add { tip: String, restore: bool },
    Modify { tip: String },
    Delete,
}

struct Slot {
    pending_attach: Option<(isize, String, bool)>,
    pending_tip: Option<(isize, String)>,
    pending_delete: Option<isize>,
    attach_in_flight: bool,
    delete_in_flight: bool,
    confirmed: String,
    cooldown_until: Option<Instant>,
    closed: bool,
}

/// 单槽合并托盘工作线程：统一在后台执行 NIM_ADD / NIM_MODIFY / NIM_DELETE，UI 线程绝不无限阻塞在 Shell_NotifyIconW。
pub(super) struct TooltipWorker {
    shared: Arc<(Mutex<Slot>, Condvar)>,
    attached: Arc<AtomicBool>,
}

impl Default for TooltipWorker {
    fn default() -> Self {
        Self::new_with_sender(|hwnd, op| unsafe {
            match op {
                TrayOp::Add { tip, restore } => {
                    let ok = Shell_NotifyIconW(NIM_ADD, &super::add_data(hwnd, tip)).as_bool();
                    if !ok && *restore {
                        let _ = ShowWindowAsync(hwnd, SW_RESTORE);
                    }
                    ok
                }
                TrayOp::Modify { tip } => {
                    Shell_NotifyIconW(NIM_MODIFY, &super::tip_data(hwnd, tip)).as_bool()
                }
                TrayOp::Delete => {
                    let _ = Shell_NotifyIconW(NIM_DELETE, &super::base_data(hwnd));
                    true
                }
            }
        })
    }
}

impl TooltipWorker {
    fn new_with_sender(send: impl Fn(HWND, &TrayOp) -> bool + Send + 'static) -> Self {
        let shared = Arc::new((
            Mutex::new(Slot {
                pending_attach: None,
                pending_tip: None,
                pending_delete: None,
                attach_in_flight: false,
                delete_in_flight: false,
                confirmed: String::new(),
                cooldown_until: None,
                closed: false,
            }),
            Condvar::new(),
        ));
        let attached = Arc::new(AtomicBool::new(false));
        let bg = shared.clone();
        let bg_attached = attached.clone();
        let _ = thread::Builder::new()
            .name("tray-tooltip".into())
            .spawn(move || loop {
                let (raw_hwnd, op) = {
                    let (lock, cvar) = &*bg;
                    let mut slot = lock.lock().unwrap_or_else(|e| e.into_inner());
                    loop {
                        if let Some(raw) = slot.pending_delete.take() {
                            slot.pending_attach = None;
                            slot.pending_tip = None;
                            slot.delete_in_flight = true;
                            break (raw, TrayOp::Delete);
                        }
                        if slot.closed {
                            return;
                        }
                        if let Some((raw, tip, restore)) = slot.pending_attach.take() {
                            slot.attach_in_flight = true;
                            break (raw, TrayOp::Add { tip, restore });
                        }
                        if let Some((raw, tip)) = slot.pending_tip.take() {
                            break (raw, TrayOp::Modify { tip });
                        }
                        slot = cvar.wait(slot).unwrap_or_else(|e| e.into_inner());
                    }
                };
                let ok = send(HWND(raw_hwnd as *mut _), &op);
                let (lock, cvar) = &*bg;
                let mut slot = lock.lock().unwrap_or_else(|e| e.into_inner());
                match op {
                    TrayOp::Add { tip, .. } => {
                        slot.attach_in_flight = false;
                        bg_attached.store(ok, Ordering::Release);
                        if ok {
                            slot.confirmed = tip;
                            slot.cooldown_until = None;
                        }
                        cvar.notify_all();
                    }
                    TrayOp::Modify { tip } => {
                        if ok {
                            slot.confirmed = tip;
                            slot.cooldown_until = None;
                        } else {
                            // Explorer 繁忙或短暂无响应时进入 5 秒退避冷却，严禁逐帧重试风暴。
                            slot.cooldown_until = Some(Instant::now() + RETRY_BACKOFF);
                        }
                    }
                    TrayOp::Delete => {
                        slot.delete_in_flight = false;
                        bg_attached.store(false, Ordering::Release);
                        slot.confirmed.clear();
                        slot.cooldown_until = None;
                        cvar.notify_all();
                    }
                }
            });
        Self { shared, attached }
    }

    pub(super) fn is_attached(&self) -> bool {
        self.attached.load(Ordering::Acquire)
    }

    /// 异步请求挂载托盘图标；当 `wait_bounded` 为 true 时最多等待 250 ms，避免隐藏窗口时因 Explorer 卡顿死锁。
    pub(super) fn request_attach(
        &self,
        hwnd: HWND,
        tip: String,
        restore: bool,
        wait_bounded: bool,
    ) -> bool {
        let (lock, cvar) = &*self.shared;
        let mut slot = lock.lock().unwrap_or_else(|e| e.into_inner());
        if !restore && self.is_attached() && slot.pending_delete.is_none() {
            return true;
        }
        if slot.pending_attach.is_none() && !slot.attach_in_flight {
            slot.pending_attach = Some((hwnd.0 as isize, tip, restore));
            cvar.notify_one();
        }
        if !wait_bounded {
            return self.is_attached();
        }
        crate::watchdog::set_phase(crate::watchdog::Phase::TrayIpc);
        let deadline = Instant::now() + ATTACH_WAIT_TIMEOUT;
        while slot.pending_attach.is_some() || slot.attach_in_flight {
            let Some(rem) = deadline.checked_duration_since(Instant::now()) else {
                break;
            };
            let (guard, timeout) = cvar
                .wait_timeout(slot, rem)
                .unwrap_or_else(|e| e.into_inner());
            slot = guard;
            if timeout.timed_out() {
                break;
            }
        }
        self.is_attached()
    }

    /// 投递最新提示文本；若处于失败冷却期则跳过，避免 Explorer 卡顿时形成逐帧 IPC 风暴。
    pub(super) fn schedule(&self, hwnd: HWND, tip: String) -> bool {
        let (lock, cvar) = &*self.shared;
        let mut slot = lock.lock().unwrap_or_else(|e| e.into_inner());
        if slot.confirmed == tip && slot.pending_tip.is_none() {
            return false;
        }
        if slot
            .cooldown_until
            .is_some_and(|until| Instant::now() < until)
        {
            return false;
        }
        slot.cooldown_until = None;
        slot.pending_tip = Some((hwnd.0 as isize, tip));
        cvar.notify_one();
        true
    }

    /// 检查上次失败冷却是否已结束且当前提示尚未成功同步，供下一周期单次补发。
    pub(super) fn retry_due(&self, desired: &str) -> bool {
        let (lock, _) = &*self.shared;
        let slot = lock.lock().unwrap_or_else(|e| e.into_inner());
        slot.pending_tip.is_none()
            && slot.confirmed != desired
            && slot
                .cooldown_until
                .is_some_and(|until| Instant::now() >= until)
    }

    /// 退出前后台执行 NIM_DELETE 并限时等待，确保正常退出秒删图标且 Explorer 挂死时不阻断进程退出。
    pub(super) fn request_delete(&self, hwnd: HWND) {
        let (lock, cvar) = &*self.shared;
        let mut slot = lock.lock().unwrap_or_else(|e| e.into_inner());
        slot.pending_attach = None;
        slot.pending_tip = None;
        slot.confirmed.clear();
        slot.cooldown_until = None;
        if !self.is_attached() && !slot.attach_in_flight {
            return;
        }
        slot.pending_delete = Some(hwnd.0 as isize);
        cvar.notify_one();
        crate::watchdog::set_phase(crate::watchdog::Phase::TrayIpc);
        let deadline = Instant::now() + DELETE_WAIT_TIMEOUT;
        while slot.pending_delete.is_some() || slot.delete_in_flight {
            let Some(rem) = deadline.checked_duration_since(Instant::now()) else {
                break;
            };
            let (guard, timeout) = cvar
                .wait_timeout(slot, rem)
                .unwrap_or_else(|e| e.into_inner());
            slot = guard;
            if timeout.timed_out() {
                break;
            }
        }
    }
}

impl Drop for TooltipWorker {
    fn drop(&mut self) {
        let (lock, cvar) = &*self.shared;
        let mut slot = lock.lock().unwrap_or_else(|e| e.into_inner());
        slot.closed = true;
        slot.pending_attach = None;
        slot.pending_tip = None;
        cvar.notify_all();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[test]
    fn tooltip_worker_coalesces_and_applies_backoff_on_failure() {
        let calls = Arc::new(AtomicUsize::new(0));
        let seen = Arc::new(Mutex::new(Vec::<String>::new()));
        let calls_bg = calls.clone();
        let seen_bg = seen.clone();
        let worker = TooltipWorker::new_with_sender(move |_, op| match op {
            TrayOp::Modify { tip } => {
                let n = calls_bg.fetch_add(1, Ordering::SeqCst);
                seen_bg.lock().unwrap().push(tip.clone());
                // 首次故意失败以触发 5s 冷却退避。
                n > 0
            }
            _ => true,
        });
        assert!(worker.schedule(HWND::default(), "曲目 A".into()));
        let deadline = Instant::now() + Duration::from_secs(2);
        while calls.load(Ordering::SeqCst) == 0 && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        thread::sleep(Duration::from_millis(20));
        assert!(!worker.schedule(HWND::default(), "曲目 A".into()));
        assert!(!worker.schedule(HWND::default(), "曲目 B".into()));
        assert!(!worker.retry_due("曲目 A"));
        assert_eq!(calls.load(Ordering::SeqCst), 1);

        {
            let (lock, _) = &*worker.shared;
            let mut slot = lock.lock().unwrap();
            slot.cooldown_until = Some(Instant::now() - Duration::from_millis(1));
        }
        assert!(worker.retry_due("曲目 A"));
        assert!(worker.schedule(HWND::default(), "曲目 B".into()));
        let deadline2 = Instant::now() + Duration::from_secs(2);
        while calls.load(Ordering::SeqCst) < 2 && Instant::now() < deadline2 {
            thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(calls.load(Ordering::SeqCst), 2);
        assert_eq!(seen.lock().unwrap().last().map(String::as_str), Some("曲目 B"));
    }

    #[test]
    fn tray_worker_runs_attach_and_delete_off_ui_thread_with_bounded_wait() {
        let ops = Arc::new(Mutex::new(Vec::<TrayOp>::new()));
        let ops_bg = ops.clone();
        let worker = TooltipWorker::new_with_sender(move |_, op| {
            ops_bg.lock().unwrap().push(op.clone());
            true
        });
        assert!(worker.request_attach(HWND::default(), "Coda".into(), false, true));
        assert!(worker.is_attached());
        worker.request_delete(HWND::default());
        assert!(!worker.is_attached());
        let recorded = ops.lock().unwrap();
        assert_eq!(
            *recorded,
            vec![
                TrayOp::Add {
                    tip: "Coda".into(),
                    restore: false,
                },
                TrayOp::Delete,
            ]
        );
    }
}
