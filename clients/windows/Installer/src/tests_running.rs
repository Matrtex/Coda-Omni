// 以临时目录中的独立测试映像模拟前台、托盘、重入和非播放器占用，不写系统安装记录。
use crate::{
    engine::{swap_with, SwapMode},
    manifest::hash,
    paths::APP,
    shutdown, transaction,
};
use anyhow::Result;
use std::{
    collections::BTreeMap,
    env, fs,
    io::Write,
    os::windows::fs::OpenOptionsExt,
    path::Path,
    process::{Child, Command, Stdio},
    thread,
    time::{Duration, Instant},
};
use windows::{
    core::w,
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, WPARAM},
        System::LibraryLoader::GetModuleHandleW,
        UI::WindowsAndMessaging::*,
    },
};

unsafe extern "system" fn window_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    DefWindowProcW(hwnd, msg, wp, lp)
}

const BRIDGE: &str = "coda-bridge.exe";
const MODE: &str = "CODA_INSTALLER_WINDOW_FIXTURE";

#[test]
#[ignore = "仅在临时副本中作为独立窗口子进程运行"]
fn isolated_window() -> Result<()> {
    let Ok(mode) = env::var(MODE) else {
        return Ok(());
    };
    let dir = env::current_dir()?;
    assert_eq!(env::current_exe()?, dir.join(APP));
    let class = if cfg!(feature = "native-lab") {
        w!("CodaNativeLab.Window")
    } else {
        w!("CodaOmni.Window")
    };
    unsafe {
        let wc = WNDCLASSW {
            hInstance: GetModuleHandleW(None)?.into(),
            lpszClassName: class,
            lpfnWndProc: Some(window_proc),
            ..Default::default()
        };
        assert_ne!(RegisterClassW(&wc), 0);
        let win = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            class,
            w!("隔离测试"),
            WS_POPUP,
            -30000,
            -30000,
            2,
            2,
            None,
            None,
            Some(wc.hInstance),
            None,
        )?;
        if mode == "visible" {
            let _ = ShowWindow(win, SW_SHOWNOACTIVATE);
        }
        assert_eq!(IsWindowVisible(win).as_bool(), mode == "visible");
        let _bridge = fs::File::open(dir.join(BRIDGE))?;
        fs::write(dir.join("ready"), mode)?;
        let deadline = Instant::now() + Duration::from_secs(12);
        let mut msg = MSG::default();
        while Instant::now() < deadline {
            if PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                if msg.message == WM_QUIT {
                    fs::write(dir.join("saved"), b"saved")?;
                    break;
                }
                DispatchMessageW(&msg);
            } else {
                thread::sleep(Duration::from_millis(10));
            }
        }
        DestroyWindow(win)?;
    }
    Ok(())
}

fn start(dir: &Path, mode: &str) -> Result<Child> {
    let mut child = Command::new(dir.join(APP))
        .args([
            "--ignored",
            "--exact",
            "tests_running::isolated_window",
            "--test-threads=1",
        ])
        .env(MODE, mode)
        .current_dir(dir)
        .stdout(Stdio::null())
        .spawn()?;
    let until = Instant::now() + Duration::from_secs(5);
    while !dir.join("ready").exists() {
        assert!(child.try_wait()?.is_none() && Instant::now() < until);
        thread::sleep(Duration::from_millis(10));
    }
    Ok(child)
}

fn setup(dir: &Path) -> Result<()> {
    fs::copy(env::current_exe()?, dir.join(APP))?;
    fs::write(dir.join(BRIDGE), b"original")?;
    fs::write(dir.join("playlist.json"), b"keep")?;
    Ok(())
}

fn replace(dir: &Path, name: &str, data: &[u8], interactive: bool, timeout: u64) -> Result<()> {
    let mut old = BTreeMap::new();
    for file in [APP, BRIDGE] {
        old.insert(file.to_string(), hash(fs::File::open(dir.join(file))?)?);
    }
    let mut next = old.clone();
    next.insert(name.to_string(), hash(data)?);
    transaction::run(|batch| {
        let stage = batch.workspace(dir, ".stage-")?;
        batch.create(&stage.join(name))?.write_all(data)?;
        swap_with(
            batch,
            dir,
            &old,
            Some((&stage, &next)),
            SwapMode::Strict,
            None,
            interactive,
            Instant::now() + Duration::from_millis(timeout),
        )
    })
}

#[test]
fn running_reinstall_and_tray_upgrade_preserve_data() -> Result<()> {
    for mode in ["visible", "tray"] {
        let temp = tempfile::tempdir()?;
        let dir = temp.path();
        setup(dir)?;
        let mut child = start(dir, mode)?;
        assert!(shutdown::running(&dir.join(APP)));
        replace(dir, BRIDGE, b"original", true, 200)?;
        assert!(child.try_wait()?.is_none());
        let err = replace(dir, BRIDGE, b"changed", false, 120).unwrap_err();
        assert!(transaction::is_locked(&err));
        assert!(child.try_wait()?.is_none());
        assert_eq!(fs::read(dir.join(BRIDGE))?, b"original");
        let change = if mode == "tray" { BRIDGE } else { APP };
        replace(dir, change, b"changed", true, 4000)?;
        assert!(child.wait()?.success());
        assert_eq!(fs::read(dir.join("saved"))?, b"saved");
        assert_eq!(fs::read(dir.join(change))?, b"changed");
        assert_eq!(fs::read(dir.join("playlist.json"))?, b"keep");
    }
    Ok(())
}

#[test]
fn different_folder_or_digest_never_receives_exit() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let dir = temp.path();
    setup(dir)?;
    let other = tempfile::tempdir()?;
    setup(other.path())?;
    let mut child = start(dir, "tray")?;
    let mut requests = shutdown::ExitRequests::default();
    let correct = hash(fs::File::open(dir.join(APP))?)?;
    requests.request(&other.path().join(APP), &correct);
    requests.request(&dir.join(APP), &"0".repeat(64));
    thread::sleep(Duration::from_millis(150));
    assert!(child.try_wait()?.is_none());
    requests.request(&dir.join(APP), &correct);
    assert!(child.wait()?.success());
    assert!(dir.join("saved").exists());
    Ok(())
}

#[test]
fn bridge_timeout_then_retry_and_relaunch_race() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let dir = temp.path();
    setup(dir)?;
    let lock = fs::File::options()
        .read(true)
        .share_mode(1)
        .open(dir.join(BRIDGE))?;
    let err = replace(dir, BRIDGE, b"next", true, 150).unwrap_err();
    assert!(transaction::is_locked(&err));
    assert_eq!(fs::read(dir.join(BRIDGE))?, b"original");
    assert_eq!(fs::read_dir(dir)?.count(), 3);
    let app = dir.join(APP);
    let waiter = thread::spawn(move || {
        let end = Instant::now() + Duration::from_secs(3);
        while fs::File::open(&app).is_ok() {
            assert!(Instant::now() < end);
            thread::sleep(Duration::from_millis(10));
        }
        // 文件锁必须阻止等待旧桥期间再次加载播放器映像。
        assert!(Command::new(&app).arg("--list").spawn().is_err());
        drop(lock);
    });
    replace(dir, BRIDGE, b"next", true, 4000)?;
    waiter.join().unwrap();
    assert_eq!(fs::read(dir.join(BRIDGE))?, b"next");
    assert_eq!(fs::read(dir.join("playlist.json"))?, b"keep");
    Ok(())
}

#[test]
fn retry_only_for_sharing_or_lock_violations() {
    for code in [5, 32, 33] {
        let retry = code != 5;
        let file = anyhow::Error::from(std::io::Error::from_raw_os_error(code));
        let moved =
            windows::core::Error::from_hresult(windows::core::HRESULT::from_win32(code as u32));
        assert_eq!(transaction::is_locked(&file.context("打开文件")), retry);
        assert_eq!(
            transaction::is_locked(&anyhow::Error::from(moved).context("移动文件")),
            retry
        );
    }
}
