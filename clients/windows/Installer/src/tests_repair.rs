// 在隔离临时目录中验证缺失清单/卸载器、HKCU 残留空目录及摘要失配时的智能修复重装与回滚。
use crate::{
    engine::{install_files, owned, Request, StagedInstall},
    health::{diagnose, resolve_target, InstallHealth, RepairReason},
    manifest::hash,
    paths::{APP, MANIFEST, UNINSTALL},
    registration::{Digests, Entry},
    shell::Links,
    tests::{package, release_manifest},
    transaction,
};
use anyhow::{bail, Result};
use std::{
    fs,
    path::{Path, PathBuf},
};

fn silent_request(target: PathBuf) -> Request {
    Request {
        target,
        interactive: false,
        uninstall: false,
        restart: false,
        links: Links {
            menu: true,
            desktop: false,
        },
    }
}

fn full_package(dir: &Path, version: &str, app: &[u8], bridge: &[u8]) -> Result<(PathBuf, String)> {
    let manifest = serde_json::json!({
        "version": version,
        "files": {
            (APP): hash(app)?,
            "coda-bridge.exe": hash(bridge)?,
        }
    })
    .to_string();
    let exe = package(
        dir,
        &[
            (MANIFEST, manifest.as_bytes()),
            (APP, app),
            ("coda-bridge.exe", bridge),
        ],
    )?;
    Ok((exe, manifest))
}

fn entry_from_staged(path: PathBuf, staged: &StagedInstall) -> Entry {
    Entry {
        path,
        version: staged.version.clone(),
        digests: Digests::Verified {
            manifest: staged.digest.clone(),
            stub: staged.stub.clone(),
        },
    }
}

fn repair_backups(dir: &Path) -> Result<Vec<PathBuf>> {
    let mut found = Vec::new();
    for item in fs::read_dir(dir)? {
        let path = item?.path();
        if path.is_dir()
            && path
                .file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with(".coda-repair-"))
        {
            found.push(path);
        }
    }
    Ok(found)
}

#[test]
fn stale_hkcu_with_missing_or_empty_dir_reinstalls_and_allows_relocation() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let user_data = temp.path().join("LocalAppData-CodaOmni");
    fs::create_dir(&user_data)?;
    fs::write(user_data.join("preferences.json"), b"{\"dark\":true}")?;

    // 1) 安装目录完全不存在但 HKCU 残留（甚至残留版本更高），允许重装到原路径或新路径。
    let missing_dir = temp.path().join("deleted-coda");
    let stale_entry = Entry {
        path: missing_dir.clone(),
        version: "0.9.9".into(),
        digests: Digests::Verified {
            manifest: "a".repeat(64),
            stub: "b".repeat(64),
        },
    };
    let health = diagnose(Some(&stale_entry))?;
    assert_eq!(health, InstallHealth::StaleRegistration);

    let new_dir = temp.path().join("relocated-coda");
    let resolved = resolve_target(
        Some(new_dir.clone()),
        Some(&stale_entry),
        health,
        || Ok(temp.path().join("default")),
    )?;
    assert_eq!(resolved, new_dir);

    let (pkg, manifest) = full_package(temp.path(), "0.1.18", b"app-18", b"bridge-18")?;
    let mut staged = None;
    transaction::run(|batch| {
        staged = Some(install_files(
            batch,
            &pkg,
            &silent_request(new_dir.clone()),
            Some(&stale_entry),
            &|_, _| {},
        )?);
        Ok(())
    })?;
    let staged = staged.unwrap();
    assert_eq!(staged.health, InstallHealth::StaleRegistration);
    assert_eq!(fs::read(new_dir.join(APP))?, b"app-18");
    assert_eq!(fs::read(new_dir.join("coda-bridge.exe"))?, b"bridge-18");
    assert_eq!(fs::read(new_dir.join(UNINSTALL))?, b"MZ test");
    assert_eq!(fs::read_to_string(new_dir.join(MANIFEST))?, manifest);
    let updated = entry_from_staged(new_dir.clone(), &staged);
    assert_eq!(diagnose(Some(&updated))?, InstallHealth::Healthy);

    // 2) 安装目录存在但为空，HKCU 残留：直接原地重装。
    let empty_dir = temp.path().join("empty-coda");
    fs::create_dir(&empty_dir)?;
    let empty_entry = Entry {
        path: empty_dir.clone(),
        version: "0.1.17".into(),
        digests: Digests::Verified {
            manifest: "c".repeat(64),
            stub: "d".repeat(64),
        },
    };
    assert_eq!(diagnose(Some(&empty_entry))?, InstallHealth::StaleRegistration);
    transaction::run(|batch| {
        install_files(
            batch,
            &pkg,
            &silent_request(empty_dir.clone()),
            Some(&empty_entry),
            &|_, _| {},
        )?;
        Ok(())
    })?;
    assert_eq!(fs::read(empty_dir.join(APP))?, b"app-18");
    assert_eq!(fs::read(empty_dir.join(UNINSTALL))?, b"MZ test");

    // 3) 残留记录切到另一个非空陌生目录时仍安全拦截。
    let non_empty_other = temp.path().join("other-photos");
    fs::create_dir(&non_empty_other)?;
    fs::write(non_empty_other.join("photo.jpg"), b"keep")?;
    let blocked = transaction::run(|batch| {
        install_files(
            batch,
            &pkg,
            &silent_request(non_empty_other.clone()),
            Some(&stale_entry),
            &|_, _| {},
        )?;
        Ok(())
    });
    assert!(blocked.is_err());
    assert!(blocked.unwrap_err().to_string().contains("非本产品文件"));
    assert_eq!(fs::read(non_empty_other.join("photo.jpg"))?, b"keep");

    // 4) 原登记目录本身已被第三方文件占用且不含任何本产品文件：
    //    归类为失效残留，默认目标回退至默认安装路径，直接覆盖该目录会明确报错保护第三方文件，重选新目录可顺利安装。
    let third_party_entry = Entry {
        path: non_empty_other.clone(),
        version: "0.1.17".into(),
        digests: Digests::Verified {
            manifest: "e".repeat(64),
            stub: "f".repeat(64),
        },
    };
    let tp_health = diagnose(Some(&third_party_entry))?;
    assert_eq!(tp_health, InstallHealth::StaleRegistration);
    let fallback_dir = temp.path().join("default-coda");
    assert_eq!(
        resolve_target(None, Some(&third_party_entry), tp_health, || {
            Ok(fallback_dir.clone())
        })?,
        fallback_dir
    );
    let blocked_in_place = transaction::run(|batch| {
        install_files(
            batch,
            &pkg,
            &silent_request(non_empty_other.clone()),
            Some(&third_party_entry),
            &|_, _| {},
        )?;
        Ok(())
    });
    assert!(blocked_in_place.is_err());
    assert!(blocked_in_place
        .unwrap_err()
        .to_string()
        .contains("非本产品文件"));
    assert_eq!(fs::read(non_empty_other.join("photo.jpg"))?, b"keep");
    transaction::run(|batch| {
        install_files(
            batch,
            &pkg,
            &silent_request(fallback_dir.clone()),
            Some(&third_party_entry),
            &|_, _| {},
        )?;
        Ok(())
    })?;
    assert_eq!(fs::read(fallback_dir.join(APP))?, b"app-18");
    assert_eq!(fs::read(user_data.join("preferences.json"))?, b"{\"dark\":true}");
    Ok(())
}

#[test]
fn missing_manifest_and_uninstaller_repairs_without_blocking_and_preserves_user_files() -> Result<()> {
    // 复现老板现场：D:\Coda-Omni 仅有手工替换的 CodaOmni.exe / coda-bridge.exe，无 coda-manifest.json / Uninstall.exe。
    let temp = tempfile::tempdir()?;
    let dir = temp.path().join("Coda-Omni");
    let user_data = temp.path().join("AppData-CodaOmni");
    fs::create_dir(&dir)?;
    fs::create_dir(&user_data)?;
    fs::write(dir.join(APP), b"manual-0.1.17-app")?;
    fs::write(dir.join("coda-bridge.exe"), b"manual-0.1.17-bridge")?;
    fs::write(dir.join("user-notes.txt"), b"keep-user-file")?;
    fs::write(user_data.join("library.sqlite3"), b"sqlite-data")?;

    let entry = Entry {
        path: dir.clone(),
        version: "0.1.17".into(),
        digests: Digests::Verified {
            manifest: "1".repeat(64),
            stub: "2".repeat(64),
        },
    };
    assert_eq!(
        diagnose(Some(&entry))?,
        InstallHealth::NeedsRepair(RepairReason::MissingManifest)
    );
    // 卸载路径仍保持严格 fail-closed，缺清单时绝不误删文件。
    assert!(transaction::run(|batch| owned(batch, &entry).map(|_| ())).is_err());

    let (pkg, manifest_18) = full_package(temp.path(), "0.1.18", b"official-0.1.18-app", b"official-0.1.18-bridge")?;
    let mut staged = None;
    transaction::run(|batch| {
        staged = Some(install_files(
            batch,
            &pkg,
            &silent_request(dir.clone()),
            Some(&entry),
            &|_, _| {},
        )?);
        Ok(())
    })?;
    let staged = staged.unwrap();
    assert_eq!(
        staged.health,
        InstallHealth::NeedsRepair(RepairReason::MissingManifest)
    );
    assert_eq!(fs::read(dir.join(APP))?, b"official-0.1.18-app");
    assert_eq!(fs::read(dir.join("coda-bridge.exe"))?, b"official-0.1.18-bridge");
    assert_eq!(fs::read(dir.join(UNINSTALL))?, b"MZ test");
    assert_eq!(fs::read_to_string(dir.join(MANIFEST))?, manifest_18);
    assert_eq!(fs::read(dir.join("user-notes.txt"))?, b"keep-user-file");
    assert_eq!(fs::read(user_data.join("library.sqlite3"))?, b"sqlite-data");
    // 被替换的手工旧二进制安全备份在 .coda-repair-* 目录中。
    let backups = repair_backups(&dir)?;
    assert_eq!(backups.len(), 1);
    assert_eq!(fs::read(backups[0].join(APP))?, b"manual-0.1.17-app");
    assert_eq!(fs::read(backups[0].join("coda-bridge.exe"))?, b"manual-0.1.17-bridge");

    // 修复完成后，新 HKCU 记录与磁盘一致，进入健康状态。
    let healthy_entry = entry_from_staged(dir.clone(), &staged);
    assert_eq!(diagnose(Some(&healthy_entry))?, InstallHealth::Healthy);
    transaction::run(|batch| owned(batch, &healthy_entry).map(|_| ()))?;
    Ok(())
}

#[test]
fn missing_uninstaller_only_repairs_cleanly_and_removes_verified_obsolete_files() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let dir = temp.path().join("Coda-Omni");
    fs::create_dir(&dir)?;
    let old_manifest = serde_json::json!({
        "version": "0.1.17",
        "files": {
            (APP): hash(&b"old-app"[..])?,
            "coda-bridge.exe": hash(&b"old-bridge"[..])?,
            "obsolete.dll": hash(&b"old-dll"[..])?,
            "settings.cfg": hash(&b"default-cfg"[..])?,
        }
    })
    .to_string();
    let old_stub = hash(&b"old-stub"[..])?;
    fs::write(dir.join(MANIFEST), &old_manifest)?;
    fs::write(dir.join(APP), b"old-app")?;
    fs::write(dir.join("coda-bridge.exe"), b"old-bridge")?;
    fs::write(dir.join("obsolete.dll"), b"old-dll")?;
    fs::write(dir.join("settings.cfg"), b"user-edited-cfg")?;
    fs::write(dir.join("playlist.json"), b"keep")?;

    let entry = Entry {
        path: dir.clone(),
        version: "0.1.17".into(),
        digests: Digests::Verified {
            manifest: hash(old_manifest.as_bytes())?,
            stub: old_stub,
        },
    };
    assert_eq!(
        diagnose(Some(&entry))?,
        InstallHealth::NeedsRepair(RepairReason::MissingUninstaller)
    );

    let (pkg, manifest_18) = full_package(temp.path(), "0.1.18", b"new-app", b"new-bridge")?;
    let mut staged = None;
    transaction::run(|batch| {
        staged = Some(install_files(
            batch,
            &pkg,
            &silent_request(dir.clone()),
            Some(&entry),
            &|_, _| {},
        )?);
        Ok(())
    })?;
    assert!(!dir.join("obsolete.dll").exists());
    assert_eq!(fs::read(dir.join("settings.cfg"))?, b"user-edited-cfg");
    assert_eq!(fs::read(dir.join("playlist.json"))?, b"keep");
    assert_eq!(fs::read(dir.join(UNINSTALL))?, b"MZ test");
    assert_eq!(fs::read_to_string(dir.join(MANIFEST))?, manifest_18);
    assert!(repair_backups(&dir)?.is_empty());
    let updated = entry_from_staged(dir.clone(), &staged.unwrap());
    assert_eq!(diagnose(Some(&updated))?, InstallHealth::Healthy);
    Ok(())
}

#[test]
fn hkcu_manifest_mismatch_incomplete_digests_and_rollback_work_safely() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let (pkg, manifest_18) = full_package(temp.path(), "0.1.18", b"new-app", b"new-bridge")?;

    // 1) HKCU ManifestSHA256 与磁盘清单不一致（含损坏 JSON、其它构建清单、或核心程序被手动修改）。
    for (case, disk_manifest, disk_app, digests) in [
        (
            "mismatched-json",
            release_manifest("0.1.17", b"other", "")?,
            &b"other"[..],
            Digests::Verified {
                manifest: "f".repeat(64),
                stub: hash(&b"old-stub"[..])?,
            },
        ),
        (
            "corrupted-json",
            "{not-valid-json".into(),
            &b"old-app"[..],
            Digests::Verified {
                manifest: "e".repeat(64),
                stub: hash(&b"old-stub"[..])?,
            },
        ),
        (
            "incomplete-hkcu",
            release_manifest("0.1.17", b"old-app", "")?,
            &b"old-app"[..],
            Digests::Incomplete,
        ),
    ] {
        let dir = temp.path().join(case);
        fs::create_dir(&dir)?;
        fs::write(dir.join(MANIFEST), &disk_manifest)?;
        fs::write(dir.join(APP), disk_app)?;
        fs::write(dir.join("coda-bridge.exe"), b"old-bridge")?;
        fs::write(dir.join(UNINSTALL), b"old-stub")?;
        fs::write(dir.join("personal.txt"), b"keep")?;
        let entry = Entry {
            path: dir.clone(),
            version: "0.1.17".into(),
            digests,
        };
        let expected_health = if case == "incomplete-hkcu" {
            InstallHealth::NeedsRepair(RepairReason::IncompleteRegistration)
        } else {
            InstallHealth::NeedsRepair(RepairReason::ManifestMismatch)
        };
        assert_eq!(diagnose(Some(&entry))?, expected_health);

        // 先模拟事务后半程失败：必须完整回滚，恢复原文件且零残留暂存目录。
        let failed = transaction::run(|batch| {
            install_files(
                batch,
                &pkg,
                &silent_request(dir.clone()),
                Some(&entry),
                &|_, _| {},
            )?;
            bail!("模拟注册表写入失败")
        });
        assert!(failed.is_err());
        assert_eq!(fs::read_to_string(dir.join(MANIFEST))?, disk_manifest);
        assert_eq!(fs::read(dir.join(APP))?, disk_app);
        assert_eq!(fs::read(dir.join("personal.txt"))?, b"keep");
        assert!(repair_backups(&dir)?.is_empty());

        // 正常提交：完成修复重装，旧冲突文件备份至 .coda-repair-*（Uninstall.exe 存为 .bak）。
        let mut staged = None;
        transaction::run(|batch| {
            staged = Some(install_files(
                batch,
                &pkg,
                &silent_request(dir.clone()),
                Some(&entry),
                &|_, _| {},
            )?);
            Ok(())
        })?;
        assert_eq!(fs::read(dir.join(APP))?, b"new-app");
        assert_eq!(fs::read(dir.join("coda-bridge.exe"))?, b"new-bridge");
        assert_eq!(fs::read(dir.join(UNINSTALL))?, b"MZ test");
        assert_eq!(fs::read_to_string(dir.join(MANIFEST))?, manifest_18);
        assert_eq!(fs::read(dir.join("personal.txt"))?, b"keep");
        let backups = repair_backups(&dir)?;
        assert_eq!(backups.len(), 1);
        assert_eq!(fs::read(backups[0].join("Uninstall.exe.bak"))?, b"old-stub");
        let updated = entry_from_staged(dir.clone(), &staged.unwrap());
        assert_eq!(diagnose(Some(&updated))?, InstallHealth::Healthy);
    }

    // 2) 清单本身与 HKCU 一致，但核心程序 CodaOmni.exe 在磁盘上被手工替换 -> 自动识别并修复。
    let mod_dir = temp.path().join("modified-app");
    fs::create_dir(&mod_dir)?;
    let valid_manifest = release_manifest("0.1.17", b"orig-app", "")?;
    let valid_stub = hash(&b"orig-stub"[..])?;
    fs::write(mod_dir.join(MANIFEST), &valid_manifest)?;
    fs::write(mod_dir.join(UNINSTALL), b"orig-stub")?;
    fs::write(mod_dir.join(APP), b"hand-replaced-app")?;
    fs::write(mod_dir.join("coda-bridge.exe"), b"bridge")?;
    fs::write(mod_dir.join("my-data.txt"), b"keep")?;
    let mod_entry = Entry {
        path: mod_dir.clone(),
        version: "0.1.17".into(),
        digests: Digests::Verified {
            manifest: hash(valid_manifest.as_bytes())?,
            stub: valid_stub,
        },
    };
    assert_eq!(
        diagnose(Some(&mod_entry))?,
        InstallHealth::NeedsRepair(RepairReason::ManifestMismatch)
    );
    let mut staged = None;
    transaction::run(|batch| {
        staged = Some(install_files(
            batch,
            &pkg,
            &silent_request(mod_dir.clone()),
            Some(&mod_entry),
            &|_, _| {},
        )?);
        Ok(())
    })?;
    assert_eq!(fs::read(mod_dir.join(APP))?, b"new-app");
    assert_eq!(fs::read(mod_dir.join("my-data.txt"))?, b"keep");
    let backups = repair_backups(&mod_dir)?;
    assert_eq!(backups.len(), 1);
    assert_eq!(fs::read(backups[0].join(APP))?, b"hand-replaced-app");
    assert_eq!(
        diagnose(Some(&entry_from_staged(mod_dir, &staged.unwrap())))?,
        InstallHealth::Healthy
    );
    Ok(())
}
