// 同卷逐文件提交，记录反向移动操作，出错时仅回滚本次改动。
use crate::paths::{same, Directories, UNINSTALL};
use anyhow::{ensure, Context, Result};
use std::{
    fs::{self, File},
    io::ErrorKind,
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant},
};
use windows::{
    core::HSTRING,
    Win32::Storage::FileSystem::{MoveFileExW, MOVEFILE_DELAY_UNTIL_REBOOT, MOVE_FILE_FLAGS},
};

fn schedule_delete_on_reboot(path: &Path) -> bool {
    unsafe {
        MoveFileExW(
            &HSTRING::from(path.as_os_str()),
            None,
            MOVEFILE_DELAY_UNTIL_REBOOT,
        )
        .is_ok()
    }
}

fn move_once(source: &Path, dest: &Path) -> Result<()> {
    // 不允许替换目标，避免并发出现的文件被覆盖。
    unsafe {
        MoveFileExW(
            &HSTRING::from(source.as_os_str()),
            &HSTRING::from(dest.as_os_str()),
            MOVE_FILE_FLAGS(0),
        )
    }
    .with_context(|| {
        format!(
            "无法移动 {} 到 {}，请先退出 {}。",
            source.display(),
            dest.display(),
            crate::PRODUCT
        )
    })
}

#[derive(Default)]
pub struct Batch {
    pub dirs: Directories,
    scratch: Vec<PathBuf>,
    cleanup: Vec<PathBuf>,
    discarded: Vec<PathBuf>,
    prune: Vec<PathBuf>,
    moves: Vec<(PathBuf, PathBuf)>,
    own_image: Option<PathBuf>,
}

impl Batch {
    pub fn workspace(&mut self, root: &Path, prefix: &str) -> Result<PathBuf> {
        self.dirs.pin(root, true)?;
        let dir = tempfile::Builder::new()
            .prefix(prefix)
            .tempdir_in(root)?
            .keep();
        self.scratch.push(dir.clone());
        ensure!(self.dirs.pin(&dir, false)?, "暂存目录已丢失");
        Ok(dir)
    }

    pub fn create(&mut self, path: &Path) -> Result<File> {
        self.dirs.pin(path.parent().context("缺少父目录")?, true)?;
        use std::os::windows::fs::OpenOptionsExt;
        let file = File::options()
            .write(true)
            .create_new(true)
            .share_mode(0)
            .open(path)
            .with_context(|| format!("无法创建 {}", path.display()))?;
        self.cleanup.push(path.to_owned());
        Ok(file)
    }

    pub fn relocate(&mut self, from: &Path, to: &Path) -> Result<()> {
        self.dirs.pin(to.parent().context("缺少父目录")?, true)?;
        move_once(from, to)?;
        self.moves.push((from.to_owned(), to.to_owned()));
        Ok(())
    }

    pub fn backup(&mut self, from: &Path, to: &Path, preserve: bool) -> Result<()> {
        self.relocate(from, to)?;
        if !preserve {
            if from.file_name().is_some_and(|name| name == UNINSTALL)
                && same(from, &std::env::current_exe()?)
            {
                self.own_image = Some(to.to_owned());
            }
            self.discarded.push(to.to_owned());
        }
        Ok(())
    }

    pub fn prune_parents(&mut self, path: &Path, root: &Path) {
        self.prune.extend(
            path.ancestors()
                .skip(1)
                .take_while(|dir| *dir != root && dir.starts_with(root))
                .map(Path::to_owned),
        );
    }

    pub fn finish(mut self, result: Result<()>) -> Result<Vec<String>> {
        if let Err(error) = result {
            self.own_image = None;
            self.prune.clear();
            let mut failures = Vec::new();
            while let Some((from, to)) = self.moves.pop() {
                if let Err(e) = move_once(&to, &from) {
                    failures.push(format!("{e:#}"));
                }
            }
            ensure!(
                failures.is_empty(),
                "{error:#}\n无法完全回滚，已保留备份和暂存目录：{}\n{}",
                self.scratch
                    .iter()
                    .map(|p| p.display().to_string())
                    .collect::<Vec<_>>()
                    .join("、"),
                failures.join("\n")
            );
            self.clean_rollback()
                .context(format!("{error:#}；回滚后清理失败"))?;
            return Err(error);
        }
        let published = self
            .moves
            .iter()
            .map(|(from, _)| from)
            .collect::<std::collections::HashSet<_>>();
        self.cleanup.retain(|path| !published.contains(path));
        self.cleanup.append(&mut self.discarded);
        Ok(self.clean_post_commit())
    }

    fn clean_rollback(&mut self) -> Result<()> {
        let mut pending = Vec::new();
        for path in &self.cleanup {
            if let Err(error) = fs::remove_file(path) {
                if error.kind() != ErrorKind::NotFound {
                    pending.push(path.clone());
                }
            }
        }
        self.prune.append(&mut self.scratch);
        self.dirs.release(std::mem::take(&mut self.prune));
        ensure!(pending.is_empty(), "无法清理 {}", pending[0].display());
        Ok(())
    }

    fn clean_post_commit(&mut self) -> Vec<String> {
        let mut warnings = Vec::new();
        for path in &self.cleanup {
            if self.own_image.as_ref() == Some(path) {
                continue;
            }
            let removed = match fs::remove_file(path) {
                Ok(()) => true,
                Err(error) if error.kind() == ErrorKind::NotFound => true,
                Err(_) => {
                    thread::sleep(Duration::from_millis(50));
                    match fs::remove_file(path) {
                        Ok(()) => true,
                        Err(e) if e.kind() == ErrorKind::NotFound => true,
                        Err(_) => false,
                    }
                }
            };
            if !removed {
                let queued = schedule_delete_on_reboot(path);
                let note = if queued {
                    "已登记重启后清理"
                } else {
                    "暂被占用，可稍后手动删除"
                };
                warnings.push(format!("暂存文件 {} {note}", path.display()));
            }
        }
        if let Some(path) = &self.own_image {
            if let Err(error) = defer_uninstaller(path) {
                let _ = schedule_delete_on_reboot(path);
                warnings.push(format!(
                    "卸载程序副本 {} 延迟清理启动失败：{error:#}",
                    path.display()
                ));
            }
        }
        self.prune.append(&mut self.scratch);
        self.dirs.release(std::mem::take(&mut self.prune));
        warnings
    }
}

fn defer_uninstaller(image: &Path) -> Result<()> {
    use std::{
        os::windows::process::CommandExt,
        process::{Command, Stdio},
    };
    use windows::Win32::{
        System::SystemInformation::GetSystemDirectoryW, System::Threading::CREATE_NO_WINDOW,
    };
    let dir = image.parent().context("找不到卸载暂存目录")?;
    let name = dir.file_name().and_then(|s| s.to_str()).unwrap_or("");
    ensure!(
        image.file_name().is_some_and(|s| s == UNINSTALL)
            && name.strip_prefix(".coda-undo-").is_some_and(|tail| {
                !tail.is_empty() && tail.bytes().all(|c| c.is_ascii_alphanumeric())
            }),
        "不允许清理非卸载暂存文件"
    );
    let mut buf = [0; 32768];
    let n = unsafe { GetSystemDirectoryW(Some(&mut buf)) } as usize;
    ensure!(n > 0 && n < buf.len(), "无法定位系统命令解释器");
    let cmd = PathBuf::from(String::from_utf16(&buf[..n])?).join("cmd.exe");
    // 运行中的映像无法立即删除。仅在独占的暂存目录中等待父进程关闭管道，
    // 固定命令不拼接用户路径，不递归删除，不对安装目录执行任何删除命令。
    let mut helper = Command::new(cmd)
        .current_dir(dir)
        .env("CODA_EMPTY_DIR", name)
        .creation_flags(CREATE_NO_WINDOW.0)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .raw_arg(concat!(
            "/d /q /v:off /c set /p codaWait= & ",
            "(for /l %i in (1,1,16) do @if exist Uninstall.exe del /q Uninstall.exe) ",
            "& cd .. & rd %CODA_EMPTY_DIR%"
        ))
        .spawn()?;
    // 保留唯一写端到本进程退出，避免按固定秒数猜测安装向导的关闭时机。
    std::mem::forget(helper.stdin.take());
    Ok(())
}

pub fn run_with_warnings(operation: impl FnOnce(&mut Batch) -> Result<()>) -> Result<Vec<String>> {
    let mut batch = Batch::default();
    let result = operation(&mut batch);
    batch.finish(result)
}

pub fn run(operation: impl FnOnce(&mut Batch) -> Result<()>) -> Result<()> {
    for warning in run_with_warnings(operation)? {
        eprintln!("{}: {warning}", crate::PRODUCT);
    }
    Ok(())
}

pub const LOCK_WAIT: Duration = Duration::from_secs(12);

pub fn is_locked(error: &anyhow::Error) -> bool {
    error.chain().any(|cause| {
        cause
            .downcast_ref::<std::io::Error>()
            .is_some_and(|e| matches!(e.raw_os_error(), Some(32 | 33)))
            || cause
                .downcast_ref::<windows::core::Error>()
                .is_some_and(|e| matches!(e.code().0 as u32, 0x80070020 | 0x80070021))
    })
}

pub fn wait_for_exit_until(path: &Path, until: Instant) -> Result<()> {
    reserve(path, until, false, None).map(drop)
}

// 同卷改名需允许删除共享，但在桥接及其他依赖就绪前不得再次映射主程序。
pub fn reserve(
    path: &Path,
    until: Instant,
    rename: bool,
    expected: Option<&str>,
) -> Result<Option<File>> {
    let mut requests = crate::shutdown::ExitRequests::default();
    loop {
        use std::os::windows::fs::OpenOptionsExt;
        match File::options()
            .read(true)
            .write(true)
            .share_mode(if rename {
                windows::Win32::Storage::FileSystem::FILE_SHARE_DELETE.0
            } else {
                0
            })
            .custom_flags(windows::Win32::Storage::FileSystem::FILE_FLAG_OPEN_REPARSE_POINT.0)
            .open(path)
        {
            Ok(file) => return Ok(Some(file)),
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
            Err(e) if matches!(e.raw_os_error(), Some(32 | 33)) && Instant::now() < until => {
                if let Some(digest) = expected {
                    requests.request(path, digest);
                }
                thread::sleep(
                    until
                        .saturating_duration_since(Instant::now())
                        .min(Duration::from_millis(100)),
                );
            }
            Err(e) => {
                return Err(e).with_context(|| {
                    format!(
                        "请从托盘退出 {}，关闭占用程序后重试。文件被占用或不可写：{}",
                        crate::PRODUCT,
                        path.display()
                    )
                })
            }
        }
    }
}
