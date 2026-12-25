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
pub const SESSION_HEADER: &str = "x-coda-session";
const SESSION_LEN: usize = 64;
const TICKET_LEN: usize = 32;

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
    match host.strip_prefix("127.0.0.1:") {
        Some(port) => {
            !port.is_empty()
                && !port.starts_with('0')
                && port.bytes().all(|b| b.is_ascii_digit())
                && port.parse::<u16>().is_ok()
        }
        None => false,
    }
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
    if is_audio_read {
        if let Some(ticket) = extract_audio_ticket_query(req.uri().query()) {
            if state.proxy_tickets.resolve(ticket).is_some() {
                return next.run(req).await;
            }
        }
    }

    deny(StatusCode::UNAUTHORIZED, "缺少或无效的本机访问凭据")
}
