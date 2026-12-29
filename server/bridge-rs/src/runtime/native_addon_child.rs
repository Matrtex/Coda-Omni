// 原生扩展进程从 spawn 成功起持有句柄，限时回收失败时转交待确认表，重试必须核实真实退出。
use super::{CallCancel, NativeWorkerPermit, POLL_STEP};
use std::collections::HashMap;
use std::io::Write;
use std::process::{Child, ChildStdin, ExitStatus};
use std::sync::{mpsc, Mutex, OnceLock};
use std::time::{Duration, Instant};

type Children = HashMap<String, Vec<Child>>;

fn pending() -> &'static Mutex<Children> {
    static CHILDREN: OnceLock<Mutex<Children>> = OnceLock::new();
    CHILDREN.get_or_init(Default::default)
}

pub(crate) fn confirm_exits(plugin: &str) -> Result<(), String> {
    let mut map = pending().lock().unwrap_or_else(|e| e.into_inner());
    if let Some(list) = map.get_mut(plugin) {
        list.retain_mut(|c| !matches!(c.try_wait(), Ok(Some(_))));
        if !list.is_empty() {
            return Err(format!(
                "插件 {plugin} 仍有 {} 个未确认退出的原生进程",
                list.len()
            ));
        }
        map.remove(plugin);
    }
    Ok(())
}

pub(super) struct ChildGuard {
    plugin: String,
    child: Option<Child>,
}

impl ChildGuard {
    pub(super) fn new(plugin: &str, child: Child) -> Self {
        Self {
            plugin: plugin.into(),
            child: Some(child),
        }
    }

    pub(super) fn pipes(&mut self) -> &mut Child {
        self.child.as_mut().expect("仅启动时提取管道")
    }

    pub(super) fn try_wait(&mut self) -> std::io::Result<Option<ExitStatus>> {
        self.pipes().try_wait()
    }

    pub(super) fn stop(&mut self) -> Result<(), String> {
        self.stop_with(Child::kill)
    }

    fn stop_with(
        &mut self,
        terminate: impl FnOnce(&mut Child) -> std::io::Result<()>,
    ) -> Result<(), String> {
        let Some(mut child) = self.child.take() else {
            return Ok(());
        };
        if matches!(child.try_wait(), Ok(Some(_))) {
            return Ok(());
        }
        let kill = terminate(&mut child);
        let deadline = Instant::now() + Duration::from_millis(400);
        loop {
            let poll = child.try_wait();
            if matches!(poll, Ok(Some(_))) {
                return Ok(());
            }
            if Instant::now() >= deadline {
                let message = format!(
                    "进程 {} 回收超时，终止结果 {kill:?}，退出状态 {poll:?}",
                    child.id()
                );
                pending()
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .entry(self.plugin.clone())
                    .or_default()
                    .push(child);
                return Err(message);
            }
            std::thread::sleep(POLL_STEP);
        }
    }
}

impl Drop for ChildGuard {
    fn drop(&mut self) {
        // 即使发生提前返回或栈展开，未退出句柄仍由待确认表持有。
        let _ = self.stop();
    }
}

// 管道写满时不能占住调用线程，否则取消、超时与停机均无法进入回收分支。
pub(super) fn send_line(
    stdin: &mut Option<ChildStdin>,
    line: String,
    deadline: Instant,
    permit: &NativeWorkerPermit,
    cancel: Option<&CallCancel>,
) -> Result<(), (&'static str, String)> {
    let failure = || {
        (
            "native-worker-failed",
            "写入原生扩展进程管道失败".to_owned(),
        )
    };
    let mut input = stdin.take().ok_or_else(failure)?;
    let (tx, rx) = mpsc::sync_channel(1);
    std::thread::Builder::new()
        .name("coda-native-input".into())
        .spawn(move || {
            if writeln!(input, "{line}")
                .and_then(|_| input.flush())
                .is_ok()
            {
                let _ = tx.send(input);
            }
        })
        .map_err(|_| failure())?;
    loop {
        if permit.is_cancelled() {
            return Err(("native-reloading", "插件正在停机".into()));
        }
        if cancel.is_some_and(CallCancel::is_cancelled) {
            return Err(("cancelled", "调用已取消".into()));
        }
        if Instant::now() >= deadline {
            return Err(("native-timeout", "写入原生扩展管道超时".into()));
        }
        match rx.recv_timeout(POLL_STEP) {
            Ok(input) => {
                *stdin = Some(input);
                return Ok(());
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(_) => return Err(failure()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;

    #[tokio::test]
    async fn real_child_blocks_repeated_drain_until_confirmed_exit() {
        let id = "test-pending-real-child";
        let child = Command::new(std::env::current_exe().unwrap())
            .args([
                "--ignored",
                "--exact",
                "runtime::native_addon::pool::child::tests::sleeping_child",
            ])
            .spawn()
            .unwrap();
        let mut handle = ChildGuard::new(id, child);
        let start = Instant::now();
        assert!(handle
            .stop_with(|_| Err(std::io::ErrorKind::PermissionDenied.into()))
            .is_err());
        assert!(start.elapsed() < Duration::from_secs(3));
        let actors =
            std::sync::Arc::new(crate::runtime::native_addon_pool::PluginActorRegistry::default());
        for _ in 0..2 {
            assert!(crate::runtime::native_addon_pool::drain_plugin_runtime(
                &actors,
                id,
                Duration::ZERO,
                Duration::from_secs(1)
            )
            .await
            .is_err());
            assert!(crate::runtime::native_addon_pool::enter_native_worker(id).is_err());
        }
        pending().lock().unwrap().get_mut(id).unwrap()[0]
            .kill()
            .unwrap();
        let until = Instant::now() + Duration::from_secs(3);
        while confirm_exits(id).is_err() {
            assert!(Instant::now() < until);
            std::thread::sleep(POLL_STEP);
        }
        crate::runtime::native_addon_pool::drain_plugin_runtime(
            &actors,
            id,
            Duration::ZERO,
            Duration::from_secs(1),
        )
        .await
        .unwrap();
    }

    #[test]
    #[ignore = "由真实回收测试在独立子进程中运行"]
    fn sleeping_child() {
        std::thread::sleep(Duration::from_secs(10));
    }
}
