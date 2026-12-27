// 独立授权窗口的 Win32 窗口、焦点、尺寸与销毁顺序。
use super::*;

pub(super) struct Pane {
    pub(super) hwnd: HWND,
    pub(super) controller: RefCell<Option<ICoreWebView2Controller>>,
    bounds: Cell<RECT>,
}

unsafe extern "system" fn window_proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let pane = (GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const Pane).as_ref();
    match msg {
        active::WM_RAISE => {
            active::handle_raise_on_owner_thread(hwnd, w.0 != 0);
            if let Some(p) = pane {
                p.focus_webview();
            }
            return LRESULT(0);
        }
        WM_SIZE => {
            if let Some(p) = pane {
                let _ = p.layout();
            }
        }
        WM_ACTIVATE if (w.0 & 0xffff) != WA_INACTIVE as usize => {
            if let Some(p) = pane {
                p.focus_webview();
            }
        }
        WM_DPICHANGED if l.0 != 0 => {
            let r = *(l.0 as *const RECT);
            let _ = SetWindowPos(
                hwnd,
                None,
                r.left,
                r.top,
                r.right - r.left,
                r.bottom - r.top,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
            if let Some(p) = pane {
                let _ = p.layout();
            }
            return LRESULT(0);
        }
        _ => {}
    }
    DefWindowProcW(hwnd, msg, w, l)
}

impl Drop for Pane {
    fn drop(&mut self) {
        unsafe {
            // 必须先清空 GWLP_USERDATA，防止 controller.Close() 期间重入 window_proc 借用正在析构的 Pane。
            if IsWindow(Some(self.hwnd)).as_bool() {
                SetWindowLongPtrW(self.hwnd, GWLP_USERDATA, 0);
            }
            if let Some(controller) = self.controller.take() {
                let _ = controller.Close();
            }
            if IsWindow(Some(self.hwnd)).as_bool() {
                let _ = DestroyWindow(self.hwnd);
            }
        }
    }
}

impl Pane {
    pub(super) unsafe fn new(
        title: &str,
        owner: Option<HWND>,
        is_popup: bool,
        light: bool,
        probe: bool,
    ) -> WinResult<Rc<Self>> {
        let instance = GetModuleHandleW(None)?;
        let class = if crate::product::LAB {
            w!("CodaNativeLabPluginWebAuthWindow")
        } else {
            w!("CodaOmniPluginWebAuthWindow")
        };
        let desc = WNDCLASSW {
            hInstance: instance.into(),
            lpszClassName: class,
            hIcon: crate::platform::app_icon()?,
            lpfnWndProc: Some(window_proc),
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            ..Default::default()
        };
        RegisterClassW(&desc);
        let mut area = RECT::default();
        SystemParametersInfoW(
            SPI_GETWORKAREA,
            0,
            Some((&mut area as *mut RECT).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS::default(),
        )?;
        let width = (area.right - area.left).min(if is_popup { 540 } else { 680 });
        let height = (area.bottom - area.top).min(760);
        let hwnd = CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            class,
            &HSTRING::from(title),
            WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
            area.left + (area.right - area.left - width) / 2,
            area.top + (area.bottom - area.top - height) / 2,
            width,
            height,
            owner,
            None,
            Some(instance.into()),
            None,
        )?;
        crate::window_rect::apply_dwm_chrome(hwnd, !light, false);
        let pane = Rc::new(Self {
            hwnd,
            controller: RefCell::new(None),
            bounds: Cell::new(RECT::default()),
        });
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, Rc::as_ptr(&pane) as isize);
        if !probe {
            let _ = ShowWindow(hwnd, SW_SHOWNORMAL);
            let _ = BringWindowToTop(hwnd);
            let _ = SetForegroundWindow(hwnd);
        }
        Ok(pane)
    }

    unsafe fn focus_webview(&self) {
        if let Some(controller) = self.controller.borrow().clone() {
            let _ = controller.MoveFocus(COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC);
        }
    }

    pub(super) unsafe fn layout(&self) -> WinResult<()> {
        if let Some(controller) = self.controller.borrow().clone() {
            let mut rect = RECT::default();
            GetClientRect(self.hwnd, &mut rect)?;
            if rect != self.bounds.get() && rect.right > 0 && rect.bottom > 0 {
                self.bounds.set(rect);
                controller.SetBounds(rect)?;
            }
        }
        Ok(())
    }
}
