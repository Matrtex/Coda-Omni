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
    song: Option<&'a Value>,
    pub primary: Scope,
    alternates: HashMap<String, Scope>,
}

// 部分插件把权限原因放在 message 中。对外可以隐藏账号提示，内部仍需保留权限边界。
pub(super) fn restriction(
    raw: &str,
    audio: &Value,
    name: &str,
    logged_in: bool,
) -> Option<(&'static str, String)> {
    use super::media_quality::{classify_unavailable_for_auth, is_account_or_auth_nag};
    let message = audio["message"].as_str().unwrap_or("");
    let result = classify_unavailable_for_auth(message, name, logged_in);
    if matches!(
        result.0,
        "vip_required"
            | "drm_protected"
            | "copyright_restricted"
            | "region_locked"
            | "login_required"
    ) {
        Some(result)
    } else if is_account_or_auth_nag(raw) || is_account_or_auth_nag(message) {
        Some(("auth_unavailable", "该曲目暂无法播放".into()))
    } else {
        None
    }
}

fn expired() -> Response {
    err_resp(StatusCode::CONFLICT, "平台状态已变化，请重新解析")
}

impl<'a> PlaybackSession<'a> {
    pub fn new(
        st: &'a BridgeState,
        source: &'a str,
        name: &'a str,
        qualities: &'a [Value],
        song: Option<&'a Value>,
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
            song,
            primary,
            alternates,
        }
    }

    pub async fn lx(&self, song: &Value, quality: &str, downgrade: bool) -> Option<Response> {
        match self
            .st
            .lx_manager
            .resolve_url(song, quality, downgrade)
            .await
        {
            Ok(Some((audio, provider, options))) => {
                let mut scope = self.primary.clone();
                scope.include(&provider);
                let mut session =
                    PlaybackSession::new(self.st, self.source, self.name, &options, None, false);
                session.primary = self.primary.clone();
                Some(session.respond(audio, scope, None))
            }
            Err(message) => Some(err_resp(StatusCode::BAD_GATEWAY, message)),
            Ok(None) => None,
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
        let trial = super::media_playback::is_trial_audio(&audio);
        if let Some(key) = key.filter(|_| !trial && !audio["url"].as_str().is_some_and(|s| s.starts_with("/api/proxy/stream/"))) {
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
        let runtime = self.st.plugin_manager.get_source_runtime(provider_id);
        // 复用已探测的单曲目录，避免起播额外等待，也不能把原来源的标签套到换源结果上。
        let profile = runtime.as_ref().and_then(|rt| rt.profile.as_ref());
        let resolved_rows = if provider_id != self.source {
            Some(super::media_quality::qualities_from_profile(profile))
        } else {
            self.song.and_then(|song| {
                let cached = super::media_quality::cached_effective_profile(self.st, provider_id, song, profile)?;
                Some(super::media_quality::qualities_from_profile(Some(&cached)))
            })
        };
        let rows = resolved_rows.as_deref().unwrap_or(self.qualities);
        super::quality_labels::align_audio(&mut audio, rows);
        let (plugin_id, overseas, allow_loopback_host) = runtime
            .map(|rt| (rt.plugin_id, rt.overseas, rt.allow_loopback_stream))
            .unwrap_or_else(|| (String::new(), false, false));
        attach_proxy_ticket(
            self.st,
            &mut audio,
            scope.clone(),
            &plugin_id,
            overseas,
            allow_loopback_host,
        );
        let mut payload = json!({
            "status":if trial {"trial_only"} else {"playable"},
            "audio":audio,
            "sourceId":self.source,
            "sourceName":self.name,
            "availableQualities":rows,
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

fn attach_proxy_ticket(
    st: &BridgeState,
    audio: &mut Value,
    scope: Scope,
    plugin_id: &str,
    overseas: bool,
    allow_loopback_host: bool,
) {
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
    obj.remove("proxiedUrl");
    if url.starts_with("/api/proxy/stream/") {
        if st.media_blobs.streams.bind(plugin_id, &url, scope) {
            obj.insert("proxiedUrl".into(), Value::String(url));
        }
        return;
    }
    if url.starts_with(super::media_blob::CODA_BLOB_SCHEME) {
        if let Some((path, mime)) = st.media_blobs.resolve_for_plugin(plugin_id, &url) {
            let ticket = st
                .proxy_tickets
                .issue_scoped_local_blob(path, mime.clone(), scope);
            if !ticket.is_empty() {
                obj.insert(
                    "proxiedUrl".to_string(),
                    Value::String(format!("/api/proxy/audio?ticket={ticket}")),
                );
                obj.entry("mimeType".to_string())
                    .or_insert_with(|| Value::String(mime));
            }
        }
        return;
    }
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
    let allow_loopback =
        allow_loopback_host && crate::runtime::cookie_jar::is_controlled_loopback_stream_url(&url);
    let ticket = st
        .proxy_tickets
        .issue_scoped_audio(url, map, scope, overseas, allow_loopback);
    obj.insert(
        "proxiedUrl".to_string(),
        Value::String(format!("/api/proxy/audio?ticket={ticket}")),
    );
}
