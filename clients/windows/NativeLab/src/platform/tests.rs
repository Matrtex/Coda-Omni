// 验证高缩放下原生编辑框位置、选区与窗口重建。
use super::*;
#[test]
fn search_field_stays_inside_capsule_across_mixed_dpi() {
    for dpi in [96, 120, 144, 168, 192] {
        for inset in [0, (10. * dpi as f32 / 96.).round() as i32] {
            let scale = dpi as f32 / 96.;
            let width = (1280. * scale) as i32 + inset * 2;
            let [x, y, w, h] = search_geometry(width, dpi, inset);
            let r = crate::wall::hub::search_input_rect(1280.);
            assert!(((x - inset) as f32 - r.left * scale).abs() <= 0.51);
            assert!(((x + w - inset) as f32 - r.right * scale).abs() <= 1.01);
            assert!(
                (y - inset) as f32 >= r.top * scale && ((y + h - inset) as f32) <= r.bottom * scale
            );
        }
    }
}

#[test]
#[ignore = "在隐藏的无重定向窗口内验证系统编辑控件"]
fn search_edit_preserves_utf16_selection_on_resize() -> Result<()> {
    use windows::Win32::UI::Controls::EM_GETSEL;
    unsafe {
        let instance: HINSTANCE = GetModuleHandleW(None)?.into();
        let name = w!("CodaOmni.SearchEditTest");
        let wc = WNDCLASSW {
            hInstance: instance,
            lpszClassName: name,
            lpfnWndProc: Some(procedure),
            ..Default::default()
        };
        assert_ne!(RegisterClassW(&wc), 0);
        CUSTOM.set(true);
        let hwnd = CreateWindowExW(
            WS_EX_NOREDIRECTIONBITMAP,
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
        let mut host = Host::new(hwnd);
        let mut model = Model::new();
        model.page = model::Page::Wall;
        model.shell.edit = Some(Edit::Search);
        host.field(Edit::Search, &model)?;
        let edit = host.field.as_ref().unwrap().hwnd;
        assert_ne!(
            GetWindowLongPtrW(edit, GWL_EXSTYLE) & WS_EX_LAYERED.0 as isize,
            0
        );
        SetWindowTextW(edit, w!("曲目🎧搜索"))?;
        assert!(host.sync_search(&mut model));
        assert_eq!(model.mosaic.draft_empty, Some(false));
        SendMessageW(edit, EM_SETSEL, Some(WPARAM(2)), Some(LPARAM(4)));
        let mut media = Model::fixture();
        let mut msg = MSG {
            hwnd: edit,
            message: WM_KEYDOWN,
            wParam: WPARAM(VK_MEDIA_PLAY_PAUSE.0 as usize),
            ..Default::default()
        };
        let before = media.playing();
        assert!(media_key(&msg, &mut media));
        assert_ne!(media.playing(), before);
        msg.lParam = LPARAM(1 << 30);
        assert!(media_key(&msg, &mut media));
        assert_ne!(media.playing(), before);
        msg.lParam = LPARAM(0);
        msg.wParam = WPARAM(VK_SPACE.0 as usize);
        assert!(!media_key(&msg, &mut media));
        assert_eq!(SendMessageW(edit, EM_GETSEL, None, None).0, 2 | (4 << 16));
        SetWindowPos(hwnd, None, 0, 0, 1720, 960, SWP_NOZORDER | SWP_NOACTIVATE)?;
        assert!(host.sync_search(&mut model));
        assert_eq!(SendMessageW(edit, EM_GETSEL, None, None).0, 2 | (4 << 16));
        let mut rect = RECT::default();
        GetWindowRect(edit, &mut rect)?;
        let mut pos = POINT {
            x: rect.left,
            y: rect.top,
        };
        assert!(ScreenToClient(hwnd, &mut pos).as_bool());
        assert_eq!(
            [pos.x, pos.y, rect.right - rect.left, rect.bottom - rect.top],
            host.field.as_ref().unwrap().geometry
        );
        assert_eq!(GetWindowTextLengthW(edit), 6);
        SetWindowTextW(edit, w!(""))?;
        assert!(host.sync_search(&mut model));
        assert_eq!(model.mosaic.draft_empty, Some(true));
        assert!(host.field.as_ref().unwrap().transparent);
        let pill = crate::paint::rect(414., 28., 520., 40.);
        model.register(pill, Action::Do(Cmd::Input(Edit::Search)));
        let scale = GetDpiForWindow(hwnd) as f32 / 96.;
        let xy = |v: f32| ((v * scale).round() as i32 + margin(hwnd)) as isize;
        assert!(host.editing(
            &MSG {
                hwnd,
                message: WM_LBUTTONDOWN,
                lParam: LPARAM(xy(416.) | (xy(43.) << 16)),
                ..Default::default()
            },
            &mut model
        ));
        assert_eq!(host.field.as_ref().unwrap().hwnd, edit);
        model.navigate(model::Page::Home);
        assert!(host.sync_search(&mut model));
        assert!(host.field.is_none() && model.shell.edit.is_none());
        drop(host);
        DestroyWindow(hwnd)?;
        UnregisterClassW(name, Some(instance))?;
        CUSTOM.set(false);
    }
    Ok(())
}
