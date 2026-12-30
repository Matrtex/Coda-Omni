// Windows 桌面子进程本地访问防护：校验会话凭据、拦截浏览器 Origin 与非法 Host，并仅放行有效音频票据读取。

use super::BridgeState;
use axum::body::Body;
use axum::extract::{Request, State};
use axum::http::{header, HeaderMap, HeaderValue, Method, StatusCode};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::json;
use std::fmt;
use std::sync::Arc;

pub const SESSION_ENV: &str = "CODA_DESKTOP_SESSION";
pub const STANDALONE_TOKEN_ENV: &str = "CODA_BRIDGE_TOKEN";
pub const CORS_ORIGINS_ENV: &str = "CODA_CORS_ORIGINS";
pub const SESSION_HEADER: &str = "x-coda-session";
const SESSION_LEN: usize = 64;
const TICKET_LEN: usize = 32;

/// 独立/远程服务模式的访问令牌（Debug 输出自动脱敏，常时间比对防侧信道）。
#[derive(Clone)]
pub struct StandaloneToken(Vec<u8>);

impl fmt::Debug for StandaloneToken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("StandaloneToken([REDACTED])")
    }
}

impl StandaloneToken {
    pub fn parse(raw: &str) -> Result<Self, String> {
        let trimmed = raw.trim();
        if trimmed.len() < 16 || trimmed.bytes().any(|b| b.is_ascii_control()) {
            return Err(format!("{STANDALONE_TOKEN_ENV} 长度不得少于 16 且不可包含控制字符"));
        }
        Ok(Self(trimmed.as_bytes().to_vec()))
    }

    pub fn take_from_env() -> Result<Option<Self>, String> {
        let Some(os_val) = std::env::var_os(STANDALONE_TOKEN_ENV) else {
            return Ok(None);
        };
        std::env::remove_var(STANDALONE_TOKEN_ENV);
        let raw = os_val
            .to_str()
            .ok_or_else(|| format!("{STANDALONE_TOKEN_ENV} 包含非 UTF-8 字符"))?;
        if raw.trim().is_empty() {
            return Ok(None);
        }
        Self::parse(raw).map(Some)
    }

    fn matches_bytes(&self, candidate: &[u8]) -> bool {
        if candidate.len() != self.0.len() {
            return false;
        }
        let mut diff = 0u8;
        for (&expected, &actual) in self.0.iter().zip(candidate.iter()) {
            diff |= expected ^ actual;
        }
        diff == 0
    }

    fn matches_headers(&self, headers: &HeaderMap) -> bool {
        if let Some(val) = headers.get(header::AUTHORIZATION).and_then(|v| v.to_str().ok()) {
            if let Some(tok) = val.strip_prefix("Bearer ").or_else(|| val.strip_prefix("bearer ")) {
                if self.matches_bytes(tok.trim().as_bytes()) {
                    return true;
                }
            }
        }
        let mut session_headers = headers.get_all(SESSION_HEADER).iter();
        if let Some(first) = session_headers.next() {
            if session_headers.next().is_none() && self.matches_bytes(first.as_bytes()) {
                return true;
            }
        }
        false
    }
}

/// 校验独立模式下允许的 CORS Origin：仅放行本机回环、原生桌面/移动壳来源与显式配置的 CODA_CORS_ORIGINS。
pub fn is_allowed_standalone_origin(origin: &str) -> bool {
    let trimmed = origin.trim();
    if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("null") {
        return false;
    }
    if let Ok(extra) = std::env::var(CORS_ORIGINS_ENV) {
        if extra.split(',').any(|item| item.trim().eq_ignore_ascii_case(trimmed)) {
            return true;
        }
    }
    let Ok(parsed) = url::Url::parse(trimmed) else {
        return false;
    };
    let scheme = parsed.scheme();
    if matches!(scheme, "codaomni" | "capacitor" | "app") {
        return parsed.host_str().is_some();
    }
    if scheme != "http" && scheme != "https" {
        return false;
    }
    matches!(
        parsed.host_str().map(|h| h.trim_matches(['[', ']']).to_ascii_lowercase()).as_deref(),
        Some("localhost" | "127.0.0.1" | "::1")
    )
}

/// 校验独立模式主机是否属于本机回环地址。
pub fn is_loopback_bind_host(host: &str) -> bool {
    matches!(
        host.trim().trim_matches(['[', ']']).to_ascii_lowercase().as_str(),
        "127.0.0.1" | "localhost" | "::1"
    )
}

/// 独立模式请求守卫：拦截未授权第三方网页 Origin、执行可选令牌鉴权并输出严格回显的 CORS 头（严禁通配 *）。
pub(super) async fn standalone_guard(
    State(state): State<Arc<BridgeState>>,
    req: Request<Body>,
    next: Next,
) -> Response {
    if state.standalone_token.is_none() && !is_allowed_loopback_host(req.headers()) {
        return deny(StatusCode::FORBIDDEN, "仅允许本机回环 Host 访问");
    }

    let origin = req
        .headers()
        .get(header::ORIGIN)
        .and_then(|v| v.to_str().ok())
        .map(str::to_owned);
    if let Some(ref orig) = origin {
        if !is_allowed_standalone_origin(orig) {
            return deny(StatusCode::FORBIDDEN, "不允许的跨源请求来源");
        }
    }

    if *req.method() == Method::OPTIONS {
        let mut res = StatusCode::NO_CONTENT.into_response();
        apply_standalone_cors(res.headers_mut(), origin.as_deref());
        return res;
    }

    if let Some(ref token) = state.standalone_token {
        let authorized = token.matches_headers(req.headers()) || state.media_blobs.streams.authorized(&req) || {
            let is_audio_read = matches!(*req.method(), Method::GET | Method::HEAD)
                && req.uri().path() == "/api/proxy/audio";
            is_audio_read
                && extract_audio_ticket_query(req.uri().query())
                    .is_some_and(|t| state.proxy_tickets.resolve(t).is_some())
        };
        if !authorized {
            let mut res = deny(StatusCode::UNAUTHORIZED, "缺少或无效的独立模式访问令牌");
            apply_standalone_cors(res.headers_mut(), origin.as_deref());
            return res;
        }
    }

    let mut res = next.run(req).await;
    apply_standalone_cors(res.headers_mut(), origin.as_deref());
    res
}

fn apply_standalone_cors(headers: &mut HeaderMap, origin: Option<&str>) {
    let Some(orig) = origin else { return };
    if let Ok(val) = HeaderValue::from_str(orig) {
        headers.insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, val);
        headers.insert(header::VARY, HeaderValue::from_static("Origin"));
        headers.insert(
            header::ACCESS_CONTROL_ALLOW_METHODS,
            HeaderValue::from_static("GET, POST, PUT, PATCH, DELETE, OPTIONS"),
        );
        headers.insert(
            header::ACCESS_CONTROL_ALLOW_HEADERS,
            HeaderValue::from_static("Content-Type, Authorization, X-Coda-Session, Range"),
        );
    }
}

/// 已校验格式的 64 位小写十六进制桌面会话凭据，Debug 输出自动脱敏。
#[derive(Clone)]
pub struct DesktopSession([u8; SESSION_LEN]);

impl fmt::Debug for DesktopSession {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("DesktopSession([REDACTED])")
    }
}

impl DesktopSession {
    /// 严格校验 64 位小写十六进制格式，错误信息绝不回显原始值。
    pub fn parse(raw: &str) -> Result<Self, String> {
        let bytes = raw.as_bytes();
        if bytes.len() != SESSION_LEN || !bytes.iter().all(|&b| is_lower_hex(b)) {
            return Err(format!("{SESSION_ENV} 格式无效：须为 {SESSION_LEN} 位小写十六进制字符串"));
        }
        let mut buf = [0u8; SESSION_LEN];
        buf.copy_from_slice(bytes);
        Ok(Self(buf))
    }

    /// 在启动多线程运行时之前读取并清除环境变量，避免凭据残留于进程环境或子进程。
    pub fn take_from_env() -> Result<Option<Self>, String> {
        let Some(os_val) = std::env::var_os(SESSION_ENV) else {
            return Ok(None);
        };
        std::env::remove_var(SESSION_ENV);
        let raw = os_val
            .to_str()
            .ok_or_else(|| format!("{SESSION_ENV} 格式无效：须为 {SESSION_LEN} 位小写十六进制字符串"))?;
        Self::parse(raw).map(Some)
    }

    /// 校验桌面模式绑定地址，仅允许精确的 127.0.0.1。
    pub fn validate_bind_host(host: &str) -> Result<(), String> {
        if host == "127.0.0.1" {
            Ok(())
        } else {
            Err("桌面严格模式仅允许绑定 127.0.0.1".to_string())
        }
    }

    fn matches_single_header(&self, value: &HeaderValue) -> bool {
        let candidate = value.as_bytes();
        if candidate.len() != SESSION_LEN {
            return false;
        }
        let mut diff = 0u8;
        for (&expected, &actual) in self.0.iter().zip(candidate.iter()) {
            diff |= expected ^ actual;
        }
        diff == 0
    }
}

fn is_lower_hex(byte: u8) -> bool {
    matches!(byte, b'0'..=b'9' | b'a'..=b'f')
}

/// 仅接受精确的 `ticket=<32位小写十六进制>` 查询串，拒绝任何额外参数或任意 URL。
pub(crate) fn extract_audio_ticket_query(query: Option<&str>) -> Option<&str> {
    let ticket = query?.strip_prefix("ticket=")?;
    if ticket.len() == TICKET_LEN && ticket.bytes().all(is_lower_hex) {
        Some(ticket)
    } else {
        None
    }
}

fn is_valid_optional_port(port: &str) -> bool {
    !port.is_empty()
        && !port.starts_with('0')
        && port.bytes().all(|b| b.is_ascii_digit())
        && port.parse::<u16>().is_ok()
}

/// 校验独立无令牌本机回环模式下的 Host 请求头（拒绝缺失/重复/非回环 Host，仅放行 localhost / 127.0.0.1 / [::1] 及可选合法端口），阻断浏览器 DNS Rebinding。
pub(crate) fn is_allowed_loopback_host(headers: &HeaderMap) -> bool {
    let mut values = headers.get_all(header::HOST).iter();
    let Some(first) = values.next() else {
        return false;
    };
    if values.next().is_some() {
        return false;
    }
    let Ok(raw) = first.to_str() else {
        return false;
    };
    let host = raw.trim().to_ascii_lowercase();
    if matches!(host.as_str(), "127.0.0.1" | "localhost" | "[::1]") {
        return true;
    }
    for prefix in ["127.0.0.1:", "localhost:", "[::1]:"] {
        if let Some(port) = host.strip_prefix(prefix) {
            return is_valid_optional_port(port);
        }
    }
    false
}

fn is_allowed_host(headers: &HeaderMap) -> bool {
    let mut values = headers.get_all(header::HOST).iter();
    let Some(first) = values.next() else {
        return true;
    };
    if values.next().is_some() {
        return false;
    }
    let Ok(host) = first.to_str() else {
        return false;
    };
    if host == "127.0.0.1" {
        return true;
    }
    host.strip_prefix("127.0.0.1:")
        .is_some_and(is_valid_optional_port)
}

fn deny(status: StatusCode, msg: &'static str) -> Response {
    let mut res = (status, Json(json!({ "error": msg }))).into_response();
    res.headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    res
}

/// 桌面严格模式请求守卫：先拒绝非法 Host 与浏览器 Origin，再校验凭据或有效音频票据例外。
pub(super) async fn guard(
    State((session, state)): State<(DesktopSession, Arc<BridgeState>)>,
    req: Request<Body>,
    next: Next,
) -> Response {
    if !is_allowed_host(req.headers()) {
        return deny(StatusCode::FORBIDDEN, "仅允许本机回环地址访问");
    }
    if req.headers().contains_key(header::ORIGIN) {
        return deny(StatusCode::FORBIDDEN, "拒绝浏览器来源请求");
    }

    let mut session_headers = req.headers().get_all(SESSION_HEADER).iter();
    if let Some(first) = session_headers.next() {
        if session_headers.next().is_some() || !session.matches_single_header(first) {
            return deny(StatusCode::UNAUTHORIZED, "缺少或无效的本机访问凭据");
        }
        return next.run(req).await;
    }

    let is_audio_read = matches!(*req.method(), Method::GET | Method::HEAD)
        && req.uri().path() == "/api/proxy/audio";
    if state.media_blobs.streams.authorized(&req) { return next.run(req).await; }
    if is_audio_read {
        if let Some(ticket) = extract_audio_ticket_query(req.uri().query()) {
            if state.proxy_tickets.resolve(ticket).is_some() {
                return next.run(req).await;
            }
        }
    }

    deny(StatusCode::UNAUTHORIZED, "缺少或无效的本机访问凭据")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loopback_host_rejects_missing_duplicate_and_non_loopback_headers() {
        assert!(!is_allowed_loopback_host(&HeaderMap::new()));

        let mut dup = HeaderMap::new();
        dup.append(header::HOST, HeaderValue::from_static("127.0.0.1:4318"));
        dup.append(header::HOST, HeaderValue::from_static("127.0.0.1:4318"));
        assert!(!is_allowed_loopback_host(&dup));

        for bad in ["", "evil.example", "127.0.0.2:4318", "localhost:0", "localhost:abc"] {
            let mut h = HeaderMap::new();
            h.insert(header::HOST, HeaderValue::from_str(bad).unwrap());
            assert!(!is_allowed_loopback_host(&h), "应拒绝 Host={bad}");
        }
        for ok in ["localhost", "localhost:4318", "127.0.0.1", "127.0.0.1:4318", "[::1]", "[::1]:4318"] {
            let mut h = HeaderMap::new();
            h.insert(header::HOST, HeaderValue::from_str(ok).unwrap());
            assert!(is_allowed_loopback_host(&h), "应放行 Host={ok}");
        }
    }
}
