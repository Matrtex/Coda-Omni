// 流式音频与封面防盗链代理路由：支持 HTTP Range 断点拖拽、SSRF 阻断与短时上游 Header 票据透传。

use super::desktop_auth;
use super::image_cache::ImageRequest;
use super::image_resize::{clamp_image_size, rewrite_image_url_for_size};
use super::BridgeState;
use crate::domain::models::now_ms;
use crate::domain::session_scope::Scope;
use futures_util::StreamExt;
use crate::runtime::cookie_jar::{is_controlled_loopback_stream_url, is_safe_external_url};
use axum::body::Body;
use axum::extract::{Query, State};
use axum::http::{HeaderMap, HeaderName, HeaderValue, Method, StatusCode, Uri};
use axum::response::{IntoResponse, Response};
use serde::Deserialize;
use serde_json::json;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

const TICKET_TTL_MS: i64 = 30 * 60 * 1000;
const MAX_TICKETS: usize = 512;

#[derive(Clone)]
pub struct ProxyTicket {
    pub url: String,
    pub headers: HashMap<String, String>,
    pub expires_at: i64,
    pub overseas: bool,
    pub allow_loopback_stream: bool,
    pub local_blob: Option<(PathBuf, String)>,
    scope: Scope,
}

#[derive(Default)]
pub struct ProxyTicketStore {
    entries: Mutex<HashMap<String, ProxyTicket>>,
    images: super::image_cache::ImageCache,
}

impl ProxyTicketStore {
    pub fn issue(&self, url: String, headers: HashMap<String, String>) -> String {
        self.issue_scoped_audio(url, headers, Scope::default(), false, false)
    }

    pub fn issue_audio_ticket(
        &self,
        url: String,
        headers: HashMap<String, String>,
        allow_loopback_stream: bool,
    ) -> String {
        let allow_loopback = allow_loopback_stream && is_controlled_loopback_stream_url(&url);
        self.issue_scoped_audio(url, headers, Scope::default(), false, allow_loopback)
    }

    pub(super) fn issue_scoped_audio(
        &self,
        url: String,
        headers: HashMap<String, String>,
        scope: Scope,
        overseas: bool,
        allow_loopback_stream: bool,
    ) -> String {
        let id = uuid::Uuid::new_v4().simple().to_string();
        let now = now_ms();
        let safe_loopback = allow_loopback_stream && is_controlled_loopback_stream_url(&url);
        if let Ok(mut map) = self.entries.lock() {
            map.retain(|_, v| v.expires_at > now && v.scope.current());
            if !scope.current() { return String::new(); }
            if map.len() >= MAX_TICKETS {
                if let Some(oldest_key) = map
                    .iter()
                    .min_by_key(|(_, v)| v.expires_at)
                    .map(|(k, _)| k.clone())
                {
                    map.remove(&oldest_key);
                }
            }
            map.insert(
                id.clone(),
                ProxyTicket {
                    url,
                    headers,
                    expires_at: now + TICKET_TTL_MS,
                    overseas,
                    allow_loopback_stream: safe_loopback,
                    local_blob: None,
                    scope,
                },
            );
        }
        id
    }

    pub(super) fn issue_scoped_local_blob(
        &self,
        path: PathBuf,
        mime_type: String,
        scope: Scope,
    ) -> String {
        let id = uuid::Uuid::new_v4().simple().to_string();
        let now = now_ms();
        if let Ok(mut map) = self.entries.lock() {
            map.retain(|_, v| v.expires_at > now && v.scope.current());
            if !scope.current() { return String::new(); }
            if map.len() >= MAX_TICKETS {
                if let Some(oldest_key) = map
                    .iter()
                    .min_by_key(|(_, v)| v.expires_at)
                    .map(|(k, _)| k.clone())
                {
                    map.remove(&oldest_key);
                }
            }
            map.insert(
                id.clone(),
                ProxyTicket {
                    url: String::new(),
                    headers: HashMap::new(),
                    expires_at: now + TICKET_TTL_MS,
                    overseas: false,
                    allow_loopback_stream: false,
                    local_blob: Some((path, mime_type)),
                    scope,
                },
            );
        }
        id
    }

    pub fn resolve(&self, ticket_id: &str) -> Option<ProxyTicket> {
        let now = now_ms();
        let mut map = self.entries.lock().ok()?;
        let t = map.get(ticket_id)?;
        if t.expires_at <= now || !t.scope.current() {
            map.remove(ticket_id);
            return None;
        }
        Some(t.clone())
    }
}

#[derive(Deserialize)]
pub(crate) struct ProxyQuery {
    url: Option<String>,
    referer: Option<String>,
    ticket: Option<String>,
    size: Option<u32>,
}

pub(crate) async fn proxy_audio(
    State(st): State<Arc<BridgeState>>,
    method: Method,
    uri: Uri,
    headers: HeaderMap,
) -> Response {
    let is_desktop = st.desktop_session.is_some();
    let is_head = method == Method::HEAD;
    if is_desktop {
        let Some(ticket) = desktop_auth::extract_audio_ticket_query(uri.query()) else {
            return json_err(
                StatusCode::BAD_REQUEST,
                "invalid_query",
                "桌面严格模式下音频代理仅允许 ticket 参数",
            );
        };
        return stream_proxy_with_state(&st, &headers, None, None, Some(ticket), None, false, is_head).await;
    }
    let Ok(Query(q)) = Query::<ProxyQuery>::try_from_uri(&uri) else {
        return json_err(StatusCode::BAD_REQUEST, "invalid_query", "无效的代理查询参数");
    };
    stream_proxy_with_state(
        &st,
        &headers,
        q.url.as_deref(),
        q.referer.as_deref(),
        q.ticket.as_deref(),
        None,
        false,
        is_head,
    )
    .await
}

pub(crate) async fn proxy_image(
    State(st): State<Arc<BridgeState>>,
    method: Method,
    headers: HeaderMap,
    Query(q): Query<ProxyQuery>,
) -> Response {
    let is_head = method == Method::HEAD;
    stream_proxy_with_state(
        &st,
        &headers,
        q.url.as_deref(),
        q.referer.as_deref(),
        q.ticket.as_deref(),
        q.size,
        true,
        is_head,
    )
    .await
}

#[allow(clippy::too_many_arguments)]
async fn stream_proxy_with_state(
    st: &BridgeState,
    req_headers: &HeaderMap,
    url_param: Option<&str>,
    referer_param: Option<&str>,
    ticket_param: Option<&str>,
    size_param: Option<u32>,
    is_image: bool,
    is_head: bool,
) -> Response {
    let (preview_url, overseas, allow_loopback) = ticket_param
        .and_then(|tid| st.proxy_tickets.resolve(tid))
        .map(|t| (t.url, t.overseas, !is_image && t.allow_loopback_stream))
        .unwrap_or_else(|| {
            let raw = url_param.unwrap_or_default();
            let resolved = if is_image {
                rewrite_image_url_for_size(raw, size_param)
            } else {
                raw.to_string()
            };
            (resolved, false, false)
        });
    let client = if allow_loopback {
        st.network.loopback_stream_client()
    } else {
        st.network.client_for_plugin(overseas, &preview_url)
    };
    stream_proxy_inner(
        &client,
        &st.proxy_tickets,
        req_headers,
        url_param,
        referer_param,
        ticket_param,
        size_param,
        is_image,
        is_head,
    )
    .await
}

fn json_err(status: StatusCode, code: &str, msg: &str) -> Response {
    (status, axum::Json(json!({ "code": code, "error": msg, "message": msg }))).into_response()
}

/// 音频及分段请求保持流式透传，仅公开完整图片参与下载合并。
pub async fn stream_proxy(
    client: &reqwest::Client,
    tickets: &ProxyTicketStore,
    req_headers: &HeaderMap,
    url_param: Option<&str>,
    referer_param: Option<&str>,
    ticket_param: Option<&str>,
    is_image: bool,
) -> Response {
    stream_proxy_sized(
        client,
        tickets,
        req_headers,
        url_param,
        referer_param,
        ticket_param,
        None,
        is_image,
    )
    .await
}

/// 支持按需指定缩略图尺寸的代理入口，便于外部集成测试与跨端统一复用。
#[allow(clippy::too_many_arguments)]
pub async fn stream_proxy_sized(
    client: &reqwest::Client,
    tickets: &ProxyTicketStore,
    req_headers: &HeaderMap,
    url_param: Option<&str>,
    referer_param: Option<&str>,
    ticket_param: Option<&str>,
    size_param: Option<u32>,
    is_image: bool,
) -> Response {
    stream_proxy_inner(
        client,
        tickets,
        req_headers,
        url_param,
        referer_param,
        ticket_param,
        size_param,
        is_image,
        false,
    )
    .await
}

/// 支持显式 HEAD 模式与尺寸重写的代理入口（供跨端与测试验证 HEAD 零下载行为）。
#[allow(clippy::too_many_arguments)]
pub async fn stream_proxy_sized_method(
    client: &reqwest::Client,
    tickets: &ProxyTicketStore,
    req_headers: &HeaderMap,
    url_param: Option<&str>,
    referer_param: Option<&str>,
    ticket_param: Option<&str>,
    size_param: Option<u32>,
    is_image: bool,
    is_head: bool,
) -> Response {
    stream_proxy_inner(
        client,
        tickets,
        req_headers,
        url_param,
        referer_param,
        ticket_param,
        size_param,
        is_image,
        is_head,
    )
    .await
}

fn upstream_forbids_client_cache(headers: &HeaderMap) -> bool {
    if headers.contains_key(reqwest::header::SET_COOKIE) {
        return true;
    }
    headers
        .get_all(reqwest::header::CACHE_CONTROL)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .any(|s| {
            let low = s.to_ascii_lowercase();
            low.contains("private") || low.contains("no-store") || low.contains("no-cache")
        })
}

#[allow(clippy::too_many_arguments)]
async fn stream_proxy_inner(
    client: &reqwest::Client,
    tickets: &ProxyTicketStore,
    req_headers: &HeaderMap,
    url_param: Option<&str>,
    referer_param: Option<&str>,
    ticket_param: Option<&str>,
    size_param: Option<u32>,
    is_image: bool,
    is_head: bool,
) -> Response {
    let clamped_size = if is_image {
        size_param.map(clamp_image_size)
    } else {
        None
    };
    let (original_url, extra_headers, scope, ticket_allow_loopback) = if let Some(tid) = ticket_param.filter(|s| !s.is_empty()) {
        let Some(ticket) = tickets.resolve(tid) else {
            return json_err(StatusCode::NOT_FOUND, "ticket_expired", "代理票据无效或已过期");
        };
        if let Some((blob_path, blob_mime)) = ticket.local_blob {
            if is_image {
                return json_err(StatusCode::BAD_REQUEST, "unsafe_url", "图片代理不支持本地音频 Blob 票据");
            }
            if !ticket.scope.current() {
                return json_err(StatusCode::NOT_FOUND, "session_expired", "代理会话已结束");
            }
            return super::media_blob::serve_blob_response(&blob_path, &blob_mime, req_headers, is_head).await;
        }
        (ticket.url, ticket.headers, ticket.scope, ticket.allow_loopback_stream)
    } else {
        let Some(raw) = url_param.filter(|s| !s.is_empty()) else {
            return json_err(StatusCode::BAD_REQUEST, "missing_url", "缺少目标代理地址 url");
        };
        let mut hdrs = HashMap::new();
        if let Some(rf) = referer_param.filter(|s| !s.is_empty()) {
            if is_safe_external_url(rf) {
                hdrs.insert("referer".to_string(), rf.to_string());
            }
        }
        (raw.to_string(), hdrs, Scope::default(), false)
    };
    let target_url = if is_image {
        rewrite_image_url_for_size(&original_url, clamped_size)
    } else {
        original_url.clone()
    };
    let fallback_url = if is_image {
        rewrite_image_url_for_size(&original_url, None)
    } else {
        original_url.clone()
    };

    let allowed_loopback_audio = !is_image
        && ticket_allow_loopback
        && is_controlled_loopback_stream_url(&target_url);
    if !is_safe_external_url(&target_url) && !allowed_loopback_audio {
        return json_err(StatusCode::BAD_REQUEST, "unsafe_url", "无效或不允许的代理地址");
    }

    let download = if is_image && !is_head && ticket_param.is_none() {
        match tickets
            .images
            .start(&target_url, referer_param, clamped_size, req_headers)
            .await
        {
            ImageRequest::Hit(hit) => return hit,
            ImageRequest::Download(download) => Some(download),
            ImageRequest::Bypass => None,
        }
    } else {
        None
    };

    let mut upstream_headers = HeaderMap::new();
    upstream_headers.insert(
        reqwest::header::USER_AGENT,
        HeaderValue::from_static("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36"),
    );
    if !is_image {
        // 音频流强制要求上游返回未压缩原始字节，保障 ExoPlayer/Media3 Range 字节偏移与 Content-Length 精确一致。
        upstream_headers.insert(
            reqwest::header::ACCEPT_ENCODING,
            HeaderValue::from_static("identity"),
        );
    }
    for (k, v) in extra_headers {
        let kl = k.to_ascii_lowercase();
        if kl == "host" || kl == "content-length" || kl == "connection" || (!is_image && kl == "accept-encoding") {
            continue;
        }
        if let (Ok(hn), Ok(hv)) = (HeaderName::from_bytes(k.as_bytes()), HeaderValue::from_str(&v)) {
            upstream_headers.insert(hn, hv);
        }
    }
    if let Some(range_val) = req_headers.get(reqwest::header::RANGE) {
        upstream_headers.insert(reqwest::header::RANGE, range_val.clone());
    }

    if !scope.current() {
        return json_err(StatusCode::NOT_FOUND, "session_expired", "代理会话已结束");
    }
    // 音频流仅约束建连与响应头超时（常规 20s，受控本机解码流 60s），不设整条流总时长上限，依赖底层 read_timeout 防死连接。
    let audio_header_timeout = Duration::from_secs(if allowed_loopback_audio { 60 } else { 20 });
    let mut req = if is_head {
        client.head(&target_url)
    } else {
        client.get(&target_url)
    }
    .headers(upstream_headers.clone());
    if is_image {
        req = req.timeout(Duration::from_secs(12));
    }
    let send_result = if is_image {
        req.send().await.map_err(|e| format!("上游流代理失败: {e}"))
    } else {
        match tokio::time::timeout(audio_header_timeout, req.send()).await {
            Ok(Ok(r)) => Ok(r),
            Ok(Err(e)) => Err(format!("上游流代理失败: {e}")),
            Err(_) => Err("上游音频响应头超时".to_string()),
        }
    };
    let mut upstream = match send_result {
        Ok(r) => r,
        Err(msg) => return json_err(StatusCode::BAD_GATEWAY, "upstream_failed", &msg),
    };
    // 若缩略图重写档位上游返回 400/404，先归一化原始地址（补全 // 与展开 {size}/{w}/{h}）再安全回退抓取，确保零破图。
    if is_image
        && target_url != fallback_url
        && matches!(upstream.status().as_u16(), 400 | 404)
        && is_safe_external_url(&fallback_url)
    {
        let fb_req = if is_head {
            client.head(&fallback_url)
        } else {
            client.get(&fallback_url)
        };
        if let Ok(fallback) = fb_req
            .headers(upstream_headers)
            .timeout(Duration::from_secs(12))
            .send()
            .await
        {
            upstream = fallback;
        }
    }

    if !scope.current() {
        return json_err(StatusCode::NOT_FOUND, "session_expired", "代理会话已结束");
    }
    let status = StatusCode::from_u16(upstream.status().as_u16()).unwrap_or(StatusCode::OK);
    let mut out_headers = HeaderMap::new();
    let allow_public_image_cache = is_image
        && status == StatusCode::OK
        && ticket_param.is_none()
        && !req_headers.contains_key(reqwest::header::RANGE)
        && !req_headers.contains_key(reqwest::header::AUTHORIZATION)
        && !req_headers.contains_key(reqwest::header::COOKIE)
        && !upstream_forbids_client_cache(upstream.headers());
    out_headers.insert(
        "cache-control",
        if allow_public_image_cache {
            HeaderValue::from_static("private, max-age=300")
        } else {
            HeaderValue::from_static("no-store")
        },
    );
    for name in [
        "content-type",
        "content-length",
        "content-range",
        "accept-ranges",
        "etag",
        "last-modified",
    ] {
        if let Some(val) = upstream.headers().get(name) {
            if let Ok(hn) = HeaderName::from_bytes(name.as_bytes()) {
                if name == "content-type" && !is_image {
                    let normalized = normalize_audio_content_type(
                        val.to_str().unwrap_or("audio/mpeg"),
                        &target_url,
                    );
                    if let Ok(hv) = HeaderValue::from_str(normalized) {
                        out_headers.insert(hn, hv);
                        continue;
                    }
                }
                out_headers.insert(hn, val.clone());
            }
        }
    }
    // 仅在上游已知总长或已支持 Range（且未显式声明 Accept-Ranges: none）时补全 Accept-Ranges: bytes。
    if !is_image
        && !out_headers.contains_key("accept-ranges")
        && (out_headers.contains_key("content-length") || out_headers.contains_key("content-range"))
    {
        out_headers.insert("accept-ranges", HeaderValue::from_static("bytes"));
    }

    let body = if is_head {
        Body::empty()
    } else if let Some(download) = download {
        match download.body(upstream, &mut out_headers).await {
            Ok(body) => body,
            Err(_) => return json_err(StatusCode::BAD_GATEWAY, "upstream_read_failed", "读取上游封面失败"),
        }
    } else {
        Body::from_stream(upstream.bytes_stream().take_while(move |_| std::future::ready(scope.current())))
    };
    let mut response = Response::new(body);
    *response.status_mut() = status;
    *response.headers_mut() = out_headers;
    response
}

fn normalize_audio_content_type<'a>(raw_ct: &'a str, target_url: &str) -> &'a str {
    let clean_ct = raw_ct.split(';').next().unwrap_or("audio/mpeg").trim();
    if clean_ct.eq_ignore_ascii_case("audio/x-m4p")
        || clean_ct.eq_ignore_ascii_case("audio/x-m4a")
        || clean_ct.eq_ignore_ascii_case("audio/m4a")
    {
        return "audio/mp4";
    }
    if clean_ct.eq_ignore_ascii_case("application/octet-stream") {
        let path_low = target_url.split(['?', '#']).next().unwrap_or("").to_ascii_lowercase();
        if path_low.ends_with(".m4a") || path_low.ends_with(".mp4") || path_low.ends_with(".m4p") {
            return "audio/mp4";
        }
    }
    clean_ct
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_m4p_and_m4a_audio_content_types() {
        let sample_url = "https://cdn.example/audio/preview.m4a";
        assert_eq!(normalize_audio_content_type("audio/x-m4p", sample_url), "audio/mp4");
        assert_eq!(normalize_audio_content_type("audio/x-m4a; charset=binary", sample_url), "audio/mp4");
        assert_eq!(normalize_audio_content_type("application/octet-stream", sample_url), "audio/mp4");
        assert_eq!(normalize_audio_content_type("audio/flac", "https://cdn.example/a.flac"), "audio/flac");
    }
}
