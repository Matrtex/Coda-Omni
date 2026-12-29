// 核对网页授权的来源、插件和验证能力，只有会话恢复成功才确认登录。
use super::{err_resp, login_error, ok, BridgeState, CookieLoginBody, LoginFailure};
use axum::{http::StatusCode, response::Response};
use serde_json::{json, Value};
use std::collections::HashMap;

pub(crate) fn origin(auth: &Value) -> Option<String> {
    if auth["hasValidate"] != true || auth["hasRestoreSession"] != true {
        return None;
    }
    let raw = auth["webLoginAuthorizeUrl"].as_str()?;
    let authority = raw
        .strip_prefix("https://")?
        .split(['/', '?', '#'])
        .next()?;
    let url = url::Url::parse(raw).ok()?;
    if raw.len() > 8192
        || authority.is_empty()
        || !authority.is_ascii()
        || authority.contains(['@', '%'])
        || url.port() == Some(0)
        || !url.username().is_empty()
        || url.password().is_some()
        || url.fragment().is_some()
        || raw.contains('\\')
        || raw.chars().any(|c| c.is_whitespace() || c.is_control())
    {
        return None;
    }
    Some(url.origin().ascii_serialization())
}

pub(super) async fn complete(st: &BridgeState, id: &str, body: CookieLoginBody) -> Response {
    let changed = || err_resp(StatusCode::CONFLICT, "插件或授权入口已变化，请重试授权");
    let login = match st.plugin_manager.begin_login(id) {
        Ok(login) => login,
        Err(e) => return login_error(e),
    };
    let auth = st.plugin_manager.inspect_auth(id).await;
    let Some(site) = origin(&auth) else {
        return changed();
    };
    if body.plugin_id.as_deref() != Some(login.plugin_id())
        || body.authorization_url.as_deref() != auth["webLoginAuthorizeUrl"].as_str()
        || !login.current()
    {
        return changed();
    }
    let Some(value) = body.cookie.filter(|v| {
        !v.is_empty()
            && v.len() <= 8192
            && v.trim() == v
            && !v.chars().any(char::is_control)
            && !v.contains('\u{fffd}')
    }) else {
        return err_resp(StatusCode::BAD_REQUEST, "授权回调格式无效");
    };
    let creds = HashMap::from([("cookie".to_owned(), value)]);
    let data = json!(creds);
    match login.invoke("validate", std::slice::from_ref(&data)).await {
        Ok(Value::Bool(true)) => {}
        Err(LoginFailure::Retry(e)) => return login_error(e),
        _ => return err_resp(StatusCode::UNAUTHORIZED, "授权已失效，请重试"),
    }
    if !login.current() {
        return changed();
    }
    match login.invoke("restoreSession", &[data]).await {
        Ok(v) if v != false && v["ok"] != false => {}
        Err(LoginFailure::Retry(e)) => return login_error(e),
        _ => return err_resp(StatusCode::UNAUTHORIZED, "恢复登录会话失败"),
    }
    if !login.current() {
        return changed();
    }
    let (profile, membership) = match login.profile(&creds).await {
        Ok(info) => info,
        Err(e) => return login_error(e),
    };
    if let Err(e) = login.commit(creds, profile, membership, Some(site)) {
        return login_error(e);
    }
    ok(json!({"ok":true,"loggedIn":true}))
}
