// 路径逐级验证，拒绝伪造的分片名、相邻目录、符号链接及非连续清单。
use super::*;

#[test]
fn reject_escape_or_replaced_parts() {
    let temp = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
    let folder = temp.join("demo");
    fs::create_dir_all(&folder).unwrap();
    let root = temp.canonicalize().unwrap();
    let seg = folder.join("seg_0.m4s");
    fs::write(folder.join("init.mp4"), b"head").unwrap();
    fs::write(&seg, b"audio").unwrap();
    let mut d = json!({"ok":true,"streamId":"demo","format":"fmp4-hls","mimeType":"audio/mp4",
    "totalDurationSec":12.5,"initPath":"demo/init.mp4","segments":[
        {"index":0,"durationSec":12.5,"ready":true,"path":"demo/seg_0.m4s"}
    ]});
    assert!(playlist(&d, &root, "demo").is_ok());
    for field in ["bitDepth", "bitrateKbps", "sampleRateHz", "isTrial"] {
        let mut bad = d.clone();
        bad[field] = json!("1");
        assert!(playlist(&bad, &root, "demo").is_err());
    }
    let mut drift = d.clone();
    drift["totalDurationSec"] = json!(12.5011);
    assert!(playlist(&drift, &root, "demo").is_err());
    d["segments"][0]["index"] = json!(1);
    assert!(playlist(&d, &root, "demo").is_err());
    for path in [
        "../demo/seg_0.m4s",
        "other/seg_0.m4s",
        "demo\\seg_0.m4s",
        "demo/seg_0.m4s:ads",
    ] {
        assert!(checked(&root, "demo", Some(0), Some(&json!(path))).is_err());
    }
    assert!(directory(&root, "..").is_err());
    fs::remove_file(&seg).unwrap();
    let source = folder.join("init.mp4");
    #[cfg(unix)]
    std::os::unix::fs::symlink(&source, &seg).unwrap();
    #[cfg(windows)]
    if let Err(e) = std::os::windows::fs::symlink_file(&source, &seg) {
        // 普通 Windows 账户通常没有文件符号链接权限，改用无需提权的真实目录重解析点。
        assert_eq!(e.raw_os_error(), Some(1314));
        let link = temp.join("alias");
        fs::write(&seg, b"audio").unwrap();
        let status = std::process::Command::new("powershell.exe")
            .args(["-NoProfile", "-NonInteractive", "-Command",
                "New-Item -ItemType Junction -Path $env:TEST_LINK -Target $env:TEST_TARGET -ErrorAction Stop | Out-Null"])
            .env("TEST_LINK", &link).env("TEST_TARGET", &folder).status().unwrap();
        assert!(status.success());
        assert!(checked(&root, "alias", Some(0), None).is_err());
        fs::remove_dir(link).unwrap();
        fs::remove_dir_all(temp).unwrap();
        return;
    }
    assert!(checked(&root, "demo", Some(0), None).is_err());
    fs::remove_dir_all(temp).unwrap();
}

#[test]
fn restart_keeps_live_and_unowned_streams() {
    use crate::http::media_blob::MediaBlobStore;
    let temp = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
    let store = MediaBlobStore::new(&temp).unwrap();
    let parent = store.stream_root().unwrap();
    let active = Workspace::new(parent.clone()).unwrap();
    let unknown = parent.join("a".repeat(32));
    let stale = parent.join("b".repeat(32));
    fs::create_dir(&unknown).unwrap();
    fs::create_dir(&stale).unwrap();
    fs::write(stale.join(".coda-owner"), "b".repeat(32)).unwrap();
    let work = store.native_work_dir("fixture").unwrap();
    let staged = store.native_staged_dir().unwrap();
    let unknown_file = staged.join("unmanaged.dll");
    fs::write(&unknown_file, b"keep").unwrap();
    let wrong = parent.join("c".repeat(32));
    fs::create_dir(&wrong).unwrap();
    fs::write(wrong.join(".coda-owner"), "d".repeat(32)).unwrap();
    let _other = MediaBlobStore::new(&temp).unwrap();
    assert!(wrong.exists() && unknown_file.exists() && work.path.exists());
    let path = work.path.clone();
    drop(store);
    assert!(path.exists());
    drop(work);
    assert!(!path.exists());
    assert!(active.path.exists() && unknown.exists() && !stale.exists());
    let path = active.path.clone();
    let reading = active.clone();
    drop(active);
    assert!(path.exists());
    drop(reading);
    assert!(!path.exists());
    fs::remove_dir_all(temp).unwrap();
}
