// 内置音乐平台鉴权桥接辅助模块：承接内置适配器的扫码登录、Cookie 校验、资料查询与会话持久化。

use super::{err_resp, ok, BridgeState};
use crate::domain::auth_store::{render_qr_png_base64, render_qr_svg};
use axum::http::StatusCode;
use axum::response::Response;
use serde_json::{json, Value};
use std::collections::HashMap;

pub(crate) fn saved_cookie(st: &BridgeState, source_id: &str) -> Option<String> {
    st.auth_store
        .get(source_id)
        .and_then(|s| s.credentials.get("cookie").cloned())
        .filter(|c| !c.trim().is_empty())
}

pub(crate) fn is_builtin_source(st: &BridgeState, source_id: &str) -> bool {
    st.builtin_enabled
        && st.plugin_manager.get_source_runtime(source_id).is_none()
        && st.providers.is_builtin(source_id)
}

pub(crate) async fn build_builtin_auth_state(st: &BridgeState, source_id: &str) -> Value {
    let inspect = st.providers.inspect_auth(source_id);
    let saved = st.auth_store.get(source_id);
    let mut profile = saved.as_ref().and_then(|s| s.profile.clone());
    let mut membership = saved.as_ref().and_then(|s| s.membership.clone());

    if let Some(ref sess) = saved {
        let missing_avatar = profile
            .as_ref()
            .and_then(|p| p.get("avatarUrl"))
            .and_then(|v| v.as_str())
            .map(|s| s.trim().is_empty())
            .unwrap_or(true);
        if profile.is_none() || missing_avatar {
            if let Some(cookie) = sess.credentials.get("cookie") {
                let (p, m) = st
                    .providers
                    .get_profile(&st.http_client, source_id, cookie)
                    .await;
                if p.is_some() || m.is_some() {
                    st.auth_store.update_profile(source_id, p.clone(), m.clone());
                    profile = p.or(profile);
                    membership = m.or(membership);
                }
            }
        }
    }

    let meta = st.providers.find_meta(source_id);
    json!({
        "sourceId": source_id,
        "builtIn": true,
        "enabled": st.providers.is_enabled(source_id),
        "brandColor": meta.map(|m| m.brand_color).unwrap_or("#FA2D48"),
        "description": meta.map(|m| m.description).unwrap_or(""),
        "supported": inspect.get("supported").and_then(|v| v.as_bool()).unwrap_or(false),
        "loggedIn": saved.is_some(),
        "qr": inspect.get("qr").and_then(|v| v.as_bool()).unwrap_or(false),
        "sms": false,
        "cookie": inspect.get("cookie").and_then(|v| v.as_bool()).unwrap_or(false),
        "webLogin": inspect.get("webLogin").and_then(|v| v.as_bool()).unwrap_or(false),
        "webLoginUrl": inspect.get("webLoginUrl").cloned().unwrap_or(Value::Null),
        "qrChannels": inspect.get("qrChannels").cloned().unwrap_or_else(|| json!([])),
        "hasLibrary": inspect.get("hasLibrary").and_then(|v| v.as_bool()).unwrap_or(false),
        "hasLogout": inspect.get("hasLogout").and_then(|v| v.as_bool()).unwrap_or(false),
        "profile": profile,
        "membership": membership,
        "updatedAt": saved.map(|s| s.updated_at),
    })
}

pub(crate) async fn create_builtin_qr(
    st: &BridgeState,
    source_id: &str,
    channel: Option<&str>,
) -> Response {
    let raw = match st.providers.create_qr(&st.http_client, source_id, channel).await {
        Ok(v) => v,
        Err(e) => return err_resp(StatusCode::BAD_REQUEST, e),
    };
    let key = raw.get("key").and_then(|v| v.as_str()).unwrap_or("").to_string();
    let qr_url = raw.get("url").and_then(|v| v.as_str()).map(|s| s.to_string());
    let prompt = raw.get("prompt").and_then(|v| v.as_str()).map(|s| s.to_string());

    let mut image_base64 = raw
        .get("imageBase64")
        .and_then(|v| v.as_str())
        .filter(|s| !s.trim().is_empty())
        .map(|s| s.trim().to_string());
    let mut qr_svg = None;
    if let Some(ref content) = qr_url {
        qr_svg = render_qr_svg(content);
        if image_base64.is_none() {
            image_base64 = render_qr_png_base64(content);
        }
    }
    let image_data_url = image_base64.as_ref().map(|b| format!("data:image/png;base64,{b}"));

    ok(json!({
        "key": key,
        "url": qr_url,
        "imageBase64": image_base64,
        "imageDataUrl": image_data_url,
        "qrSvg": qr_svg,
        "prompt": prompt,
    }))
}

pub(crate) async fn poll_builtin_qr(st: &BridgeState, source_id: &str, key: &str) -> Response {
    let raw = match st.providers.poll_qr(&st.http_client, source_id, key).await {
        Ok(v) => v,
        Err(e) => return err_resp(StatusCode::BAD_REQUEST, e),
    };
    let status = raw.get("status").and_then(|v| v.as_str()).unwrap_or("waiting");
    let nickname = raw.get("nickname").and_then(|v| v.as_str()).map(|s| s.to_string());
    let message = raw.get("message").and_then(|v| v.as_str()).map(|s| s.to_string());

    if status == "confirmed" {
        let cookie = raw
            .get("credentials")
            .and_then(|c| c.get("cookie"))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let mut creds = HashMap::new();
        if !cookie.is_empty() {
            creds.insert("cookie".to_string(), cookie.clone());
        }
        let (mut profile, membership) = st
            .providers
            .get_profile(&st.http_client, source_id, &cookie)
            .await;
        if profile.is_none() {
            if let Some(ref nick) = nickname {
                let av = raw.get("avatarUrl").and_then(|v| v.as_str()).unwrap_or("");
                profile = Some(json!({ "nickname": nick, "avatarUrl": av }));
            }
        }
        st.auth_store
            .save(source_id, creds, profile.clone(), membership.clone());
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

    ok(json!({
        "status": status,
        "nickname": nickname,
        "message": message,
    }))
}

pub(crate) async fn cookie_builtin_login(
    st: &BridgeState,
    source_id: &str,
    cookie: String,
) -> Response {
    let trimmed = cookie.trim().to_string();
    if trimmed.is_empty() {
        return err_resp(StatusCode::BAD_REQUEST, "请填写有效的 Cookie 或登录令牌");
    }
    if source_id == "itunes" {
        let Some(mut_token) = crate::providers::apple_music::extract_media_user_token(&trimmed) else {
            return err_resp(
                StatusCode::BAD_REQUEST,
                "未检测到有效的 Apple Music media-user-token，请先在 Apple 官方页面登录并复制令牌",
            );
        };
        return match crate::providers::apple_music::verify_and_get_profile(&st.http_client, &mut_token).await {
            Ok((profile, membership)) => {
                let mut creds = HashMap::new();
                creds.insert("cookie".to_string(), format!("media-user-token={mut_token}"));
                st.auth_store
                    .save(source_id, creds, Some(profile.clone()), membership.clone());
                ok(json!({
                    "ok": true,
                    "loggedIn": true,
                    "profile": profile,
                    "membership": membership,
                }))
            }
            Err(msg) => err_resp(StatusCode::UNAUTHORIZED, msg),
        };
    }
    let (mut profile, membership) = st
        .providers
        .get_profile(&st.http_client, source_id, &trimmed)
        .await;
    if profile.is_none() {
        let fallback_name = st
            .providers
            .find_meta(source_id)
            .map(|m| format!("{}听友", m.short_name))
            .unwrap_or_else(|| "已认证听友".to_string());
        profile = Some(json!({ "nickname": fallback_name }));
    }
    let mut creds = HashMap::new();
    creds.insert("cookie".to_string(), trimmed);
    st.auth_store
        .save(source_id, creds, profile.clone(), membership.clone());
    ok(json!({
        "ok": true,
        "loggedIn": true,
        "profile": profile,
        "membership": membership,
    }))
}
