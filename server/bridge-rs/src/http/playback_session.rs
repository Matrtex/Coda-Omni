// 解析前保留请求源和候选源的会话代次，缓存命中也必须校验真正提供音频的一方。
use super::{err_resp, ok, BridgeState};
use crate::domain::session_scope::Scope;
use axum::{http::StatusCode, response::Response};
use serde_json::{json, Value};
use std::{collections::HashMap, time::Duration};

const PLAYBACK_CACHE_TTL_SECS: u64 = 180;

pub(super) struct PlaybackSession<'a> {
    st: &'a BridgeState,
    source: &'a str,
    name: &'a str,
    qualities: &'a [Value],
    pub primary: Scope,
    alternates: HashMap<String, Scope>,
}

fn expired() -> Response {
    err_resp(StatusCode::CONFLICT, "平台授权已变化，请重新解析")
}

impl<'a> PlaybackSession<'a> {
    pub fn new(
        st: &'a BridgeState,
        source: &'a str,
        name: &'a str,
        qualities: &'a [Value],
        cross: bool,
    ) -> Self {
        let primary = st.auth_store.scope(source);
        let mut alternates = HashMap::new();
        if cross {
            for candidate in st.plugin_manager.list_sources() {
                alternates.insert(candidate.id.clone(), st.auth_store.scope(&candidate.id));
            }
        }
        Self {
            st,
            source,
            name,
            qualities,
            primary,
            alternates,
        }
    }

    pub fn matched(&self, audio: Value, key: Option<String>) -> Response {
        let Some(id) = audio
            .get("matchedSourceId")
            .and_then(Value::as_str)
            .map(str::to_owned)
        else {
            return expired();
        };
        self.foreign(audio, &id, key)
    }

    pub fn foreign(&self, audio: Value, id: &str, key: Option<String>) -> Response {
        let Some(provider) = self.alternates.get(id) else {
            return expired();
        };
        let mut scope = self.primary.clone();
        scope.include(provider);
        self.respond(audio, scope, key)
    }

    pub fn respond(&self, mut audio: Value, scope: Scope, key: Option<String>) -> Response {
        if !scope.current() || !self.primary.current() {
            return expired();
        }
        let trial = audio["isTrial"] == true;
        if let Some(key) = key.filter(|_| !trial) {
            self.st.media_cache.insert_scoped(
                key,
                audio.clone(),
                Duration::from_secs(PLAYBACK_CACHE_TTL_SECS),
                scope.clone(),
            );
        }
        let provider_id = audio
            .get("matchedSourceId")
            .and_then(Value::as_str)
            .unwrap_or(self.source);
        let overseas = self
            .st
            .plugin_manager
            .get_source_runtime(provider_id)
            .map(|rt| rt.overseas)
            .unwrap_or(false);
        attach_proxy_ticket(self.st, &mut audio, scope.clone(), overseas);
        let mut payload = json!({
            "status":if trial {"trial_only"} else {"playable"},
            "audio":audio,
            "sourceId":self.source,
            "sourceName":self.name,
            "availableQualities":self.qualities,
        });
        if trial {
            payload["reason"] = json!("trial_only");
            payload["message"] = json!(format!(
                "{} 当前仅返回试听片段（受平台版权或会员限制）",
                self.name
            ));
        }
        if !scope.current() || !self.primary.current() {
            return expired();
        }
        ok(payload)
    }
}

fn attach_proxy_ticket(st: &BridgeState, audio: &mut Value, scope: Scope, overseas: bool) {
    let Some(obj) = audio.as_object_mut() else {
        return;
    };
    let Some(url) = obj
        .get("url")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
    else {
        return;
    };
    if !url.starts_with("http://") && !url.starts_with("https://") {
        return;
    }
    let mut map: HashMap<String, String> = HashMap::new();
    if let Some(hdrs) = obj.get("headers").and_then(|v| v.as_object()) {
        for (k, v) in hdrs {
            if let Some(s) = v.as_str() {
                map.insert(k.clone(), s.to_string());
            }
        }
    }
    let ticket = st.proxy_tickets.issue_scoped_overseas(url, map, scope, overseas);
    obj.insert(
        "proxiedUrl".to_string(),
        Value::String(format!("/api/proxy/audio?ticket={ticket}")),
    );
}
