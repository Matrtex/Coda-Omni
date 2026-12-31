// 普通调用按库复用，分段调用按宿主工作区独占进程，撤权和完整性失败仍按插件或库统一回收。
use super::*;

pub(super) struct WorkerSlot {
    plugin_id: String,
    pub(super) process: Mutex<Option<ResidentProcess>>,
    addon: PathBuf,
    stream: bool,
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
        .map(|m| m.values().filter(|s| !s.stream).cloned().collect())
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

pub(crate) fn has_live_worker_for(canon_addon: &Path, expected_sha: &str) -> bool {
    let slot = pool()
        .slots
        .lock()
        .ok()
        .and_then(|m| m.get(canon_addon).cloned());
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

pub(crate) fn kill_worker_by_path(path: &Path) -> Result<(), String> {
    let slots: Vec<_> = pool()
        .slots
        .lock()
        .map_err(|_| "进程池锁失败")?
        .values()
        .filter(|s| s.addon == path)
        .cloned()
        .collect();
    for slot in slots {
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
        if let Err(e) = stop_slot(slot) {
            errors.push(e);
        }
    }
    if !errors.is_empty() {
        return Err(errors.join("，"));
    }
    map.retain(|_, s| s.plugin_id != plugin_id || Arc::strong_count(s) > 1);
    confirm_exits(plugin_id)
}

/// 终止并清理指定插件名下的所有常驻原生扩展子进程及摘要/信息缓存（用于卸载、停用、重装与撤销授权）。
pub fn shutdown_plugin_worker(plugin_id: &str) {
    let _ = shutdown_plugin_worker_checked(plugin_id);
}

pub(super) fn acquire(
    plugin: &str,
    addon: &Path,
    work: Option<&Path>,
    method: Option<&str>,
) -> Result<Arc<WorkerSlot>, (&'static str, String)> {
    let key = work.unwrap_or(addon);
    let mut map = pool().slots.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(slot) = map.get(key) {
        if slot.addon != addon || slot.plugin_id != plugin || slot.stream != work.is_some() {
            return Err(("invalid-stream", "原生进程不属于本次调用".into()));
        }
        return Ok(slot.clone());
    }
    if work.is_some() {
        if method != Some("stream_open") {
            return Err(("invalid-stream", "分段进程已关闭".into()));
        }
        if map
            .values()
            .filter(|s| s.stream && s.plugin_id == plugin)
            .count()
            >= 4
            || map.values().filter(|s| s.stream).count() >= 64
        {
            return Err(("native-busy", "分段进程已满，请稍后重试".into()));
        }
    }
    let slot = Arc::new(WorkerSlot {
        plugin_id: plugin.into(),
        addon: addon.into(),
        stream: work.is_some(),
        process: Mutex::new(None),
    });
    map.insert(key.into(), slot.clone());
    Ok(slot)
}

pub(crate) fn release_stream(work: &Path) -> Result<(), String> {
    let slot = pool()
        .slots
        .lock()
        .map_err(|_| "进程池锁失败")?
        .remove(work);
    if let Some(s) = slot {
        stop_slot(&s)?;
        confirm_exits(&s.plugin_id)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn queued_timeout_does_not_remove_the_current_slot() {
        use crate::runtime::native_addon_pool::enter_native_worker;
        let plugin = "queued-fixture";
        let addon = Path::new("fixture-library");
        let work = Path::new("fixture-stream");
        let current = acquire(plugin, addon, Some(work), Some("stream_open")).unwrap();
        let guard = current.process.lock().unwrap();
        let error = call_resident_worker(
            enter_native_worker(plugin).unwrap(),
            plugin,
            addon,
            "test",
            "plugin_call",
            Some("stream_fetch_segment"),
            Some("{}"),
            Some(work),
            work,
            work,
            20,
            false,
            None,
            &|| true,
        )
        .unwrap_err();
        assert_eq!(error.0, "native-queue-timeout");
        drop(guard);
        let next = acquire(plugin, addon, Some(work), Some("stream_fetch_segment")).unwrap();
        assert!(Arc::ptr_eq(&current, &next));
        assert!(next.process.try_lock().is_ok());
        release_stream(work).unwrap();
    }
}
