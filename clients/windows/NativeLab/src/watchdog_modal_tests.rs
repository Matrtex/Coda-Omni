// 用隐藏窗口实际分派定时消息，验证模态循环停泵及恢复时的看门狗日志。
use super::*;
use windows::{core::w, Win32::UI::WindowsAndMessaging::*};

fn pump(millis: u64) {
    let end = Instant::now() + Duration::from_millis(millis);
    let mut msg = MSG::default();
    while Instant::now() < end {
        unsafe {
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                DispatchMessageW(&msg);
            }
        }
        thread::sleep(Duration::from_millis(10));
    }
}

#[test]
#[ignore = "独占进程级看门狗，使用隐藏窗口和真实三秒阈值，需串行运行"]
fn modal_pump_detects_stall_and_recovery() {
    let hwnd = unsafe {
        CreateWindowExW(
            Default::default(),
            w!("STATIC"),
            w!("CodaWatchdogTest"),
            WS_OVERLAPPED,
            0,
            0,
            1,
            1,
            None,
            None,
            None,
            None,
        )
        .unwrap()
    };
    let path = std::env::temp_dir().join(format!(
        "coda-modal-{}-{}.log",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let guard = WatchdogGuard::start_with_log(hwnd, Some(path.clone()));
    with_modal_pump(hwnd, || {
        pump(4300);
        assert!(!path.exists(), "{:?}", fs::read_to_string(&path));
        eprintln!("responsive pump 4300ms, no alarm");
        let before = HEARTBEAT_MS.load(Ordering::Relaxed);
        thread::sleep(Duration::from_millis(4300));
        assert_eq!(HEARTBEAT_MS.load(Ordering::Relaxed), before);
        assert!(fs::read_to_string(&path).unwrap().contains(" HANG "));
        // 即使 Windows 尚未判断窗口挂起，停泵本身也必须触发原有阈值。
        let mut sample = capture_snapshot();
        sample.hung_api = false;
        let line = WatchdogState::default()
            .evaluate(now_ms(), sample, std::process::id(), "heartbeat-only")
            .unwrap();
        assert!(line.contains(" HANG "));
        eprintln!("{line}");
        pump(1600);
    });
    let after = HEARTBEAT_MS.load(Ordering::Relaxed);
    thread::sleep(Duration::from_millis(15));
    unsafe {
        modal_tick(hwnd, WM_TIMER, MODAL_TIMER, 0);
        DestroyWindow(hwnd).unwrap();
    }
    assert_eq!(HEARTBEAT_MS.load(Ordering::Relaxed), after);
    drop(guard);
    let log = fs::read_to_string(&path).unwrap();
    eprintln!("{log}");
    assert_eq!(log.matches(" HANG ").count(), 1);
    assert_eq!(log.matches(" RECOVERED ").count(), 1);
    fs::remove_file(path).unwrap();
}
