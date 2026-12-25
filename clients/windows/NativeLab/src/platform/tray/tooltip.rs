// 系统托盘悬浮提示单槽合并后台线程：剥离 Explorer Shell_NotifyIconW 同步 IPC 并对失败执行 5 秒退避。

use std::{
    sync::{Arc, Condvar, Mutex},
    thread,
    time::{Duration, Instant},
};
use windows::Win32::{Foundation::HWND, UI::Shell::*};

pub(super) const RETRY_BACKOFF: Duration = Duration::from_secs(5);

struct Slot {
    pending: Option<(isize, String)>,
    confirmed: String,
    cooldown_until: Option<Instant>,
    closed: bool,
}

/// 单槽合并托盘提示更新器：UI 线程仅写入最新提示串并唤醒后台线程，绝不阻塞在 Shell_NotifyIconW。
pub(super) struct TooltipWorker {
    shared: Arc<(Mutex<Slot>, Condvar)>,
}

impl Default for TooltipWorker {
    fn default() -> Self {
        Self::new_with_sender(|hwnd, tip| unsafe {
            Shell_NotifyIconW(NIM_MODIFY, &super::tip_data(hwnd, tip)).as_bool()
        })
    }
}

impl TooltipWorker {
    fn new_with_sender(send: impl Fn(HWND, &str) -> bool + Send + 'static) -> Self {
        let shared = Arc::new((
            Mutex::new(Slot {
                pending: None,
                confirmed: String::new(),
                cooldown_until: None,
                closed: false,
            }),
            Condvar::new(),
        ));
        let bg = shared.clone();
        let _ = thread::Builder::new()
            .name("tray-tooltip".into())
            .spawn(move || loop {
                let job = {
                    let (lock, cvar) = &*bg;
                    let mut slot = lock.lock().unwrap_or_else(|e| e.into_inner());
                    loop {
                        if slot.closed {
                            return;
                        }
                        if let Some(item) = slot.pending.take() {
                            break item;
                        }
                        slot = cvar.wait(slot).unwrap_or_else(|e| e.into_inner());
                    }
                };
                let (raw_hwnd, tip) = job;
                let ok = send(HWND(raw_hwnd as *mut _), &tip);
                let (lock, _) = &*bg;
                let mut slot = lock.lock().unwrap_or_else(|e| e.into_inner());
                if ok {
                    slot.confirmed = tip;
                    slot.cooldown_until = None;
                } else {
                    // Explorer 繁忙或短暂无响应时进入 5 秒退避冷却，严禁逐帧重试风暴。
                    slot.cooldown_until = Some(Instant::now() + RETRY_BACKOFF);
                }
            });
        Self { shared }
    }

    pub(super) fn seed_confirmed(&self, tip: &str) {
        let (lock, _) = &*self.shared;
        let mut slot = lock.lock().unwrap_or_else(|e| e.into_inner());
        slot.confirmed = tip.to_owned();
        slot.cooldown_until = None;
    }

    /// 投递最新提示文本；若处于失败冷却期则跳过，避免 Explorer 卡顿时形成逐帧 IPC 风暴。
    pub(super) fn schedule(&self, hwnd: HWND, tip: String) -> bool {
        let (lock, cvar) = &*self.shared;
        let mut slot = lock.lock().unwrap_or_else(|e| e.into_inner());
        if slot.confirmed == tip && slot.pending.is_none() {
            return false;
        }
        if slot
            .cooldown_until
            .is_some_and(|until| Instant::now() < until)
        {
            return false;
        }
        slot.cooldown_until = None;
        slot.pending = Some((hwnd.0 as isize, tip));
        cvar.notify_one();
        true
    }

    /// 检查上次失败冷却是否已结束且当前提示尚未成功同步，供下一周期单次补发。
    pub(super) fn retry_due(&self, desired: &str) -> bool {
        let (lock, _) = &*self.shared;
        let slot = lock.lock().unwrap_or_else(|e| e.into_inner());
        slot.pending.is_none()
            && slot.confirmed != desired
            && slot
                .cooldown_until
                .is_some_and(|until| Instant::now() >= until)
    }

    pub(super) fn clear_pending(&self) {
        let (lock, _) = &*self.shared;
        let mut slot = lock.lock().unwrap_or_else(|e| e.into_inner());
        slot.pending = None;
        slot.confirmed.clear();
        slot.cooldown_until = None;
    }
}

impl Drop for TooltipWorker {
    fn drop(&mut self) {
        let (lock, cvar) = &*self.shared;
        let mut slot = lock.lock().unwrap_or_else(|e| e.into_inner());
        slot.closed = true;
        slot.pending = None;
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
        let worker = TooltipWorker::new_with_sender(move |_, tip| {
            let n = calls_bg.fetch_add(1, Ordering::SeqCst);
            seen_bg.lock().unwrap().push(tip.to_owned());
            // 首次故意失败以触发 5s 冷却退避。
            n > 0
        });
        assert!(worker.schedule(HWND::default(), "曲目 A".into()));
        let deadline = Instant::now() + Duration::from_secs(2);
        while calls.load(Ordering::SeqCst) == 0 && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        // 等待 worker 写回 cooldown_until。
        thread::sleep(Duration::from_millis(20));
        // 冷却期内连续调用不会再次发起 IPC，彻底杜绝逐帧重试风暴。
        assert!(!worker.schedule(HWND::default(), "曲目 A".into()));
        assert!(!worker.schedule(HWND::default(), "曲目 B".into()));
        assert!(!worker.retry_due("曲目 A"));
        assert_eq!(calls.load(Ordering::SeqCst), 1);

        // 模拟冷却期结束后可恢复单次重试并成功确认。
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
}
