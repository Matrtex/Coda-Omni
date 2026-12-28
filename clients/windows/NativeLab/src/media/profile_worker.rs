// 独占资料目录锁与合并式会话后台写入线程，退出时采用有界等待防止主线程卡死。

use super::library::{local, regular};
use super::profile::Session;
use std::fs::{self, File};
use std::io;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, SyncSender};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

const PROFILE_DROP_TIMEOUT: Duration = Duration::from_millis(1200);

#[derive(Default)]
struct SaveSlot {
    pending: Option<Session>,
    sync_waiters: Vec<SyncSender<io::Result<()>>>,
    closed: bool,
    done: bool,
}

pub(super) struct Profile {
    pub dir: PathBuf,
    slot: Arc<(Mutex<SaveSlot>, Condvar)>,
    worker: Option<JoinHandle<()>>,
    pub failed: Arc<AtomicBool>,
    pub last: Instant,
    _lock: File,
}

impl Profile {
    pub(super) fn open(dir: PathBuf) -> io::Result<Self> {
        if !local(&dir) {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        fs::create_dir_all(&dir)?;
        if !regular(&dir).is_some_and(|m| m.is_dir()) {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let lock = File::options()
            .write(true)
            .create(true)
            .truncate(false)
            .open(dir.join("profile.lock"))?;
        lock.try_lock()?;
        let failed = Arc::new(AtomicBool::new(false));
        let error = failed.clone();
        let slot = Arc::new((Mutex::new(SaveSlot::default()), Condvar::new()));
        let bg = slot.clone();
        let root = dir.clone();
        let worker = thread::Builder::new()
            .name("coda-lab-save".into())
            .spawn(move || loop {
                let (next, waiters) = {
                    let (lock, cvar) = &*bg;
                    let mut guard = lock.lock().unwrap_or_else(|e| e.into_inner());
                    loop {
                        if let Some(state) = guard.pending.take() {
                            let waiters = std::mem::take(&mut guard.sync_waiters);
                            break (Some(state), waiters);
                        }
                        if guard.closed {
                            guard.done = true;
                            cvar.notify_all();
                            break (None, Vec::new());
                        }
                        guard = cvar.wait(guard).unwrap_or_else(|e| e.into_inner());
                    }
                };
                let Some(state) = next else {
                    return;
                };
                let result = state.write(&root);
                error.store(result.is_err(), Ordering::Release);
                for tx in waiters {
                    let reply = match &result {
                        Ok(()) => Ok(()),
                        Err(e) => Err(io::Error::new(e.kind(), e.to_string())),
                    };
                    let _ = tx.send(reply);
                }
            })?;
        Ok(Self {
            dir,
            slot,
            worker: Some(worker),
            failed,
            last: Instant::now(),
            _lock: lock,
        })
    }

    pub(super) fn enqueue(&self, state: Session) {
        let (lock, cvar) = &*self.slot;
        let mut guard = lock.lock().unwrap_or_else(|e| e.into_inner());
        if !guard.closed {
            guard.pending = Some(state);
            cvar.notify_one();
        }
    }

    /// 经由同一写盘工作线程同步落盘并返回真实磁盘结果，杜绝与后台保存竞争。
    pub(super) fn write_now(&self, state: Session) -> io::Result<()> {
        let (tx, rx) = mpsc::sync_channel(1);
        {
            let (lock, cvar) = &*self.slot;
            let mut guard = lock.lock().unwrap_or_else(|e| e.into_inner());
            if guard.closed {
                return Err(io::Error::other("存档服务已关闭"));
            }
            guard.pending = Some(state);
            guard.sync_waiters.push(tx);
            cvar.notify_one();
        }
        rx.recv_timeout(Duration::from_secs(5))
            .map_err(|_| io::Error::other("等待歌单落盘确认超时"))?
    }
}

impl Drop for Profile {
    fn drop(&mut self) {
        let deadline = Instant::now() + PROFILE_DROP_TIMEOUT;
        let finished = {
            let (lock, cvar) = &*self.slot;
            let mut guard = lock.lock().unwrap_or_else(|e| e.into_inner());
            guard.closed = true;
            cvar.notify_all();
            while !guard.done {
                let Some(rem) = deadline.checked_duration_since(Instant::now()) else {
                    break;
                };
                if rem.is_zero() {
                    break;
                }
                let (next, res) = cvar
                    .wait_timeout(guard, rem)
                    .unwrap_or_else(|e| e.into_inner());
                guard = next;
                if res.timed_out() {
                    break;
                }
            }
            guard.done
        };
        // 仅在有限时间内确认后台写盘已收尾时 join，避免文件系统卡顿拖死窗口关闭。
        if finished {
            if let Some(worker) = self.worker.take() {
                let _ = worker.join();
            }
        }
    }
}
