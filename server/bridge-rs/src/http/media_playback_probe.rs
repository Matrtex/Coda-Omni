// 音频流轻量可用性探测：在播放总预算截止时间内校验受控 Blob、安全外链与 HEAD/Range 响应头。

use super::{is_suspiciously_short_audio_bytes, is_trial_audio, BridgeState};
use serde_json::Value;
use std::time::{Duration, Instant};

const AUDIO_HEAD_PROBE_TIMEOUT_MS: u64 = 1_200;
const OVERSEAS_HEAD_PROBE_TIMEOUT_MS: u64 = 2_200;

#[derive(Debug, PartialEq, Eq)]
pub(super) enum AudioProbeStatus {
    Valid,
    TrialClip,
    Unusable,
    TimedOut,
}

fn classify_probe_headers(headers: &reqwest::header::HeaderMap, target_duration_ms: i64) -> AudioProbeStatus {
    if let Some(ct) = headers.get(reqwest::header::CONTENT_TYPE).and_then(|v| v.to_str().ok()) {
        let ct_low = ct.to_ascii_lowercase();
        if ct_low.contains("mpegurl") || ct_low.contains("dash+xml") {
            return AudioProbeStatus::Valid;
        }
        if ct_low.contains("text/html") || ct_low.contains("application/json") || ct_low.starts_with("text/") {
            return AudioProbeStatus::Unusable;
        }
    }
    let content_len = headers
        .get(reqwest::header::CONTENT_RANGE)
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.rsplit('/').next())
        .and_then(|s| s.trim().parse::<u64>().ok())
        .filter(|&n| n > 0)
        .or_else(|| {
            headers
                .get(reqwest::header::CONTENT_LENGTH)
                .and_then(|v| v.to_str().ok())
                .and_then(|s| s.parse::<u64>().ok())
        })
        .unwrap_or(0);
    if content_len > 0 && is_suspiciously_short_audio_bytes(content_len, target_duration_ms) {
        return if content_len < 280_000 {
            AudioProbeStatus::Unusable
        } else {
            AudioProbeStatus::TrialClip
        };
    }
    AudioProbeStatus::Valid
}

/// 轻量校验音频流：校验受控本地 Blob 归属、海外代理与声明 127.0.0.1 的受控本机流，
/// 并在 `deadline` 剩余总预算内执行 HEAD 与 403/405 时的 Range 0-1 探测，绝不突破 total_budget。
pub(super) async fn probe_audio_stream_validity(
    st: &BridgeState,
    audio: &Value,
    target_duration_ms: i64,
    plugin_id: &str,
    overseas: bool,
    allow_loopback: bool,
    deadline: Instant,
) -> AudioProbeStatus {
    if is_trial_audio(audio) {
        return AudioProbeStatus::TrialClip;
    }
    let Some(url) = audio.get("url").and_then(|v| v.as_str()) else {
        return AudioProbeStatus::Unusable;
    };
    if url.starts_with("/api/proxy/stream/") {
        return if st.media_blobs.streams.owns(plugin_id, url) {
            AudioProbeStatus::Valid
        } else {
            AudioProbeStatus::Unusable
        };
    }
    if let Some(valid) = st.media_blobs.check_blob_url(plugin_id, url) {
        return if valid {
            AudioProbeStatus::Valid
        } else {
            AudioProbeStatus::Unusable
        };
    }
    let lower = url.to_ascii_lowercase();
    if !lower.starts_with("http://") && !lower.starts_with("https://") {
        return AudioProbeStatus::Valid;
    }
    if !crate::runtime::cookie_jar::is_safe_plugin_audio_url(url, allow_loopback) {
        return AudioProbeStatus::Unusable;
    }
    if lower.contains(".example.")
        || lower.contains(".invalid")
        || lower.contains(".m3u8")
        || lower.contains(".mpd")
    {
        return AudioProbeStatus::Valid;
    }

    let remaining = deadline.saturating_duration_since(Instant::now());
    if remaining.is_zero() {
        return AudioProbeStatus::TimedOut;
    }
    let base_timeout = Duration::from_millis(if overseas {
        OVERSEAS_HEAD_PROBE_TIMEOUT_MS
    } else {
        AUDIO_HEAD_PROBE_TIMEOUT_MS
    });
    let head_budget_limited = remaining <= base_timeout;
    let head_timeout = base_timeout.min(remaining);
    let client = st.network.client_for_plugin(overseas, url);
    let apply_headers = |mut req: reqwest::RequestBuilder, timeout: Duration| {
        req = req
            .header(
                reqwest::header::USER_AGENT,
                "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36",
            )
            .timeout(timeout);
        if let Some(hdrs) = audio.get("headers").and_then(|v| v.as_object()) {
            for (k, v) in hdrs {
                if let Some(s) = v.as_str() {
                    req = req.header(k.as_str(), s);
                }
            }
        }
        req
    };

    let resp = match tokio::time::timeout(
        head_timeout,
        apply_headers(client.head(url), head_timeout).send(),
    )
    .await
    {
        Ok(Ok(r)) => r,
        Err(_) if head_budget_limited || Instant::now() >= deadline => {
            return AudioProbeStatus::TimedOut;
        }
        Ok(Err(e)) if Instant::now() >= deadline || (head_budget_limited && e.is_timeout()) => {
            return AudioProbeStatus::TimedOut;
        }
        _ => return AudioProbeStatus::Valid,
    };
    let code = resp.status().as_u16();
    if matches!(code, 404 | 410) {
        return AudioProbeStatus::Unusable;
    }
    if matches!(code, 403 | 405) {
        let remaining_range = deadline.saturating_duration_since(Instant::now());
        if remaining_range.is_zero() {
            return AudioProbeStatus::TimedOut;
        }
        let range_budget_limited = remaining_range <= base_timeout;
        let range_timeout = base_timeout.min(remaining_range);
        let range_resp = match tokio::time::timeout(
            range_timeout,
            apply_headers(client.get(url), range_timeout)
                .header(reqwest::header::RANGE, "bytes=0-1")
                .send(),
        )
        .await
        {
            Ok(Ok(r)) => r,
            Err(_) if range_budget_limited || Instant::now() >= deadline => {
                return AudioProbeStatus::TimedOut;
            }
            Ok(Err(e)) if Instant::now() >= deadline || (range_budget_limited && e.is_timeout()) => {
                return AudioProbeStatus::TimedOut;
            }
            _ => return AudioProbeStatus::Valid,
        };
        let rcode = range_resp.status().as_u16();
        if matches!(rcode, 403 | 404 | 410) {
            return AudioProbeStatus::Unusable;
        }
        return if rcode >= 400 {
            AudioProbeStatus::Valid
        } else {
            classify_probe_headers(range_resp.headers(), target_duration_ms)
        };
    }
    if code >= 400 {
        AudioProbeStatus::Valid
    } else {
        classify_probe_headers(resp.headers(), target_duration_ms)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::StatusCode;
    use axum::routing::head;
    use axum::Router;
    use serde_json::json;
    use tokio::net::TcpListener;

    #[tokio::test]
    async fn probe_returns_timed_out_when_budget_exhausted_before_or_during_head_and_range() {
        let tmp = std::env::temp_dir().join(format!("coda-probe-budget-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&tmp).unwrap();
        let st = BridgeState::new_without_builtins(tmp.clone()).unwrap();

        let app = Router::new()
            .route(
                "/slow-head",
                head(|| async {
                    tokio::time::sleep(Duration::from_millis(400)).await;
                    StatusCode::OK
                }),
            )
            .route(
                "/head403-slow-range",
                head(|| async { StatusCode::FORBIDDEN }).get(|| async {
                    tokio::time::sleep(Duration::from_millis(400)).await;
                    StatusCode::PARTIAL_CONTENT
                }),
            );
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

        // 1. 进入探测时预算已耗尽：必须立即返回 TimedOut，而非 Valid。
        let expired = Instant::now() - Duration::from_millis(1);
        let audio_head = json!({ "url": format!("http://{addr}/slow-head") });
        let s0 = probe_audio_stream_validity(&st, &audio_head, 200_000, "p", false, true, expired).await;
        assert_eq!(s0, AudioProbeStatus::TimedOut);

        // 2. HEAD 探测期间触发总预算耗尽：必须返回 TimedOut，且在预算窗口内结束。
        let t_head = Instant::now();
        let s1 = probe_audio_stream_validity(
            &st,
            &audio_head,
            200_000,
            "p",
            false,
            true,
            Instant::now() + Duration::from_millis(80),
        )
        .await;
        assert_eq!(s1, AudioProbeStatus::TimedOut);
        assert!(t_head.elapsed() < Duration::from_millis(350));

        // 3. HEAD 返回 403 后，Range 探测期间触发总预算耗尽：必须返回 TimedOut，而非 Valid。
        let audio_range = json!({ "url": format!("http://{addr}/head403-slow-range") });
        let t_range = Instant::now();
        let s2 = probe_audio_stream_validity(
            &st,
            &audio_range,
            200_000,
            "p",
            false,
            true,
            Instant::now() + Duration::from_millis(120),
        )
        .await;
        assert_eq!(s2, AudioProbeStatus::TimedOut);
        assert!(t_range.elapsed() < Duration::from_millis(350));

        server.abort();
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
