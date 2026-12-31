// 用本进程隐藏窗口的实际消息循环验证首帧、抓手、反向切换和键盘，不触碰用户桌面。
use super::*;

fn post(hwnd: HWND, kind: u32, key: u16, x: i32, y: i32) {
    let dpi = ui_scale::current() as i32;
    let coords = ((x * dpi / 96) & 65535) | ((y * dpi / 96) << 16);
    unsafe {
        PostMessageW(
            Some(hwnd),
            kind,
            WPARAM(key as usize),
            LPARAM(coords as isize),
        )
        .unwrap();
    }
}
#[test]
#[ignore = "使用隐藏 Win32 窗口和实际 DXGI 设备"]
fn window_messages_drive_real_frames() -> Result<()> {
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        let instance: HINSTANCE = GetModuleHandleW(None)?.into();
        let name = w!("CodaNativeLab.MessageTest");
        let wc = WNDCLASSW {
            hInstance: instance,
            lpszClassName: name,
            lpfnWndProc: Some(procedure),
            ..Default::default()
        };
        assert_ne!(RegisterClassW(&wc), 0);
        let hwnd = CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            name,
            name,
            WS_OVERLAPPEDWINDOW,
            0,
            0,
            1300,
            840,
            None,
            None,
            Some(instance),
            None,
        )?;
        let start = Instant::now();
        let mut state = 0;
        interactive(hwnd, Vec::new(), false, |m| {
            assert!(start.elapsed().as_secs() < 15, "消息状态停在 {state}");
            let key = |k: VIRTUAL_KEY| post(hwnd, WM_KEYDOWN, k.0, 0, 0);
            let click = |x, y| {
                post(hwnd, WM_LBUTTONDOWN, 0, x, y);
                post(hwnd, WM_LBUTTONUP, 0, x, y)
            };
            let command = |cmd| {
                let r = m.hotspots.iter().find(|(_, a)| *a == Action::Do(cmd)).unwrap().0;
                click(((r.left + r.right) * 0.5) as i32, ((r.top + r.bottom) * 0.5) as i32);
            };
            let handle = || {
                let r = m
                    .hotspots
                    .iter()
                    .find(|(_, a)| *a == Action::Grab)
                    .unwrap()
                    .0;
                (
                    ((r.left + r.right) * 0.5) as i32,
                    ((r.top + r.bottom) * 0.5) as i32,
                )
            };
            match state {
                0 => {
                    let r = m
                        .hotspots
                        .iter()
                        .find(|(_, a)| *a == Action::Stage)
                        .unwrap()
                        .0;
                    click((r.left + 14.) as i32, (r.top + 14.) as i32);
                }
                1 => {
                    assert!(m.stage.open);
                    assert_eq!(m.stage.frame.opacity, 0.);
                }
                2 if !m.stage.moving() => {
                    let (x, y) = handle();
                    post(hwnd, WM_LBUTTONDOWN, 0, x, y);
                    post(hwnd, WM_MOUSEMOVE, 0, x, y + 70);
                }
                3 => {
                    assert!(m.stage.frame.scale < 1.);
                    post(hwnd, WM_CANCELMODE, 0, 0, 0);
                }
                4 if !m.stage.moving() && m.stage.frame.scale == 1. => {
                    assert!(m.stage.open);
                    assert_ne!(GetCapture(), hwnd);
                    let (x, y) = handle();
                    post(hwnd, WM_LBUTTONDOWN, 0, x, y);
                    post(hwnd, WM_MOUSEMOVE, 0, x, y + 110);
                    post(hwnd, WM_LBUTTONUP, 0, x, y + 110);
                }
                5 => {
                    assert!(!m.stage.open);
                    key(VK_RETURN);
                }
                6 if !m.stage.moving() => {
                    assert!(m.stage.open);
                    key(VK_SPACE);
                    key(VK_RIGHT);
                }
                7 => {
                    assert!(m.playing());
                    assert_eq!(m.index(), 1);
                    key(VK_SPACE);
                    key(VK_ESCAPE);
                }
                8 if !m.stage.moving() => {
                    assert!(!m.stage.open && !m.playing());
                    key(VK_T);
                }
                9 => {
                    assert_eq!(m.wave.unwrap().2, 0.);
                    key(VK_T);
                }
                10 => {
                    assert!(m.light);
                    assert_eq!(m.wave.unwrap().2, 0.);
                    command(shell::Cmd::Go(model::Page::Settings));
                }
                11 => {
                    assert_eq!(m.page, model::Page::Settings);
                    command(shell::Cmd::UiScale(75));
                }
                12 => {
                    assert_eq!(ui_scale::current(), 72);
                    command(shell::Cmd::UiScale(125));
                }
                13 => {
                    assert_eq!(ui_scale::current(), 120);
                    command(shell::Cmd::UiScale(0));
                }
                14 => {
                    assert_eq!(m.shell.prefs.ui_scale, 0);
                    post(hwnd, WM_CLOSE, 0, 0, 0);
                }
                _ => return,
            }
            state += 1;
        })?;
        CoUninitialize();
        assert_eq!(state, 15);
    }
    Ok(())
}
