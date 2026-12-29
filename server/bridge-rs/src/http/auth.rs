// 纯插件平台账号鉴权、会话持久化恢复与全方式登录路由（统一驱动 .codaplugin auth@1 能力）。

use super::{err_resp, ok, BridgeState};
use crate::runtime::plugin_manager::{LoginAttempt, LoginFailure};
use crate::domain::auth_store::{render_qr_png_base64, render_qr_svg};
use crate::domain::models::{ActiveSourceSummary, PluginEnableMode};
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::Json;
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::Arc;

fn extract_string_map(val: &Value) -> HashMap<String, String> {
    let mut out = HashMap::new();
    if let Some(obj) = val.as_object() {
        for (k, v) in obj {
            if let Some(s) = v.as_str() {
                out.insert(k.clone(), s.to_string());
            } else if !v.is_null() {
                out.insert(k.clone(), v.to_string());
            }
        }
    } else if let Some(s) = val.as_str() {
        if !s.trim().is_empty() {
            out.insert("cookie".to_string(), s.trim().to_string());
        }
    }
    out
}

fn detect_base64_image_mime(b64: &str) -> &'static str {
    let t = b64.trim_start();
    if t.starts_with("/9j/") { "image/jpeg" }
    else if t.starts_with("UklGR") { "image/webp" }
    else if t.starts_with("R0lGOD") { "image/gif" }
    else { "image/png" }
}

fn strip_data_url_prefix(raw: &str) -> String {
    raw.find("base64,").map_or_else(|| raw.trim().to_string(), |idx| raw[idx + 7..].trim().to_string())
}

async fn fetch_profile_and_membership_selective(
    st: &BridgeState,
    source_id: &str,
    scope: &crate::domain::session_scope::Scope,
    query_profile: bool,
    query_membership: bool,
) -> (Option<Value>, Option<Value>, bool, bool) {
    let query = |method: &'static str| st.plugin_manager.invoke_saved_auth(source_id, method, scope);
    let profile_res = if query_profile { query("getProfile").await } else { Ok(Value::Null) };
    let membership_res = if query_membership { query("getMembership").await } else { Ok(Value::Null) };
    let profile_ok = query_profile && profile_res.is_ok();
    let membership_ok = query_membership && membership_res.is_ok();
    let profile = profile_res.ok().filter(|v| !v.is_null());
    let membership = membership_res.ok().filter(|v| !v.is_null());
    (profile, membership, profile_ok, membership_ok)
}

fn login_error(message: &'static str) -> Response {
    err_resp(StatusCode::CONFLICT, message)
}

async fn finalize_login_session(
    login: &LoginAttempt<'_>,
    creds: HashMap<String, String>,
    fallback_nickname: Option<String>,
    fallback_avatar: Option<String>,
) -> Result<Option<(Option<Value>, Option<Value>)>, &'static str> {
    let restoration = login.invoke("restoreSession", &[json!(creds)]).await;
    if let Err(LoginFailure::Retry(e)) = restoration {
        return Err(e);
    }
    let (mut profile, membership) = login.profile(&creds).await?;
    if restoration.as_ref().is_ok_and(restore::rejected)
        && !restore::confirmed(profile.as_ref(), membership.as_ref())
    {
        return Ok(None);
    }
    let fb_nick = fallback_nickname.filter(|s| !s.trim().is_empty());
    let fb_av = fallback_avatar.filter(|s| !s.trim().is_empty());
    match profile.as_mut() {
        None => if let Some(nick) = fb_nick {
            profile = Some(json!({ "nickname": nick, "avatarUrl": fb_av.unwrap_or_default() }));
        },
        Some(Value::Object(map)) => {
            // 若插件 getProfile 返回占位 id=0 或空头像，保留登录态回调带来的真实昵称与头像
            let placeholder_id = map.get("id").and_then(Value::as_str).is_some_and(|s| matches!(s.trim(), "" | "0"));
            let no_avatar = map.get("avatarUrl").and_then(Value::as_str).map_or(true, |s| s.trim().is_empty());
            if placeholder_id { if let Some(nick) = fb_nick { map.insert("nickname".into(), Value::String(nick)); } }
            if no_avatar { if let Some(av) = fb_av { map.insert("avatarUrl".into(), Value::String(av)); } }
        }
        _ => {}
    }
    login.commit(creds, profile.clone(), membership.clone(), None)?;
    Ok(Some((profile, membership)))
}

fn expired_session() -> Response {
    use axum::response::IntoResponse;
    (StatusCode::UNAUTHORIZED, Json(json!({
        "ok": false, "loggedIn": false, "status": "expired",
        "error": "登录会话已失效，请重新登录", "message": "登录会话已失效，请重新登录"
    }))).into_response()
}

#[cfg(test)]
#[path = "login_race.rs"]
mod login_race;
#[path = "auth_direct.rs"]
mod direct;
#[path = "restore.rs"]
mod restore;
#[path = "web_grant.rs"]
mod web_grant;
pub(crate) use web_grant::origin as web_grant_origin;
pub(crate) use direct::{PasswordLoginBody, TwoFactorSendBody};
pub use restore::restore_saved_sessions;
pub(super) use restore::restore_package;

async fn build_source_auth_state(st: &BridgeState, src: &ActiveSourceSummary) -> Value {
    let source_id = src.id.as_str();
    let enabled = src.mode != PluginEnableMode::Disabled;
    let inspect = if enabled {
        st.plugin_manager.inspect_auth(source_id).await
    } else {
        json!({ "supported": false })
    };
    let scope = st.auth_store.scope(source_id);
    let saved = st.auth_store.get(source_id).filter(|s| st.plugin_manager.saved_session_allowed(source_id, s));
    let mut logged_in = saved.is_some();
    let mut profile = saved.as_ref().and_then(|s| s.profile.clone());
    let mut membership = saved.as_ref().and_then(|s| s.membership.clone());

    if enabled {
        if let Some(ref sess) = saved {
            let has_profile = inspect.get("hasProfile").and_then(Value::as_bool).unwrap_or(false);
            let has_membership = inspect.get("hasMembership").and_then(Value::as_bool).unwrap_or(false);
            let missing_avatar = profile
                .as_ref()
                .and_then(|p| p.get("avatarUrl"))
                .and_then(Value::as_str)
                .map_or(true, |s| s.trim().is_empty());
            let need_profile = has_profile && !sess.profile_checked && (profile.is_none() || missing_avatar);
            let need_membership = has_membership && !sess.membership_checked && membership.is_none();
            if need_profile || need_membership {
                let (p, m, profile_ok, membership_ok) = fetch_profile_and_membership_selective(
                    st, source_id, &scope, need_profile, need_membership,
                ).await;
                if p.is_some() || m.is_some() || profile_ok || membership_ok {
                    // 按接口粒度分别记录完成态：单侧成功即不再重复查该项，报错侧保持未探测以便下次仅重试失败项。
                    st.auth_store.update_current_profile(
                        source_id, &scope, p.clone(), m.clone(), profile_ok, membership_ok,
                    );
                    profile = p.or(profile);
                    membership = m.or(membership);
                }
            }
        } else if !inspect["webLoginAuthorizeUrl"].is_string()
            && !(inspect["webLoginUrl"].is_string()
                && src.profile.as_ref().is_some_and(|p| p["playback"]["webPlayer"].is_object()))
            && st.auth_store.for_restore(source_id).is_none()
            && inspect.get("hasProfile").and_then(|v| v.as_bool()).unwrap_or(false) {
            if let Ok(p) = st
                .plugin_manager
                .invoke_capability(source_id, "auth@1", "getProfile", &[json!({})])
                .await
            {
                if !p.is_null() && p.get("nickname").and_then(|v| v.as_str()).is_some() {
                    logged_in = true;
                    profile = Some(p);
                }
            }
        }
    }

    let brand_color = src
        .brand_color
        .as_deref()
        .or_else(|| src.palette.as_ref().map(|p| p[0].as_str()))
        .unwrap_or("#5E9EFF");

    if !scope.current() { return json!({ "enabled": enabled, "loggedIn": false }); }
    json!({
        "sourceId": source_id,
        "pluginId": src.plugin_id,
        "builtIn": false,
        "enabled": enabled,
        "brandColor": brand_color,
        "description": src.description.clone().unwrap_or_default(),
        "iconUrl": src.icon_url,
        "supported": inspect.get("supported").and_then(|v| v.as_bool()).unwrap_or(false),
        "loggedIn": logged_in,
        "qr": inspect.get("qr").and_then(|v| v.as_bool()).unwrap_or(false),
        "sms": inspect.get("sms").and_then(|v| v.as_bool()).unwrap_or(false),
        "password": inspect.get("password").and_then(|v| v.as_bool()).unwrap_or(false),
        "twoStep": inspect.get("twoStep").and_then(|v| v.as_bool()).unwrap_or(false),
        "twoStepSendMethod": inspect.get("twoStepSendMethod").cloned().unwrap_or(Value::Null),
        "passwordAccountKind": inspect.get("passwordAccountKind").cloned().unwrap_or(Value::Null),
        "requiresCountryCode": inspect.get("requiresCountryCode").cloned().unwrap_or(Value::Null),
        "passwordRequiresNativeAddon": inspect.get("passwordRequiresNativeAddon").and_then(|v| v.as_bool()).unwrap_or(false),
        "localQuick": inspect.get("localQuick").and_then(|v| v.as_bool()).unwrap_or(false),
        "cookie": inspect.get("cookie").and_then(|v| v.as_bool()).unwrap_or(false),
        "webLogin": inspect.get("webLogin").and_then(|v| v.as_bool()).unwrap_or(false),
        "webAuthorizationReady": web_grant::origin(&inspect).is_some(),
        "webLoginAuthorizeUrl": inspect.get("webLoginAuthorizeUrl").and_then(Value::as_str),
        "webLoginUrl": inspect.get("webLoginUrl").cloned().unwrap_or(Value::Null),
        "webLoginTitle": inspect.get("webLoginTitle").cloned().unwrap_or(Value::Null),
        "webLoginHint": inspect.get("webLoginHint").cloned().unwrap_or(Value::Null),
        "webLoginExtractScript": inspect.get("webLoginExtractScript").cloned().unwrap_or(Value::Null),
        "webLoginTokenLabel": inspect.get("webLoginTokenLabel").cloned().unwrap_or(Value::Null),
        "loginButtonLabel": inspect.get("loginButtonLabel").cloned().unwrap_or(Value::Null),
        "qrChannels": inspect.get("qrChannels").cloned().unwrap_or_else(|| json!([])),
        "hasLibrary": inspect.get("hasLibrary").and_then(|v| v.as_bool()).unwrap_or(false),
        "supportsSetLiked": inspect.get("supportsSetLiked").and_then(Value::as_bool).unwrap_or(false),
        "hasLogout": inspect.get("hasLogout").and_then(|v| v.as_bool()).unwrap_or(false),
        "profile": profile,
        "membership": membership,
        "updatedAt": saved.map(|s| s.updated_at),
    })
}

pub(crate) async fn get_auth_summary(State(st): State<Arc<BridgeState>>) -> Response {
    let sources = st.plugin_manager.list_all_installed_sources();
    use futures_util::stream::{self, StreamExt};
    let items: Vec<_> = stream::iter(sources)
        .map(|src| {
            let st = st.clone();
            async move {
                let auth = build_source_auth_state(&st, &src).await;
                json!({ "source": src, "auth": auth })
            }
        })
        .buffered(4)
        .collect()
        .await;
    ok(json!({ "platforms": items }))
}

pub(crate) async fn get_source_auth_state(
    State(st): State<Arc<BridgeState>>,
    Path(id): Path<String>,
) -> Response {
    let Some(src) = st
        .plugin_manager
        .list_all_installed_sources()
        .into_iter()
        .find(|s| s.id == id)
    else {
        return err_resp(StatusCode::NOT_FOUND, format!("音源未安装或不存在: {id}"));
    };
    ok(build_source_auth_state(&st, &src).await)
}

#[derive(Deserialize, Default)]
pub(crate) struct CreateQrBody {
    channel: Option<String>,
}

pub(crate) async fn create_qr_login(
    State(st): State<Arc<BridgeState>>,
    Path(id): Path<String>,
    body: Option<Json<CreateQrBody>>,
) -> Response {
    let channel = body.and_then(|b| b.0.channel);
    let args: Vec<Value> = match channel.filter(|c| !c.trim().is_empty()) {
        Some(ch) => vec![Value::String(ch)],
        None => Vec::new(),
    };
    let login = match st.plugin_manager.begin_login(&id) { Ok(login) => login, Err(e) => return login_error(e) };
    let raw = match login.invoke("createQr", &args).await {
        Ok(v) => v,
        Err(LoginFailure::Retry(e)) => return login_error(e),
        Err(LoginFailure::Host(e)) => return err_resp(StatusCode::BAD_REQUEST, e),
    };
    let key = raw.get("key").or_else(|| raw.get("sessionId")).and_then(|v| v.as_str()).unwrap_or("").to_string();
    if let Err(e) = login.register_qr_challenge(key.clone()) {
        return login_error(e);
    }
    let qr_url = raw.get("url").or_else(|| raw.get("qrUrl")).or_else(|| raw.get("qrcode")).and_then(|v| v.as_str()).map(str::to_string);
    let prompt = raw.get("prompt").or_else(|| raw.get("message")).and_then(|v| v.as_str()).map(str::to_string);
    let mut image_base64 = raw.get("imageBase64").or_else(|| raw.get("qrImageBase64")).and_then(|v| v.as_str()).filter(|s| !s.trim().is_empty()).map(strip_data_url_prefix);
    let mut qr_svg: Option<String> = None;

    if let Some(ref content) = qr_url {
        qr_svg = render_qr_svg(content);
        if image_base64.is_none() {
            image_base64 = render_qr_png_base64(content);
        }
    }

    let image_data_url = image_base64
        .as_ref()
        .map(|b64| format!("data:{};base64,{b64}", detect_base64_image_mime(b64)));

    ok(json!({
        "key": key,
        "url": qr_url,
        "imageBase64": image_base64,
        "imageDataUrl": image_data_url,
        "qrSvg": qr_svg,
        "prompt": prompt,
    }))
}

#[derive(Deserialize)]
pub(crate) struct QrKeyBody {
    key: String,
}

pub(crate) async fn poll_qr_login(
    State(st): State<Arc<BridgeState>>,
    Path(id): Path<String>,
    Json(body): Json<QrKeyBody>,
) -> Response {
    let login = match st.plugin_manager.resume_qr_login(&id, body.key.clone()) {
        Ok(login) => login,
        Err(e) => return login_error(e),
    };
    let raw = match login.invoke("checkLogin", &[Value::String(body.key)])
        .await
    {
        Ok(v) => v,
        Err(LoginFailure::Retry(e)) => return login_error(e),
        Err(LoginFailure::Host(e)) => return err_resp(StatusCode::BAD_REQUEST, e),
    };

    let status = raw.get("status").and_then(|v| v.as_str()).unwrap_or("waiting").to_string();
    let nickname = raw.get("nickname").and_then(|v| v.as_str()).map(|s| s.to_string());
    let avatar = raw.get("avatarUrl").and_then(|v| v.as_str()).map(|s| s.to_string());
    let message = raw.get("message").and_then(|v| v.as_str()).map(|s| s.to_string());

    if status == "confirmed" || status == "success" {
        let creds = raw.get("credentials").map(extract_string_map).unwrap_or_default();
        let (profile, membership) = match finalize_login_session(&login, creds, nickname.clone(), avatar).await {
            Ok(Some(info)) => info,
            Ok(None) => return expired_session(),
            Err(e) => return login_error(e),
        };
        let resolved_nick = profile
            .as_ref()
            .and_then(|p| p.get("nickname"))
            .and_then(|v| v.as_str())
            .map(|s| s.to_string())
            .or(nickname);
        return ok(json!({
            "status": "confirmed",
            "nickname": resolved_nick,
            "message": message,
            "profile": profile,
            "membership": membership,
        }));
    }

    if let Err(e) = login.keep_qr_challenge() {
        return login_error(e);
    }
    ok(json!({ "status": status, "nickname": nickname, "message": message }))
}

pub(crate) async fn cancel_qr_login(
    State(st): State<Arc<BridgeState>>,
    Path(id): Path<String>,
    Json(body): Json<QrKeyBody>,
) -> Response {
    st.plugin_manager.cancel_qr_login(&id, &body.key).await;
    ok(json!({ "ok": true }))
}

#[derive(Deserialize)]
pub(crate) struct SmsSendBody {
    phone: String,
    #[serde(rename = "countryCode")]
    country_code: Option<String>,
}

pub(crate) async fn send_sms_code(
    State(st): State<Arc<BridgeState>>,
    Path(id): Path<String>,
    Json(body): Json<SmsSendBody>,
) -> Response {
    let payload = json!({
        "phone": body.phone.trim(),
        "countryCode": body.country_code.unwrap_or_else(|| "86".to_string()),
    });
    let login = match st.plugin_manager.begin_login(&id) { Ok(login) => login, Err(e) => return login_error(e) };
    match login.invoke("sendSmsCode", &[payload]).await {
        Ok(res) => {
            login.keep_challenge();
            ok(json!({ "ok": true, "result": res, "message": res.get("message").cloned().unwrap_or(Value::Null) }))
        }
        Err(LoginFailure::Retry(e)) => login_error(e),
        Err(LoginFailure::Host(e)) => err_resp(StatusCode::BAD_REQUEST, e),
    }
}

#[derive(Deserialize)]
pub(crate) struct SmsLoginBody {
    phone: String,
    #[serde(rename = "countryCode")]
    country_code: Option<String>,
    code: String,
}

pub(crate) async fn sms_login(
    State(st): State<Arc<BridgeState>>,
    Path(id): Path<String>,
    Json(body): Json<SmsLoginBody>,
) -> Response {
    let payload = json!({
        "phone": body.phone.trim(),
        "countryCode": body.country_code.unwrap_or_else(|| "86".to_string()),
        "code": body.code.trim(),
    });
    let login = match st.plugin_manager.resume_login(&id) { Ok(login) => login, Err(e) => return login_error(e) };
    let raw = match login.invoke("smsLogin", &[payload])
        .await
    {
        Ok(v) => v,
        Err(LoginFailure::Retry(e)) => return login_error(e),
        Err(LoginFailure::Host(e)) => return err_resp(StatusCode::BAD_REQUEST, e),
    };
    direct::finish_direct_auth_resp(&login, &raw).await
}

pub(crate) async fn password_login(
    State(st): State<Arc<BridgeState>>,
    Path(id): Path<String>,
    Json(body): Json<PasswordLoginBody>,
) -> Response {
    direct::handle_password_login(&st, &id, body).await
}

pub(crate) async fn two_factor_send(
    State(st): State<Arc<BridgeState>>,
    Path(id): Path<String>,
    Json(body): Json<TwoFactorSendBody>,
) -> Response {
    direct::handle_two_factor_send(&st, &id, body).await
}

pub(crate) async fn get_local_accounts(
    State(st): State<Arc<BridgeState>>,
    Path(id): Path<String>,
) -> Response {
    match st
        .plugin_manager
        .invoke_capability(&id, "auth@1", "detectLocalAccounts", &[])
        .await
    {
        Ok(data) => ok(data),
        Err(_) => ok(json!({ "supported": false, "protocolAvailable": false, "accounts": [] })),
    }
}

#[derive(Deserialize)]
pub(crate) struct LocalQuickBody {
    uin: String,
    #[serde(rename = "sessionToken")]
    session_token: String,
}

pub(crate) async fn local_quick_login(
    State(st): State<Arc<BridgeState>>,
    Path(id): Path<String>,
    Json(body): Json<LocalQuickBody>,
) -> Response {
    let payload = json!({
        "uin": body.uin.trim(),
        "sessionToken": body.session_token.trim(),
    });
    let login = match st.plugin_manager.begin_login(&id) { Ok(login) => login, Err(e) => return login_error(e) };
    let raw = match login.invoke("localQuickLogin", &[payload])
        .await
    {
        Ok(v) => v,
        Err(LoginFailure::Retry(e)) => return login_error(e),
        Err(LoginFailure::Host(e)) => return err_resp(StatusCode::BAD_REQUEST, e),
    };
    direct::finish_direct_auth_resp(&login, &raw).await
}

#[derive(Deserialize)]
pub(crate) struct CookieLoginBody {
    cookie: Option<String>,
    credentials: Option<Value>,
    #[serde(rename = "methodId")]
    method_id: Option<String>,
    #[serde(rename = "authorizationUrl")]
    authorization_url: Option<String>,
    #[serde(rename = "pluginId")]
    plugin_id: Option<String>,
}

pub(crate) async fn cookie_login(
    State(st): State<Arc<BridgeState>>,
    Path(id): Path<String>,
    Json(body): Json<CookieLoginBody>,
) -> Response {
    if body.authorization_url.is_some() {
        return web_grant::complete(&st, &id, body).await;
    }
    let login = match st.plugin_manager.begin_login(&id) { Ok(login) => login, Err(e) => return login_error(e) };
    let mut creds = body.credentials.as_ref().map(extract_string_map).unwrap_or_default();
    if let Some(ref c) = body.cookie {
        let trimmed = c.trim();
        if !trimmed.is_empty() {
            creds.insert("cookie".to_string(), trimmed.to_string());
        }
    }
    if creds.is_empty() {
        return err_resp(StatusCode::BAD_REQUEST, "请填写有效的 Cookie 或凭据内容");
    }

    let inspect = st.plugin_manager.inspect_auth(&id).await;
    let creds_val = serde_json::to_value(&creds).unwrap_or_else(|_| json!({}));

    // 区分旧插件确实没有校验方法与探测失败，后者不可跳过校验写入会话。
    let Some(has_validate) = inspect.get("hasValidate").and_then(Value::as_bool) else {
        return err_resp(StatusCode::BAD_REQUEST, "无法读取插件认证能力，请稍后再试");
    };
    if inspect["webLoginAuthorizeUrl"].is_string() && (!has_validate || inspect["hasRestoreSession"] != true) {
        return err_resp(StatusCode::BAD_REQUEST, "插件缺少网页授权校验或会话恢复方法");
    }
    if has_validate {
        match login.invoke("validate", std::slice::from_ref(&creds_val))
            .await
        {
            Ok(Value::Bool(true)) => {}
            Err(LoginFailure::Retry(e)) => return login_error(e),
            _ => return err_resp(StatusCode::UNAUTHORIZED, "凭据校验未通过或已失效"),
        }
    }

    let has_cred_login = inspect.get("hasCredentialLogin").and_then(Value::as_bool).unwrap_or(false);
    let raw_cookie = creds
        .get("cookie")
        .or_else(|| creds.get("qplugCredential"))
        .map(|s| s.trim().to_string())
        .unwrap_or_default();
    let method_val = body.method_id.map(Value::String).unwrap_or(Value::Null);
    if !has_validate && has_cred_login && raw_cookie.is_empty() {
        return err_resp(StatusCode::BAD_REQUEST, "请填写有效的 Cookie 或凭据内容");
    }
    if !raw_cookie.is_empty() {
        match login.invoke("credentialLogin", &[Value::String(raw_cookie), method_val]).await {
            Ok(v) if v == false || v["ok"] == false => return err_resp(StatusCode::UNAUTHORIZED, "凭据校验未通过或已失效"),
            Ok(v) => {
                if let Some(extra) = v.get("credentials").map(extract_string_map) {
                    creds.extend(extra);
                }
            }
            Err(LoginFailure::Retry(e)) => return login_error(e),
            Err(LoginFailure::Host(e)) if has_cred_login || (!e.contains("未实现方法") && !e.contains("不支持能力")) => {
                return err_resp(StatusCode::UNAUTHORIZED, format!("凭据校验未通过: {e}"));
            }
            Err(_) => {}
        }
    }

    let creds_val = serde_json::to_value(&creds).unwrap_or_else(|_| json!({}));
    match login.invoke("restoreSession", &[creds_val]).await {
        Ok(value) if !restore::rejected(&value) => {}
        Err(LoginFailure::Retry(e)) => return login_error(e),
        _ => return err_resp(StatusCode::UNAUTHORIZED, "恢复登录会话失败"),
    }

    let (mut profile, membership) = match login.profile(&creds).await {
        Ok(info) => info,
        Err(e) => return login_error(e),
    };
    if profile.is_none() {
        let fallback_name = st
            .plugin_manager
            .get_source_runtime(&id)
            .map(|r| format!("{}听友", r.short_name))
            .unwrap_or_else(|| "已认证听友".to_string());
        profile = Some(json!({ "nickname": fallback_name }));
    }
    if let Err(e) = login.commit(creds, profile.clone(), membership.clone(), None) {
        return login_error(e);
    }
    ok(json!({
        "ok": true,
        "loggedIn": true,
        "profile": profile,
        "membership": membership,
    }))
}

pub(crate) async fn logout_auth(
    State(st): State<Arc<BridgeState>>,
    Path(id): Path<String>,
) -> Response {
    st.plugin_manager.discard_pending_login_cookies(&id).await;
    let scope = st.auth_store.scope(&id);
    if st.auth_store.get(&id).is_some() {
        let _ = st.plugin_manager.invoke_saved_auth(&id, "revoke", &scope).await;
    }
    let _ = st
        .plugin_manager
        .invoke_capability(&id, "auth@1", "logout", &[])
        .await;
    if let Err(e) = st.auth_store.remove(&id) {
        return err_resp(StatusCode::INTERNAL_SERVER_ERROR, e);
    }
    ok(json!({ "ok": true, "loggedIn": false }))
}
