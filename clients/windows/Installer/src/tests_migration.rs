// 用隔离临时目录和真实文件锁回归验证旧版迁移、占用等待、大小写重命名与回滚。
use crate::{
    engine::{swap_with, SwapMode},
    manifest::hash,
    paths::{APP, UNINSTALL},
    transaction,
};
use anyhow::{bail, Result};
use std::{
    collections::BTreeMap,
    fs,
    io::Write,
    os::windows::fs::OpenOptionsExt,
    thread,
    time::{Duration, Instant},
};
use windows::Win32::Storage::FileSystem::{FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE};

#[test]
fn locked_dll_blocks_before_moving_any_file() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let dir = temp.path();
    let old = BTreeMap::from([
        (APP.to_owned(), hash(&b"old-app"[..])?),
        ("coda_native.dll".to_owned(), hash(&b"old-dll"[..])?),
    ]);
    let next = BTreeMap::from([(APP.to_owned(), hash(&b"new-app"[..])?)]);
    fs::write(dir.join(APP), b"old-app")?;
    fs::write(dir.join("coda_native.dll"), b"old-dll")?;
    // 只允许读取、拒绝删除共享，模拟运行中旧 DLL 占用。
    let lock = fs::OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ.0)
        .open(dir.join("coda_native.dll"))?;
    let wait = Duration::from_millis(120);
    let upgrade = transaction::run(|batch| {
        let stage = batch.workspace(dir, ".stage-")?;
        batch.create(&stage.join(APP))?.write_all(b"new-app")?;
        swap_with(
            batch,
            dir,
            &old,
            Some((&stage, &next)),
            SwapMode::Strict,
            None,
            false,
            Instant::now() + wait,
        )
    });
    assert!(upgrade.is_err());
    assert_eq!(fs::read(dir.join(APP))?, b"old-app");
    assert_eq!(fs::read(dir.join("coda_native.dll"))?, b"old-dll");
    assert_eq!(fs::read_dir(dir)?.count(), 2);
    let remove = transaction::run(|batch| {
        swap_with(
            batch,
            dir,
            &old,
            None,
            SwapMode::Strict,
            None,
            false,
            Instant::now() + wait,
        )
    });
    assert!(remove.is_err());
    assert_eq!(fs::read(dir.join(APP))?, b"old-app");
    assert_eq!(fs::read_dir(dir)?.count(), 2);
    drop(lock);
    // 读写共享但无删除共享时也应先等待超时并保留原目录不变。
    let writer = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .share_mode(FILE_SHARE_READ.0 | FILE_SHARE_WRITE.0)
        .open(dir.join(APP))?;
    let blocked = transaction::run(|batch| {
        swap_with(
            batch,
            dir,
            &old,
            None,
            SwapMode::Strict,
            None,
            false,
            Instant::now() + wait,
        )
    });
    assert!(blocked.is_err());
    assert_eq!(fs::read_dir(dir)?.count(), 2);
    drop(writer);
    Ok(())
}

#[test]
fn upgrade_waits_for_releasing_lock_and_preserves_open_user_file() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let dir = temp.path();
    let old = BTreeMap::from([
        (APP.to_owned(), hash(&b"old-app"[..])?),
        ("coda_library.dll".to_owned(), hash(&b"old-dll"[..])?),
        ("settings.json".to_owned(), hash(&b"default"[..])?),
    ]);
    let next = BTreeMap::from([(APP.to_owned(), hash(&b"new-app"[..])?)]);
    fs::write(dir.join(APP), b"old-app")?;
    fs::write(dir.join("coda_library.dll"), b"old-dll")?;
    fs::write(dir.join("settings.json"), b"user-modified")?;
    // 已修改的用户文件被外部只读打开时不应阻塞升级或卸载。
    let user_lock = fs::OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ.0)
        .open(dir.join("settings.json"))?;
    let dll_lock = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .share_mode(0)
        .open(dir.join("coda_library.dll"))?;
    let releaser = thread::spawn(move || {
        thread::sleep(Duration::from_millis(150));
        drop(dll_lock);
    });
    transaction::run(|batch| {
        let stage = batch.workspace(dir, ".stage-")?;
        batch.create(&stage.join(APP))?.write_all(b"new-app")?;
        swap_with(
            batch,
            dir,
            &old,
            Some((&stage, &next)),
            SwapMode::Strict,
            None,
            false,
            Instant::now() + Duration::from_secs(2),
        )
    })?;
    releaser.join().unwrap();
    assert!(!dir.join("coda_library.dll").exists());
    assert_eq!(fs::read(dir.join(APP))?, b"new-app");
    assert_eq!(fs::read(dir.join("settings.json"))?, b"user-modified");
    drop(user_lock);
    Ok(())
}

#[test]
fn self_image_exclusion_and_case_rename_and_prune() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let dir = temp.path();
    fs::create_dir_all(dir.join("runtimes/win-x64/native"))?;
    fs::create_dir_all(dir.join("user_dir"))?;
    fs::create_dir_all(dir.join("sub"))?;
    fs::write(dir.join(APP), b"old-app")?;
    fs::write(dir.join(UNINSTALL), b"stub")?;
    fs::write(dir.join("sub/OldName.dll"), b"same")?;
    fs::write(dir.join("runtimes/win-x64/native/coda_native.dll"), b"wpf")?;
    fs::write(dir.join("user_dir/keep.dll"), b"modified")?;
    let old = BTreeMap::from([
        (APP.to_owned(), hash(&b"old-app"[..])?),
        (UNINSTALL.to_owned(), hash(&b"stub"[..])?),
        ("sub/OldName.dll".to_owned(), hash(&b"same"[..])?),
        (
            "runtimes/win-x64/native/coda_native.dll".to_owned(),
            hash(&b"wpf"[..])?,
        ),
        ("user_dir/keep.dll".to_owned(), hash(&b"orig"[..])?),
    ]);
    let next = BTreeMap::from([
        (APP.to_owned(), hash(&b"new-app"[..])?),
        (UNINSTALL.to_owned(), hash(&b"stub"[..])?),
        ("sub/oldname.dll".to_owned(), hash(&b"same"[..])?),
    ]);
    transaction::run(|batch| {
        let stage = batch.workspace(dir, ".stage-")?;
        batch.create(&stage.join(APP))?.write_all(b"new-app")?;
        batch
            .create(&stage.join("sub/oldname.dll"))?
            .write_all(b"same")?;
        swap_with(
            batch,
            dir,
            &old,
            Some((&stage, &next)),
            SwapMode::Strict,
            None,
            false,
            Instant::now() + Duration::from_secs(1),
        )
    })?;
    assert!(!dir.join("runtimes").exists());
    assert_eq!(fs::read(dir.join("user_dir/keep.dll"))?, b"modified");
    assert_eq!(fs::read(dir.join("sub/oldname.dll"))?, b"same");
    // 验证磁盘上的真实文件名大小写已更新。
    let sub_name = fs::read_dir(dir.join("sub"))?
        .next()
        .unwrap()?
        .file_name()
        .into_string()
        .unwrap();
    assert_eq!(sub_name, "oldname.dll");
    // 模拟卸载器自身映像被系统映射时的共享模式，确认不会自我阻塞。
    let self_path = dir.join(UNINSTALL);
    let self_lock = fs::OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ.0 | FILE_SHARE_DELETE.0)
        .open(&self_path)?;
    transaction::run(|batch| {
        swap_with(
            batch,
            dir,
            &next,
            None,
            SwapMode::Strict,
            Some(&self_path),
            false,
            Instant::now() + Duration::from_millis(120),
        )
    })?;
    drop(self_lock);
    assert!(!self_path.exists());
    assert!(!dir.join("sub").exists());
    assert_eq!(fs::read(dir.join("user_dir/keep.dll"))?, b"modified");
    Ok(())
}

#[test]
fn rollback_uninstall_restores_removed_files_and_dirs() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let dir = temp.path();
    fs::create_dir_all(dir.join("sub/nested"))?;
    fs::write(dir.join(APP), b"app")?;
    fs::write(dir.join("sub/nested/lib.dll"), b"lib")?;
    let installed = BTreeMap::from([
        (APP.to_owned(), hash(&b"app"[..])?),
        ("sub/nested/lib.dll".to_owned(), hash(&b"lib"[..])?),
    ]);
    let result = transaction::run(|batch| {
        swap_with(
            batch,
            dir,
            &installed,
            None,
            SwapMode::Strict,
            None,
            false,
            Instant::now() + Duration::from_secs(1),
        )?;
        assert!(!dir.join(APP).exists());
        bail!("模拟卸载最后一步失败")
    });
    assert_eq!(result.unwrap_err().to_string(), "模拟卸载最后一步失败");
    assert_eq!(fs::read(dir.join(APP))?, b"app");
    assert_eq!(fs::read(dir.join("sub/nested/lib.dll"))?, b"lib");
    assert_eq!(fs::read_dir(dir)?.count(), 2);
    Ok(())
}
