// 流式音频与封面防盗链代理路由：支持 HTTP Range 断点拖拽、SSRF 阻断与短时上游 Header 票据透传。

use super::desktop_auth;
use super::image_cache::ImageRequest;
use super::image_resize::{clamp_image_size, rewrite_image_url_for_size};
use super::BridgeState;
use crate::domain::models::now_ms;
use crate::domain::session_scope::Scope;
use futures_util::StreamExt;
use crate::runtime::cookie_jar::is_safe_external_url;
use axum::body::Body;
use axum::extract::{Query, State};
use axum::http::{HeaderMap, HeaderName, HeaderValue, Method, StatusCode, Uri};
use axum::response::{IntoResponse, Response};
use serde::Deserialize;
use serde_json::json;
use std::collections::HashMap;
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
    scope: Scope,
}

#[derive(Default)]
pub struct ProxyTicketStore {
    entries: Mutex<HashMap<String, ProxyTicket>>,
    images: super::image_cache::ImageCache,
}

impl ProxyTicketStore {
    pub fn issue(&self, url: String, headers: HashMap<String, String>) -> String {
        self.issue_scoped_overseas(url, headers, Scope::default(), false)
    }

    pub(super) fn issue_scoped_overseas(
        &self,
        url: String,
        headers: HashMap<String, String>,
        scope: Scope,
        overseas: bool,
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
                    url,
                    headers,
                    expires_at: now + TICKET_TTL_MS,
                    overseas,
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
    let allow_cors = st.desktop_session.is_none();
    let is_head = method == Method::HEAD;
    if !allow_cors {
        let Some(ticket) = desktop_auth::extract_audio_ticket_query(uri.query()) else {
            return json_err(
                StatusCode::BAD_REQUEST,
                "桌面严格模式下音频代理仅允许 ticket 参数",
                false,
            );
        };
        return stream_proxy_with_state(&st, &headers, None, None, Some(ticket), None, false, false, is_head).await;
    }
    let Ok(Query(q)) = Query::<ProxyQuery>::try_from_uri(&uri) else {
        return json_err(StatusCode::BAD_REQUEST, "无效的代理查询参数", true);
    };
    stream_proxy_with_state(
        &st,
        &headers,
        q.url.as_deref(),
        q.referer.as_deref(),
        q.ticket.as_deref(),
        None,
        false,
        true,
        is_head,
    )
    .await
}

pub(crate) async fn proxy_image(
    State(st): State<Arc<BridgeState>>,
    headers: HeaderMap,
    Query(q): Query<ProxyQuery>,
) -> Response {
    let allow_cors = st.desktop_session.is_none();
    stream_proxy_with_state(
        &st,
        &headers,
        q.url.as_deref(),
        q.referer.as_deref(),
        q.ticket.as_deref(),
        q.size,
        true,
        allow_cors,
        false,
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
    allow_cors: bool,
    is_head: bool,
) -> Response {
    let (preview_url, overseas) = ticket_param
        .and_then(|tid| st.proxy_tickets.resolve(tid))
        .map(|t| (t.url, t.overseas))
        .unwrap_or_else(|| {
            let raw = url_param.unwrap_or_default();
            let resolved = if is_image {
                rewrite_image_url_for_size(raw, size_param)
            } else {
                raw.to_string()
            };
            (resolved, false)
        });
    let client = st.network.client_for_plugin(overseas, &preview_url);
    stream_proxy_inner(
        &client,
        &st.proxy_tickets,
        req_headers,
        url_param,
        referer_param,
        ticket_param,
        size_param,
        is_image,
        allow_cors,
        is_head,
    )
    .await
}

fn json_err(status: StatusCode, msg: &str, allow_cors: bool) -> Response {
    let mut res = (status, axum::Json(json!({ "error": msg }))).into_response();
    if allow_cors {
        res.headers_mut()
            .insert("access-control-allow-origin", HeaderValue::from_static("*"));
    }
    res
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
        true,
        false,
    )
    .await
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
    allow_cors: bool,
    is_head: bool,
) -> Response {
    let clamped_size = if is_image {
        size_param.map(clamp_image_size)
    } else {
        None
    };
    let (original_url, extra_headers, scope) = if let Some(tid) = ticket_param.filter(|s| !s.is_empty()) {
        let Some(ticket) = tickets.resolve(tid) else {
            return json_err(StatusCode::NOT_FOUND, "代理票据无效或已过期", allow_cors);
        };
        (ticket.url, ticket.headers, ticket.scope)
    } else {
        let Some(raw) = url_param.filter(|s| !s.is_empty()) else {
            return json_err(StatusCode::BAD_REQUEST, "缺少目标代理地址 url", allow_cors);
        };
        let mut hdrs = HashMap::new();
        if let Some(rf) = referer_param.filter(|s| !s.is_empty()) {
            if is_safe_external_url(rf) {
                hdrs.insert("referer".to_string(), rf.to_string());
            }
        }
        (raw.to_string(), hdrs, Scope::default())
    };
    let target_url = if is_image {
        rewrite_image_url_for_size(&original_url, clamped_size)
    } else {
        original_url.clone()
    };

    if !is_safe_external_url(&target_url) {
        return json_err(StatusCode::BAD_REQUEST, "无效或不允许的代理地址", allow_cors);
    }

    let download = if is_image && ticket_param.is_none() {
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
    for (k, v) in extra_headers {
        let kl = k.to_ascii_lowercase();
        if kl == "host" || kl == "content-length" || kl == "connection" {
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
        return json_err(StatusCode::NOT_FOUND, "代理会话已结束", allow_cors);
    }
    // 音频流仅约束建连与响应头超时（15s），不设整条流总时长上限，依赖底层 read_timeout 防死连接。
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
        match tokio::time::timeout(Duration::from_secs(15), req.send()).await {
            Ok(Ok(r)) => Ok(r),
            Ok(Err(e)) => Err(format!("上游流代理失败: {e}")),
            Err(_) => Err("上游音频响应头超时".to_string()),
        }
    };
    let mut upstream = match send_result {
        Ok(r) => r,
        Err(msg) => return json_err(StatusCode::BAD_GATEWAY, &msg, allow_cors),
    };
    // 若缩略图重写档位上游返回 400/404，安全回退至原始封面 URL，保证零破图。
    if is_image
        && target_url != original_url
        && matches!(upstream.status().as_u16(), 400 | 404)
        && is_safe_external_url(&original_url)
    {
        if let Ok(fallback) = client
            .get(&original_url)
            .headers(upstream_headers)
            .timeout(Duration::from_secs(12))
            .send()
            .await
        {
            upstream = fallback;
        }
    }

    if !scope.current() {
        return json_err(StatusCode::NOT_FOUND, "代理会话已结束", allow_cors);
    }
    let status = StatusCode::from_u16(upstream.status().as_u16()).unwrap_or(StatusCode::OK);
    let mut out_headers = HeaderMap::new();
    if allow_cors {
        out_headers.insert("access-control-allow-origin", HeaderValue::from_static("*"));
    }
    out_headers.insert("cache-control", HeaderValue::from_static("no-store"));
    for name in ["content-type", "content-length", "content-range", "accept-ranges"] {
        if let Some(val) = upstream.headers().get(name) {
            if let Ok(hn) = HeaderName::from_bytes(name.as_bytes()) {
                if name == "content-type" && !is_image {
                    let raw_ct = val.to_str().unwrap_or("audio/mpeg");
                    let clean_ct = raw_ct.split(';').next().unwrap_or("audio/mpeg").trim();
                    let normalized = if clean_ct.eq_ignore_ascii_case("audio/x-m4p") {
                        "audio/mp4"
                    } else {
                        clean_ct
                    };
                    if let Ok(hv) = HeaderValue::from_str(normalized) {
                        out_headers.insert(hn, hv);
                        continue;
                    }
                }
                out_headers.insert(hn, val.clone());
            }
        }
    }
    if !is_image && !out_headers.contains_key("accept-ranges") {
        out_headers.insert("accept-ranges", HeaderValue::from_static("bytes"));
    }

    let body = if is_head {
        Body::empty()
    } else if let Some(download) = download {
        match download.body(upstream, &mut out_headers).await {
            Ok(body) => body,
            Err(_) => return json_err(StatusCode::BAD_GATEWAY, "读取上游封面失败", allow_cors),
        }
    } else {
        Body::from_stream(upstream.bytes_stream().take_while(move |_| std::future::ready(scope.current())))
    };
    let mut response = Response::new(body);
    *response.status_mut() = status;
    *response.headers_mut() = out_headers;
    response
}
