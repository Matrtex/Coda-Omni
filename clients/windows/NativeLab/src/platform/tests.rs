// 验证高缩放下原生编辑框位置、选区与窗口重建。
use super::*;

#[test]
fn dialog_text_stays_centered_inside_the_pill_at_mixed_dpi() {
    for dpi in [72, 82, 86, 96, 106, 120, 144, 168, 192] {
        let scale = dpi as f32 / 96.;
        for inset in [0, (10. * scale).round() as i32] {
            let client = RECT {
                right: (1281. * scale) as i32 + 2 * inset,
                bottom: (821. * scale) as i32 + 2 * inset,
                ..Default::default()
            };
            let [x, y, w, h] = field_geometry(Edit::Create, client, dpi, inset);
            assert!((2 * x + w - client.right).abs() <= 1);
            assert!((2 * y + h - client.bottom).abs() <= 1);
            assert!((w as f32 - 410. * scale).abs() <= 1.);
            assert!((h as f32 - 24. * scale).abs() <= 1.);
        }
    }
}

#[test]
#[ignore = "在隐藏窗口验证歌单原生输入框、焦点和中英文选区"]
fn playlist_edit_survives_theme_changes_and_submits_only_on_enter() -> Result<()> {
    use windows::Win32::UI::{Controls::EM_GETSEL, Input::Ime::*};
    unsafe {
        let instance: HINSTANCE = GetModuleHandleW(None)?.into();
        let name = w!("CodaOmni.PlaylistEditTest");
        CUSTOM.set(true);
        let hwnd = window_loop::create_window(instance, name, Some(procedure), false)?;
        let mut host = Host::new(hwnd);
        let mut m = Model::new();
        for key in [VK_ESCAPE, VK_RETURN] {
            host.field(Edit::Create, &m)?;
            m.shell.edit = Some(Edit::Create);
            host.sync_field(&mut m);
            let edit = host.field.as_ref().unwrap().hwnd;
            assert_eq!(
                GetWindowLongPtrW(edit, GWL_EXSTYLE) & WS_EX_CLIENTEDGE.0 as isize,
                0
            );
            assert_eq!(GetWindowLongPtrW(edit, GWL_STYLE) & WS_BORDER.0 as isize, 0);
            assert_eq!(GetFocus(), edit);
            assert!(m.shell.edit_focused);
            for ch in "夜曲🎧 Live".encode_utf16() {
                SendMessageW(edit, WM_CHAR, Some(WPARAM(ch as usize)), None);
            }
            SendMessageW(edit, EM_SETSEL, Some(WPARAM(2)), Some(LPARAM(4)));
            let imc = ImmGetContext(edit);
            assert!(!imc.is_invalid());
            let _ = ImmReleaseContext(edit, imc);
            for light in [false, true, false, true] {
                m.click(Action::Theme);
                assert!(host.sync_field(&mut m));
                assert!(!host.sync_field(&mut m));
                assert_eq!(FIELD_LIGHT.get(), light);
                assert_eq!(host.field.as_ref().unwrap().hwnd, edit);
                assert_eq!(SendMessageW(edit, EM_GETSEL, None, None).0, 2 | (4 << 16));
                let current = ImmGetContext(edit);
                assert_eq!(current, imc);
                let _ = ImmReleaseContext(edit, current);
            }
            let _ = SetFocus(None);
            assert!(host.sync_field(&mut m) && !m.shell.edit_focused);
            let mut client = RECT::default();
            GetClientRect(hwnd, &mut client)?;
            let x = client.right / 2 - 212 * GetDpiForWindow(hwnd) as i32 / 96;
            let y = client.bottom / 2;
            assert!(host.editing(
                &MSG {
                    hwnd,
                    message: WM_LBUTTONDOWN,
                    lParam: LPARAM((x | (y << 16)) as isize),
                    ..Default::default()
                },
                &mut m
            ));
            assert!(host.sync_field(&mut m) && m.shell.edit_focused);
            assert!(host.editing(
                &MSG {
                    hwnd: edit,
                    message: WM_KEYDOWN,
                    wParam: WPARAM(key.0 as usize),
                    ..Default::default()
                },
                &mut m
            ));
            assert!(host.field.is_none() && m.shell.edit.is_none());
            assert_eq!(m.media.playlists.len(), usize::from(key == VK_RETURN));
        }
        assert_eq!(m.media.playlists[0].name, "夜曲🎧 Live");
        drop(host);
        DestroyWindow(hwnd)?;
        UnregisterClassW(name, Some(instance))?;
        CUSTOM.set(false);
    }
    Ok(())
}

#[test]
fn search_field_stays_inside_capsule_across_mixed_dpi() {
    for dpi in [72, 82, 86, 96, 106, 120, 144, 168, 192] {
        for inset in [0, (10. * dpi as f32 / 96.).round() as i32] {
            let scale = dpi as f32 / 96.;
            let width = (1280. * scale) as i32 + inset * 2;
            let [x, y, w, h] = search_geometry(width, dpi, inset);
            let r = crate::wall::hub::search_input_rect((width - inset * 2) as f32 / scale);
            assert!(((x - inset) as f32 - r.left * scale).abs() <= 0.51);
            assert!(((x + w - inset) as f32 - r.right * scale).abs() <= 0.51);
            assert!(
                (y - inset) as f32 >= r.top * scale && ((y + h - inset) as f32) <= r.bottom * scale
            );
        }
    }
}

#[test]
fn search_dropdown_consumes_padding_selection_and_outside_clicks() -> Result<()> {
    unsafe {
        let hwnd = CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            w!("STATIC"),
            w!("Search"),
            WS_OVERLAPPEDWINDOW,
            0,
            0,
            1280,
            820,
            None,
            None,
            None,
            None,
        )?;
        let mut host = Host::new(hwnd);
        let mut m = Model::new();
        m.page = model::Page::Wall;
        m.shell.prefs.search_history = vec!["晴天".into()];
        m.online.hot_words = vec!["动漫".into()];
        let pill = crate::wall::hub::search_pill_rect(1280.);
        let x = pill.left + 60.;
        for outside in [true, false] {
            host.field(Edit::Search, &m)?;
            m.shell.edit = Some(Edit::Search);
            let panel = m.layout_search_suggestions(pill).unwrap();
            assert!(host.handle_search_click(x, panel.top + 2., &mut m));
            assert!(host.field.is_some() && m.shell.query.is_empty());
            if outside {
                let edit = host.field.as_ref().unwrap().hwnd;
                let mut msg = MSG {
                    hwnd: edit,
                    message: WM_KEYDOWN,
                    wParam: WPARAM(VK_ESCAPE.0 as usize),
                    ..Default::default()
                };
                assert!(host.editing(&msg, &mut m));
                host.sync_field(&mut m);
                assert!(m.layout_search_suggestions(pill).is_none());
                msg.message = WM_LBUTTONDOWN;
                assert!(!host.editing(&msg, &mut m));
                assert!(m.layout_search_suggestions(pill).is_some());
                m.register(crate::paint::rect(280., 92., 90., 26.), Action::Wall);
                assert!(host.handle_search_click(300., 105., &mut m));
                assert_eq!(m.page, model::Page::Wall);
                assert!(m.shell.query.is_empty());
            } else {
                assert!(host.handle_search_click(x, panel.top + 17., &mut m));
                assert_eq!(m.shell.query, "晴天");
                assert_eq!(m.page, model::Page::Search);
            }
            assert!(host.field.is_none() && m.shell.edit.is_none());
            assert!(!m.mosaic.suggest.visible());
        }
        drop(host);
        DestroyWindow(hwnd)?;
    }
    Ok(())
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
        assert!(host.sync_field(&mut model));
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
        assert!(host.sync_field(&mut model));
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
        assert!(host.sync_field(&mut model));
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
        assert!(host.sync_field(&mut model));
        assert!(host.field.is_none() && model.shell.edit.is_none());
        drop(host);
        DestroyWindow(hwnd)?;
        UnregisterClassW(name, Some(instance))?;
        CUSTOM.set(false);
    }
    Ok(())
}


#[test]
#[ignore = "在隐藏窗口核对新建歌单和洛雪地址共用的原生输入框及对话框底板"]
fn shared_input_dialogs() -> Result<()> {
    unsafe {
        let instance: HINSTANCE = GetModuleHandleW(None)?.into();
        let name = w!("CodaOmni.SharedDialogTest");
        CUSTOM.set(true);
        let hwnd = window_loop::create_window(instance, name, Some(procedure), false)?;
        let mut host = Host::new(hwnd);
        let mut m = Model::new();
        let mut scene = crate::view::Scene::new(hwnd, 1300, 840, 96)?;
        for (kind, label) in [(Edit::Create, "playlist"), (Edit::LxUrl, "lx-url")] {
            host.field(kind, &m)?;
            m.shell.edit = Some(kind);
            for (light, theme) in [(true, "light"), (false, "dark")] {
                m.light = light;
                host.sync_field(&mut m);
                assert!(m.shell.edit_focused);
                assert_eq!(host.field.as_ref().unwrap().kind, kind);
                let file = std::env::var_os("CODA_QA_FRAMES")
                    .map(|p| std::path::PathBuf::from(p).join(format!("{label}-{theme}.bmp")));
                scene.frame(&mut m, file.as_deref())?;
            }
        }
        drop(scene);
        drop(host);
        DestroyWindow(hwnd)?;
        UnregisterClassW(name, Some(instance))?;
        CUSTOM.set(false);
    }
    Ok(())
}

#[test]
fn inline_comment_edit_uses_ime_and_preserves_draft_on_failed_send() -> Result<()> {
    use windows::Win32::UI::Input::Ime::*;
    unsafe {
        let instance: HINSTANCE = GetModuleHandleW(None)?.into();
        let name = w!("CodaOmni.InlineCommentTest");
        let hwnd = window_loop::create_window(instance, name, Some(procedure), false)?;
        let mut host = Host::new(hwnd);
        let mut m = Model::fixture();
        m.stage.set_open(true);
        m.shell.panel = Some(Panel::Comments);
        m.online.composer.writable = true;
        let id = m.index();
        let mut song = crate::online::Song::default();
        song.id = "one".into();
        song.source = "mock".into();
        m.shell.current = Some((id, song));
        let kind = Edit::Comment(id);
        assert!(!kind.dialog());
        m.register(crate::paint::rect(520., 610., 420., 40.), Action::Do(Cmd::Input(kind)));
        m.register(crate::paint::rect(950., 611., 38., 38.), Action::Do(Cmd::PostComment(id)));
        for dpi in [96, 144, 192] {
            let bounds = search::active_geometry(kind, &m, RECT::default(), dpi, 0).unwrap();
            assert_eq!(bounds, [536, 620, 388, 22].map(|v| v * dpi / 96));
        }
        host.field(kind, &m)?;
        m.shell.edit = Some(kind);
        let edit = host.field.as_ref().unwrap().hwnd;
        assert_eq!(GetFocus(), edit);
        let imc = ImmGetContext(edit);
        assert!(!imc.is_invalid());
        let _ = ImmReleaseContext(edit, imc);
        for ch in "中文🎧".encode_utf16() {
            SendMessageW(edit, WM_CHAR, Some(WPARAM(ch as usize)), None);
        }
        assert!(host.editing(&MSG {
            hwnd: edit, message: WM_KEYDOWN, wParam: WPARAM(VK_RETURN.0 as usize), ..Default::default()
        }, &mut m));
        assert_eq!(m.online.composer.draft, "中文🎧");
        assert_eq!(m.online.composer.error.take(), Some("评论服务暂不可用"));
        assert!(host.field.is_none() && m.shell.edit.is_none());
        host.field(kind, &m)?;
        m.shell.edit = Some(kind);
        let dpi = GetDpiForWindow(hwnd) as i32;
        let x = 960 * dpi / 96;
        let y = 625 * dpi / 96;
        assert!(!host.editing(&MSG {
            hwnd, message: WM_LBUTTONDOWN, lParam: LPARAM((x | (y << 16)) as isize), ..Default::default()
        }, &mut m));
        assert!(host.field.is_none());
        m.down(960., 625.);
        m.up(960., 625., false);
        assert_eq!(m.online.composer.error, Some("评论服务暂不可用"));
        assert_eq!(m.online.composer.draft, "中文🎧");
        drop(host);
        DestroyWindow(hwnd)?;
        UnregisterClassW(name, Some(instance))?;
    }
    Ok(())
}
