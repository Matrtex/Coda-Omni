// 用隔离的临时目录和合成载荷验证解包、增量合并与失败回滚。
use crate::{
    engine::{owned, swap},
    manifest::{hash, Manifest},
    paths::*,
    payload,
    registration::{Digests, Entry},
    transaction,
};
use anyhow::{bail, Result};
use lzma_rust2::{XzOptions, XzWriter};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
};

pub(crate) fn package(dir: &Path, entries: &[(&str, &[u8])]) -> Result<PathBuf> {
    let writer = XzWriter::new(Vec::new(), XzOptions::with_preset(0))?;
    let mut tar = tar::Builder::new(writer);
    for (name, data) in entries {
        let mut header = tar::Header::new_gnu();
        header.set_size(data.len() as u64);
        header.set_mode(0o644);
        tar.append_data(&mut header, name, *data)?;
    }
    let payload = tar.into_inner()?.finish()?;
    let path = dir.join("setup.bin");
    let mut out = fs::File::create(&path)?;
    out.write_all(b"MZ test")?;
    out.write_all(&payload)?;
    out.write_all(&Sha256::digest(&payload))?;
    out.write_all(&(payload.len() as u64).to_le_bytes())?;
    out.write_all(b"CODAFUL1")?;
    Ok(path)
}

fn manifest(other: &str) -> Result<String> {
    Ok(serde_json::json!({
        "version": "0.1.8",
        "files": { (APP): hash(&b"app"[..])?, (other): hash(&b"data"[..])? }
    })
    .to_string())
}

// 与 build_windows.py 的 sort_keys=True 输出一致，卸载器位于大小写不同的文件名之间。
pub(crate) fn release_manifest(version: &str, app: &[u8], extra: &str) -> Result<String> {
    let exe = hash(app)?;
    let bridge = hash(&b"bridge"[..])?;
    Ok(format!(
        r#"{{"files": {{"{APP}": "{exe}"{extra}, "coda-bridge.exe": "{bridge}"}}, "version": "{version}"}}"#
    ))
}

#[test]
fn reinstall_and_delta_recover_only_the_registered_manifest() -> Result<()> {
    for (version, delta) in [("0.1.17", false), ("0.1.18", true)] {
        let temp = tempfile::tempdir()?;
        let dir = temp.path().join("已安装");
        fs::create_dir(&dir)?;
        let original = release_manifest("0.1.17", b"old", "")?;
        let stub = hash(&b"old stub"[..])?;
        let extra = format!(r#", "Uninstall.exe": "{stub}""#);
        let rebuilt = release_manifest("0.1.17", b"old", &extra)?;
        let entry = Entry {
            path: dir.clone(),
            version: "0.1.17".into(),
            digests: Digests::Verified {
                manifest: hash(original.as_bytes())?,
                stub,
            },
        };
        fs::write(dir.join(MANIFEST), &rebuilt)?;
        fs::write(dir.join(UNINSTALL), b"old stub")?;
        fs::write(dir.join(APP), b"old")?;
        fs::write(dir.join("coda-bridge.exe"), b"bridge")?;
        fs::write(dir.join("playlist.json"), b"keep")?;
        let next = release_manifest(version, b"new", "")?;
        let mut entries = vec![(MANIFEST, next.as_bytes()), (APP, &b"new"[..])];
        if !delta {
            entries.push(("coda-bridge.exe", b"bridge"));
        }
        let exe = package(temp.path(), &entries)?;
        transaction::run(|batch| {
            let mut payload = payload::Payload::open(&exe)?;
            let stage = payload.extract(batch, &dir, Some(&dir), &|_, _| {})?;
            let old = owned(batch, &entry)?;
            assert_eq!(old[MANIFEST], hash(rebuilt.as_bytes())?);
            let mut files = stage.manifest.files;
            files.insert(MANIFEST.into(), stage.digest);
            files.insert(UNINSTALL.into(), payload.stub(batch, &stage.path)?);
            swap(batch, &dir, &old, Some((&stage.path, &files)), false)
        })?;
        assert_eq!(fs::read(dir.join(APP))?, b"new");
        assert_eq!(fs::read(dir.join(UNINSTALL))?, b"MZ test");
        assert_eq!(fs::read(dir.join("coda-bridge.exe"))?, b"bridge");
        assert_eq!(fs::read_to_string(dir.join(MANIFEST))?, next);
        assert_eq!(fs::read(dir.join("playlist.json"))?, b"keep");
    }
    Ok(())
}

#[test]
fn uninstaller_entry_cannot_authorize_other_changes() -> Result<()> {
    let stub = hash(&b"stub"[..])?;
    let extra = format!(r#", "Uninstall.exe": "{stub}""#);
    let original = release_manifest("0.1.17", b"app", "")?;
    let expected = hash(original.as_bytes())?;
    let rebuilt = release_manifest("0.1.17", b"app", &extra)?;
    Manifest::installed(original.as_bytes(), &expected, &stub)?;
    assert!(Manifest::parse(rebuilt.as_bytes()).is_err());
    for altered in [
        rebuilt.replace(&stub, &"0".repeat(64)),
        rebuilt.replace(UNINSTALL, "uninstall.exe"),
        rebuilt.replace(&extra, &extra.repeat(2)),
        rebuilt.replace(&extra, &format!(r#"{extra}, "playlist.json": "{stub}""#)),
        original.replace("0.1.17", &format!("0.1{extra}.17")),
        release_manifest("0.1.18", b"app", &extra)?,
        release_manifest("0.1.17", b"changed", &extra)?,
    ] {
        assert!(Manifest::installed(altered.as_bytes(), &expected, &stub).is_err());
    }
    Ok(())
}

#[test]
fn full_and_stub() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let dest = dir.path().join("验证 目录");
    fs::create_dir(&dest)?;
    let name = format!("资源/{}/文件", "abcd".repeat(32));
    let json = manifest(&name)?;
    let exe = package(
        dir.path(),
        &[(APP, b"app"), (&name, b"data"), (MANIFEST, json.as_bytes())],
    )?;
    payload::verify(&exe, &dest, None)?;
    assert_eq!(fs::read(dest.join(&name))?, b"data");
    assert_eq!(fs::read_dir(&dest)?.count(), 3);
    assert!(payload::verify(&exe, &dest, None).is_err());
    transaction::run(|batch| {
        payload::Payload::open(&exe)?.stub(batch, dir.path())?;
        assert_eq!(fs::read(dir.path().join(UNINSTALL))?, b"MZ test");
        Ok(())
    })
}

#[test]
fn delta_requires_matching_file_in_base() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let dest = dir.path().join("out");
    let base = dir.path().join("old");
    fs::create_dir(&dest)?;
    fs::create_dir(&base)?;
    let json = manifest("file.bin")?;
    let exe = package(dir.path(), &[(MANIFEST, json.as_bytes()), (APP, b"app")])?;
    assert!(payload::verify(&exe, &dest, None).is_err());
    for data in [None, Some("wrong"), Some("data")] {
        if let Some(value) = data {
            fs::write(base.join("file.bin"), value)?;
        }
        let result = payload::verify(&exe, &dest, Some(&base));
        if data == Some("data") {
            result?;
            assert_eq!(fs::read(dest.join("file.bin"))?, b"data");
        } else {
            assert!(result.is_err());
            assert_eq!(fs::read_dir(&dest)?.count(), 0);
        }
    }
    Ok(())
}

#[test]
fn corrupt_incomplete_and_unlisted_files_fail_closed() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let dest = dir.path().join("out");
    fs::create_dir(&dest)?;
    let json = manifest("file")?;
    for (name, data) in [("file", "bad"), ("extra", "data")] {
        let path = package(
            dir.path(),
            &[
                (MANIFEST, json.as_bytes()),
                (APP, b"app"),
                (name, data.as_bytes()),
            ],
        )?;
        assert!(payload::verify(&path, &dest, None).is_err());
        assert_eq!(fs::read_dir(&dest)?.count(), 0);
    }
    let path = package(
        dir.path(),
        &[
            (MANIFEST, json.as_bytes()),
            (APP, b"app"),
            ("file", b"data"),
        ],
    )?;
    let mut bytes = fs::read(&path)?;
    for offset in [1, 14, 35, 58] {
        let index = bytes.len() - offset;
        bytes[index] ^= 1;
        fs::write(&path, &bytes)?;
        assert!(payload::verify(&path, &dest, None).is_err());
        assert_eq!(fs::read_dir(&dest)?.count(), 0);
        bytes[index] ^= 1;
    }
    Ok(())
}

#[test]
fn reject_aliases_and_duplicate_keys() -> Result<()> {
    for path in [
        "../x",
        "a\\b",
        "/foo",
        "C:/foo",
        "d:",
        "file:ads",
        "CON.txt",
        "LPT¹",
        "a/.",
        "x ",
        "x.",
        "a//b",
        "uNinstall.exe",
        "e~1.txt",
        "NUL .zip",
    ] {
        assert!(relative(path).is_err(), "{path}");
    }
    for path in [
        r"C:\",
        r"\\host\share\file",
        r"\\?\C:\somedir",
        r"C:\foo\..\x",
    ] {
        assert!(local(Path::new(path)).is_err(), "{path}");
    }
    let alias = APP.to_ascii_uppercase();
    for name in [APP, alias.as_str(), "../file", MANIFEST, UNINSTALL] {
        let h = "a".repeat(64);
        let json = format!(r#"{{"version":"0.1.8","files":{{"{APP}":"{h}","{name}":"{h}"}}}}"#);
        assert!(Manifest::parse(json.as_bytes()).is_err(), "{name}");
    }
    Ok(())
}

#[test]
fn shortcut_folders_allow_redirected_locations_but_targets_stay_local() {
    for path in [
        r"C:\",
        r"D:\",
        r"\\server\share\Desktop",
        r"\\?\C:\Users\Example\Desktop",
    ] {
        assert_eq!(absolute(Path::new(path)).unwrap(), Path::new(path));
        assert!(local(Path::new(path)).is_err(), "{path}");
    }
    assert_eq!(
        absolute(Path::new(r"C:\Users\Example\Desktop")).unwrap(),
        Path::new(r"C:\Users\Example\Desktop")
    );
    for path in ["", "relative", r"C:relative", r"\root-only"] {
        assert!(absolute(Path::new(path)).is_err(), "{path:?}");
    }
}

#[test]
fn rollback_does_not_overwrite_unrelated_data() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let app = dir.path().join(APP);
    let unknown = dir.path().join("library.db");
    fs::write(&app, b"old")?;
    fs::write(&unknown, b"keep")?;
    let result = transaction::run(|batch| {
        let stage = batch.workspace(dir.path(), ".stage-")?;
        let new = stage.join("new");
        batch.create(&new)?.write_all(b"new")?;
        batch.backup(&app, &stage.join("old"), false)?;
        batch.relocate(&new, &app)?;
        assert!(batch.relocate(&app, &unknown).is_err());
        bail!("模拟安装中断")
    });
    assert!(result.is_err());
    assert_eq!(fs::read(app)?, b"old");
    assert_eq!(fs::read(unknown)?, b"keep");
    assert_eq!(fs::read_dir(dir.path())?.count(), 2);
    Ok(())
}

#[test]
fn deferred_cleanup() -> Result<()> {
    use std::{env, process::Command, thread, time::Duration};
    let image = env::current_exe()?;
    if image.file_name().is_some_and(|name| name == UNINSTALL) {
        let dir = image.parent().unwrap();
        assert!(
            dir.canonicalize()?
                .starts_with(env::temp_dir().canonicalize()?)
                && dir.join("cleanup.fixture").is_file()
        );
        return transaction::run(|batch| {
            let backup = batch.workspace(dir, ".coda-undo-")?;
            batch.backup(&image, &backup.join(UNINSTALL), false)
        });
    }
    let temp = tempfile::tempdir()?;
    let dir = temp.path().join("卸载 & 空格 %TEST%");
    fs::create_dir(&dir)?;
    fs::write(dir.join("cleanup.fixture"), b"keep")?;
    let copy = dir.join(UNINSTALL);
    fs::copy(image, &copy)?;
    let output = Command::new(copy)
        .args(["--exact", "tests::deferred_cleanup"])
        .output()?;
    assert!(output.status.success(), "{output:?}");
    for _ in 0..100 {
        if fs::read_dir(&dir)?.count() == 1 {
            break;
        }
        thread::sleep(Duration::from_millis(25));
    }
    assert_eq!(fs::read(dir.join("cleanup.fixture"))?, b"keep");
    assert_eq!(fs::read_dir(&dir)?.count(), 1);
    Ok(())
}

#[test]
fn upgrade_and_remove_preserve_user_files() -> Result<()> {
    use std::collections::BTreeMap;
    let temp = tempfile::tempdir()?;
    let dir = temp.path();
    let digest = |bytes: &[u8]| hash(bytes);
    let old = BTreeMap::from([
        (APP.to_owned(), digest(b"old")?),
        ("stale.dll".to_owned(), digest(b"obsolete")?),
        ("settings".to_owned(), digest(b"default")?),
    ]);
    fs::write(dir.join(APP), b"old")?;
    fs::write(dir.join("stale.dll"), b"obsolete")?;
    fs::write(dir.join("settings"), b"user")?;
    fs::write(dir.join("personal"), b"music")?;
    let next = BTreeMap::from([(APP.to_owned(), digest(b"new")?)]);
    transaction::run(|batch| {
        let stage = batch.workspace(dir, ".stage-")?;
        batch.create(&stage.join(APP))?.write_all(b"new")?;
        swap(batch, dir, &old, Some((&stage, &next)), false)
    })?;
    assert!(!dir.join("stale.dll").exists());
    assert_eq!(fs::read(dir.join(APP))?, b"new");
    transaction::run(|batch| swap(batch, dir, &next, None, false))?;
    assert!(!dir.join(APP).exists());
    assert_eq!(fs::read(dir.join("settings"))?, b"user");
    assert_eq!(fs::read(dir.join("personal"))?, b"music");
    assert_eq!(fs::read_dir(dir)?.count(), 2);
    Ok(())
}

#[test]
fn reserved_arguments_fail_before_any_installation() {
    let parse =
        |args: &[&str]| crate::parse(&args.iter().map(|s| s.to_string()).collect::<Vec<_>>());
    assert!(parse(&["/VERIFY=", "/SILENT"]).is_err());
    assert!(parse(&["/VERIFY=x", "/uninstall"]).is_err());
    assert!(parse(&["/VERIFY=x", "/restart"]).is_err());
    assert!(parse(&["/base=x"]).is_err());
    assert!(parse(&["/SILENT", "/DIR=one", "/dir=two"]).is_err());
    assert!(parse(&["/VERIFY=x", "/BASE=y"]).is_ok());
    assert!(parse(&["/SILENT", r"/DIR=C:\test dir", "/RESTART"]).is_ok());
    assert!(local(Path::new(r"C:\Users\RUNNER~1\Temp\out")).is_ok());
}

#[test]
fn legacy_collision_is_saved_and_new_collisions_are_rejected() -> Result<()> {
    use std::collections::BTreeMap;
    let root = tempfile::tempdir()?;
    let dir = root.path();
    let next = BTreeMap::from([(APP.to_owned(), hash(&b"release"[..])?)]);
    fs::write(dir.join(APP), b"legacy")?;
    let attempt = |legacy| {
        transaction::run(|batch| {
            let stage = batch.workspace(dir, ".stage-")?;
            batch.create(&stage.join(APP))?.write_all(b"release")?;
            swap(batch, dir, &BTreeMap::new(), Some((&stage, &next)), legacy)
        })
    };
    assert!(attempt(false).is_err());
    assert_eq!(fs::read(dir.join(APP))?, b"legacy");
    assert_eq!(fs::read_dir(dir)?.count(), 1);
    attempt(true)?;
    let backup = fs::read_dir(dir)?
        .find_map(|e| {
            let path = e.ok()?.path();
            path.is_dir().then_some(path)
        })
        .unwrap();
    assert_eq!(fs::read(backup.join(APP))?, b"legacy");
    assert_eq!(fs::read(dir.join(APP))?, b"release");
    Ok(())
}

#[test]
fn rollback_restores_files_when_a_late_step_fails() -> Result<()> {
    use std::collections::BTreeMap;
    let root = tempfile::tempdir()?;
    let dir = root.path();
    let old = BTreeMap::from([(APP.to_owned(), hash(&b"previous"[..])?)]);
    let new = BTreeMap::from([
        (APP.to_owned(), hash(&b"release"[..])?),
        ("assets/audio".into(), hash(&b"new"[..])?),
    ]);
    fs::write(dir.join(APP), b"previous")?;
    let result = transaction::run(|batch| {
        let stage = batch.workspace(dir, ".stage-")?;
        batch.create(&stage.join(APP))?.write_all(b"release")?;
        batch
            .create(&stage.join("assets/audio"))?
            .write_all(b"new")?;
        swap(batch, dir, &old, Some((&stage, &new)), false)?;
        assert_eq!(fs::read(dir.join(APP))?, b"release");
        bail!("后续步骤失败")
    });
    assert_eq!(result.unwrap_err().to_string(), "后续步骤失败");
    assert_eq!(fs::read(dir.join(APP))?, b"previous");
    assert_eq!(fs::read_dir(dir)?.count(), 1);
    Ok(())
}

#[test]
fn rejects_other_windows_edition() {
    let other = if cfg!(feature = "native-lab") {
        "CodaOmni.exe"
    } else {
        "CodaNativeLab.exe"
    };
    let h = "a".repeat(64);
    let body = serde_json::json!({"version":"0.1.0","files":{(other):h}});
    assert!(Manifest::parse(body.to_string().as_bytes()).is_err());
    assert_ne!(APP, other);
    assert_eq!(
        crate::PRODUCT == "Coda-Omni NativeLab",
        cfg!(feature = "native-lab")
    );
}

#[test]
fn full_upgrade_from_0_1_18_preserves_data_and_rolls_back_on_failure() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let dir = temp.path().join("coda-0.1.18");
    fs::create_dir(&dir)?;
    let old_manifest = release_manifest("0.1.18", b"app-0.1.18", "")?;
    let old_stub = hash(&b"stub-0.1.18"[..])?;
    let entry = Entry {
        path: dir.clone(),
        version: "0.1.18".into(),
        digests: Digests::Verified {
            manifest: hash(old_manifest.as_bytes())?,
            stub: old_stub,
        },
    };
    fs::write(dir.join(MANIFEST), &old_manifest)?;
    fs::write(dir.join(UNINSTALL), b"stub-0.1.18")?;
    fs::write(dir.join(APP), b"app-0.1.18")?;
    fs::write(dir.join("coda-bridge.exe"), b"bridge")?;
    fs::write(dir.join("user-playlist.json"), b"{\"tracks\":[1,2,3]}")?;
    fs::write(dir.join("custom-notes.txt"), b"keep-me")?;

    let new_manifest = release_manifest("0.1.19", b"app-0.1.19", "")?;
    let full_exe = package(
        temp.path(),
        &[
            (MANIFEST, new_manifest.as_bytes()),
            (APP, b"app-0.1.19"),
            ("coda-bridge.exe", b"bridge"),
        ],
    )?;

    // 1. 模拟全量包在替换后阶段失败，必须完整回滚到 0.1.18 且用户文件零损失。
    let failed = transaction::run(|batch| {
        let mut payload = payload::Payload::open(&full_exe)?;
        let stage = payload.extract(batch, &dir, None, &|_, _| {})?;
        let old = owned(batch, &entry)?;
        let mut files = stage.manifest.files;
        files.insert(MANIFEST.into(), stage.digest);
        files.insert(UNINSTALL.into(), payload.stub(batch, &stage.path)?);
        swap(batch, &dir, &old, Some((&stage.path, &files)), false)?;
        bail!("模拟安装后半程失败")
    });
    assert!(failed.is_err());
    assert_eq!(fs::read(dir.join(APP))?, b"app-0.1.18");
    assert_eq!(fs::read(dir.join(UNINSTALL))?, b"stub-0.1.18");
    assert_eq!(fs::read_to_string(dir.join(MANIFEST))?, old_manifest);
    assert_eq!(fs::read(dir.join("user-playlist.json"))?, b"{\"tracks\":[1,2,3]}");
    assert_eq!(fs::read(dir.join("custom-notes.txt"))?, b"keep-me");

    // 2. 再次使用同一完整包（无 base 增量基线）升级到 0.1.19，全部文件更新且用户数据保留。
    transaction::run(|batch| {
        let mut payload = payload::Payload::open(&full_exe)?;
        let stage = payload.extract(batch, &dir, None, &|_, _| {})?;
        let old = owned(batch, &entry)?;
        let mut files = stage.manifest.files;
        files.insert(MANIFEST.into(), stage.digest);
        files.insert(UNINSTALL.into(), payload.stub(batch, &stage.path)?);
        swap(batch, &dir, &old, Some((&stage.path, &files)), false)
    })?;
    assert_eq!(fs::read(dir.join(APP))?, b"app-0.1.19");
    assert_eq!(fs::read(dir.join(UNINSTALL))?, b"MZ test");
    assert_eq!(fs::read(dir.join("coda-bridge.exe"))?, b"bridge");
    assert_eq!(fs::read_to_string(dir.join(MANIFEST))?, new_manifest);
    assert_eq!(fs::read(dir.join("user-playlist.json"))?, b"{\"tracks\":[1,2,3]}");
    assert_eq!(fs::read(dir.join("custom-notes.txt"))?, b"keep-me");
    Ok(())
}
