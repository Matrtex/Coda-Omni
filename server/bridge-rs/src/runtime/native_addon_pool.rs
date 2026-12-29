// 插件运行时停机同步器：管理 QuickJS Actor 退出信号与原生扩展隔离 worker 子进程/DLL 句柄排空，保障目录切换前零句柄残留。

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;
use tokio::sync::{watch, Notify};

/// QuickJS Actor 停机控制句柄：通知事件循环退出并等待线程释放全部 JS 上下文资源。
#[derive(Clone)]
pub struct ActorShutdown {
    stop_flag: Arc<AtomicBool>,
    stop_notify: Arc<Notify>,
    exit_rx: watch::Receiver<bool>,
}

/// 放于 Actor 线程最外层作用域，确保在 JS 上下文与局部运行时完全析构后才发出已退出信号。
pub struct ActorExitGuard {
    tx: watch::Sender<bool>,
}

impl Drop for ActorExitGuard {
    fn drop(&mut self) {
        let _ = self.tx.send_replace(true);
    }
}

impl ActorShutdown {
    pub fn pair() -> (Self, ActorExitGuard) {
        let (tx, exit_rx) = watch::channel(false);
        (
            Self {
                stop_flag: Arc::new(AtomicBool::new(false)),
                stop_notify: Arc::new(Notify::new()),
                exit_rx,
            },
            ActorExitGuard { tx },
        )
    }

    pub fn is_stopped(&self) -> bool {
        self.stop_flag.load(Ordering::Acquire)
    }

    pub fn is_exited(&self) -> bool {
        *self.exit_rx.borrow()
    }

    pub async fn notified(&self) {
        let fut = self.stop_notify.notified();
        if self.is_stopped() {
            return;
        }
        fut.await;
    }

    pub async fn shutdown_and_wait(&self, timeout: Duration) -> Result<(), String> {
        self.stop_flag.store(true, Ordering::Release);
        self.stop_notify.notify_waiters();
        let mut rx = self.exit_rx.clone();
        if *rx.borrow() {
            return Ok(());
        }
        let waited = tokio::time::timeout(timeout, rx.wait_for(|&exited| exited))
            .await
            .map(|r| r.is_ok());
        match waited {
            Ok(true) => Ok(()),
            Ok(false) if *rx.borrow() => Ok(()),
            Ok(false) => Err("插件 JS 沙盒退出通道异常中断".to_string()),
            Err(_) => Err(format!("等待插件 JS 沙盒退出超时（{}ms）", timeout.as_millis())),
        }
    }
}

#[derive(Default)]
struct WorkerPoolInner {
    draining: HashMap<String, usize>,
    active: HashMap<String, Vec<Arc<AtomicBool>>>,
}

struct NativeWorkerTracker {
    inner: Mutex<WorkerPoolInner>,
    notify: Notify,
}

impl NativeWorkerTracker {
    fn global() -> &'static Self {
        static INSTANCE: OnceLock<NativeWorkerTracker> = OnceLock::new();
        INSTANCE.get_or_init(|| Self {
            inner: Mutex::new(WorkerPoolInner::default()),
            notify: Notify::new(),
        })
    }
}

/// 单个原生扩展 worker 子进程租约：析构时（子进程 wait 完成后）自动释放计数并唤醒等待排空的更新任务。
pub struct NativeWorkerPermit {
    plugin_id: String,
    cancel: Arc<AtomicBool>,
}

impl NativeWorkerPermit {
    pub fn is_cancelled(&self) -> bool {
        self.cancel.load(Ordering::Acquire)
    }
}

impl Drop for NativeWorkerPermit {
    fn drop(&mut self) {
        let tracker = NativeWorkerTracker::global();
        if let Ok(mut guard) = tracker.inner.lock() {
            if let Some(list) = guard.active.get_mut(&self.plugin_id) {
                list.retain(|flag| !Arc::ptr_eq(flag, &self.cancel));
                if list.is_empty() {
                    guard.active.remove(&self.plugin_id);
                }
            }
        }
        tracker.notify.notify_waiters();
    }
}

/// 插件目录切换期间持有的排空守卫：持有期间禁止该插件启动新的原生扩展子进程。
pub struct PluginDrainGuard {
    plugin_id: String,
}

impl Drop for PluginDrainGuard {
    fn drop(&mut self) {
        let tracker = NativeWorkerTracker::global();
        if let Ok(mut guard) = tracker.inner.lock() {
            if let Some(cnt) = guard.draining.get_mut(&self.plugin_id) {
                *cnt = cnt.saturating_sub(1);
                if *cnt == 0 {
                    guard.draining.remove(&self.plugin_id);
                }
            }
        }
        tracker.notify.notify_waiters();
    }
}

/// 启动原生扩展子进程前登记租约；若插件正在升级/卸载排空中则立即拒绝。
pub fn enter_native_worker(plugin_id: &str) -> Result<NativeWorkerPermit, (&'static str, String)> {
    let tracker = NativeWorkerTracker::global();
    let mut guard = tracker
        .inner
        .lock()
        .map_err(|_| ("internal", "原生扩展状态锁异常".to_string()))?;
    if guard.draining.get(plugin_id).copied().unwrap_or(0) > 0 {
        return Err(("native-reloading", "插件正在更新或停用，请稍后重试".to_string()));
    }
    let cancel = Arc::new(AtomicBool::new(false));
    guard
        .active
        .entry(plugin_id.to_string())
        .or_default()
        .push(cancel.clone());
    Ok(NativeWorkerPermit {
        plugin_id: plugin_id.to_string(),
        cancel,
    })
}

/// 停止并等待指定插件的全部活跃原生扩展子进程退出并释放 DLL 句柄；超时或仍有活跃任务时 fail-closed 返回 Err。
pub async fn drain_plugin_workers(
    plugin_id: &str,
    grace: Duration,
    total: Duration,
) -> Result<PluginDrainGuard, String> {
    let tracker = NativeWorkerTracker::global();
    {
        let mut guard = tracker.inner.lock().unwrap_or_else(|e| e.into_inner());
        *guard.draining.entry(plugin_id.to_string()).or_insert(0) += 1;
    }
    let drain_guard = PluginDrainGuard {
        plugin_id: plugin_id.to_string(),
    };

    let wait_zero = async {
        loop {
            let notified = tracker.notify.notified();
            let count = tracker
                .inner
                .lock()
                .ok()
                .and_then(|g| g.active.get(plugin_id).map(Vec::len))
                .unwrap_or(0);
            if count == 0 {
                return true;
            }
            notified.await;
        }
    };

    if tokio::time::timeout(grace, wait_zero).await.is_ok()
        && active_native_worker_count(plugin_id) == 0
    {
        return Ok(drain_guard);
    }

    // 超过平滑等待窗口后，立即向该插件在途子进程下发取消标记触发 kill + wait 释放句柄。
    if let Ok(guard) = tracker.inner.lock() {
        if let Some(flags) = guard.active.get(plugin_id) {
            for f in flags {
                f.store(true, Ordering::Release);
            }
        }
    }

    let wait_forced = async {
        loop {
            let notified = tracker.notify.notified();
            let count = tracker
                .inner
                .lock()
                .ok()
                .and_then(|g| g.active.get(plugin_id).map(Vec::len))
                .unwrap_or(0);
            if count == 0 {
                return;
            }
            notified.await;
        }
    };
    let remaining_budget = total.saturating_sub(grace);
    let drained = tokio::time::timeout(remaining_budget, wait_forced).await.is_ok()
        && active_native_worker_count(plugin_id) == 0;
    if !drained {
        let remaining = active_native_worker_count(plugin_id);
        drop(drain_guard);
        return Err(format!(
            "等待插件 {plugin_id} 原生扩展句柄释放超时（仍有 {remaining} 个活跃任务）"
        ));
    }
    Ok(drain_guard)
}

pub fn active_native_worker_count(plugin_id: &str) -> usize {
    NativeWorkerTracker::global()
        .inner
        .lock()
        .ok()
        .and_then(|g| g.active.get(plugin_id).map(Vec::len))
        .unwrap_or(0)
}

#[allow(dead_code)]
pub fn draining_plugin_ids() -> HashSet<String> {
    NativeWorkerTracker::global()
        .inner
        .lock()
        .ok()
        .map(|g| g.draining.keys().cloned().collect())
        .unwrap_or_default()
}
