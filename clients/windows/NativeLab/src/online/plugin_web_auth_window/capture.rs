// 插件登录页的 Cookie 捕获规则：只接受明确声明的 HTTPS 来源和 Cookie 名称。
use super::{origin, Session};
use serde_json::Value;
use std::rc::Rc;
use webview2_com::{
    take_pwstr, GetCookiesCompletedHandler,
    Microsoft::Web::WebView2::Win32::{ICoreWebView2CookieList, *},
};
use windows::core::{Interface, HSTRING, PWSTR};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::online) struct CookieCapture {
    pub(in crate::online) login_url: String,
    cookie_url: String,
    cookie_names: Vec<String>,
    allowed_sites: Vec<String>,
}

impl CookieCapture {
    pub(in crate::online) fn parse(raw: &Value) -> Option<Self> {
        let object = raw.as_object()?;
        let login_url = object.get("loginUrl")?.as_str()?.trim();
        let login_site = origin(login_url)?;
        let cookie_url = object.get("cookieUrl")?.as_str()?.trim();
        let cookie_site = origin(cookie_url)?;
        let names = object.get("cookieNames")?.as_array()?;
        if names.is_empty() || names.len() > 4 {
            return None;
        }
        let mut cookie_names = Vec::new();
        for item in names {
            let name = item.as_str()?.trim();
            if name.is_empty()
                || name.len() > 64
                || !name
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-' || b == b'.')
                || cookie_names.iter().any(|existing: &String| existing.eq_ignore_ascii_case(name))
            {
                return None;
            }
            cookie_names.push(name.to_owned());
        }
        let mut allowed_sites = vec![login_site, cookie_site];
        if let Some(origins) = object.get("allowedOrigins") {
            let origins = origins.as_array()?;
            if origins.len() > 16 {
                return None;
            }
            for item in origins {
                let site = origin(item.as_str()?.trim())?;
                if !allowed_sites.contains(&site) {
                    allowed_sites.push(site);
                }
            }
        }
        Some(Self {
            login_url: login_url.to_owned(),
            cookie_url: cookie_url.to_owned(),
            cookie_names,
            allowed_sites,
        })
    }

    pub(super) fn allows(&self, site: &str) -> bool {
        self.allowed_sites.iter().any(|allowed| allowed == site)
    }
}

unsafe fn find_cookie(
    list: &ICoreWebView2CookieList,
    names: &[String],
) -> Option<(String, String)> {
    let mut count = 0u32;
    list.Count(&mut count).ok()?;
    for index in 0..count {
        let Ok(cookie) = list.GetValueAtIndex(index) else {
            continue;
        };
        let mut raw = PWSTR::null();
        if cookie.Name(&mut raw).is_err() {
            continue;
        }
        let name = take_pwstr(raw);
        if !names
            .iter()
            .any(|candidate| candidate.eq_ignore_ascii_case(&name))
        {
            continue;
        }
        let mut raw = PWSTR::null();
        if cookie.Value(&mut raw).is_err() {
            continue;
        }
        let value = take_pwstr(raw);
        if value.len() < 20
            || value.len() > 8192
            || value.trim() != value
            || value.chars().any(char::is_control)
        {
            continue;
        }
        return Some((name, value));
    }
    None
}

// 在当前 STA 线程轮询隔离会话中的指定 Cookie，命中后自动返回插件验证。
pub(super) unsafe fn poll(session: &Rc<Session>) {
    let Some(capture) = session.capture.as_ref() else {
        return;
    };
    if session.cookie_checking.get() {
        return;
    }
    let Some(controller) = session.main.controller.borrow().clone() else {
        return;
    };
    let Ok(view) = controller.CoreWebView2() else {
        return;
    };
    let Ok(view) = view.cast::<ICoreWebView2_2>() else {
        return;
    };
    let Ok(manager) = view.CookieManager() else {
        return;
    };
    let weak = Rc::downgrade(session);
    let names = capture.cookie_names.clone();
    let handler = GetCookiesCompletedHandler::create(Box::new(move |status, list| {
        if let Some(session) = weak.upgrade() {
            session.cookie_checking.set(false);
            if status.is_ok() {
                if let Some((name, value)) = list.and_then(|list| find_cookie(&list, &names)) {
                    session.finish(Ok(format!("{name}={value}")));
                }
            }
        }
        Ok(())
    }));
    session.cookie_checking.set(true);
    if manager
        .GetCookies(&HSTRING::from(capture.cookie_url.as_str()), &handler)
        .is_err()
    {
        session.cookie_checking.set(false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn accepts_only_declared_origins_and_cookie_names() {
        let capture = CookieCapture::parse(&json!({
            "loginUrl": "https://login.example.test/sign-in",
            "cookieUrl": "https://login.example.test/",
            "cookieNames": ["media-user-token"],
            "allowedOrigins": ["https://auth.example.test"]
        }))
        .unwrap();
        assert_eq!(capture.login_url, "https://login.example.test/sign-in");
        assert_eq!(capture.cookie_names, ["media-user-token"]);
        assert!(capture.allows("https://login.example.test"));
        assert!(capture.allows("https://auth.example.test"));
        assert!(!capture.allows("https://evil.example.test"));
        for bad in [
            json!(null),
            json!({"loginUrl":"http://login.example.test","cookieUrl":"https://login.example.test/","cookieNames":["x"]}),
            json!({"loginUrl":"https://login.example.test","cookieUrl":"https://login.example.test/","cookieNames":[]}),
            json!({"loginUrl":"https://login.example.test","cookieUrl":"https://login.example.test/","cookieNames":["bad;name"]}),
            json!({"loginUrl":"https://login.example.test","cookieUrl":"https://login.example.test/","cookieNames":["ok"],"allowedOrigins":["http://evil.test"]}),
        ] {
            assert!(CookieCapture::parse(&bad).is_none());
        }
    }
}
