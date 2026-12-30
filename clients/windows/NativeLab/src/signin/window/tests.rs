// 使用虚构资料验证隐藏登录窗口的控件、键盘操作、缩放与深浅色绘制。
use super::*;
use windows::Win32::UI::Controls::{EM_CANUNDO, EM_GETPASSWORDCHAR};

#[test]
fn direct_methods_do_not_create_a_form_or_submit_input() {
    let manual = ManualOptions::default();
    let route = |m: Method| choose("demo", "", "", &[m], &manual, false, || true, |_| panic!());
    assert!(matches!(route(Method::Local), Ok(Choice::Local)));
    assert!(matches!(route(Method::Web), Ok(Choice::Web)));
    assert!(
        matches!(route(Method::Qr("test".into(), "".into())), Ok(Choice::Qr(s)) if s == "test")
    );
    assert!(matches!(
        choose(
            "demo",
            "",
            "",
            &[Method::Sms],
            &manual,
            true,
            || false,
            |_| panic!()
        ),
        Err(CLOSED)
    ));
    assert!(choose(
        "demo",
        "",
        "",
        &[Method::Sms, Method::Manual],
        &manual,
        false,
        || true,
        |_| panic!()
    )
    .is_err());
}

#[test]
fn hidden_signin_controls_are_masked_and_cleared() -> WinResult<()> {
    unsafe {
        let manual = ManualOptions {
            web_url: "https://auth.example.invalid/login".into(),
            web_host: "auth.example.invalid".into(),
            hint: "可先在官方登录页获取凭据。".into(),
            token_label: "测试授权凭据".into(),
            ..Default::default()
        };
        for m in [Method::Sms, Method::Password, Method::Manual] {
            let f = Form::new("测试插件", "demo", std::slice::from_ref(&m), &manual, false)?;
            assert!(!IsWindowVisible(f.hwnd).as_bool());
            assert!(f.view.chrome.borrow().is_some());
            assert!(!f.field(CLOSE_BTN).is_invalid());
            assert_eq!(!f.field(OPEN_WEB).is_invalid(), m == Method::Manual);
            let tip = f.view.tooltip.get();
            assert!(IsWindow(Some(tip)).as_bool());
            assert_eq!(
                SendMessageW(
                    tip,
                    windows::Win32::UI::Controls::TTM_GETTOOLCOUNT,
                    None,
                    None
                )
                .0,
                1
            );
            let secret = f.field(SECRET);
            assert_ne!(GetWindowLongW(secret, GWL_STYLE) & ES_PASSWORD, 0);
            assert_ne!(SendMessageW(secret, EM_GETPASSWORDCHAR, None, None).0, 0);
            assert_eq!(f.field(ACCOUNT).is_invalid(), m == Method::Manual);
            assert_eq!(!f.field(COUNTRY).is_invalid(), m == Method::Password);
            assert_eq!(!f.field(SEND).is_invalid(), m == Method::Sms);
            assert_eq!(!f.field(PASTE).is_invalid(), m == Method::Manual);
            assert!(f.input(&m, false, &TwoFactorState::default()).is_none());
            assert_ne!(f.view.invalid.get(), 0);
            if m != Method::Manual {
                set(f.field(ACCOUNT), "13800000000");
            }
            set(secret, "1234");
            assert_eq!(f.view.invalid.get(), 0);
            if m != Method::Manual {
                assert_eq!(
                    GetNextDlgTabItem(f.hwnd, Some(f.field(ACCOUNT)), false)?,
                    secret
                );
                assert_eq!(
                    GetNextDlgTabItem(f.hwnd, Some(secret), true)?,
                    f.field(ACCOUNT)
                );
            }
            if m == Method::Sms {
                assert!(f.input(&m, true, &TwoFactorState::default()).unwrap().secret.is_empty());
            }
            let input = f.input(&m, false, &TwoFactorState::default()).unwrap();
            assert_eq!(input.secret, "1234");
            assert_eq!(input.country, "86");
            f.clear();
            assert!(text(secret).is_empty());
            assert_eq!(SendMessageW(secret, EM_CANUNDO, None, None).0, 0);
            f.busy(true, false);
            assert!(!IsWindowEnabled(secret).as_bool());
            assert!(IsWindowEnabled(f.field(CANCEL)).as_bool());
            f.busy(false, false);
            assert!(IsWindowEnabled(secret).as_bool());
            assert_eq!(f.key(VK_ESCAPE), Some(CANCEL));
            SendMessageW(f.hwnd, WM_CLOSE, None, None);
            assert_eq!(f.action().unwrap(), CANCEL);
        }
    }
    Ok(())
}

#[test]
fn native_list_keeps_accounts_scrollable_and_requires_confirmation() -> WinResult<()> {
    unsafe {
        let methods: Vec<_> = (0..32)
            .map(|i| Method::Account(i, format!("模拟账号 {i}")))
            .collect();
        let f = Form::new("测试插件", "demo", &methods, &ManualOptions::default(), true)?;
        assert!(f.field(SECRET).is_invalid());
        let list = f.field(LIST);
        assert_eq!(SendMessageW(list, LB_GETCOUNT, None, None).0, 32);
        assert_eq!(SendMessageW(list, LB_GETCURSEL, None, None).0, 0);
        SendMessageW(list, LB_SETCURSEL, Some(WPARAM(29)), None);
        assert_eq!(SendMessageW(list, LB_GETCURSEL, None, None).0, 29);
        assert_eq!(f.view.action.get(), 0);
        SendMessageW(f.field(SUBMIT), BM_CLICK, None, None);
        assert_eq!(f.action().unwrap(), SUBMIT);
        let empty = ManualOptions::default();
        assert!(f.view.layout.height > Layout::new(&methods[0], 1, &empty).height);
        assert!(
            Layout::new(&Method::Manual, 1, &empty).height
                < Layout::new(&Method::Password, 1, &empty).height
        );
    }
    Ok(())
}

#[test]
fn dpi_changes_keep_native_edit_inside_its_border() -> WinResult<()> {
    unsafe {
        let f = Form::new(
            "测试插件",
            "demo",
            &[Method::Password],
            &ManualOptions::default(),
            true,
        )?;
        set(f.field(SECRET), "隐藏字符");
        let work = work_area()?.0;
        for dpi in [96, 120, 144, 168, 192] {
            f.view.resize(f.hwnd, dpi, work, true)?;
            assert!(
                f.view.chrome.borrow().is_some(),
                "DPI={dpi} 变更时必须先释放旧 DirectComposition 目标并重建成功"
            );
            let off = px(f.view.inset(), dpi);
            for c in f.view.layout.controls.iter().filter(|c| c.edit()) {
                let mut r = RECT::default();
                GetWindowRect(f.field(c.id), &mut r)?;
                let mut pt = POINT {
                    x: r.left,
                    y: r.top,
                };
                ScreenToClient(f.hwnd, &mut pt).ok()?;
                let [x, y, w, h] = c.area.map(|v| px(v, dpi));
                let (x, y) = (x + off, y + off);
                assert!(pt.x > x && pt.x + r.right - r.left < x + w);
                assert!(pt.y > y && pt.y + r.bottom - r.top < y + h);
            }
            assert_eq!(text(f.field(SECRET)), "隐藏字符");
        }
    }
    Ok(())
}

#[test]
fn signin_form_has_no_cross_thread_owner_and_supports_unframed_fallback() -> WinResult<()> {
    unsafe {
        let framed = Form::new(
            "测试插件",
            "demo",
            &[Method::Manual],
            &ManualOptions::default(),
            false,
        )?;
        assert!(GetWindow(framed.hwnd, GW_OWNER).is_err());

        let fallback = Form::create(
            "测试插件",
            "demo",
            &[Method::Manual],
            &ManualOptions::default(),
            false,
            false,
        )?;
        assert!(!fallback.view.framed.get());
        assert!(fallback.view.chrome.borrow().is_none());
        assert_eq!(fallback.view.inset(), 0);
        assert_eq!(
            GetWindowLongPtrW(fallback.hwnd, GWL_EXSTYLE) & WS_EX_NOREDIRECTIONBITMAP.0 as isize,
            0
        );
    }
    Ok(())
}

#[test]
fn framed_signin_paints_buttons_and_descriptions_immediately_in_dark_and_light() -> WinResult<()> {
    unsafe {
        let manual = ManualOptions {
            web_url: "https://music.apple.com/cn/login".into(),
            web_host: "music.apple.com".into(),
            hint: "当前插件尚未配置 MusicKit 授权。可以继续使用公开内容，或导入已有的有效凭据。".into(),
            token_label: "Apple Music 授权凭据".into(),
            ..Default::default()
        };
        let expected_ids = [CLOSE_BTN, OPEN_WEB, LABEL + 2, PASTE, NOTICE, CANCEL, SUBMIT];
        for light in [false, true] {
            let f = Form::new(
                "Apple Music",
                "来源  itunes\n插件  itunes",
                &[Method::Manual],
                &manual,
                light,
            )?;
            let _ = SetWindowPos(
                f.hwnd,
                None,
                -20000,
                -20000,
                0,
                0,
                SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
            );
            let _ = ShowWindow(f.hwnd, SW_SHOWNOACTIVATE);
            f.view.repaint_chrome(f.hwnd);
            f.view.redraw_children(f.hwnd);
            let drawn = f.view.drawn.borrow();
            for id in expected_ids {
                let hit = drawn.iter().find(|&&(cid, ok, w, h)| cid == id && ok && w > 0 && h > 0);
                assert!(
                    hit.is_some(),
                    "light={light} 首帧显隐后控件 id={id} 必须在无悬停时完成 WM_DRAWITEM 绘制，实际={drawn:?}"
                );
            }
            // 验证深浅主题下提示文案与按钮的离屏绘制结果均含有效非背景前景像素。
            let bg_r = ((f.view.canvas.bg >> 16) & 0xff) as i32;
            let bg_g = ((f.view.canvas.bg >> 8) & 0xff) as i32;
            let bg_b = (f.view.canvas.bg & 0xff) as i32;
            for id in [LABEL + 2, NOTICE, CANCEL, SUBMIT, PASTE, OPEN_WEB] {
                let child = f.field(id);
                let mut rc = RECT::default();
                GetClientRect(child, &mut rc)?;
                let (w, h) = (rc.right.max(1), rc.bottom.max(1));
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
                let mut bits = std::ptr::null_mut();
                let bmp = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0)?;
                let dc = CreateCompatibleDC(None);
                let old = SelectObject(dc, bmp.into());
                let item = DRAWITEMSTRUCT {
                    CtlID: id as u32,
                    hwndItem: child,
                    hDC: dc,
                    rcItem: rc,
                    ..Default::default()
                };
                f.view.draw_item(&item)?;
                let _ = GdiFlush();
                let slice = std::slice::from_raw_parts(bits.cast::<u8>(), (w * h * 4) as usize);
                let contrasted = slice.as_chunks::<4>().0.iter().filter(|px| {
                    let db = (px[0] as i32 - bg_b).abs();
                    let dg = (px[1] as i32 - bg_g).abs();
                    let dr = (px[2] as i32 - bg_r).abs();
                    dr + dg + db >= 40
                }).count();
                SelectObject(dc, old);
                let _ = DeleteObject(bmp.into());
                let _ = DeleteDC(dc);
                assert!(
                    contrasted >= 24,
                    "light={light} 控件 id={id} 绘制缺少高对比度前景像素 (contrasted={contrasted})"
                );
            }
        }
    }
    Ok(())
}

#[test]
fn manual_warning_survives_validation_and_cancel_at_each_scale() -> WinResult<()> {
    let options = ManualOptions {
        web_url: "https://music.apple.com/cn/login".into(),
        web_host: "music.apple.com".into(),
        hint: format!("{}请勿输入 Apple 账号密码。", "测试说明。".repeat(26)),
        token_label: "Apple Music 网页凭据（media-user-token）".into(),
        ..Default::default()
    }.with_website_notice();
    unsafe {
        for light in [false, true] {
            let f = Form::new("Apple Music", "来源  itunes\n插件  itunes", &[Method::Manual], &options, light)?;
            let capture_enabled = std::env::var_os("CODA_SIGNIN_CAPTURE").is_some();
            if capture_enabled {
                let ex = WS_EX_NOACTIVATE | WS_EX_LAYERED | WS_EX_TOOLWINDOW;
                SetWindowLongW(f.hwnd, GWL_EXSTYLE, ex.0 as i32);
                SetLayeredWindowAttributes(f.hwnd, COLORREF(0), 0, LWA_ALPHA)?;
            }
            for dpi in [96, 120, 144, 168, 192] {
                f.view.resize(f.hwnd, dpi, work_area()?.0, true)?;
                if capture_enabled {
                    let _ = ShowWindow(f.hwnd, SW_SHOWNOACTIVATE);
                }
                let warning = f.field(PASSWORD_WARNING);
                let bounds = |id| -> WinResult<RECT> {
                    let mut r = RECT::default();
                    GetWindowRect(f.field(id), &mut r)?;
                    Ok(r)
                };
                let r = bounds(PASSWORD_WARNING)?;
                assert!(r.top >= bounds(NOTICE)?.bottom && r.bottom < bounds(SUBMIT)?.top);
                assert!(r.bottom - r.top >= px(18, dpi));
                assert_eq!(text(warning), "请勿输入 Apple 账号密码。");
                let theme = if light { "light" } else { "dark" };
                capture(&f, &format!("manual-{theme}-{dpi}"))?;
                SendMessageW(f.field(SUBMIT), BM_CLICK, None, None);
                assert_eq!(f.action().unwrap(), SUBMIT);
                assert!(f.input(&Method::Manual, false, &TwoFactorState::default()).is_none());
                assert_eq!(text(warning), options.password_warning);
                capture(&f, &format!("invalid-{theme}-{dpi}"))?;
                set(f.field(SECRET), "synthetic");
                assert!(f.input(&Method::Manual, false, &TwoFactorState::default()).is_some());
                f.clear();
                f.busy(true, false);
                f.status("正在验证…", 0);
                assert_eq!(text(warning), options.password_warning);
                SendMessageW(f.field(CANCEL), BM_CLICK, None, None);
                assert_eq!(f.action().unwrap(), CANCEL);
                f.busy(false, false);
                f.status(&options.hint, 0);
                assert_eq!(f.key(VK_ESCAPE), Some(CANCEL));
            }
        }
    }
    Ok(())
}

unsafe fn capture(f: &Form, name: &str) -> WinResult<()> {
    let Some(folder) = std::env::var_os("CODA_SIGNIN_CAPTURE") else {
        return Ok(());
    };
    let mut area = RECT::default();
    GetClientRect(f.hwnd, &mut area)?;
    let (w, h) = (area.right, area.bottom);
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
    f.view.draw_body(f.hwnd, dc)?;
    for control in &f.view.layout.controls {
        let child = f.field(control.id);
        let mut at = POINT::default();
        ClientToScreen(child, &mut at).ok()?;
        ScreenToClient(f.hwnd, &mut at).ok()?;
        let state = SaveDC(dc);
        SetViewportOrgEx(dc, at.x, at.y, None).ok()?;
        let mut rc = RECT::default();
        GetClientRect(child, &mut rc)?;
        IntersectClipRect(dc, 0, 0, rc.right, rc.bottom);
        SendMessageW(
            child,
            WM_PRINTCLIENT,
            Some(WPARAM(dc.0 as usize)),
            Some(LPARAM((PRF_CLIENT | PRF_ERASEBKGND) as isize)),
        );
        RestoreDC(dc, state).ok()?;
    }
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
#[ignore = "仅在本机显式指定输出目录后抓取隐藏窗口的模拟资料"]
fn capture_demo_login_forms() -> WinResult<()> {
    if std::env::var_os("CODA_SIGNIN_CAPTURE").is_none() {
        return Ok(());
    }
    unsafe {
        for (name, methods, light, dpi) in [
            ("sms", vec![Method::Sms], false, 96),
            ("password", vec![Method::Password], true, 144),
            ("manual", vec![Method::Manual], false, 120),
            (
                "list",
                vec![
                    Method::Account(0, "春晓  ·  尾号 0011".into()),
                    Method::Account(1, "秋水  ·  尾号 0022".into()),
                ],
                true,
                96,
            ),
        ] {
            let f = Form::new(
                "示例音乐",
                "来源  demo\n插件  demo.example",
                &methods,
                &ManualOptions::default(),
                light,
            )?;
            f.view.resize(f.hwnd, dpi, work_area()?.0, true)?;
            // EDIT 对隐藏祖先不响应打印。将测试窗口透明度固定为零，且禁止激活。
            let ex = WS_EX_NOACTIVATE | WS_EX_LAYERED | WS_EX_TOOLWINDOW;
            SetWindowLongW(f.hwnd, GWL_EXSTYLE, ex.0 as i32);
            SetLayeredWindowAttributes(f.hwnd, COLORREF(0), 0, LWA_ALPHA)?;
            let _ = ShowWindow(f.hwnd, SW_SHOWNOACTIVATE);
            if !f.field(ACCOUNT).is_invalid() {
                set(f.field(ACCOUNT), "13800000000");
                set(f.field(SECRET), "123456");
            }
            capture(&f, name)?;
            if name == "sms" {
                f.clear();
                set(f.field(ACCOUNT), "123");
                assert!(f.input(&Method::Sms, true, &TwoFactorState::default()).is_none());
                capture(&f, "invalid")?;
            }
        }
    }
    Ok(())
}

#[test]
fn password_dialog_switches_in_place_for_email_and_two_factor() -> WinResult<()> {
    unsafe {
        let f = Form::new(
            "通用测试插件",
            "来源  demo\n插件  demo",
            &[Method::Password],
            &ManualOptions::default(),
            false,
        )?;
        set(f.field(ACCOUNT), "listener@example.test");
        set(f.field(COUNTRY), "");
        set(f.field(SECRET), "pass-1234");
        let step1 = f.input(&Method::Password, false, &TwoFactorState::default()).unwrap();
        assert_eq!(step1.account, "listener@example.test");
        assert!(step1.pending_token.is_empty());

        let mut tf = TwoFactorState::default();
        tf.enter(
            "pending-tok-9".into(),
            step1.account.clone(),
            step1.country.clone(),
            "请输入 6 位验证码".into(),
        );
        f.apply_two_factor_ui(true, "", false);
        assert!(!IsWindowEnabled(f.field(ACCOUNT)).as_bool());
        assert!(!IsWindowEnabled(f.field(COUNTRY)).as_bool());
        assert_eq!(SendMessageW(f.field(SECRET), EM_GETPASSWORDCHAR, None, None).0, 0);
        assert_eq!(text(f.field(LABEL + 2)), crate::signin::TWO_FACTOR_CODE_LABEL);
        assert_eq!(text(f.field(NOTICE)), crate::signin::TWO_FACTOR_DEFAULT_PROMPT);
        assert_eq!(text(f.field(SUBMIT)), "验证并登录");

        // 非法长度（3 位 / 9 位）被拦截并标红，合法 4–8 位验证码均通过。
        set(f.field(SECRET), "123");
        assert!(f.input(&Method::Password, false, &tf).is_none());
        assert_eq!(f.view.invalid.get(), SECRET);
        assert_eq!(text(f.field(NOTICE)), crate::signin::TWO_FACTOR_CODE_ERR);

        set(f.field(SECRET), "12345678");
        let step2 = f.input(&Method::Password, false, &tf).unwrap();
        assert_eq!(step2.pending_token, "pending-tok-9");
        assert_eq!(step2.secret, "12345678");

        f.apply_two_factor_ui(false, "挑战已失效", true);
        assert!(IsWindowEnabled(f.field(ACCOUNT)).as_bool());
        assert!(IsWindowEnabled(f.field(COUNTRY)).as_bool());
        assert_ne!(SendMessageW(f.field(SECRET), EM_GETPASSWORDCHAR, None, None).0, 0);
        assert_eq!(text(f.field(SUBMIT)), "登录");
    }
    Ok(())
}

#[test]
fn centered_origin_aligns_to_parent_center_across_dpis_and_clamps_to_work_area() {
    // 模拟主窗口位于屏幕偏右侧以及负坐标副屏场景，覆盖 100%–200% 全 DPI 与高度重排版。
    let work = RECT { left: 0, top: 0, right: 2560, bottom: 1392 };
    let parent = RECT { left: 900, top: 120, right: 2200, bottom: 960 };
    for dpi in [96u32, 120, 144, 168, 192] {
        let w = px(WIDTH + INSET * 2, dpi);
        for extra_h in [0i32, 92] {
            let h = px(380 + extra_h + INSET * 2, dpi);
            let (x, y) = centered_origin(parent, work, w, h);
            assert_eq!(x, parent.left + (parent.right - parent.left - w) / 2, "dpi={dpi}");
            assert_eq!(y, parent.top + (parent.bottom - parent.top - h) / 2, "dpi={dpi}");
            assert!(x >= work.left && x + w <= work.right);
            assert!(y >= work.top && y + h <= work.bottom);
        }
    }

    // 负坐标副屏同样按父窗口几何中心对齐。
    let secondary_work = RECT { left: -1920, top: 0, right: 0, bottom: 1040 };
    let secondary_parent = RECT { left: -1400, top: 80, right: -100, bottom: 920 };
    let (sx, sy) = centered_origin(secondary_parent, secondary_work, 460, 400);
    assert_eq!(sx, -980);
    assert_eq!(sy, 300);

    // 父窗口拖出屏幕边缘时仅钳制回工作区，绝不截断弹窗。
    let off_right = RECT { left: 2100, top: 900, right: 3400, bottom: 1740 };
    let (cx, cy) = centered_origin(off_right, work, 520, 480);
    assert_eq!(cx, work.right - 520);
    assert_eq!(cy, work.bottom - 480);

    let off_left = RECT { left: -900, top: -600, right: 200, bottom: 100 };
    let (lx, ly) = centered_origin(off_left, work, 520, 480);
    assert_eq!(lx, work.left);
    assert_eq!(ly, work.top);
}
