// 使用无输入框的本地静态子窗验证独立外壳，不创建网页控制器。
use super::*;
use windows::core::BOOL;
use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};

#[link(name = "user32")]
extern "system" {
    fn PrintWindow(hwnd: HWND, dc: HDC, flags: u32) -> BOOL;
}

#[test]
fn mock_window() -> WinResult<()> {
    unsafe {
        for light in [true, false] {
            let p = Pane::new(
                "https://login.example.invalid",
                GRANT,
                None,
                false,
                light,
                true,
            )?;
            SetWindowPos(
                p.hwnd,
                None,
                -20000,
                -20000,
                680,
                760,
                SWP_NOACTIVATE | SWP_NOZORDER,
            )?;
            let mut r = RECT::default();
            GetClientRect(p.hwnd, &mut r)?;
            p.status("https://login.example.invalid", "插件授权")?;
            r.top = p.top.get();
            CreateWindowExW(
                WINDOW_EX_STYLE::default(),
                w!("STATIC"),
                w!("本地模拟页   ·   无账号、无网络连接"),
                WS_CHILD | WS_VISIBLE | WINDOW_STYLE(0x201),
                r.left,
                r.top,
                r.right - r.left,
                r.bottom - r.top,
                Some(p.hwnd),
                None,
                None,
                None,
            )?;
            let _ = ShowWindow(p.hwnd, SW_SHOWNOACTIVATE);
            RedrawWindow(
                Some(p.hwnd),
                None,
                None,
                RDW_INVALIDATE | RDW_ALLCHILDREN | RDW_UPDATENOW | RDW_ERASE,
            )
            .ok()?;
            capture(p.hwnd, if light { "after-light" } else { "after-dark" })?;
        }
    }
    Ok(())
}

unsafe fn caption(hwnd: HWND) -> String {
    let mut data = [0u16; 512];
    let len = GetWindowTextW(hwnd, &mut data);
    String::from_utf16_lossy(&data[..len as usize])
}

#[test]
fn origin_notice_theme_and_dpi() -> WinResult<()> {
    unsafe {
        let site = format!(
            "https://{}.{}.{}.{}:65535",
            "w".repeat(63),
            "w".repeat(63),
            "w".repeat(63),
            "w".repeat(61)
        );
        let p = Pane::new(&site, GRANT, None, false, true, true)?;
        assert!(caption(p.hwnd).starts_with("正在连接"));
        p.status(&site, "插件授权")?;
        assert_eq!(caption(p.child(CARD)), format!("{site}\n{GRANT}"));
        for dpi in [96, 120, 144, 192] {
            let w = px(360, dpi);
            let h = px(540, dpi);
            let r = RECT {
                left: -20000,
                top: -20000,
                right: -20000 + w,
                bottom: -20000 + h,
            };
            SendMessageW(
                p.hwnd,
                WM_DPICHANGED,
                Some(WPARAM(dpi as usize * 65537)),
                Some(LPARAM(std::ptr::from_ref(&r) as isize)),
            );
            SendMessageW(
                p.hwnd,
                active::WM_LOGIN_THEME,
                Some(WPARAM(usize::from(dpi == 120))),
                None,
            );
            assert_eq!(p.light(), dpi == 120);
            let mut client = RECT::default();
            GetClientRect(p.hwnd, &mut client)?;
            assert!(
                p.top.get() < client.bottom,
                "{dpi} DPI: {} / {}",
                p.top.get(),
                client.bottom
            );
            let mut card = RECT::default();
            GetWindowRect(p.child(CARD), &mut card)?;
            assert!(card.bottom < r.bottom);
            if dpi == 144 {
                let _ = ShowWindow(p.hwnd, SW_SHOWNOACTIVATE);
                capture(p.hwnd, "narrow-150")?;
            }
        }
    }
    Ok(())
}

#[test]
fn cancellation_and_focus_on_reopen() -> WinResult<()> {
    unsafe {
        for key in [VK_ESCAPE, VK_RETURN, VK_SPACE] {
            let p = Pane::new(
                "https://login.example.invalid",
                GRANT,
                None,
                false,
                true,
                true,
            )?;
            let btn = p.child(CANCEL_BTN);
            assert_eq!(caption(btn), "取消  Esc");
            assert_ne!(GetWindowLongPtrW(btn, GWL_STYLE) & WS_TABSTOP.0 as isize, 0);
            let _ = SetFocus(Some(btn));
            SendMessageW(
                p.hwnd,
                WM_ACTIVATE,
                Some(WPARAM(WA_INACTIVE as usize)),
                None,
            );
            assert!(p.focus_cancel.get());
            let _ = SetFocus(Some(p.hwnd));
            p.restore_focus();
            assert_eq!(GetFocus(), btn);
            let mut msg = MSG {
                hwnd: btn,
                message: WM_KEYDOWN,
                wParam: WPARAM(key.0 as usize),
                ..Default::default()
            };
            if key == VK_SPACE {
                SendMessageW(btn, BM_CLICK, None, None);
            } else {
                assert!(p.input(&msg));
            }
            assert!(PeekMessageW(&mut msg, Some(p.hwnd), WM_CLOSE, WM_CLOSE, PM_REMOVE).as_bool());
            DispatchMessageW(&msg);
            assert!(!IsWindow(Some(p.hwnd)).as_bool());
        }
    }
    Ok(())
}

unsafe fn capture(hwnd: HWND, name: &str) -> WinResult<()> {
    let Some(folder) = std::env::var_os("CODA_LOGIN_UI") else {
        return Ok(());
    };
    let mut area = RECT::default();
    GetWindowRect(hwnd, &mut area)?;
    let (w, h) = (area.right - area.left, area.bottom - area.top);
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w,
            biHeight: -h,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut pixels = std::ptr::null_mut();
    let bitmap = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut pixels, None, 0)?;
    let dc = CreateCompatibleDC(None);
    let old = SelectObject(dc, bitmap.into());
    PrintWindow(hwnd, dc, 0).ok()?;
    let _ = GdiFlush();
    let size = w * h * 4;
    let mut bytes = b"BM".to_vec();
    for value in [
        54 + size,
        0,
        54,
        40,
        w,
        -h,
        (32 << 16) | 1,
        0,
        size,
        0,
        0,
        0,
        0,
    ] {
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    bytes.extend_from_slice(std::slice::from_raw_parts(
        pixels.cast::<u8>(),
        size as usize,
    ));
    SelectObject(dc, old);
    let _ = DeleteObject(bitmap.into());
    let _ = DeleteDC(dc);
    std::fs::write(
        std::path::Path::new(&folder).join(format!("{name}.bmp")),
        bytes,
    )?;
    Ok(())
}

#[test]
fn retry_stays_in_the_panel_until_user_action() -> WinResult<()> {
    use crate::{
        model::{Action, Model, Page},
        online::Plugin,
        shell::Cmd,
        signin::Method,
        view::Scene,
    };
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        let result = (|| -> WinResult<()> {
            let host = Pane::new(
                "https://login.example.invalid",
                GRANT,
                None,
                false,
                true,
                true,
            )?;
            let mut m = Model::new();
            m.page = Page::Sources;
            m.online.ready = true;
            m.online.plugins.push(Plugin {
                id: "offline".into(),
                name: "示例插件".into(),
                installed: true,
                enabled: true,
                can_login: true,
                methods: vec![Method::Web],
                entry: "https://login.example.invalid/start".into(),
                ..Default::default()
            });
            m.command(Cmd::Auth(0));
            m.tick(0.3);
            let mut scene = Scene::new(host.hwnd, 1300, 840, 96)?;
            for light in [true, false] {
                m.light = light;
                m.online.sign_in.as_mut().unwrap().error =
                    Some("加载授权页失败，请检查网络后重试".into());
                let path = std::env::var_os("CODA_LOGIN_UI").map(|dir| {
                    std::path::PathBuf::from(dir).join(if light {
                        "retry-light.bmp"
                    } else {
                        "retry-dark.bmp"
                    })
                });
                scene.frame(&mut m, path.as_deref())?;
                let retry = Action::Do(Cmd::LoginMethod(Some(0)));
                let (r, _) = m
                    .hotspots
                    .iter()
                    .find(|(_, a)| *a == retry)
                    .expect("应保留手动重试按钮");
                assert_eq!(
                    m.hit((r.left + r.right) * 0.5, (r.top + r.bottom) * 0.5),
                    Some(retry)
                );
                assert!(!m.online.sign_in.as_ref().unwrap().busy);
                assert!(m.shell.pending.is_none());
            }
            Ok(())
        })();
        CoUninitialize();
        result
    }
}
