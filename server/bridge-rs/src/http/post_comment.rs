// 只向原曲所属的已登录音源提交一次评论，拒绝跨源写入和未确认的回执。
use super::{media::rewrite_item_cover_proxy, ok, BridgeState};
use axum::{
    extract::{rejection::JsonRejection, Path, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    Json,
};
use serde_json::{json, Value};
use std::{sync::Arc, time::Duration};

pub(super) fn can_post(st: &BridgeState, source: &str) -> bool {
    st.plugin_manager
        .get_source_runtime(source)
        .is_some_and(|s| !s.post_capability.is_empty())
}

fn error(status: StatusCode, code: &str, message: &str) -> Response {
    (
        status,
        Json(json!({"ok":false, "code":code, "error":message})),
    )
        .into_response()
}

fn login_required() -> Response {
    error(
        StatusCode::UNAUTHORIZED,
        "login_required",
        "请先登录该平台账号后再发表评论",
    )
}

fn account_changed() -> Response {
    error(
        StatusCode::CONFLICT,
        "account_changed",
        "账号已变化，发表结果待确认，请刷新评论",
    )
}

fn unsupported() -> Response {
    error(
        StatusCode::NOT_IMPLEMENTED,
        "comment_unsupported",
        "当前来源暂不支持发表评论",
    )
}

fn input(body: &Value, track: &str) -> Option<Value> {
    let content = body["content"].as_str()?.trim();
    if content.is_empty() || content.chars().count() > 2000 || track.trim().is_empty() {
        return None;
    }
    let mut args = json!({"trackId": track, "content": content});
    if let Some(reply) = body.get("replyToCommentId") {
        let id = reply.as_str()?.trim();
        if id.is_empty() || id.chars().count() > 256 {
            return None;
        }
        args["replyToCommentId"] = json!(id);
    }
    Some(args)
}

pub(crate) async fn post_comment(
    State(st): State<Arc<BridgeState>>,
    Path((source, id)): Path<(String, String)>,
    body: Result<Json<Value>, JsonRejection>,
) -> Response {
    let Some(args) = body
        .ok()
        .and_then(|v| input(&v, &id))
        .filter(|_| !source.trim().is_empty())
    else {
        return error(StatusCode::BAD_REQUEST, "invalid_comment", "评论参数无效");
    };
    let Some(rt) = st
        .plugin_manager
        .get_source_runtime(&source)
        .filter(|s| !s.post_capability.is_empty())
    else {
        return unsupported();
    };
    let scope = st.auth_store.scope(&source);
    if st.auth_store.get(&source).is_none() {
        return login_required();
    }
    let result = tokio::time::timeout(
        Duration::from_secs(10),
        st.plugin_manager
            .invoke_post_comment(&source, &rt.post_capability, args, &scope),
    )
    .await;
    // 本次明确撤权会主动使旧代次失效，不能把它误报为切号。
    if matches!(result, Ok(Ok(None))) {
        return login_required();
    }
    if !scope.current() {
        return account_changed();
    }
    let failed = || {
        error(
            StatusCode::BAD_GATEWAY,
            "comment_failed",
            "未确认发表结果，请刷新评论",
        )
    };
    let mut item = match result {
        Ok(Ok(Some(item))) => item,
        Ok(Err(e)) if e.contains("account_changed") => return account_changed(),
        Ok(Err(e)) if e == "comment_unsupported" => return unsupported(),
        Ok(Err(e)) if e.contains("login_required") => return login_required(),
        _ => return failed(),
    };
    if item["code"] == "account_changed" || item["reason"] == "account_changed" {
        return account_changed();
    }
    if item["code"] == "login_required" || item["reason"] == "login_required" {
        return login_required();
    }
    if item["supported"] == false || item["code"] == "comment_unsupported" {
        return unsupported();
    }
    if item["ok"] == false
        || !item["error"].is_null()
        || !item["content"]
            .as_str()
            .is_some_and(|s| !s.trim().is_empty())
        || !item["id"].as_str().is_some_and(|s| !s.trim().is_empty())
    {
        return failed();
    }
    rewrite_item_cover_proxy(&mut item);
    st.media_cache.remove_prefix(&format!(
        "comment_count:{}:{id}:",
        source.to_ascii_lowercase()
    ));
    ok(json!({"ok": true, "comment": item}))
}
