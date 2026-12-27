// 控制安装、旧版迁移和按清单卸载，系统注册始终在文件事务的最后一步提交。
use crate::{
    manifest::{hash, version, Manifest},
    paths::{local, same, APP, MANIFEST, UNINSTALL},
    payload::{Payload, Progress},
    registration::{self, Entry},
    shell::{self, Apartment, Exclusive, Links},
    transaction::{self, is_locked, wait_for_exit_until, Batch, LOCK_WAIT},
};
use anyhow::{ensure, Context, Result};
use std::{
    collections::{BTreeMap, HashMap},
    env, fs,
    path::{Path, PathBuf},
    process::Command,
    thread,
    time::{Duration, Instant},
};

type Files = BTreeMap<String, String>;

#[derive(Clone)]
pub struct Request {
    pub target: PathBuf,
    pub interactive: bool,
    pub uninstall: bool,
    pub restart: bool,
    pub links: Links,
}

pub(crate) fn owned(batch: &mut Batch, entry: &Entry) -> Result<Files> {
    let dir = &entry.path;
    let (manifest, stub) = entry
        .digests
        .as_ref()
        .context("旧版没有可信文件清单，请先使用 Full 版升级后再卸载。")?;
    let file = batch.dirs.required(&dir.join(MANIFEST))?;
    let (old, actual) = Manifest::installed(file, manifest, stub)?;
    ensure!(old.version == entry.version, "原安装版本与卸载项不一致。");
    let mut files = old.files;
    // 交换前仍需用磁盘原文摘要复核，不能用还原后的登记摘要替代。
    files.insert(MANIFEST.into(), actual);
    files.insert(UNINSTALL.into(), stub.clone());
    Ok(files)
}

// v0.1.0 至 v0.1.8 会将完整安装包复制为卸载器。仅在文件名和官方发行摘要都匹配时回收。
fn legacy_setup(name: &str, digest: &str) -> bool {
    const RELEASES: [&str; 9] = [
        "357570932cc9a8e31451cd6bf930914bfc8946c937ba13b63b1e03d6fd577adb",
        "f8281bee7e0f9ec0e27ad3414ba1c0db8dc91c9326ce0c2462044f852ea9835e",
        "63d568b7438be347d1772a1bb982f45be34aeb59736ef6166f0b4439eb3b5236",
        "554b867647200c27bbd50b1e3b375e2707a813d0017b5cb29d74a8713584eb76",
        "4c21aabfac1a216a2c7c4fc235f882dfd59a1f6322ea16cb867282a888ecdb8c",
        "6614f8690e9e383a49d428e168c25776e85e5adb313bbcdd83a89a97b5ca3658",
        "a4bacbe0f9eb1bb93ec31ab1f011b27592c40fc8e3ae3ed5b07b8cf6aab62156",
        "b5103e57223b2e03133d86d4f73816cfaaabe9ef870d035d8e1e84d6f5d26ae7",
        "47f46b2d7b196978fcf2b64c6b4bde29ad38334d102840e4c8f6daa549ffb30b",
    ];
    name == UNINSTALL && RELEASES.contains(&digest)
}

#[test]
fn preserve_unrecognized_legacy_files() {
    let official = "47f46b2d7b196978fcf2b64c6b4bde29ad38334d102840e4c8f6daa549ffb30b";
    assert!(legacy_setup(UNINSTALL, official));
    assert!(!legacy_setup(APP, official));
    assert!(!legacy_setup(UNINSTALL, &"0".repeat(64)));
}

fn existing_waiting(batch: &mut Batch, path: &Path, until: Instant) -> Result<Option<fs::File>> {
    loop {
        match batch.dirs.existing(path) {
            Ok(file) => return Ok(file),
            Err(error) if is_locked(&error) && Instant::now() < until => {
                thread::sleep(
                    until
                        .saturating_duration_since(Instant::now())
                        .min(Duration::from_millis(100)),
                );
            }
            Err(error) => return Err(error),
        }
    }
}

#[cfg(test)]
pub(crate) fn swap(
    batch: &mut Batch,
    dir: &Path,
    old: &Files,
    new: Option<(&Path, &Files)>,
    legacy: bool,
) -> Result<()> {
    swap_with(
        batch,
        dir,
        old,
        new,
        legacy,
        None,
        false,
        Instant::now() + LOCK_WAIT,
    )
}

pub(crate) fn swap_with(
    batch: &mut Batch,
    dir: &Path,
    old: &Files,
    new: Option<(&Path, &Files)>,
    legacy: bool,
    self_exe: Option<&Path>,
    interactive: bool,
    until: Instant,
) -> Result<()> {
    let old_ci: HashMap<String, (&String, &String)> = old
        .iter()
        .map(|(name, digest)| (name.to_uppercase(), (name, digest)))
        .collect();
    let new_ci: HashMap<String, (&String, &String)> = new
        .map(|(_, files)| {
            files
                .iter()
                .map(|(name, digest)| (name.to_uppercase(), (name, digest)))
                .collect()
        })
        .unwrap_or_default();
    let mut names: Vec<_> = old.keys().collect();
    if let Some((_, next)) = new {
        names.extend(
            next.keys()
                .filter(|n| !old_ci.contains_key(&n.to_uppercase())),
        );
    }
    // 先移走旧主程序，最后放回新主程序，缩短可能启动半更新版本的时间。
    names.sort_by_key(|name| name.as_str() != APP);
    let mut changed = Vec::new();
    for name in names {
        let path = dir.join(name);
        let key = name.to_uppercase();
        let prev = old_ci.get(&key).copied();
        let next = new_ci.get(&key).copied();
        if let Some(current) = existing_waiting(batch, &path, until)? {
            let actual = hash(&current)?;
            if legacy {
                ensure!(
                    !name.eq_ignore_ascii_case(MANIFEST),
                    "旧版目录中存在未登记的清单"
                );
            } else if prev.map(|(_, digest)| digest.as_str()) != Some(actual.as_str()) {
                ensure!(
                    next.is_none(),
                    "无法覆盖来源不明或已修改的文件：{}",
                    path.display()
                );
                continue;
            }
            if next
                .is_some_and(|(next_name, next_digest)| next_name == name && next_digest == &actual)
            {
                continue;
            }
            changed.push((name, actual, next.is_none()));
        }
    }
    // 仅修复快捷方式、清单或卸载器时，不要求已校验且无需替换的播放器和桥退出。
    let replacing = changed.iter().any(|(name, _, _)| {
        name.eq_ignore_ascii_case(APP) || name.eq_ignore_ascii_case("coda-bridge.exe")
    });
    let mut app_guard = None;
    if replacing {
        let expected = old
            .get(APP)
            .filter(|_| interactive && !legacy)
            .map(String::as_str);
        app_guard = transaction::reserve(&dir.join(APP), until, true, expected)?;
        wait_for_exit_until(&dir.join("coda-bridge.exe"), until)?;
    }
    // 在移走任何文件前先统一等待全部待替换或待删除文件解除占用，
    // 避免先移走主程序后再因旧 DLL 等文件仍被占用而中断回滚。
    for (name, _, _) in &changed {
        let path = dir.join(name);
        if name.eq_ignore_ascii_case(APP) || self_exe.is_some_and(|exe| same(&path, exe)) {
            continue;
        }
        wait_for_exit_until(&path, until)?;
    }
    if !changed.is_empty() {
        let backup = batch.workspace(
            dir,
            if legacy {
                ".coda-legacy-"
            } else {
                ".coda-undo-"
            },
        )?;
        for (name, expected, removed) in changed {
            let path = dir.join(name);
            let saved = if legacy && name == UNINSTALL {
                backup.join("Uninstall.exe.bak")
            } else {
                backup.join(name)
            };
            // 无法确定归属的旧文件保留备份，已知安装包也要等事务成功后才移除。
            batch.backup(&path, &saved, legacy && !legacy_setup(name, &expected))?;
            if name.eq_ignore_ascii_case(APP) {
                drop(app_guard.take());
            }
            if removed {
                batch.prune_parents(&path, dir);
            }
            ensure!(
                hash(batch.dirs.required(&saved)?)? == expected,
                "安装过程中原文件发生变化：{name}"
            );
        }
    }
    if let Some((stage, files)) = new {
        let mut order: Vec<_> = files.keys().collect();
        order.sort_by_key(|name| name.as_str() == APP);
        for name in order {
            let path = dir.join(name);
            if name.eq_ignore_ascii_case(APP) {
                drop(app_guard.take());
            }
            if batch.dirs.existing(&path)?.is_none() {
                batch.relocate(&stage.join(name), &path)?;
            }
            ensure!(
                hash(batch.dirs.required(&path)?)? == files[name],
                "最终校验失败：{name}"
            );
        }
    }
    Ok(())
}

fn install(
    batch: &mut Batch,
    package: &Path,
    request: &Request,
    current: Option<&Entry>,
    progress: Progress,
) -> Result<()> {
    let dir = &request.target;
    let mut payload = Payload::open(package)?;
    if current.is_none() && batch.dirs.pin(dir, false)? {
        ensure!(
            fs::read_dir(dir)?.next().is_none(),
            "首次安装请选择空目录或新建目录。"
        );
    }
    let stage = payload.extract(
        batch,
        dir,
        current.map(|entry| entry.path.as_path()),
        progress,
    )?;
    let legacy = current.is_some_and(|entry| entry.digests.is_none());
    let old = match current {
        Some(entry) => {
            ensure!(
                version(&entry.version)? <= version(&stage.manifest.version)?,
                "已安装的版本较新，已取消降级。"
            );
            if legacy {
                batch.dirs.required(&dir.join(APP))?;
                batch.dirs.required(&dir.join(UNINSTALL))?;
                Files::new()
            } else {
                owned(batch, entry)?
            }
        }
        None => Files::new(),
    };
    let stub = payload.stub(batch, &stage.path)?;
    let size = stage.size
        + batch
            .dirs
            .required(&stage.path.join(UNINSTALL))?
            .metadata()?
            .len();
    let digest = stage.digest;
    let mut files = stage.manifest.files;
    files.insert(UNINSTALL.into(), stub.clone());
    files.insert(MANIFEST.into(), digest.clone());
    let self_exe = env::current_exe().ok();
    let deadline = Instant::now() + LOCK_WAIT;
    progress(78, "正在检查占用。请勿重开播放器，必要时从托盘退出。");
    // 应用内更新在拉起静默安装器后自行退出。即便只换卸载器，也要等旧实例完成存盘再重启。
    if !request.interactive && request.restart && current.is_some() {
        wait_for_exit_until(&dir.join(APP), deadline)?;
        wait_for_exit_until(&dir.join("coda-bridge.exe"), deadline)?;
    }
    swap_with(
        batch,
        dir,
        &old,
        Some((&stage.path, &files)),
        legacy,
        self_exe.as_deref(),
        request.interactive,
        deadline,
    )?;
    progress(94, "正在设置快捷方式和卸载信息…");
    shell::update(batch, dir, Some(request.links))?;
    registration::register(dir, &stage.manifest.version, size, &digest, &stub)
}

fn uninstall(
    batch: &mut Batch,
    request: &Request,
    current: &Entry,
    progress: Progress,
) -> Result<()> {
    let dir = &request.target;
    progress(8, "正在核对已安装文件…");
    let files = owned(batch, current)?;
    let self_exe = env::current_exe().ok();
    let deadline = Instant::now() + LOCK_WAIT;
    progress(35, "正在等待播放器退出，保留个人数据…");
    swap_with(
        batch,
        dir,
        &files,
        None,
        false,
        self_exe.as_deref(),
        request.interactive,
        deadline,
    )?;
    progress(82, "正在检查快捷方式的目标…");
    shell::update(batch, dir, None)?;
    progress(92, "正在清理卸载信息…");
    registration::remove()
}

pub fn execute(mut request: Request, progress: Progress) -> Result<()> {
    let _exclusive = Exclusive::acquire()?;
    let _com = Apartment::init()?;
    request.target = local(&request.target)?;
    let current = registration::installed()?;
    if let Some(entry) = &current {
        ensure!(
            same(&entry.path, &request.target),
            "已安装在 {}，请使用原安装位置。",
            entry.path.display()
        );
        request.target.clone_from(&entry.path);
    }
    let dir = &request.target;
    transaction::run(|batch| {
        if request.uninstall {
            let entry = current.as_ref().context("没有找到当前用户的安装记录。")?;
            uninstall(batch, &request, entry, progress)
        } else {
            install(
                batch,
                &env::current_exe()?,
                &request,
                current.as_ref(),
                progress,
            )
        }
    })?;
    if request.restart && !request.uninstall {
        let app = dir.join(APP);
        {
            let mut batch = Batch::default();
            let entry = registration::installed()?.context("找不到新版本的安装记录")?;
            let files = owned(&mut batch, &entry)?;
            let handle = batch.dirs.required(&app)?;
            ensure!(hash(&handle)? == files[APP], "主程序校验失败，已取消启动");
        }
        if !crate::shutdown::running(&app) {
            Command::new(app)
                .current_dir(dir)
                .spawn()
                .context("安装已完成，但无法启动应用")?;
        }
    }
    progress(100, "操作已完成。");
    Ok(())
}
