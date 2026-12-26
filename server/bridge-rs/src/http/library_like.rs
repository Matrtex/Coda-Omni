// 云端红心收藏回写路由（POST /api/library/like）与曲目热度值 popularity（0..=100）归一化透传。

use super::{err_resp, ok, scoped_response, BridgeState};
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::Response;
use axum::Json;
use serde::Deserialize;
use serde_json::{json, Value};
use std::sync::Arc;
use std::time::Duration;

const SET_LIKED_TIMEOUT_MS: u64 = 8_000;

/// 保留并归一化插件曲目自带的可选 `popularity`（0..=100 整数）；缺省或非法时省略，绝不伪造。
pub(crate) fn normalize_track_popularity(item: &mut Value) {
    let Some(obj) = item.as_object_mut() else {
        return;
    };
    let Some(raw) = obj.get("popularity") else {
        return;
    };
    let parsed = raw
        .as_u64()
        .or_else(|| {
            raw.as_f64()
                .filter(|f| f.is_finite() && *f >= 0.0)
                .map(|f| f.round() as u64)
        })
        .or_else(|| {
            raw.as_str()
                .map(str::trim)
                .and_then(|s| s.parse::<f64>().ok())
                .filter(|f| f.is_finite() && *f >= 0.0)
                .map(|f| f.round() as u64)
        })
        .filter(|&n| n <= 100)
        .map(|n| n as u8);
    match parsed {
        Some(score) => {
            obj.insert("popularity".to_string(), json!(score));
        }
        None => {
            obj.remove("popularity");
        }
    }
}

#[derive(Deserialize)]
pub(crate) struct SetLikedBody {
    #[serde(rename = "sourceId")]
    source_id: Option<String>,
    song: Value,
    liked: bool,
}

fn is_unsupported_error(err: &str) -> bool {
    let low = err.to_ascii_lowercase();
    err.contains("未实现")
        || low.contains("not a function")
        || low.contains("not implemented")
        || low.contains("unsupported")
}

fn invalidate_favorites_cache(st: &BridgeState, source_id: &str) {
    st.media_cache.remove_prefix(&format!("liked:{source_id}:"));
    let lower = source_id.to_ascii_lowercase();
    if lower != source_id {
        st.media_cache.remove_prefix(&format!("liked:{lower}:"));
    }
    st.media_cache.remove_prefix("fav_sorted:");
}

/// 调用插件 `library@1.setLiked(song, liked)` 同步云端喜欢状态，成功后立即失效对应平台喜欢列表缓存。
pub(crate) async fn set_track_liked(
    State(st): State<Arc<BridgeState>>,
    Json(body): Json<SetLikedBody>,
) -> Response {
    let source_id = body
        .source_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .or_else(|| {
            body.song
                .get("sourceId")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
        })
        .unwrap_or("")
        .to_string();

    if source_id.is_empty() {
        return err_resp(StatusCode::BAD_REQUEST, "缺少音源标识 sourceId");
    }
    let Some(rt) = st.plugin_manager.get_source_runtime(&source_id) else {
        return ok(json!({
            "ok": false,
            "supported": false,
            "message": format!("音源未启用或不存在: {source_id}"),
        }));
    };
    if st.auth_store.get(&source_id).is_none() {
        return ok(json!({
            "ok": false,
            "supported": false,
            "reason": "login_required",
            "message": format!("请先登录 {} 后再同步云端收藏", rt.name),
        }));
    }
    if !rt.capabilities.iter().any(|c| c == "library@1") {
        return ok(json!({
            "ok": false,
            "supported": false,
            "message": format!("{} 暂不支持云端收藏同步", rt.name),
        }));
    }

    let scope = st.auth_store.scope(&source_id);
    let mut song_arg = body.song.clone();
    if let Some(obj) = song_arg.as_object_mut() {
        obj.entry("sourceId")
            .or_insert_with(|| Value::String(source_id.clone()));
    }

    let invoked = tokio::time::timeout(
        Duration::from_millis(SET_LIKED_TIMEOUT_MS),
        st.plugin_manager.invoke_capability(
            &source_id,
            "library@1",
            "setLiked",
            &[song_arg, Value::Bool(body.liked)],
        ),
    )
    .await;

    if !scope.current() {
        return err_resp(StatusCode::CONFLICT, "账号已变化，请重新操作");
    }

    match invoked {
        Ok(Ok(val)) => {
            if val.get("supported").and_then(Value::as_bool) == Some(false) {
                let msg = val
                    .get("message")
                    .and_then(Value::as_str)
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or("该平台暂不支持云端收藏写入");
                return ok(json!({
                    "ok": false,
                    "supported": false,
                    "message": msg,
                }));
            }
            let explicit_fail = val == Value::Bool(false)
                || val.get("ok").and_then(Value::as_bool) == Some(false);
            if explicit_fail {
                let msg = val
                    .get("message")
                    .or_else(|| val.get("error"))
                    .and_then(Value::as_str)
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or("云端收藏写入失败");
                return ok(json!({
                    "ok": false,
                    "supported": true,
                    "liked": !body.liked,
                    "message": msg,
                }));
            }
            invalidate_favorites_cache(&st, &source_id);
            scoped_response(
                &scope,
                json!({
                    "ok": true,
                    "liked": body.liked,
                    "supported": true,
                }),
            )
        }
        Ok(Err(err)) => {
            if is_unsupported_error(&err) {
                ok(json!({
                    "ok": false,
                    "supported": false,
                    "message": format!("{} 暂不支持云端收藏写入", rt.name),
                }))
            } else {
                ok(json!({
                    "ok": false,
                    "supported": true,
                    "message": err,
                }))
            }
        }
        Err(_) => ok(json!({
            "ok": false,
            "supported": true,
            "message": "云端收藏同步超时，请稍后重试",
        })),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::to_bytes;
    use std::collections::HashMap;

    #[test]
    fn normalize_track_popularity_preserves_valid_and_omits_absent_or_invalid() {
        let mut valid_int = json!({"id": "1", "popularity": 95});
        normalize_track_popularity(&mut valid_int);
        assert_eq!(valid_int["popularity"], 95);

        let mut valid_float = json!({"id": "2", "popularity": 87.6});
        normalize_track_popularity(&mut valid_float);
        assert_eq!(valid_float["popularity"], 88);

        let mut absent = json!({"id": "3", "title": "无热度字段"});
        normalize_track_popularity(&mut absent);
        assert!(absent.get("popularity").is_none());

        let mut out_of_range = json!({"id": "4", "popularity": 150});
        normalize_track_popularity(&mut out_of_range);
        assert!(out_of_range.get("popularity").is_none());

        let mut invalid_null = json!({"id": "5", "popularity": null});
        normalize_track_popularity(&mut invalid_null);
        assert!(invalid_null.get("popularity").is_none());
    }

    async fn install_like_fixture() -> (Arc<BridgeState>, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!(
            "coda-bridge-like-test-{}",
            uuid::Uuid::new_v4().simple()
        ));
        let st = BridgeState::new(dir.clone()).unwrap();

        let plugin_dir = dir.join("test-plugin");
        std::fs::create_dir_all(&plugin_dir).unwrap();
        std::fs::write(
            plugin_dir.join("plugin.json"),
            r#"{
                "coda": 1,
                "id": "demo-like-plugin",
                "name": "DemoLike",
                "version": "1.0.0",
                "main": "index.js",
                "sources": [
                    {"id": "demo", "name": "Demo"},
                    {"id": "readonly", "name": "ReadOnly"},
                    {"id": "invalid", "name": "Invalid"}
                ]
            }"#,
        )
        .unwrap();
        std::fs::write(
            plugin_dir.join("index.js"),
            r#"
            module.exports.activate = function (coda) {
                coda.sources.register({
                    id: "demo",
                    name: "Demo",
                    capabilities: {
                        "auth@1": { restoreSession() {} },
                        "library@1": {
                            setLiked(song, liked) {
                                if (song && song.id === "reject") {
                                    return { ok: false, message: "风控拒绝" };
                                }
                                return { ok: true, liked: !!liked };
                            }
                        }
                    }
                });
                coda.sources.register({
                    id: "readonly",
                    name: "ReadOnly",
                    capabilities: {
                        "auth@1": { restoreSession() {} },
                        "library@1": {
                            getLikedSongs() { return { items: [] }; }
                        }
                    }
                });
                coda.sources.register({
                    id: "invalid",
                    name: "Invalid",
                    capabilities: {
                        "auth@1": { restoreSession() {} },
                        "library@1": { setLiked: true }
                    }
                });
            };
            "#,
        )
        .unwrap();
        let rec = st
            .plugin_manager
            .install_from_directory(&plugin_dir, true)
            .await
            .unwrap();
        assert!(rec.active, "{:?}", rec.last_error);
        (st, dir)
    }

    #[tokio::test]
    async fn auth_summary_reports_callable_set_liked_per_source() {
        use crate::domain::models::PluginEnableMode;
        use crate::http::auth::get_auth_summary;

        let (st, dir) = install_like_fixture().await;
        for id in ["demo", "readonly", "invalid"] {
            st.auth_store.save(
                id,
                HashMap::from([("cookie".to_string(), "sid=test".to_string())]),
                None,
                None,
            );
        }
        let summary = || async {
            let response = get_auth_summary(State(st.clone())).await;
            assert_eq!(response.status(), StatusCode::OK);
            let bytes = to_bytes(response.into_body(), 1 << 16).await.unwrap();
            let data: Value = serde_json::from_slice(&bytes).unwrap();
            data["platforms"].as_array().unwrap().clone()
        };
        let rows = summary().await;
        assert_eq!(rows.len(), 3);
        for (id, writable) in [("demo", true), ("readonly", false), ("invalid", false)] {
            let row = rows.iter().find(|row| row["source"]["id"] == id).unwrap();
            assert_eq!(row["auth"]["loggedIn"], true);
            assert_eq!(row["auth"]["hasLibrary"], true);
            assert_eq!(row["auth"]["supportsSetLiked"], writable);
        }

        st.plugin_manager
            .set_plugin_mode("demo-like-plugin", PluginEnableMode::Disabled)
            .await
            .unwrap();
        let disabled = summary().await;
        assert_eq!(disabled.len(), 3);
        for row in disabled {
            assert_eq!(row["auth"]["enabled"], false);
            assert_eq!(row["auth"]["supportsSetLiked"], false);
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn library_like_handles_auth_unsupported_and_cache_invalidation() {
        let (st, dir) = install_like_fixture().await;

        let call = |source_id: &str, song_id: &str, liked: bool| {
            let st_c = st.clone();
            let body = SetLikedBody {
                source_id: Some(source_id.into()),
                song: json!({"id": song_id, "sourceId": source_id}),
                liked,
            };
            async move {
                let resp = set_track_liked(State(st_c), Json(body)).await;
                let status = resp.status();
                let bytes = to_bytes(resp.into_body(), 1 << 16).await.unwrap();
                let val: Value = serde_json::from_slice(&bytes).unwrap();
                (status, val)
            }
        };

        // 1. 未登录返回 structured ok=false, supported=false
        let (status1, body1) = call("demo", "1", true).await;
        assert_eq!(status1, StatusCode::OK);
        assert_eq!(body1["ok"], false);
        assert_eq!(body1["supported"], false);
        assert_eq!(body1["reason"], "login_required");

        // 2. 登录后写入成功，且同步清空 liked:demo: 与 fav_sorted: 缓存
        st.auth_store.save(
            "demo",
            HashMap::from([("cookie".to_string(), "sid=test".to_string())]),
            None,
            None,
        );
        st.media_cache.insert(
            "liked:demo:1000:page:native:0:50".into(),
            json!({"stale": true}),
            Duration::from_secs(60),
        );
        st.media_cache.insert(
            "fav_sorted:addedDesc:0:50".into(),
            json!({"stale": true}),
            Duration::from_secs(60),
        );

        let (status2, body2) = call("demo", "42", true).await;
        assert_eq!(status2, StatusCode::OK);
        assert_eq!(body2["ok"], true);
        assert_eq!(body2["liked"], true);
        assert_eq!(body2["supported"], true);
        assert!(st.media_cache.get("liked:demo:1000:page:native:0:50").is_none());
        assert!(st.media_cache.get("fav_sorted:addedDesc:0:50").is_none());

        // 3. 插件显式拒绝返回 ok=false, supported=true 与错误信息
        let (status3, body3) = call("demo", "reject", true).await;
        assert_eq!(status3, StatusCode::OK);
        assert_eq!(body3["ok"], false);
        assert_eq!(body3["supported"], true);
        assert_eq!(body3["message"], "风控拒绝");

        // 4. 插件未实现 setLiked 返回 ok=false, supported=false
        st.auth_store.save(
            "readonly",
            HashMap::from([("cookie".to_string(), "sid=ro".to_string())]),
            None,
            None,
        );
        let (status4, body4) = call("readonly", "99", true).await;
        assert_eq!(status4, StatusCode::OK);
        assert_eq!(body4["ok"], false);
        assert_eq!(body4["supported"], false);

        let _ = std::fs::remove_dir_all(&dir);
    }
}
