// 独立 STA 授权窗口仅接受插件声明的 HTTPS 页和受信回调，绝不复用播放器页面或用户浏览器资料。
pub(super) use super::challenge::origin;
use super::{
    challenge::{navigation, nonce, Challenge},
    Result,
};
use crate::signin::active;
mod capture;
mod pane;
pub(super) use capture::CookieCapture;
use pane::Pane;
use std::{
    cell::{Cell, RefCell},
    fs,
    path::Path,
    rc::Rc,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::{Duration, Instant},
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

pub fn authorize(
    source_id: &str,
    entry: &str,
    capture: Option<CookieCapture>,
    light: bool,
    active_fn: impl Fn() -> bool,
) -> Result<String> {
    run(source_id, entry, capture, light, active_fn, false)
}

fn run(
    source_id: &str,
    entry: &str,
    capture: Option<CookieCapture>,
    light: bool,
    active_fn: impl Fn() -> bool,
    probe: bool,
) -> Result<String> {
    let challenge = Challenge::new(entry)?;
    let root = std::env::temp_dir().join(format!("{}-Auth-{}", env!("APP_PRODUCT"), nonce()?));
    fs::create_dir(&root).map_err(|_| INIT)?;
    let exited = Arc::new(AtomicBool::new(false));
    let result = unsafe {
        match CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok() {
            Ok(()) => {
                let r = pump(
                    source_id,
                    entry,
                    challenge,
                    capture,
                    &root,
                    light,
                    active_fn,
                    probe,
                    exited.clone(),
                );
                CoUninitialize();
                r
            }
            Err(_) => Err(INIT),
        }
    };
    // 等待独立浏览器进程退出后再清理临时目录，避免删除正在使用的文件。
    for _ in 0..24 {
        if fs::remove_dir_all(&root).is_ok() {
            break;
        }
        let ms = if exited.load(Ordering::Acquire) { 80 } else { 120 };
        std::thread::sleep(std::time::Duration::from_millis(ms));
    }
    result
}

struct Session {
    main: Rc<Pane>,
    popup: RefCell<Option<Rc<Pane>>>,
    challenge: Challenge,
    capture: Option<CookieCapture>,
    result: RefCell<Option<Result<String>>>,
    probe: bool,
    cookie_checking: Cell<bool>,
    last_cookie_check: Cell<Instant>,
}
impl Session {
    fn finish(&self, result: Result<String>) {
        if self.result.borrow().is_none() {
            self.result.replace(Some(result));
        }
    }

    fn allows_site(&self, site: &str) -> bool {
        self.capture
            .as_ref()
            .map_or(site == self.challenge.site, |capture| capture.allows(site))
    }

    unsafe fn show_site(&self, hwnd: HWND, site: &str, state: &str) -> WinResult<()> {
        if self.main.hwnd == hwnd {
            self.main.status(site, state)
        } else if let Some(p) = { self.popup.borrow().clone() }.filter(|p| p.hwnd == hwnd) {
            p.status(site, state)
        } else {
            Ok(())
        }
    }

    fn mode_label(&self) -> &'static str {
        if self.capture.is_some() {
            "插件登录"
        } else {
            "插件授权"
        }
    }
}

#[allow(clippy::too_many_arguments)]
unsafe fn pump(
    source_id: &str,
    entry: &str,
    challenge: Challenge,
    capture: Option<CookieCapture>,
    root: &Path,
    light: bool,
    active_fn: impl Fn() -> bool,
    probe: bool,
    exited: Arc<AtomicBool>,
) -> Result<String> {
    let cookie_mode = capture.is_some();
    let notice = if cookie_mode { pane::LOGIN } else { pane::GRANT };
    // 独立 STA 线程窗口不跨线程绑定主窗 owner HWND，避免隐式 AttachThreadInput 死锁。
    let main = Pane::new(&challenge.site, notice, None, false, light, probe).map_err(|_| INIT)?;
    let _guard = (!probe).then(|| active::register(source_id, main.hwnd));
    let launch = capture
        .as_ref()
        .map_or_else(|| challenge.launch(entry), |capture| capture.login_url.clone());
    let session = Rc::new(Session {
        main,
        popup: RefCell::new(None),
        challenge,
        capture,
        result: RefCell::new(None),
        probe,
        cookie_checking: Cell::new(false),
        last_cookie_check: Cell::new(Instant::now()),
    });
    let path = root.to_path_buf();
    let weak = Rc::downgrade(&session);
    let options = CoreWebView2EnvironmentOptions::default();
    options.set_exclusive_user_data_folder_access(true);
    let options: ICoreWebView2EnvironmentOptions = options.into();
    let handler =
        CreateCoreWebView2EnvironmentCompletedHandler::create(Box::new(move |status, env| {
            let Some(session) = weak.upgrade() else { return Ok(()); };
            let init = || -> WinResult<()> {
                status?;
                let env = env.ok_or_else(|| Error::from(E_FAIL))?.cast::<ICoreWebView2Environment10>()?;
                let actual = text(|raw| env.UserDataFolder(raw))?;
                if fs::canonicalize(&actual).map_err(|_| Error::from(E_FAIL))?
                    != fs::canonicalize(&path).map_err(|_| Error::from(E_FAIL))?
                    || !path.is_dir()
                {
                    return Err(E_FAIL.into());
                }
                let flag = exited.clone();
                let mut tok = 0;
                let _ = env.add_BrowserProcessExited(
                    &BrowserProcessExitedEventHandler::create(Box::new(move |_, _| {
                        flag.store(true, Ordering::Release);
                        Ok(())
                    })),
                    &mut tok,
                );
                start_controller(&env, &session, session.main.clone(), Some(launch), None)
            };
            if init().is_err() {
                session.finish(Err(INIT));
            }
            Ok(())
        }));
    CreateCoreWebView2EnvironmentWithOptions(
        PCWSTR::null(), &HSTRING::from(root.as_os_str()), &options, &handler,
    )
    .map_err(|_| INIT)?;
    loop {
        if let Some(result) = session.result.take() {
            return result;
        }
        if !active_fn() || !IsWindow(Some(session.main.hwnd)).as_bool() {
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
                active::set_popup(session.main.hwnd, None);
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
            let popup = session.popup.borrow().clone();
            if session.main.input(&msg) || popup.is_some_and(|p| p.input(&msg)) {
                continue;
            }
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        MsgWaitForMultipleObjectsEx(None, 80, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
        if session.capture.is_some()
            && session.last_cookie_check.get().elapsed() >= Duration::from_millis(400)
        {
            session.last_cookie_check.set(Instant::now());
            capture::poll(&session);
        }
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
        unsafe { let _ = self.deferral.Complete(); }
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
            let Some(session) = weak.upgrade() else { return Ok(()); };
            let init = || -> WinResult<()> {
                status?;
                let controller = controller.ok_or_else(|| Error::from(E_FAIL))?;
                pane.attach(&controller)?;
                controller.cast::<ICoreWebView2Controller4>()?.SetAllowExternalDrop(false)?;
                let view = controller.CoreWebView2()?;
                let mut private = BOOL::default();
                view.cast::<ICoreWebView2_13>()?.Profile()?.IsInPrivateModeEnabled(&mut private)?;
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
    let s = view.Settings()?.cast::<ICoreWebView2Settings4>()?;
    s.SetAreDefaultContextMenusEnabled(false)?;
    s.SetAreDefaultScriptDialogsEnabled(false)?;
    s.SetAreDevToolsEnabled(false)?;
    s.SetAreBrowserAcceleratorKeysEnabled(false)?;
    s.SetAreHostObjectsAllowed(false)?;
    s.SetIsWebMessageEnabled(false)?;
    s.SetIsGeneralAutofillEnabled(false)?;
    s.SetIsPasswordAutosaveEnabled(false)?;
    s.SetIsBuiltInErrorPageEnabled(false)?;
    s.SetIsStatusBarEnabled(false)?;
    let engine = view.cast::<ICoreWebView2_18>()?;
    let mut tok = 0;
    engine.add_DownloadStarting(
        &DownloadStartingEventHandler::create(Box::new(|_, a| {
            if let Some(a) = a { a.SetCancel(true)?; a.SetHandled(true)?; }
            Ok(())
        })), &mut tok,
    )?;
    engine.add_PermissionRequested(
        &PermissionRequestedEventHandler::create(Box::new(|_, a| {
            if let Some(a) = a { a.SetState(COREWEBVIEW2_PERMISSION_STATE_DENY)?; }
            Ok(())
        })), &mut tok,
    )?;
    engine.add_BasicAuthenticationRequested(
        &BasicAuthenticationRequestedEventHandler::create(Box::new(|_, a| {
            if let Some(a) = a { a.SetCancel(true)?; }
            Ok(())
        })), &mut tok,
    )?;
    engine.add_ClientCertificateRequested(
        &ClientCertificateRequestedEventHandler::create(Box::new(|_, a| {
            if let Some(a) = a { a.SetCancel(true)?; }
            Ok(())
        })), &mut tok,
    )?;
    let weak = Rc::downgrade(session);
    engine.add_ServerCertificateErrorDetected(
        &ServerCertificateErrorDetectedEventHandler::create(Box::new(move |_, a| {
            if let Some(a) = a { a.SetAction(COREWEBVIEW2_SERVER_CERTIFICATE_ERROR_ACTION_CANCEL)?; }
            if let Some(s) = weak.upgrade() { s.finish(Err("授权站点证书无效，已停止登录")); }
            Ok(())
        })), &mut tok,
    )?;
    engine.add_LaunchingExternalUriScheme(
        &LaunchingExternalUriSchemeEventHandler::create(Box::new(|_, a| {
            if let Some(a) = a { a.SetCancel(true)?; }
            Ok(())
        })), &mut tok,
    )?;
    engine.add_FrameNavigationStarting(
        &NavigationStartingEventHandler::create(Box::new(|_, a| {
            if let Some(a) = a {
                a.SetCancel(true)?;
                let uri = text(|p| a.Uri(p))?;
                if matches!(uri.as_str(), "about:blank" | "about:srcdoc") || navigation(&uri).is_some() {
                    a.SetCancel(false)?;
                }
            }
            Ok(())
        })), &mut tok,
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
    let mut tok = 0i64;
    let weak = Rc::downgrade(session);
    view.add_NavigationStarting(
        &NavigationStartingEventHandler::create(Box::new(move |sender, args| {
            let Some(a) = args else { return Ok(()); };
            a.SetCancel(true)?;
            let (Some(s), Some(sender)) = (weak.upgrade(), sender) else { return Ok(()); };
            let uri = text(|p| a.Uri(p))?;
            if main && uri.get(..14).is_some_and(|p| p.eq_ignore_ascii_case("codaomni-auth:")) {
                if s.capture.is_some() {
                    s.finish(Err("已阻止不安全的授权回调"));
                    return Ok(());
                }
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
            if main && !s.allows_site(&site) {
                s.finish(Err("已阻止跳出插件登录页"));
                return Ok(());
            }
            s.show_site(hwnd, &site, "正在连接")?;
            a.SetCancel(false)
        })), &mut tok,
    )?;
    let weak = Rc::downgrade(session);
    view.add_NavigationCompleted(
        &NavigationCompletedEventHandler::create(Box::new(move |sender, args| {
            let (Some(s), Some(a)) = (weak.upgrade(), args) else { return Ok(()); };
            let (mut ok, mut err) = (BOOL::default(), COREWEBVIEW2_WEB_ERROR_STATUS::default());
            let _ = a.IsSuccess(&mut ok);
            let _ = a.WebErrorStatus(&mut err);
            if !ok.as_bool() && err != COREWEBVIEW2_WEB_ERROR_STATUS_OPERATION_CANCELED {
                s.finish(Err("加载授权页失败，请检查网络后重试"));
            } else if let Some(sender) = sender {
                if let Some(site) = navigation(&text(|p| sender.Source(p))?) {
                    let _ = s.show_site(hwnd, &site, s.mode_label());
                }
            }
            Ok(())
        })), &mut tok,
    )?;
    let weak = Rc::downgrade(session);
    view.add_ProcessFailed(
        &ProcessFailedEventHandler::create(Box::new(move |_, args| {
            let (Some(s), Some(a)) = (weak.upgrade(), args) else { return Ok(()); };
            let mut kind = COREWEBVIEW2_PROCESS_FAILED_KIND::default();
            let _ = a.ProcessFailedKind(&mut kind);
            if matches!(
                kind,
                COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED
                    | COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED
            ) {
                s.finish(Err("授权窗口意外退出，请重试"));
            }
            Ok(())
        })), &mut tok,
    )?;
    let weak = Rc::downgrade(session);
    view.add_SourceChanged(
        &SourceChangedEventHandler::create(Box::new(move |sender, _| {
            if let Some(s) = weak.upgrade() {
                if let Some(sender) = sender {
                    if let Some(site) = navigation(&text(|p| sender.Source(p))?) {
                        s.show_site(hwnd, &site, s.mode_label())?;
                    }
                }
            }
            Ok(())
        })), &mut tok,
    )?;
    let weak = Rc::downgrade(session);
    let env = environment.clone();
    view.add_NewWindowRequested(
        &NewWindowRequestedEventHandler::create(Box::new(move |sender, args| {
            let Some(a) = args else { return Ok(()); };
            a.SetHandled(true)?;
            let (Some(s), Some(sender)) = (weak.upgrade(), sender) else { return Ok(()); };
            let Some(source) = navigation(&text(|p| sender.Source(p))?) else {
                return Ok(());
            };
            if !main || s.popup.borrow().is_some() || !s.allows_site(&source) {
                return Ok(());
            }
            let frame = a.cast::<ICoreWebView2NewWindowRequestedEventArgs3>()?
                .OriginalSourceFrameInfo()?.cast::<ICoreWebView2FrameInfo2>()?;
            let mut kind = COREWEBVIEW2_FRAME_KIND::default();
            frame.FrameKind(&mut kind)?;
            let Some(frame_source) = navigation(&text(|p| frame.Source(p))?) else {
                return Ok(());
            };
            if kind != COREWEBVIEW2_FRAME_KIND_MAIN_FRAME || !s.allows_site(&frame_source) {
                return Ok(());
            }
            let uri = text(|p| a.Uri(p))?;
            if uri != "about:blank" && navigation(&uri).is_none() {
                return Ok(());
            }
            let pane = Pane::new("等待站点地址", s.main.notice, Some(s.main.hwnd), true, s.main.light(), s.probe)?;
            active::set_popup(s.main.hwnd, Some(pane.hwnd));
            s.popup.replace(Some(pane.clone()));
            let deferred = Popup { deferral: a.GetDeferral()?, args: a };
            if start_controller(&env, &s, pane, None, Some(deferred)).is_err() {
                s.finish(Err(INIT));
            }
            Ok(())
        })), &mut tok,
    )?;
    let weak = Rc::downgrade(session);
    view.add_WindowCloseRequested(
        &WindowCloseRequestedEventHandler::create(Box::new(move |_, _| {
            if let Some(s) = weak.upgrade() {
                if main {
                    s.finish(Err(CANCEL));
                } else if s.popup.borrow().as_ref().is_some_and(|p| p.hwnd == hwnd) {
                    active::set_popup(s.main.hwnd, None);
                    let _ = DestroyWindow(hwnd);
                }
            }
            Ok(())
        })), &mut tok,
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
            "demo",
            "https://example.invalid/auth",
            None,
            false,
            || begin.elapsed().as_secs() < 20,
            true,
        );
        assert_eq!(result, Ok(String::new()));
    }
}
