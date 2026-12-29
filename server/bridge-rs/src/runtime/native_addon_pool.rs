// 插件运行时停机同步器：按实例隔离追踪未退出 QuickJS Actor，并全局管理原生扩展隔离 worker 子进程/DLL 句柄排空与故障隔离。

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock, Weak};
use std::time::{Duration, Instant};
use tokio::sync::{watch, Notify};

/// QuickJS Actor 停机控制句柄：通知事件循环退出并等待线程释放全部 JS 上下文资源。
#[derive(Clone)]
pub struct ActorShutdown {
    stop_flag: Arc<AtomicBool>,
    stop_notify: Arc<Notify>,
    exit_rx: watch::Receiver<bool>,
}

/// 放于 Actor 线程最外层作用域，确保在 JS 上下文与局部运行时完全析构后才发出已退出信号并从所属追踪表注销。
pub struct ActorExitGuard {
    registry: Option<(Weak<PluginActorRegistry>, String)>,
    tx: watch::Sender<bool>,
}

impl Drop for ActorExitGuard {
    fn drop(&mut self) {
        let _ = self.tx.send_replace(true);
        if let Some((weak, pid)) = self.registry.take() {
            if let Some(reg) = weak.upgrade() {
                reg.prune_exited(&pid);
            }
        }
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
            ActorExitGuard { registry: None, tx },
        )
    }

    pub fn request_stop(&self) {
        self.stop_flag.store(true, Ordering::Release);
        self.stop_notify.notify_waiters();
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
        self.request_stop();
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

/// 归属于单个 PluginManager 的运行时状态表：追踪未退出 JS Actor、排空计数与隔离守卫，避免同进程多实例互扰。
#[derive(Default)]
pub struct PluginActorRegistry {
    inner: Mutex<ActorRegistryInner>,
}

#[derive(Default)]
struct ActorRegistryInner {
    actors: HashMap<String, Vec<ActorShutdown>>,
    draining: HashMap<String, usize>,
}

impl PluginActorRegistry {
    pub fn register(self: &Arc<Self>, plugin_id: &str) -> (ActorShutdown, ActorExitGuard) {
        let (tx, exit_rx) = watch::channel(false);
        let handle = ActorShutdown {
            stop_flag: Arc::new(AtomicBool::new(false)),
            stop_notify: Arc::new(Notify::new()),
            exit_rx,
        };
        if let Ok(mut guard) = self.inner.lock() {
            let list = guard.actors.entry(plugin_id.to_string()).or_default();
            list.retain(|a| !a.is_exited());
            list.push(handle.clone());
        }
        (
            handle,
            ActorExitGuard {
                registry: Some((Arc::downgrade(self), plugin_id.to_string())),
                tx,
            },
        )
    }

    fn prune_exited(&self, plugin_id: &str) {
        if let Ok(mut guard) = self.inner.lock() {
            if let Some(list) = guard.actors.get_mut(plugin_id) {
                list.retain(|a| !a.is_exited());
                if list.is_empty() {
                    guard.actors.remove(plugin_id);
                }
            }
        }
    }

    pub fn active_count(&self, plugin_id: &str) -> usize {
        self.prune_exited(plugin_id);
        self.inner
            .lock()
            .ok()
            .and_then(|g| g.actors.get(plugin_id).map(Vec::len))
            .unwrap_or(0)
    }

    pub fn ensure_no_unexited(&self, plugin_id: &str) -> Result<(), String> {
        if self
            .inner
            .lock()
            .ok()
            .and_then(|g| g.draining.get(plugin_id).copied())
            .unwrap_or(0)
            > 0
        {
            return Err("插件正在停机排空中，暂禁止启动新实例".to_string());
        }
        let remain = self.active_count(plugin_id);
        if remain > 0 {
            return Err(format!(
                "插件尚有 {remain} 个旧 JS 沙盒实例未退出，禁止重启或替换目录"
            ));
        }
        Ok(())
    }

    pub async fn shutdown_all(&self, plugin_id: &str, timeout: Duration) -> Result<(), String> {
        let snapshot = {
            let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(list) = guard.actors.get_mut(plugin_id) {
                list.retain(|a| !a.is_exited());
                list.clone()
            } else {
                Vec::new()
            }
        };
        for actor in &snapshot {
            actor.request_stop();
        }
        let deadline = Instant::now() + timeout;
        for actor in &snapshot {
            let remain = deadline.saturating_duration_since(Instant::now());
            actor.shutdown_and_wait(remain).await?;
        }
        let remain = self.active_count(plugin_id);
        if remain > 0 {
            return Err(format!(
                "插件尚有 {remain} 个旧 JS 沙盒实例未退出，禁止重启或替换目录"
            ));
        }
        Ok(())
    }
}

#[derive(Default)]
struct WorkerPoolInner {
    draining: HashMap<String, usize>,
    quarantined: HashMap<String, String>,
    active: HashMap<String, Vec<Arc<AtomicBool>>>,
    unreaped: HashMap<String, Vec<String>>,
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

/// 单个原生扩展 worker 子进程租约：仅当确认子进程已回收后析构才注销计数；若回收失败则保留计数并标记状态未知。
pub struct NativeWorkerPermit {
    plugin_id: String,
    cancel: Arc<AtomicBool>,
    unreaped_reason: Option<String>,
}

impl NativeWorkerPermit {
    pub fn is_cancelled(&self) -> bool {
        self.cancel.load(Ordering::Acquire)
    }

    /// 标记该子进程终止/回收状态未知：保留任务计数不注销并立即触发排空中止，阻止目录切换。
    pub fn set_unreaped(&mut self, reason: String) {
        self.unreaped_reason = Some(reason);
    }

    pub fn mark_unreaped(mut self, reason: String) {
        self.unreaped_reason = Some(reason);
        drop(self);
    }
}

impl Drop for NativeWorkerPermit {
    fn drop(&mut self) {
        let tracker = NativeWorkerTracker::global();
        if let Ok(mut guard) = tracker.inner.lock() {
            if let Some(reason) = self.unreaped_reason.take() {
                guard
                    .unreaped
                    .entry(self.plugin_id.clone())
                    .or_default()
                    .push(reason);
            } else if let Some(list) = guard.active.get_mut(&self.plugin_id) {
                list.retain(|flag| !Arc::ptr_eq(flag, &self.cancel));
                if list.is_empty() {
                    guard.active.remove(&self.plugin_id);
                }
            }
        }
        tracker.notify.notify_waiters();
    }
}

/// 插件目录切换期间持有的排空守卫：持有期间禁止该插件启动新的 JS Actor 或原生扩展子进程。
pub struct PluginDrainGuard {
    actor_registry: Arc<PluginActorRegistry>,
    plugin_id: String,
}

impl Drop for PluginDrainGuard {
    fn drop(&mut self) {
        if let Ok(mut guard) = self.actor_registry.inner.lock() {
            if let Some(cnt) = guard.draining.get_mut(&self.plugin_id) {
                *cnt = cnt.saturating_sub(1);
                if *cnt == 0 {
                    guard.draining.remove(&self.plugin_id);
                }
            }
        }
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

pub fn quarantine_plugin(plugin_id: &str, reason: String) {
    let tracker = NativeWorkerTracker::global();
    if let Ok(mut guard) = tracker.inner.lock() {
        guard.quarantined.insert(plugin_id.to_string(), reason);
    }
    tracker.notify.notify_waiters();
}

pub fn clear_plugin_quarantine(plugin_id: &str) {
    let tracker = NativeWorkerTracker::global();
    if let Ok(mut guard) = tracker.inner.lock() {
        guard.quarantined.remove(plugin_id);
    }
}

pub fn plugin_quarantine_reason(plugin_id: &str) -> Option<String> {
    NativeWorkerTracker::global()
        .inner
        .lock()
        .ok()
        .and_then(|g| g.quarantined.get(plugin_id).cloned())
}

pub fn ensure_plugin_can_start(plugin_id: &str) -> Result<(), String> {
    crate::runtime::native_addon::confirm_exits(plugin_id)?;
    let tracker = NativeWorkerTracker::global();
    let guard = tracker
        .inner
        .lock()
        .map_err(|_| "插件运行时状态锁异常".to_string())?;
    if let Some(reason) = guard.quarantined.get(plugin_id) {
        return Err(format!("插件处于故障隔离保护态，禁止重启或进入新任务: {reason}"));
    }
    if let Some(reasons) = guard.unreaped.get(plugin_id) {
        if let Some(first) = reasons.first() {
            return Err(format!("插件存在未确认回收的原生子进程，禁止重启: {first}"));
        }
    }
    Ok(())
}

/// 启动原生扩展子进程前登记租约；若插件处于排空、隔离或存在未回收子进程则立即拒绝。
pub fn enter_native_worker(plugin_id: &str) -> Result<NativeWorkerPermit, (&'static str, String)> {
    crate::runtime::native_addon::confirm_exits(plugin_id).map_err(|e| ("native-worker-unreaped", e))?;
    let tracker = NativeWorkerTracker::global();
    let mut guard = tracker
        .inner
        .lock()
        .map_err(|_| ("internal", "原生扩展状态锁异常".to_string()))?;
    if let Some(reason) = guard.quarantined.get(plugin_id) {
        return Err(("native-reloading", format!("插件处于故障隔离保护态: {reason}")));
    }
    if guard.draining.get(plugin_id).copied().unwrap_or(0) > 0 {
        return Err(("native-reloading", "插件正在更新或停用，请稍后重试".to_string()));
    }
    if let Some(reasons) = guard.unreaped.get(plugin_id) {
        if let Some(first) = reasons.first() {
            return Err(("native-worker-unreaped", format!("插件存在未确认回收的子进程: {first}")));
        }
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
        unreaped_reason: None,
    })
}

/// 停止并等待该插件所属的全部未退出 JS Actor 与原生扩展 worker 句柄完全退出释放；超时或回收状态未知均 fail-closed 返回 Err。
pub async fn drain_plugin_runtime(
    actor_registry: &Arc<PluginActorRegistry>,
    plugin_id: &str,
    grace: Duration,
    total: Duration,
) -> Result<PluginDrainGuard, String> {
    if let Ok(mut guard) = actor_registry.inner.lock() {
        *guard.draining.entry(plugin_id.to_string()).or_insert(0) += 1;
    }
    let tracker = NativeWorkerTracker::global();
    {
        let mut guard = tracker.inner.lock().unwrap_or_else(|e| e.into_inner());
        *guard.draining.entry(plugin_id.to_string()).or_insert(0) += 1;
    }
    let drain_guard = PluginDrainGuard {
        actor_registry: actor_registry.clone(),
        plugin_id: plugin_id.to_string(),
    };
    let deadline = Instant::now() + total;

    if let Err(e) = actor_registry.shutdown_all(plugin_id, total).await {
        drop(drain_guard);
        return Err(e);
    }

    let check_unreaped = || -> Option<String> {
        tracker
            .inner
            .lock()
            .ok()
            .and_then(|g| g.unreaped.get(plugin_id)?.first().cloned())
    };
    if let Some(reason) = check_unreaped() {
        drop(drain_guard);
        return Err(format!("插件 {plugin_id} 存在未确认回收的原生扩展子进程，已中止切换: {reason}"));
    }

    let wait_workers = async {
        loop {
            let notified = tracker.notify.notified();
            if check_unreaped().is_some() || active_native_worker_count(plugin_id) == 0 {
                return;
            }
            notified.await;
        }
    };
    let grace_budget = grace.min(deadline.saturating_duration_since(Instant::now()));
    let _ = tokio::time::timeout(grace_budget, wait_workers).await;

    if let Some(reason) = check_unreaped() {
        drop(drain_guard);
        return Err(format!("插件 {plugin_id} 原生扩展子进程回收状态未知，已中止切换: {reason}"));
    }
    if active_native_worker_count(plugin_id) == 0 {
        if let Err(e) = crate::runtime::native_addon::shutdown_plugin_worker_checked(plugin_id) {
            drop(drain_guard);
            return Err(format!("回收插件 {plugin_id} 常驻原生扩展子进程失败，已中止切换: {e}"));
        }
        return Ok(drain_guard);
    }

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
            if check_unreaped().is_some() || active_native_worker_count(plugin_id) == 0 {
                return;
            }
            notified.await;
        }
    };
    let remain_budget = deadline.saturating_duration_since(Instant::now());
    let _ = tokio::time::timeout(remain_budget, wait_forced).await;

    if let Some(reason) = check_unreaped() {
        drop(drain_guard);
        return Err(format!("插件 {plugin_id} 原生扩展子进程回收状态未知，已中止切换: {reason}"));
    }
    let remaining = active_native_worker_count(plugin_id);
    if remaining > 0 {
        drop(drain_guard);
        return Err(format!(
            "等待插件 {plugin_id} 原生扩展句柄释放超时（仍有 {remaining} 个活跃任务）"
        ));
    }
    if let Err(e) = crate::runtime::native_addon::shutdown_plugin_worker_checked(plugin_id) {
        drop(drain_guard);
        return Err(format!("回收插件 {plugin_id} 常驻原生扩展子进程失败，已中止切换: {e}"));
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
