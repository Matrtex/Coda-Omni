// 回归验证全清单校验、畸形注册项降级、提交后清理告警降级及重解析点/同名目录/文件占位边界。
use crate::{
    engine::{install_files, owned, swap, Request},
    health::{diagnose, resolve_target, InstallHealth, LocationIssue, RepairReason},
    manifest::hash,
    paths::{APP, MANIFEST, UNINSTALL},
    registration::{parse_entry, Digests, Entry, Field, RawRegistration},
    shell::Links,
    tests::package,
    transaction,
};
use anyhow::Result;
use std::{
    fs,
    io::Write,
    os::windows::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    process::Command,
};
use windows::Win32::Storage::FileSystem::FILE_SHARE_READ;

const PUBLISHER: &str = "Coda-Omni Contributors (Noncommercial)";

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

fn full_package(
    dir: &Path,
    version: &str,
    entries: &[(&str, &[u8])],
) -> Result<(PathBuf, String)> {
    let mut files = serde_json::Map::new();
    for (name, data) in entries {
        files.insert((*name).into(), serde_json::Value::String(hash(*data)?));
    }
    let manifest = serde_json::json!({
        "version": version,
        "files": files,
    })
    .to_string();
    let mut packed = Vec::with_capacity(entries.len() + 1);
    packed.push((MANIFEST, manifest.as_bytes()));
    packed.extend_from_slice(entries);
    Ok((package(dir, &packed)?, manifest))
}

#[test]
fn non_core_file_tamper_or_missing_and_missing_core_entry_trigger_repair() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let (pkg, manifest_18) = full_package(
        temp.path(),
        "0.1.18",
        &[
            (APP, b"app-18"),
            ("coda-bridge.exe", b"bridge-18"),
            ("assets/theme.bin", b"theme-18"),
        ],
    )?;

    // 1) 非核心已登记文件被篡改或缺失：绝不能误判 Healthy 而在 Strict 模式阻塞，必须转 NeedsRepair 并成功修复。
    for mode in ["tampered", "missing"] {
        let dir = temp.path().join(format!("noncore-{mode}"));
        fs::create_dir_all(dir.join("assets"))?;
        let old_manifest = serde_json::json!({
            "version": "0.1.17",
            "files": {
                (APP): hash(&b"app-17"[..])?,
                "coda-bridge.exe": hash(&b"bridge-17"[..])?,
                "assets/theme.bin": hash(&b"theme-17"[..])?,
            }
        })
        .to_string();
        let old_stub = hash(&b"stub-17"[..])?;
        fs::write(dir.join(MANIFEST), &old_manifest)?;
        fs::write(dir.join(UNINSTALL), b"stub-17")?;
        fs::write(dir.join(APP), b"app-17")?;
        fs::write(dir.join("coda-bridge.exe"), b"bridge-17")?;
        if mode == "tampered" {
            fs::write(dir.join("assets/theme.bin"), b"user-modified-theme")?;
        }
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
            InstallHealth::NeedsRepair(RepairReason::ManifestMismatch)
        );
        transaction::run(|batch| {
            install_files(
                batch,
                &pkg,
                &silent_request(dir.clone()),
                Some(&entry),
                &|_, _| {},
            )?;
            Ok(())
        })?;
        assert_eq!(fs::read(dir.join("assets/theme.bin"))?, b"theme-18");
        assert_eq!(fs::read_to_string(dir.join(MANIFEST))?, manifest_18);
    }

    // 2) 清单本身缺少必需核心文件 coda-bridge.exe：不能误判 Healthy，必须转 NeedsRepair。
    let nocore = temp.path().join("missing-core-in-manifest");
    fs::create_dir(&nocore)?;
    let partial_manifest = serde_json::json!({
        "version": "0.1.17",
        "files": { (APP): hash(&b"app-17"[..])? }
    })
    .to_string();
    let old_stub = hash(&b"stub-17"[..])?;
    fs::write(nocore.join(MANIFEST), &partial_manifest)?;
    fs::write(nocore.join(UNINSTALL), b"stub-17")?;
    fs::write(nocore.join(APP), b"app-17")?;
    let entry = Entry {
        path: nocore.clone(),
        version: "0.1.17".into(),
        digests: Digests::Verified {
            manifest: hash(partial_manifest.as_bytes())?,
            stub: old_stub,
        },
    };
    assert_eq!(
        diagnose(Some(&entry))?,
        InstallHealth::NeedsRepair(RepairReason::ManifestMismatch)
    );
    transaction::run(|batch| {
        install_files(
            batch,
            &pkg,
            &silent_request(nocore.clone()),
            Some(&entry),
            &|_, _| {},
        )?;
        Ok(())
    })?;
    assert_eq!(fs::read(nocore.join("coda-bridge.exe"))?, b"bridge-18");
    Ok(())
}

#[test]
fn malformed_hkcu_registration_degrades_on_install_but_fails_closed_on_uninstall() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let valid_dir = temp.path().join("Coda-Omni");
    fs::create_dir(&valid_dir)?;
    fs::write(valid_dir.join(APP), b"app-17")?;
    let valid_cmd = format!("\"{}\" /UNINSTALL", valid_dir.join(UNINSTALL).display());
    let valid_sha = "a".repeat(64);
    let base = RawRegistration {
        display_name: Field::Value(crate::PRODUCT.into()),
        publisher: Field::Value(PUBLISHER.into()),
        install_location: Field::Value(valid_dir.to_string_lossy().into_owned()),
        uninstall_string: Field::Value(valid_cmd),
        manifest_sha: Field::Value(valid_sha.clone()),
        uninstaller_sha: Field::Value(valid_sha),
        display_version: Field::Value("0.1.17".into()),
    };

    // 1) 缺失字段或类型错误（模拟 REG_DWORD 等）：安装入口映射为 Incomplete -> NeedsRepair，卸载入口严格失败。
    for broken in [
        RawRegistration {
            display_name: Field::Missing,
            ..base.clone()
        },
        RawRegistration {
            publisher: Field::InvalidType,
            ..base.clone()
        },
        RawRegistration {
            uninstall_string: Field::InvalidType,
            ..base.clone()
        },
        RawRegistration {
            uninstall_string: Field::Value("broken-cmd".into()),
            ..base.clone()
        },
        RawRegistration {
            manifest_sha: Field::InvalidType,
            ..base.clone()
        },
        RawRegistration {
            uninstaller_sha: Field::Value("not-hex".into()),
            ..base.clone()
        },
    ] {
        let entry = parse_entry(&broken, false)?.expect("install entry");
        assert_eq!(entry.digests, Digests::Incomplete);
        assert_eq!(
            diagnose(Some(&entry))?,
            InstallHealth::NeedsRepair(RepairReason::IncompleteRegistration)
        );
        assert!(transaction::run(|batch| owned(batch, &entry).map(|_| ())).is_err());
        if broken.manifest_sha == base.manifest_sha && broken.uninstaller_sha == base.uninstaller_sha
        {
            assert!(parse_entry(&broken, true).is_err());
        }
    }

    // 2) InstallLocation 缺失、类型错误或路径畸形：安装入口映射为 InvalidLocation -> StaleRegistration，允许重选默认目录。
    for bad_loc in [
        Field::Missing,
        Field::Value("   ".into()),
        Field::InvalidType,
        Field::Value(r"relative\Coda-Omni".into()),
        Field::Value(r"C:\".into()),
        Field::Value(r"C:\CON".into()),
    ] {
        let broken = RawRegistration {
            install_location: bad_loc.clone(),
            ..base.clone()
        };
        let entry = parse_entry(&broken, false)?.expect("stale entry");
        assert_eq!(entry.digests, Digests::InvalidLocation);
        assert_eq!(diagnose(Some(&entry))?, InstallHealth::StaleRegistration);
        let fallback = temp.path().join("default-coda");
        assert_eq!(
            resolve_target(None, Some(&entry), InstallHealth::StaleRegistration, || {
                Ok(fallback.clone())
            })?,
            fallback
        );
        assert!(transaction::run(|batch| owned(batch, &entry).map(|_| ())).is_err());
        if !matches!(bad_loc, Field::Missing)
            && !matches!(&bad_loc, Field::Value(s) if s.trim().is_empty())
        {
            assert!(parse_entry(&broken, true).is_err());
        }
    }

    // 3) 明确属于第三方产品的 DisplayName / Publisher：安装与卸载均拒绝覆盖。
    let foreign = RawRegistration {
        publisher: Field::Value("Other Vendor Inc.".into()),
        ..base
    };
    assert!(parse_entry(&foreign, false).is_err());
    assert!(parse_entry(&foreign, true).is_err());
    Ok(())
}

#[test]
fn post_commit_cleanup_failure_downgrades_to_warning_without_failing_commit() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let dir = temp.path();
    let target = dir.join("app.bin");
    fs::write(&target, b"old-content")?;

    let mut locked_handle = None;
    let warnings = transaction::run_with_warnings(|batch| {
        let stage = batch.workspace(dir, ".coda-stage-")?;
        let new_file = stage.join("app.bin");
        batch.create(&new_file)?.write_all(b"new-content")?;
        let undo = batch.workspace(dir, ".coda-undo-")?;
        let backed = undo.join("app.bin");
        batch.backup(&target, &backed, false)?;
        batch.relocate(&new_file, &target)?;
        // 模拟杀软/索引器在提交后短暂独占暂存旧文件（不共享删除），使 remove_file 失败。
        locked_handle = Some(
            fs::OpenOptions::new()
                .read(true)
                .share_mode(FILE_SHARE_READ.0)
                .open(&backed)?,
        );
        Ok(())
    })?;
    assert!(!warnings.is_empty());
    assert_eq!(fs::read(&target)?, b"new-content");
    drop(locked_handle);
    Ok(())
}

#[test]
fn regular_file_same_name_dir_and_reparse_point_preserve_boundary_and_allow_relocation() -> Result<()>
{
    let temp = tempfile::tempdir()?;
    let (pkg, _) = full_package(
        temp.path(),
        "0.1.18",
        &[(APP, b"app-18"), ("coda-bridge.exe", b"bridge-18")],
    )?;
    let fallback = temp.path().join("safe-reinstall");

    // 1) 原安装路径被普通文件占用：识别为 RelocateRequired(NotDirectory)，拦截原地覆盖并允许重选新目录。
    let file_path = temp.path().join("occupied-by-file");
    fs::write(&file_path, b"do-not-touch")?;
    let file_entry = Entry {
        path: file_path.clone(),
        version: "0.1.17".into(),
        digests: Digests::Verified {
            manifest: "a".repeat(64),
            stub: "b".repeat(64),
        },
    };
    let h_file = diagnose(Some(&file_entry))?;
    assert_eq!(h_file, InstallHealth::RelocateRequired(LocationIssue::NotDirectory));
    assert_eq!(
        resolve_target(None, Some(&file_entry), h_file, || Ok(fallback.clone()))?,
        fallback
    );
    let blocked = transaction::run(|batch| {
        install_files(
            batch,
            &pkg,
            &silent_request(file_path.clone()),
            Some(&file_entry),
            &|_, _| {},
        )?;
        Ok(())
    });
    assert!(blocked.is_err());
    assert_eq!(fs::read(&file_path)?, b"do-not-touch");

    // 2) 原安装目录中存在与 coda-manifest.json 同名的子目录：识别为 RelocateRequired(SameNameDirectory)。
    let same_name_dir = temp.path().join("same-name-dir");
    fs::create_dir_all(same_name_dir.join(MANIFEST))?;
    fs::write(same_name_dir.join(APP), b"app-17")?;
    let same_entry = Entry {
        path: same_name_dir.clone(),
        version: "0.1.17".into(),
        digests: Digests::Verified {
            manifest: "a".repeat(64),
            stub: "b".repeat(64),
        },
    };
    let h_same = diagnose(Some(&same_entry))?;
    assert_eq!(
        h_same,
        InstallHealth::RelocateRequired(LocationIssue::SameNameDirectory)
    );
    assert!(transaction::run(|batch| owned(batch, &same_entry).map(|_| ())).is_err());
    let blocked_same = transaction::run(|batch| {
        install_files(
            batch,
            &pkg,
            &silent_request(same_name_dir.clone()),
            Some(&same_entry),
            &|_, _| {},
        )?;
        Ok(())
    });
    assert!(blocked_same.is_err());

    // 3) 原安装路径为 Windows 联接点（reparse point）：严守重解析点安全边界，不追踪不写入目标，支持重选安全目录。
    let junction_target = temp.path().join("junction-real-target");
    fs::create_dir(&junction_target)?;
    fs::write(junction_target.join("secret.txt"), b"must-stay-intact")?;
    let junction_path = temp.path().join("junction-coda");
    let mklink = Command::new("cmd")
        .args(["/C", "mklink", "/J"])
        .arg(&junction_path)
        .arg(&junction_target)
        .output()?;
    if mklink.status.success() {
        let j_entry = Entry {
            path: junction_path.clone(),
            version: "0.1.17".into(),
            digests: Digests::Verified {
                manifest: "a".repeat(64),
                stub: "b".repeat(64),
            },
        };
        let h_j = diagnose(Some(&j_entry))?;
        assert_eq!(h_j, InstallHealth::RelocateRequired(LocationIssue::ReparsePoint));
        assert!(transaction::run(|batch| owned(batch, &j_entry).map(|_| ())).is_err());
        let blocked_j = transaction::run(|batch| {
            install_files(
                batch,
                &pkg,
                &silent_request(junction_path.clone()),
                Some(&j_entry),
                &|_, _| {},
            )?;
            Ok(())
        });
        assert!(blocked_j.is_err());
        transaction::run(|batch| {
            install_files(
                batch,
                &pkg,
                &silent_request(fallback.clone()),
                Some(&j_entry),
                &|_, _| {},
            )?;
            Ok(())
        })?;
        assert_eq!(fs::read(fallback.join(APP))?, b"app-18");
        assert_eq!(fs::read(junction_target.join("secret.txt"))?, b"must-stay-intact");
        let _ = fs::remove_dir(&junction_path);
    }

    // 4) 安装目录本身正常，但已登记子目录为联接点：诊断同样命中 ReparsePoint 并禁止遍历目标。
    let inner_dir = temp.path().join("inner-reparse-coda");
    fs::create_dir(&inner_dir)?;
    let inner_manifest = serde_json::json!({
        "version": "0.1.17",
        "files": {
            (APP): hash(&b"app-17"[..])?,
            "coda-bridge.exe": hash(&b"bridge-17"[..])?,
            "assets/theme.bin": hash(&b"theme-17"[..])?,
        }
    })
    .to_string();
    let inner_stub = hash(&b"stub-17"[..])?;
    fs::write(inner_dir.join(MANIFEST), &inner_manifest)?;
    fs::write(inner_dir.join(UNINSTALL), b"stub-17")?;
    fs::write(inner_dir.join(APP), b"app-17")?;
    fs::write(inner_dir.join("coda-bridge.exe"), b"bridge-17")?;
    let assets_junction = inner_dir.join("assets");
    let mklink_inner = Command::new("cmd")
        .args(["/C", "mklink", "/J"])
        .arg(&assets_junction)
        .arg(&junction_target)
        .output()?;
    if mklink_inner.status.success() {
        let inner_entry = Entry {
            path: inner_dir.clone(),
            version: "0.1.17".into(),
            digests: Digests::Verified {
                manifest: hash(inner_manifest.as_bytes())?,
                stub: inner_stub,
            },
        };
        assert_eq!(
            diagnose(Some(&inner_entry))?,
            InstallHealth::RelocateRequired(LocationIssue::ReparsePoint)
        );
        // 卸载流程遇到子目录联接点必须 fail-closed，绝不追踪或删除联接目标中的文件。
        let uninstall_res = transaction::run(|batch| {
            let files = owned(batch, &inner_entry)?;
            swap(batch, &inner_dir, &files, None, false)
        });
        assert!(uninstall_res.is_err());
        assert_eq!(fs::read(junction_target.join("secret.txt"))?, b"must-stay-intact");
        let _ = fs::remove_dir(&assets_junction);
    }
    Ok(())
}
