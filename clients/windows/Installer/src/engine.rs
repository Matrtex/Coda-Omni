// 控制安装、旧版迁移和按清单卸载，系统注册始终在文件事务的最后一步提交。
use crate::{
    manifest::{hash, version, Manifest},
    paths::{local, same, APP, MANIFEST, UNINSTALL},
    payload::{Payload, Progress},
    registration::{self, Entry},
    shell::{self, Apartment, Exclusive, Links},
    transaction::{self, wait_for_exit, Batch},
};
use anyhow::{ensure, Context, Result};
use std::{
    collections::BTreeMap,
    env, fs,
    io::Seek,
    path::{Path, PathBuf},
    process::Command,
};

type Files = BTreeMap<String, String>;

#[derive(Clone)]
pub struct Request {
    pub target: PathBuf,
    pub uninstall: bool,
    pub restart: bool,
    pub links: Links,
}

fn owned(batch: &mut Batch, entry: &Entry) -> Result<Files> {
    let dir = &entry.path;
    let (manifest, stub) = entry
        .digests
        .as_ref()
        .context("旧版没有可信文件清单，请先使用 Full 版升级后再卸载。")?;
    let mut file = batch.dirs.required(&dir.join(MANIFEST))?;
    ensure!(
        hash(&file)? == *manifest,
        "原安装清单已改变，无法安全确认文件归属。"
    );
    file.rewind()?;
    let old = Manifest::parse(file)?;
    ensure!(old.version == entry.version, "原安装版本与卸载项不一致。");
    let mut files = old.files;
    files.insert(MANIFEST.into(), manifest.clone());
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

pub(crate) fn swap(
    batch: &mut Batch,
    dir: &Path,
    old: &Files,
    new: Option<(&Path, &Files)>,
    legacy: bool,
) -> Result<()> {
    let backup = batch.workspace(
        dir,
        if legacy {
            ".coda-legacy-"
        } else {
            ".coda-undo-"
        },
    )?;
    let mut names: Vec<_> = old.keys().collect();
    if let Some((_, next)) = new {
        names.extend(next.keys().filter(|n| !old.contains_key(*n)));
    }
    // 先移走旧主程序，最后放回新主程序，缩短可能启动半更新版本的时间。
    names.sort_by_key(|name| name.as_str() != APP);
    let mut changed = Vec::new();
    for name in names {
        let path = dir.join(name);
        let next = new.and_then(|(_, files)| files.get(name));
        if let Some(current) = batch.dirs.existing(&path)? {
            let actual = hash(&current)?;
            if legacy {
                ensure!(name != MANIFEST, "旧版目录中存在未登记的清单");
            } else if old.get(name) != Some(&actual) {
                ensure!(
                    next.is_none(),
                    "无法覆盖来源不明或已修改的文件：{}",
                    path.display()
                );
                continue;
            }
            if next == Some(&actual) {
                continue;
            }
            changed.push((name, actual));
        }
    }
    for (name, expected) in changed {
        let path = dir.join(name);
        let saved = if legacy && name == UNINSTALL {
            backup.join("Uninstall.exe.bak")
        } else {
            backup.join(name)
        };
        // 无法确定归属的旧文件保留备份，已知安装包也要等事务成功后才移除。
        batch.backup(&path, &saved, legacy && !legacy_setup(name, &expected))?;
        if new.is_none() {
            batch.prune_parents(&path, dir);
        }
        ensure!(
            hash(batch.dirs.required(&saved)?)? == expected,
            "安装过程中原文件发生变化：{name}"
        );
    }
    if let Some((stage, files)) = new {
        let mut order: Vec<_> = files.keys().collect();
        order.sort_by_key(|name| name.as_str() == APP);
        for name in order {
            let path = dir.join(name);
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
    progress(78, "正在等待应用退出…");
    wait_for_exit(&dir.join(APP))?;
    wait_for_exit(&dir.join("coda-bridge.exe"))?;
    progress(82, "正在更新程序文件并复核 SHA-256…");
    swap(batch, dir, &old, Some((&stage.path, &files)), legacy)?;
    progress(94, "正在设置快捷方式和卸载信息…");
    shell::update(batch, dir, Some(request.links))?;
    registration::register(dir, &stage.manifest.version, size, &digest, &stub)
}

fn uninstall(batch: &mut Batch, dir: &Path, current: &Entry, progress: Progress) -> Result<()> {
    progress(8, "正在核对已安装文件…");
    let files = owned(batch, current)?;
    wait_for_exit(&dir.join(APP))?;
    wait_for_exit(&dir.join("coda-bridge.exe"))?;
    progress(25, "正在检查快捷方式的目标…");
    shell::update(batch, dir, None)?;
    progress(35, "正在移除程序文件，保留个人数据…");
    swap(batch, dir, &files, None, false)?;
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
            uninstall(batch, dir, entry, progress)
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
        let mut batch = Batch::default();
        let entry = registration::installed()?.context("找不到新版本的安装记录")?;
        let files = owned(&mut batch, &entry)?;
        let app = dir.join(APP);
        let handle = batch.dirs.required(&app)?;
        ensure!(hash(&handle)? == files[APP], "主程序校验失败，已取消启动");
        Command::new(app)
            .current_dir(dir)
            .spawn()
            .context("安装已完成，但无法启动应用")?;
    }
    progress(100, "操作已完成。");
    Ok(())
}
