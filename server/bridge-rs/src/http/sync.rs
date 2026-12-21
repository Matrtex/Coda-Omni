// 跨端收藏与歌单快照读写同步 HTTP 路由。

use super::{err_resp, ok, BridgeState};
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::Response;
use axum::Json;
use serde::Deserialize;
use serde_json::{json, Value};
use std::fs;
use std::sync::Arc;

pub(crate) async fn pull_sync(State(st): State<Arc<BridgeState>>) -> Response {
    if !st.sync_path.exists() {
        return ok(json!({ "snapshot": null }));
    }
    match fs::read_to_string(&st.sync_path)
        .ok()
        .and_then(|s| serde_json::from_str::<Value>(&s).ok())
    {
        Some(snap) => ok(json!({ "snapshot": snap })),
        None => ok(json!({ "snapshot": null })),
    }
}

#[derive(Deserialize)]
pub(crate) struct SyncPutBody {
    snapshot: Option<Value>,
}

pub(crate) async fn push_sync(
    State(st): State<Arc<BridgeState>>,
    Json(body): Json<SyncPutBody>,
) -> Response {
    let Some(snap) = body.snapshot else {
        return err_resp(StatusCode::BAD_REQUEST, "同步快照格式无效");
    };
    if snap.get("version").and_then(|v| v.as_i64()) != Some(1) {
        return err_resp(StatusCode::BAD_REQUEST, "同步快照格式无效");
    }
    if let Ok(text) = serde_json::to_string_pretty(&snap) {
        if let Err(e) = fs::write(&st.sync_path, text) {
            return err_resp(StatusCode::INTERNAL_SERVER_ERROR, format!("写入同步快照失败: {e}"));
        }
    }
    let updated_at = snap.get("updatedAt").cloned().unwrap_or(Value::from(0));
    ok(json!({ "ok": true, "updatedAt": updated_at }))
}
