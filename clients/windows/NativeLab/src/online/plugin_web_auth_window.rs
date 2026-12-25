// 独立 STA 授权窗口仅接受插件声明的 HTTPS 页和受信回调，绝不复用播放器页面或用户浏览器资料。
pub(super) use super::challenge::origin;
use super::{
    challenge::{navigation, nonce, Challenge},
    Result,
};
use std::{
    cell::{Cell, RefCell},
    fs,
    path::Path,
    rc::Rc,
};
use webview2_com::{Microsoft::Web::WebView2::Win32::*, *};
use windows::{
    core::{w, Error, Interface, Result as WinResult, BOOL, HSTRING, PCWSTR, PWSTR},
    Win32::{
        Foundation::{E_FAIL, HWND, LPARAM, LRESULT, RECT, WPARAM},
        System::{Com::*, LibraryLoader::GetModuleHandleW},
        UI::WindowsAndMessaging::*,
    },
};

const INIT: &str = "无法启动独立授权页，请检查系统网页运行时";
const CANCEL: &str = "已取消授权";

pub fn authorize(entry: &str, active: impl Fn() -> bool) -> Result<String> {
    run(entry, active, false)
}

fn run(entry: &str, active: impl Fn() -> bool, probe: bool) -> Result<String> {
    let challenge = Challenge::new(entry)?;
    let root = std::env::temp_dir().join(format!("{}-Auth-{}", env!("APP_PRODUCT"), nonce()?));
    fs::create_dir(&root).map_err(|_| INIT)?;
    let result = unsafe {
        match CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok() {
            Ok(()) => {
                let result = pump(entry, challenge, &root, active, probe);
                CoUninitialize();
                result
            }
            Err(_) => Err(INIT),
        }
    };
    // 目录仅由本次会话创建，进程退出后允许短暂释放文件锁。
    for _ in 0..12 {
        if fs::remove_dir_all(&root).is_ok() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    result
}

unsafe extern "system" fn window_proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    DefWindowProcW(hwnd, msg, w, l)
}

struct Pane {
    hwnd: HWND,
    controller: RefCell<Option<ICoreWebView2Controller>>,
    bounds: Cell<RECT>,
}
impl Drop for Pane {
    fn drop(&mut self) {
        unsafe {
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
    unsafe fn new(title: &str, owner: Option<HWND>, probe: bool) -> WinResult<Rc<Self>> {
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
        let width = (area.right - area.left).min(if owner.is_none() { 680 } else { 540 });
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
        if !probe {
            let _ = ShowWindow(hwnd, SW_SHOWNORMAL);
        }
        Ok(Rc::new(Self {
            hwnd,
            controller: RefCell::new(None),
            bounds: Cell::new(RECT::default()),
        }))
    }
    unsafe fn layout(&self) -> WinResult<()> {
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

struct Session {
    main: Rc<Pane>,
    popup: RefCell<Option<Rc<Pane>>>,
    challenge: Challenge,
    result: RefCell<Option<Result<String>>>,
    probe: bool,
}
impl Session {
    fn finish(&self, result: Result<String>) {
        if self.result.borrow().is_none() {
            self.result.replace(Some(result));
        }
    }
}

unsafe fn pump(
    entry: &str,
    challenge: Challenge,
    root: &Path,
    active: impl Fn() -> bool,
    probe: bool,
) -> Result<String> {
    let title = format!("{}  ·  插件授权", challenge.site);
    let main = Pane::new(&title, None, probe).map_err(|_| INIT)?;
    let launch = challenge.launch(entry);
    let session = Rc::new(Session {
        main,
        popup: RefCell::new(None),
        challenge,
        result: RefCell::new(None),
        probe,
    });
    let path = root.to_path_buf();
    let weak = Rc::downgrade(&session);
    let options = CoreWebView2EnvironmentOptions::default();
    options.set_exclusive_user_data_folder_access(true);
    let options: ICoreWebView2EnvironmentOptions = options.into();
    let handler =
        CreateCoreWebView2EnvironmentCompletedHandler::create(Box::new(move |status, env| {
            let Some(session) = weak.upgrade() else {
                return Ok(());
            };
            let init = || -> WinResult<()> {
                status?;
                let env = env
                    .ok_or_else(|| Error::from(E_FAIL))?
                    .cast::<ICoreWebView2Environment10>()?;
                let actual = text(|raw| env.UserDataFolder(raw))?;
                if fs::canonicalize(&actual).map_err(|_| Error::from(E_FAIL))?
                    != fs::canonicalize(&path).map_err(|_| Error::from(E_FAIL))?
                    || !path.is_dir()
                {
                    return Err(E_FAIL.into());
                }
                start_controller(&env, &session, session.main.clone(), Some(launch), None)
            };
            if init().is_err() {
                session.finish(Err(INIT));
            }
            Ok(())
        }));
    CreateCoreWebView2EnvironmentWithOptions(
        PCWSTR::null(),
        &HSTRING::from(root.as_os_str()),
        &options,
        &handler,
    )
    .map_err(|_| INIT)?;
    loop {
        if let Some(result) = session.result.take() {
            return result;
        }
        if !active() || !IsWindow(Some(session.main.hwnd)).as_bool() {
            return Err(CANCEL);
        }
        if session.challenge.expired() {
            return Err("授权超时，请重试");
        }
        session.main.layout().map_err(|_| INIT)?;
        let popup = session.popup.borrow().clone();
        if let Some(popup) = popup {
            if IsWindow(Some(popup.hwnd)).as_bool() {
                popup.layout().map_err(|_| INIT)?;
            } else {
                session.popup.take();
            }
        }
        let mut msg = MSG::default();
        for _ in 0..48 {
            if !PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                break;
            }
            if msg.message == WM_QUIT {
                return Err(CANCEL);
            }
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        MsgWaitForMultipleObjectsEx(None, 80, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
    }
}

fn text(get: impl FnOnce(*mut PWSTR) -> WinResult<()>) -> WinResult<String> {
    let mut raw = PWSTR::null();
    get(&mut raw)?;
    Ok(take_pwstr(raw))
}

struct Popup {
    args: ICoreWebView2NewWindowRequestedEventArgs,
    deferral: ICoreWebView2Deferral,
}
impl Drop for Popup {
    fn drop(&mut self) {
        unsafe {
            let _ = self.deferral.Complete();
        }
    }
}

unsafe fn start_controller(
    env: &ICoreWebView2Environment10,
    session: &Rc<Session>,
    pane: Rc<Pane>,
    launch: Option<String>,
    popup: Option<Popup>,
) -> WinResult<()> {
    let options = env.CreateCoreWebView2ControllerOptions()?;
    options.SetProfileName(w!("Authorization"))?;
    options.SetIsInPrivateModeEnabled(true)?;
    let weak = Rc::downgrade(session);
    let parent = pane.hwnd;
    let environment = env.clone();
    let handler = CreateCoreWebView2ControllerCompletedHandler::create(Box::new(
        move |status, controller| {
            let Some(session) = weak.upgrade() else {
                return Ok(());
            };
            let init = || -> WinResult<()> {
                status?;
                let controller = controller.ok_or_else(|| Error::from(E_FAIL))?;
                pane.controller.replace(Some(controller.clone()));
                controller
                    .cast::<ICoreWebView2Controller4>()?
                    .SetAllowExternalDrop(false)?;
                let view = controller.CoreWebView2()?;
                let mut private = BOOL::default();
                view.cast::<ICoreWebView2_13>()?
                    .Profile()?
                    .IsInPrivateModeEnabled(&mut private)?;
                if !private.as_bool() {
                    return Err(E_FAIL.into());
                }
                restrict(&view, &session)?;
                navigation_policy(&view, &session, &environment, pane.hwnd, launch.is_some())?;
                pane.layout()?;
                if session.probe {
                    session.finish(Ok(String::new()));
                    return Ok(());
                }
                controller.SetIsVisible(true)?;
                if let Some(url) = launch {
                    view.Navigate(&HSTRING::from(url))?;
                }
                if let Some(request) = popup {
                    request.args.SetNewWindow(&view)?;
                }
                Ok(())
            };
            if init().is_err() {
                session.finish(Err(INIT));
            }
            Ok(())
        },
    ));
    env.CreateCoreWebView2ControllerWithOptions(parent, &options, &handler)
}
unsafe fn restrict(view: &ICoreWebView2, session: &Rc<Session>) -> WinResult<()> {
    let settings = view.Settings()?.cast::<ICoreWebView2Settings4>()?;
    settings.SetAreDefaultContextMenusEnabled(false)?;
    settings.SetAreDefaultScriptDialogsEnabled(false)?;
    settings.SetAreDevToolsEnabled(false)?;
    settings.SetAreBrowserAcceleratorKeysEnabled(false)?;
    settings.SetAreHostObjectsAllowed(false)?;
    settings.SetIsWebMessageEnabled(false)?;
    settings.SetIsGeneralAutofillEnabled(false)?;
    settings.SetIsPasswordAutosaveEnabled(false)?;
    settings.SetIsBuiltInErrorPageEnabled(false)?;
    settings.SetIsStatusBarEnabled(false)?;
    let engine = view.cast::<ICoreWebView2_18>()?;
    let mut token = 0;
    engine.add_DownloadStarting(
        &DownloadStartingEventHandler::create(Box::new(|_, a| {
            if let Some(a) = a {
                a.SetCancel(true)?;
                a.SetHandled(true)?;
            }
            Ok(())
        })),
        &mut token,
    )?;
    engine.add_PermissionRequested(
        &PermissionRequestedEventHandler::create(Box::new(|_, a| {
            if let Some(a) = a {
                a.SetState(COREWEBVIEW2_PERMISSION_STATE_DENY)?;
            }
            Ok(())
        })),
        &mut token,
    )?;
    engine.add_BasicAuthenticationRequested(
        &BasicAuthenticationRequestedEventHandler::create(Box::new(|_, a| {
            if let Some(a) = a {
                a.SetCancel(true)?;
            }
            Ok(())
        })),
        &mut token,
    )?;
    engine.add_ClientCertificateRequested(
        &ClientCertificateRequestedEventHandler::create(Box::new(|_, a| {
            if let Some(a) = a {
                a.SetCancel(true)?;
            }
            Ok(())
        })),
        &mut token,
    )?;
    let weak = Rc::downgrade(session);
    engine.add_ServerCertificateErrorDetected(
        &ServerCertificateErrorDetectedEventHandler::create(Box::new(move |_, a| {
            if let Some(a) = a {
                a.SetAction(COREWEBVIEW2_SERVER_CERTIFICATE_ERROR_ACTION_CANCEL)?;
            }
            if let Some(s) = weak.upgrade() {
                s.finish(Err("授权站点证书无效，已停止登录"));
            }
            Ok(())
        })),
        &mut token,
    )?;
    engine.add_LaunchingExternalUriScheme(
        &LaunchingExternalUriSchemeEventHandler::create(Box::new(|_, a| {
            if let Some(a) = a {
                a.SetCancel(true)?;
            }
            Ok(())
        })),
        &mut token,
    )?;
    engine.add_FrameNavigationStarting(
        &NavigationStartingEventHandler::create(Box::new(|_, a| {
            if let Some(a) = a {
                a.SetCancel(true)?;
                let uri = text(|p| a.Uri(p))?;
                if matches!(uri.as_str(), "about:blank" | "about:srcdoc")
                    || navigation(&uri).is_some()
                {
                    a.SetCancel(false)?;
                }
            }
            Ok(())
        })),
        &mut token,
    )?;
    Ok(())
}

unsafe fn navigation_policy(
    view: &ICoreWebView2,
    session: &Rc<Session>,
    environment: &ICoreWebView2Environment10,
    hwnd: HWND,
    main: bool,
) -> WinResult<()> {
    let mut token = 0i64;
    let weak = Rc::downgrade(session);
    view.add_NavigationStarting(
        &NavigationStartingEventHandler::create(Box::new(move |sender, args| {
            let Some(a) = args else {
                return Ok(());
            };
            a.SetCancel(true)?;
            let (Some(s), Some(sender)) = (weak.upgrade(), sender) else {
                return Ok(());
            };
            let uri = text(|p| a.Uri(p))?;
            if main && uri.starts_with("codaomni-auth:") {
                let mut redirected = BOOL::default();
                a.IsRedirected(&mut redirected)?;
                let current = text(|p| sender.Source(p))?;
                s.finish(s.challenge.complete(&current, &uri, redirected.as_bool()));
                return Ok(());
            }
            if !main && uri == "about:blank" {
                a.SetCancel(false)?;
                return Ok(());
            }
            let Some(site) = navigation(&uri) else {
                s.finish(Err("已阻止不安全的授权地址"));
                return Ok(());
            };
            if main && site != s.challenge.site {
                s.finish(Err("已阻止跳出插件授权页"));
                return Ok(());
            }
            SetWindowTextW(hwnd, &HSTRING::from(format!("{site}  ·  正在连接")))?;
            a.SetCancel(false)
        })),
        &mut token,
    )?;
    view.add_SourceChanged(
        &SourceChangedEventHandler::create(Box::new(move |sender, _| {
            if let Some(sender) = sender {
                if let Some(site) = navigation(&text(|p| sender.Source(p))?) {
                    SetWindowTextW(hwnd, &HSTRING::from(format!("{site}  ·  插件授权")))?;
                }
            }
            Ok(())
        })),
        &mut token,
    )?;
    let weak = Rc::downgrade(session);
    let env = environment.clone();
    view.add_NewWindowRequested(
        &NewWindowRequestedEventHandler::create(Box::new(move |sender, args| {
            let Some(a) = args else {
                return Ok(());
            };
            a.SetHandled(true)?;
            let (Some(s), Some(sender)) = (weak.upgrade(), sender) else {
                return Ok(());
            };
            if !main
                || s.popup.borrow().is_some()
                || navigation(&text(|p| sender.Source(p))?).as_ref() != Some(&s.challenge.site)
            {
                return Ok(());
            }
            let frame = a
                .cast::<ICoreWebView2NewWindowRequestedEventArgs3>()?
                .OriginalSourceFrameInfo()?
                .cast::<ICoreWebView2FrameInfo2>()?;
            let mut kind = COREWEBVIEW2_FRAME_KIND::default();
            frame.FrameKind(&mut kind)?;
            if kind != COREWEBVIEW2_FRAME_KIND_MAIN_FRAME
                || navigation(&text(|p| frame.Source(p))?).as_ref() != Some(&s.challenge.site)
            {
                return Ok(());
            }
            let uri = text(|p| a.Uri(p))?;
            if uri != "about:blank" && navigation(&uri).is_none() {
                return Ok(());
            }
            let pane = Pane::new("正在连接授权站点…", Some(s.main.hwnd), s.probe)?;
            s.popup.replace(Some(pane.clone()));
            let deferred = Popup {
                deferral: a.GetDeferral()?,
                args: a,
            };
            if start_controller(&env, &s, pane, None, Some(deferred)).is_err() {
                s.finish(Err(INIT));
            }
            Ok(())
        })),
        &mut token,
    )?;
    let weak = Rc::downgrade(session);
    view.add_WindowCloseRequested(
        &WindowCloseRequestedEventHandler::create(Box::new(move |_, _| {
            if let Some(s) = weak.upgrade() {
                if main {
                    s.finish(Err(CANCEL));
                } else if s.popup.borrow().as_ref().is_some_and(|p| p.hwnd == hwnd) {
                    let _ = DestroyWindow(hwnd);
                }
            }
            Ok(())
        })),
        &mut token,
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "需要系统授权运行时，在隐藏窗口校验临时隐私会话，不导航"]
    fn in_private_blank_session() {
        let begin = std::time::Instant::now();
        let result = run(
            "https://example.invalid/auth",
            || begin.elapsed().as_secs() < 20,
            true,
        );
        assert_eq!(result, Ok(String::new()));
    }
}
