// 合并式后台原子写盘器，避免 preferences.json 与 desktop.json 在 UI 线程触发同步 NTFS 阻塞。

use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    sync::{Arc, Condvar, Mutex, OnceLock},
    thread,
    time::{Duration, Instant},
};

#[derive(Default)]
struct SaveQueue {
    pending: HashMap<PathBuf, Vec<u8>>,
    in_flight: bool,
}

struct SaveWorker {
    state: Mutex<SaveQueue>,
    ready: Condvar,
    idle: Condvar,
}

fn write_atomic_file(path: &Path, bytes: &[u8]) {
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let tmp = path.with_extension("tmp");
    if fs::write(&tmp, bytes).is_ok() && fs::rename(&tmp, path).is_err() {
        let _ = fs::remove_file(path);
        let _ = fs::rename(&tmp, path);
    }
}

fn worker() -> &'static Arc<SaveWorker> {
    static WORKER: OnceLock<Arc<SaveWorker>> = OnceLock::new();
    WORKER.get_or_init(|| {
        let w = Arc::new(SaveWorker {
            state: Mutex::new(SaveQueue::default()),
            ready: Condvar::new(),
            idle: Condvar::new(),
        });
        let bg = w.clone();
        let _ = thread::Builder::new()
            .name("coda-prefs-save".into())
            .spawn(move || run_loop(bg));
        w
    })
}

fn run_loop(w: Arc<SaveWorker>) {
    loop {
        let batch = {
            let mut guard = w.state.lock().unwrap_or_else(|e| e.into_inner());
            while guard.pending.is_empty() {
                guard.in_flight = false;
                w.idle.notify_all();
                guard = w.ready.wait(guard).unwrap_or_else(|e| e.into_inner());
            }
            guard.in_flight = true;
            std::mem::take(&mut guard.pending)
        };
        for (path, bytes) in batch {
            write_atomic_file(&path, &bytes);
        }
    }
}

/// 将小配置文件投递到后台合并队列：同一路径的高频修改自动覆盖为最新字节，UI 线程零磁盘等待。
pub fn save_atomic(path: PathBuf, bytes: Vec<u8>) {
    let w = worker();
    let mut guard = w.state.lock().unwrap_or_else(|e| e.into_inner());
    guard.pending.insert(path, bytes);
    w.ready.notify_one();
}

/// 在进程退出路径上有限等待后台写盘完成，超限时直接返回绝不卡死关闭流程。
pub fn flush_bounded(timeout: Duration) {
    let w = worker();
    let deadline = Instant::now() + timeout;
    let mut guard = w.state.lock().unwrap_or_else(|e| e.into_inner());
    while !guard.pending.is_empty() || guard.in_flight {
        let Some(rem) = deadline.checked_duration_since(Instant::now()) else {
            break;
        };
        if rem.is_zero() {
            break;
        }
        let (next, res) = w
            .idle
            .wait_timeout(guard, rem)
            .unwrap_or_else(|e| e.into_inner());
        guard = next;
        if res.timed_out() {
            break;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn coalescing_async_save_writes_latest_payload_without_blocking_caller() {
        let dir = std::env::temp_dir().join(format!("coda-async-save-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let target = dir.join("preferences.json");
        let start = Instant::now();
        save_atomic(target.clone(), br#"{"v":1}"#.to_vec());
        save_atomic(target.clone(), br#"{"v":2}"#.to_vec());
        save_atomic(target.clone(), br#"{"v":3}"#.to_vec());
        assert!(start.elapsed() < Duration::from_millis(100));
        flush_bounded(Duration::from_secs(2));
        let text = fs::read_to_string(&target).unwrap();
        assert_eq!(text, r#"{"v":3}"#);
        let _ = fs::remove_dir_all(&dir);
    }
}
