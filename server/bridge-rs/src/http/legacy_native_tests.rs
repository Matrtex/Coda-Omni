// 使用自建私有目录和独立测试进程模拟正常并发与崩溃遗留。
use super::*;
use crate::{http::media_blob::MediaBlobStore, runtime::owned_dir::OwnedDir};
use uuid::Uuid;

#[test]
fn ipc_crash_child() {
    let Some(root) = std::env::var_os("CODA_CRASH_FIXTURE") else {
        return;
    };
    let ipc = OwnedDir::new(Path::new(&root)).unwrap();
    let file = ipc
        .path
        .join(format!("resp-{}.json", Uuid::new_v4().simple()));
    fs::write(file, vec![b'x'; 300_000]).unwrap();
    std::process::exit(41);
}

#[test]
fn ipc_crash_and_parallel_restart() {
    let tmp = std::env::temp_dir().join(Uuid::new_v4().to_string());
    let store = MediaBlobStore::new(&tmp).unwrap();
    let root = store.native_ipc_dir().unwrap();
    let live = OwnedDir::new(&root).unwrap();
    let status = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["ipc_crash_child", "--nocapture"])
        .env("CODA_CRASH_FIXTURE", &root)
        .status()
        .unwrap();
    assert_eq!(status.code(), Some(41));
    assert_eq!(fs::read_dir(&root).unwrap().count(), 2);
    std::thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(|| {
                MediaBlobStore::new(&tmp).unwrap();
            });
        }
    });
    assert_eq!(fs::read_dir(&root).unwrap().count(), 1);
    assert!(live.path.is_dir());
    drop(live);
    fs::remove_dir_all(tmp).unwrap();
}

#[test]
fn old_layout_requires_known_owner_age_and_unlocked_files() {
    let tmp = std::env::temp_dir().join(Uuid::new_v4().to_string());
    let store = MediaBlobStore::new(&tmp).unwrap();
    let root = tmp.join("media-blobs");
    let ipc = store.native_ipc_dir().unwrap();
    let staged = store.native_staged_dir().unwrap();
    let resp = ipc.join(format!("resp-{}.json", Uuid::new_v4().simple()));
    let addon = staged.join(format!("addon-{}.dll", Uuid::new_v4().simple()));
    let bad = staged.join(format!("addon-{}.dll", Uuid::new_v4().simple()));
    fs::write(
        &resp,
        serde_json::json!({"id":42,"ok":"x".repeat(300_000)}).to_string(),
    )
    .unwrap();
    fs::write(&addon, b"fixture").unwrap();
    fs::write(&bad, b"other").unwrap();
    let old = root.join("native-work").join(sha256_hex(b"sample"));
    let stream = old.join("test");
    fs::create_dir_all(&stream).unwrap();
    let init = stream.join("init.mp4");
    fs::write(&init, b"head").unwrap();
    let stray = stream.join("other");
    fs::write(&stray, b"keep").unwrap();
    let approvals = HashMap::from([(
        "sample".into(),
        NativeAddonApproval {
            plugin_id: "sample".into(),
            package_sha256: "a".repeat(64),
            native_binary_sha256: sha256_hex(b"fixture"),
        },
    )]);
    let future = SystemTime::now() + Duration::from_secs(1000);
    sweep(&root, &approvals, cutoff().unwrap());
    assert!(addon.exists() && resp.exists() && old.exists());
    let hold = lock(&resp.canonicalize().unwrap(), future).unwrap();
    sweep(&root, &approvals, future);
    assert!(!addon.exists() && bad.exists() && resp.exists() && init.exists());
    drop(hold);
    fs::remove_file(stray).unwrap();
    let alias = tmp.join("hard-link");
    fs::hard_link(&init, &alias).unwrap();
    sweep(&root, &approvals, future);
    assert!(init.exists() && alias.exists());
    fs::remove_file(alias).unwrap();
    let hold = lock(&init.canonicalize().unwrap(), future).unwrap();
    sweep(&root, &approvals, future);
    assert!(init.exists() && !resp.exists());
    drop(hold);
    sweep(&root, &HashMap::new(), future);
    assert!(init.exists());
    let external = tmp.join("outside");
    fs::create_dir(&external).unwrap();
    fs::write(external.join("init.mp4"), b"kept").unwrap();
    let link = old.join("alias");
    #[cfg(unix)]
    std::os::unix::fs::symlink(&external, &link).unwrap();
    #[cfg(windows)]
    assert!(std::process::Command::new("powershell.exe")
        .args(["-NoProfile","-NonInteractive","-Command","New-Item -ItemType Junction -Path $env:FIX_LINK -Target $env:FIX_TARGET -ErrorAction Stop | Out-Null"])
        .env("FIX_LINK",&link).env("FIX_TARGET",&external).status().unwrap().success());
    sweep(&root, &approvals, future);
    assert!(init.exists() && external.join("init.mp4").exists());
    #[cfg(windows)]
    fs::remove_dir(link).unwrap();
    #[cfg(unix)]
    fs::remove_file(link).unwrap();
    sweep(&root, &approvals, future);
    assert!(!old.exists() && external.join("init.mp4").exists());
    fs::remove_dir_all(tmp).unwrap();
}
