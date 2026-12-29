// 直接登录（账号密码、短信、本机快捷与通用两步 2FA）请求构造、响应裁决与无脏会话保护。

use super::{extract_string_map, finalize_login_session, login_error, LoginAttempt, LoginFailure};
use crate::http::{err_resp, ok, BridgeState};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::Deserialize;
use serde_json::{json, Map, Value};
use std::collections::HashMap;

#[derive(Deserialize, Default)]
pub(crate) struct PasswordLoginBody {
    #[serde(default)]
    pub(crate) phone: Option<String>,
    #[serde(default)]
    pub(crate) email: Option<String>,
    #[serde(default)]
    pub(crate) account: Option<String>,
    #[serde(default)]
    pub(crate) password: Option<String>,
    #[serde(rename = "countryCode", default)]
    pub(crate) country_code: Option<String>,
    #[serde(rename = "twoFactor", default)]
    pub(crate) two_factor: Option<String>,
    #[serde(default)]
    pub(crate) code: Option<String>,
    #[serde(rename = "pendingToken", default)]
    pub(crate) pending_token: Option<String>,
    #[serde(rename = "preferTwoStep", default)]
    pub(crate) prefer_two_step: Option<bool>,
    #[serde(default)]
    pub(crate) interactive: Option<bool>,
    #[serde(rename = "challengeAction", default)]
    pub(crate) challenge_action: Option<String>,
    #[serde(default)]
    pub(crate) channel: Option<String>,
    #[serde(rename = "targetId", default)]
    pub(crate) target_id: Option<String>,
    #[serde(default)]
    pub(crate) resend: Option<bool>,
    #[serde(rename = "switchChannel", default)]
    pub(crate) switch_channel: Option<String>,
}

#[derive(Deserialize, Default)]
pub(crate) struct TwoFactorSendBody {
    #[serde(rename = "pendingToken", default)]
    pub(crate) pending_token: Option<String>,
    #[serde(default)]
    pub(crate) channel: Option<String>,
    #[serde(rename = "targetId", default)]
    pub(crate) target_id: Option<String>,
    #[serde(rename = "challengeAction", default)]
    pub(crate) challenge_action: Option<String>,
}

fn clean_opt(s: &Option<String>) -> Option<&str> {
    s.as_deref().map(str::trim).filter(|v| !v.is_empty())
}

/// 构造透传给插件 auth@1 的通用登录参数，兼容手机号、邮箱、通用账号与两步 2FA 续验字段。
pub(crate) fn build_password_login_payload(body: &PasswordLoginBody) -> Value {
    let phone = clean_opt(&body.phone);
    let email = clean_opt(&body.email);
    let account = clean_opt(&body.account);
    let resolved_account = email.or(account).or(phone).unwrap_or("");
    let resolved_email = email.or_else(|| {
        resolved_account
            .contains('@')
            .then_some(resolved_account)
    });
    let resolved_phone = phone.unwrap_or(resolved_account);
    let code = clean_opt(&body.two_factor).or_else(|| clean_opt(&body.code));
    let pending_token = clean_opt(&body.pending_token);
    let country_code = clean_opt(&body.country_code).unwrap_or("86");

    let mut map = Map::new();
    map.insert("phone".to_string(), Value::String(resolved_phone.to_string()));
    map.insert("account".to_string(), Value::String(resolved_account.to_string()));
    if let Some(em) = resolved_email {
        map.insert("email".to_string(), Value::String(em.to_string()));
    }
    map.insert(
        "password".to_string(),
        Value::String(body.password.clone().unwrap_or_default()),
    );
    map.insert("countryCode".to_string(), Value::String(country_code.to_string()));
    if let Some(c) = code {
        map.insert("twoFactor".to_string(), Value::String(c.to_string()));
        map.insert("code".to_string(), Value::String(c.to_string()));
    }
    if let Some(tok) = pending_token {
        map.insert("pendingToken".to_string(), Value::String(tok.to_string()));
    }
    if let Some(prefer) = body.prefer_two_step {
        map.insert("preferTwoStep".to_string(), Value::Bool(prefer));
        if prefer && body.interactive.is_none() {
            map.insert("interactive".to_string(), Value::Bool(false));
        }
    }
    if let Some(interactive) = body.interactive {
        map.insert("interactive".to_string(), Value::Bool(interactive));
    }
    if let Some(action) = clean_opt(&body.challenge_action) {
        map.insert("challengeAction".to_string(), Value::String(action.to_string()));
    }
    let channel = clean_opt(&body.channel).or_else(|| clean_opt(&body.switch_channel));
    if let Some(ch) = channel {
        map.insert("channel".to_string(), Value::String(ch.to_string()));
    }
    if let Some(sw) = clean_opt(&body.switch_channel) {
        map.insert("switchChannel".to_string(), Value::String(sw.to_string()));
    }
    if let Some(tid) = clean_opt(&body.target_id) {
        map.insert("targetId".to_string(), Value::String(tid.to_string()));
    }
    if let Some(resend) = body.resend {
        map.insert("resend".to_string(), Value::Bool(resend));
    }
    Value::Object(map)
}

/// 判断密码登录兼容路由是否正在执行 2FA 重发或切换渠道操作（有挑战令牌、无验证码且显式带渠道动作）。
pub(crate) fn is_two_factor_send_request(body: &PasswordLoginBody) -> bool {
    let has_token = clean_opt(&body.pending_token).is_some();
    let has_code = clean_opt(&body.two_factor).or_else(|| clean_opt(&body.code)).is_some();
    if !has_token || has_code {
        return false;
    }
    clean_opt(&body.challenge_action).is_some()
        || body.resend == Some(true)
        || clean_opt(&body.channel).is_some()
        || clean_opt(&body.switch_channel).is_some()
        || clean_opt(&body.target_id).is_some()
}

/// 构造透传给插件 2FA 发送/切换渠道方法的通用载荷。
pub(crate) fn build_two_factor_send_payload(body: &TwoFactorSendBody) -> Value {
    let mut map = Map::new();
    if let Some(tok) = clean_opt(&body.pending_token) {
        map.insert("pendingToken".to_string(), Value::String(tok.to_string()));
    }
    let channel = clean_opt(&body.channel);
    let target_id = clean_opt(&body.target_id);
    if let Some(ch) = channel {
        map.insert("channel".to_string(), Value::String(ch.to_string()));
    }
    if let Some(tid) = target_id {
        map.insert("targetId".to_string(), Value::String(tid.to_string()));
    }
    let action = clean_opt(&body.challenge_action).unwrap_or_else(|| {
        if channel.is_some() || target_id.is_some() {
            "switch_channel"
        } else {
            "resend"
        }
    });
    map.insert("challengeAction".to_string(), Value::String(action.to_string()));
    map.insert("preferTwoStep".to_string(), Value::Bool(true));
    Value::Object(map)
}

pub(crate) fn select_two_factor_send_method(inspect: &Value) -> String {
    inspect
        .get("twoStepSendMethod")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("passwordLogin")
        .to_string()
}

/// 按插件声明的 auth@1 能力选择调用方法：优先在两步模式下使用通用两步开始/校验/重发方法，未声明时回退 passwordLogin。
pub(crate) fn select_password_auth_method(inspect: &Value, body: &PasswordLoginBody) -> String {
    if is_two_factor_send_request(body) {
        return select_two_factor_send_method(inspect);
    }
    let has_password = inspect
        .get("hasPasswordLogin")
        .and_then(Value::as_bool)
        .unwrap_or(true);
    let begin_method = inspect.get("twoStepBeginMethod").and_then(Value::as_str);
    let verify_method = inspect.get("twoStepVerifyMethod").and_then(Value::as_str);
    let prefer_two_step = body.prefer_two_step == Some(true) || body.interactive == Some(false);
    let has_token = clean_opt(&body.pending_token).is_some();
    let has_code = clean_opt(&body.two_factor).or_else(|| clean_opt(&body.code)).is_some();

    if has_token {
        if let Some(m) = verify_method.filter(|_| !has_password || prefer_two_step) {
            return m.to_string();
        }
    } else if !has_code {
        if let Some(m) = begin_method.filter(|_| !has_password || prefer_two_step) {
            return m.to_string();
        }
    }
    "passwordLogin".to_string()
}

#[derive(Debug, PartialEq)]
pub(crate) enum DirectAuthDecision {
    TwoFactorChallenge(Value),
    Failed {
        code: Option<String>,
        message: String,
        needs_two_factor: Option<bool>,
    },
    Authenticated {
        creds: HashMap<String, String>,
        nickname: Option<String>,
        avatar: Option<String>,
    },
}

/// 严格裁决插件直接登录返回值：2FA 挑战与失败绝不误判为已登录，仅显式确认或合法凭据包允许落库。
pub(crate) fn evaluate_direct_auth(raw: &Value) -> DirectAuthDecision {
    if raw.get("needsTwoFactor").and_then(Value::as_bool) == Some(true)
        || raw.get("requiresTwoFactor").and_then(Value::as_bool) == Some(true)
    {
        let mut challenge = raw.as_object().cloned().unwrap_or_default();
        challenge.insert("ok".to_string(), Value::Bool(false));
        challenge.insert("loggedIn".to_string(), Value::Bool(false));
        challenge.insert("needsTwoFactor".to_string(), Value::Bool(true));
        return DirectAuthDecision::TwoFactorChallenge(Value::Object(challenge));
    }

    let Some(obj) = raw.as_object() else {
        return DirectAuthDecision::Failed {
            code: None,
            message: "登录验证未通过".to_string(),
            needs_two_factor: None,
        };
    };

    let explicit_ok = obj.get("ok").and_then(Value::as_bool);
    let explicit_logged_in = obj.get("loggedIn").and_then(Value::as_bool);
    let extract_err = || -> DirectAuthDecision {
        let message = obj
            .get("message")
            .or_else(|| obj.get("error"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("登录验证未通过")
            .to_string();
        let code = obj
            .get("code")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        let needs_two_factor = obj.get("needsTwoFactor").and_then(Value::as_bool);
        DirectAuthDecision::Failed {
            code,
            message,
            needs_two_factor,
        }
    };

    if explicit_ok != Some(true) || explicit_logged_in == Some(false) {
        return extract_err();
    }

    let mut creds = obj
        .get("credentials")
        .map(extract_string_map)
        .filter(|m| !m.is_empty())
        .unwrap_or_default();
    if creds.is_empty() {
        if let Some(c) = obj
            .get("cookie")
            .or_else(|| obj.get("credential"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            creds.insert("cookie".to_string(), c.to_string());
        }
    }

    let nickname = obj
        .get("nickname")
        .and_then(Value::as_str)
        .or_else(|| obj.get("profile").and_then(|p| p.get("nickname")).and_then(Value::as_str))
        .map(str::to_string);
    let avatar = obj
        .get("avatarUrl")
        .and_then(Value::as_str)
        .or_else(|| obj.get("profile").and_then(|p| p.get("avatarUrl")).and_then(Value::as_str))
        .map(str::to_string);

    DirectAuthDecision::Authenticated {
        creds,
        nickname,
        avatar,
    }
}

fn failed_auth_resp(
    code: Option<String>,
    message: String,
    needs_two_factor: Option<bool>,
) -> Response {
    let mut body = json!({
        "ok": false,
        "loggedIn": false,
        "error": message,
        "message": message,
    });
    if let Some(c) = code {
        body["code"] = Value::String(c);
    }
    if let Some(ntf) = needs_two_factor {
        body["needsTwoFactor"] = Value::Bool(ntf);
    }
    (StatusCode::UNAUTHORIZED, Json(body)).into_response()
}

pub(crate) async fn finish_direct_auth_resp(login: &LoginAttempt<'_>, raw: &Value) -> Response {
    match evaluate_direct_auth(raw) {
        DirectAuthDecision::TwoFactorChallenge(challenge) => {
            login.keep_challenge();
            ok(challenge)
        }
        DirectAuthDecision::Failed { code, message, needs_two_factor } => {
            failed_auth_resp(code, message, needs_two_factor)
        }
        DirectAuthDecision::Authenticated { creds, nickname, avatar } => {
            let (profile, membership) = match finalize_login_session(login, creds, nickname, avatar).await {
                Ok(Some(info)) => info,
                Ok(None) => return super::expired_session(),
                Err(e) => return login_error(e),
            };
            ok(json!({ "ok": true, "loggedIn": true, "profile": profile, "membership": membership }))
        }
    }
}

/// 2FA 验证码发送/切换渠道绝不允许直接落库或标记已登录。
pub(crate) fn evaluate_two_factor_send(raw: &Value) -> DirectAuthDecision {
    match evaluate_direct_auth(raw) {
        DirectAuthDecision::Authenticated { .. } => DirectAuthDecision::Failed {
            code: Some("invalid_two_factor_response".to_string()),
            message: "验证码发送接口不可直接完成登录".to_string(),
            needs_two_factor: None,
        },
        other => other,
    }
}

pub(crate) fn finish_two_factor_send_resp(login: &LoginAttempt<'_>, raw: &Value) -> Response {
    match evaluate_two_factor_send(raw) {
        DirectAuthDecision::TwoFactorChallenge(challenge) => {
            login.keep_challenge();
            ok(challenge)
        }
        DirectAuthDecision::Failed { code, message, needs_two_factor } => {
            failed_auth_resp(code, message, needs_two_factor)
        }
        DirectAuthDecision::Authenticated { .. } => unreachable!(),
    }
}

pub(crate) async fn handle_password_login(
    st: &BridgeState,
    id: &str,
    body: PasswordLoginBody,
) -> Response {
    let is_send = is_two_factor_send_request(&body);
    let continuing = is_send
        || clean_opt(&body.pending_token).is_some()
        || clean_opt(&body.two_factor).is_some()
        || clean_opt(&body.code).is_some();
    let login = match if continuing {
        st.plugin_manager.resume_login(id)
    } else {
        st.plugin_manager.begin_login(id)
    } {
        Ok(login) => login,
        Err(e) => return login_error(e),
    };
    let inspect = st.plugin_manager.inspect_auth(id).await;
    let method = select_password_auth_method(&inspect, &body);
    let payload = build_password_login_payload(&body);
    let raw = match login.invoke(&method, &[payload]).await {
        Ok(v) => v,
        Err(LoginFailure::Retry(e)) => return login_error(e),
        Err(LoginFailure::Host(e)) => return err_resp(StatusCode::BAD_REQUEST, e),
    };
    if is_send {
        finish_two_factor_send_resp(&login, &raw)
    } else {
        finish_direct_auth_resp(&login, &raw).await
    }
}

pub(crate) async fn handle_two_factor_send(
    st: &BridgeState,
    id: &str,
    body: TwoFactorSendBody,
) -> Response {
    if clean_opt(&body.pending_token).is_none() {
        return err_resp(StatusCode::BAD_REQUEST, "缺少双重认证挑战标识");
    }
    let login = match st.plugin_manager.resume_login(id) {
        Ok(login) => login,
        Err(e) => return login_error(e),
    };
    let inspect = st.plugin_manager.inspect_auth(id).await;
    let method = select_two_factor_send_method(&inspect);
    let payload = build_two_factor_send_payload(&body);
    let raw = match login.invoke(&method, &[payload]).await {
        Ok(v) => v,
        Err(LoginFailure::Retry(e)) => return login_error(e),
        Err(LoginFailure::Host(e)) => return err_resp(StatusCode::BAD_REQUEST, e),
    };
    finish_two_factor_send_resp(&login, &raw)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn password_payload_forwards_email_account_two_factor_and_pending_token() {
        let body = PasswordLoginBody {
            email: Some("  demo@example.test ".into()),
            password: Some("secret".into()),
            two_factor: Some(" 123456 ".into()),
            pending_token: Some(" tok-42 ".into()),
            prefer_two_step: Some(true),
            ..Default::default()
        };
        let payload = build_password_login_payload(&body);
        assert_eq!(payload["email"], "demo@example.test");
        assert_eq!(payload["account"], "demo@example.test");
        assert_eq!(payload["twoFactor"], "123456");
        assert_eq!(payload["code"], "123456");
        assert_eq!(payload["pendingToken"], "tok-42");
        assert_eq!(payload["preferTwoStep"], true);
        assert_eq!(payload["interactive"], false);
    }

    #[test]
    fn direct_auth_never_marks_two_factor_challenge_or_failure_as_logged_in() {
        let challenge = json!({
            "ok": false,
            "loggedIn": false,
            "needsTwoFactor": true,
            "pendingToken": "flow-99",
            "message": "请输入 6 位验证码"
        });
        match evaluate_direct_auth(&challenge) {
            DirectAuthDecision::TwoFactorChallenge(v) => {
                assert_eq!(v["ok"], false);
                assert_eq!(v["loggedIn"], false);
                assert_eq!(v["needsTwoFactor"], true);
                assert_eq!(v["pendingToken"], "flow-99");
            }
            other => panic!("expected 2FA challenge, got {other:?}"),
        }

        let failed = json!({ "ok": false, "code": "login_failed", "message": "密码错误" });
        assert!(matches!(evaluate_direct_auth(&failed), DirectAuthDecision::Failed { .. }));

        let ambiguous = json!({ "status": "unknown" });
        assert!(matches!(evaluate_direct_auth(&ambiguous), DirectAuthDecision::Failed { .. }));

        // 缺少 ok == true 时，即使 credentials 非空或 loggedIn == true 也必须严格拒绝。
        let missing_ok_with_creds = json!({
            "nickname": "无ok凭据",
            "credentials": { "cookie": "SID=1" }
        });
        assert!(matches!(
            evaluate_direct_auth(&missing_ok_with_creds),
            DirectAuthDecision::Failed { .. }
        ));

        let missing_ok_with_logged_in = json!({
            "loggedIn": true,
            "credentials": { "cookie": "SID=2" }
        });
        assert!(matches!(
            evaluate_direct_auth(&missing_ok_with_logged_in),
            DirectAuthDecision::Failed { .. }
        ));

        let ok_but_logged_out = json!({
            "ok": true,
            "loggedIn": false,
            "credentials": { "cookie": "SID=3" }
        });
        assert!(matches!(
            evaluate_direct_auth(&ok_but_logged_out),
            DirectAuthDecision::Failed { .. }
        ));

        let valid_ok = json!({
            "ok": true,
            "nickname": "已确认用户",
            "credentials": { "cookie": "SID=1" }
        });
        assert!(matches!(
            evaluate_direct_auth(&valid_ok),
            DirectAuthDecision::Authenticated { .. }
        ));
    }

    #[test]
    fn method_selection_prefers_generic_two_step_methods_when_requested() {
        let inspect = json!({
            "hasPasswordLogin": true,
            "twoStepBeginMethod": "storeLoginBegin",
            "twoStepVerifyMethod": "storeLoginVerify"
        });
        let step1 = PasswordLoginBody {
            email: Some("a@b.test".into()),
            password: Some("pw".into()),
            prefer_two_step: Some(true),
            ..Default::default()
        };
        assert_eq!(select_password_auth_method(&inspect, &step1), "storeLoginBegin");

        let step2 = PasswordLoginBody {
            pending_token: Some("tok-1".into()),
            code: Some("654321".into()),
            prefer_two_step: Some(true),
            ..Default::default()
        };
        assert_eq!(select_password_auth_method(&inspect, &step2), "storeLoginVerify");

        let default_mode = PasswordLoginBody {
            phone: Some("13800138000".into()),
            password: Some("pw".into()),
            ..Default::default()
        };
        assert_eq!(select_password_auth_method(&inspect, &default_mode), "passwordLogin");

        let inspect_with_send = json!({
            "hasPasswordLogin": true,
            "twoStepBeginMethod": "storeLoginBegin",
            "twoStepVerifyMethod": "storeLoginVerify",
            "twoStepSendMethod": "sendTwoFactorCode"
        });
        let resend = PasswordLoginBody {
            pending_token: Some("tok-1".into()),
            challenge_action: Some("switch_channel".into()),
            channel: Some("sms".into()),
            target_id: Some("2".into()),
            ..Default::default()
        };
        assert!(is_two_factor_send_request(&resend));
        assert_eq!(select_password_auth_method(&inspect_with_send, &resend), "sendTwoFactorCode");
        assert_eq!(select_password_auth_method(&inspect, &resend), "passwordLogin");
        let payload = build_password_login_payload(&resend);
        assert_eq!(payload["challengeAction"], "switch_channel");
        assert_eq!(payload["channel"], "sms");
        assert_eq!(payload["targetId"], "2");
    }

    #[test]
    fn two_factor_send_never_marks_session_authenticated() {
        let send_payload = build_two_factor_send_payload(&TwoFactorSendBody {
            pending_token: Some(" tok-9 ".into()),
            channel: Some("sms".into()),
            target_id: Some("2".into()),
            challenge_action: None,
        });
        assert_eq!(send_payload["pendingToken"], "tok-9");
        assert_eq!(send_payload["channel"], "sms");
        assert_eq!(send_payload["targetId"], "2");
        assert_eq!(send_payload["challengeAction"], "switch_channel");

        let forged_login = json!({
            "ok": true,
            "loggedIn": true,
            "credentials": { "cookie": "SHOULD_NEVER_COMMIT" }
        });
        assert!(matches!(
            evaluate_two_factor_send(&forged_login),
            DirectAuthDecision::Failed { .. }
        ));
    }
}
