// 仅连接本次拉起的回环服务：采用安全 TCP HTTP/1.1 与有界取消线程池，零跨线程句柄悬空且支持 404 不可用原因透传。
#[path = "transport_http.rs"]
mod http;

use super::Result;
use http::{HttpReader, Lines};
use serde_json::Value;
use std::{
    io::Write,
    net::{IpAddr, Ipv4Addr, Shutdown, SocketAddr, TcpStream},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc, Mutex, OnceLock,
    },
    thread,
    time::{Duration, Instant},
};

const CANCEL_POOL_WORKERS: usize = 4;
const MAX_ERROR_BODY_BYTES: usize = 4096;

fn cancel_pool() -> Option<&'static mpsc::Sender<Vec<Arc<TcpStream>>>> {
    static TX: OnceLock<Option<mpsc::Sender<Vec<Arc<TcpStream>>>>> = OnceLock::new();
    TX.get_or_init(|| {
        let (tx, rx) = mpsc::channel::<Vec<Arc<TcpStream>>>();
        let shared = Arc::new(Mutex::new(rx));
        let mut spawned = 0usize;
        for _ in 0..CANCEL_POOL_WORKERS {
            let jobs = shared.clone();
            if thread::Builder::new()
                .name("http-cancel".into())
                .spawn(move || loop {
                    let Ok(streams) = jobs.lock().unwrap_or_else(|e| e.into_inner()).recv() else {
                        return;
                    };
                    for stream in streams {
                        let _ = stream.shutdown(Shutdown::Both);
                    }
                })
                .is_ok()
            {
                spawned += 1;
            }
        }
        (spawned > 0).then_some(tx)
    })
    .as_ref()
}

fn shutdown_streams_async(mut streams: Vec<Arc<TcpStream>>) {
    if streams.is_empty() {
        return;
    }
    if let Some(tx) = cancel_pool() {
        match tx.send(streams) {
            Ok(()) => return,
            Err(mpsc::SendError(returned)) => streams = returned,
        }
    }
    // 绝不在调用/UI 线程同步执行关闭回退，兜底派发独立短命线程。
    let _ = thread::Builder::new()
        .name("http-cancel-fb".into())
        .spawn(move || {
            for stream in streams {
                let _ = stream.shutdown(Shutdown::Both);
            }
        });
}

/// 分组取消令牌：标记失效并异步 shutdown 在途回环连接，保证零 UAF 且绝不阻塞 UI 线程。
pub struct CancelToken {
    active: AtomicBool,
    in_flight: Mutex<Vec<Arc<TcpStream>>>,
}

impl Default for CancelToken {
    fn default() -> Self {
        Self::new()
    }
}

impl CancelToken {
    pub fn new() -> Self {
        Self {
            active: AtomicBool::new(true),
            in_flight: Mutex::new(Vec::new()),
        }
    }

    pub fn is_active(&self) -> bool {
        self.active.load(Ordering::Acquire)
    }

    pub fn cancel(&self) {
        self.active.store(false, Ordering::Release);
        let streams = {
            let mut list = self.in_flight.lock().unwrap_or_else(|e| e.into_inner());
            std::mem::take(&mut *list)
        };
        shutdown_streams_async(streams);
    }

    fn register(&self, stream: &Arc<TcpStream>) -> bool {
        let mut list = self.in_flight.lock().unwrap_or_else(|e| e.into_inner());
        if !self.is_active() {
            drop(list);
            shutdown_streams_async(vec![stream.clone()]);
            return false;
        }
        list.push(stream.clone());
        true
    }

    fn unregister(&self, stream: &Arc<TcpStream>) {
        let mut list = self.in_flight.lock().unwrap_or_else(|e| e.into_inner());
        list.retain(|item| !Arc::ptr_eq(item, stream));
    }
}

struct ClientInner {
    port: u16,
    session_token: String,
    live: Arc<AtomicBool>,
}

#[derive(Clone)]
pub struct Client {
    pub port: u16,
    inner: Arc<ClientInner>,
    cancel: Option<Arc<CancelToken>>,
}

impl Client {
    pub fn new(port: u16, live: Arc<AtomicBool>, session: String) -> Self {
        // 提前预热取消线程池，避免首次取消产生线程初始化开销。
        let _ = cancel_pool();
        Self {
            port,
            inner: Arc::new(ClientInner {
                port,
                session_token: session,
                live,
            }),
            cancel: None,
        }
    }

    pub fn with_cancel(&self, cancel: Arc<CancelToken>) -> Self {
        Self {
            port: self.port,
            inner: self.inner.clone(),
            cancel: Some(cancel),
        }
    }

    pub fn alive(&self) -> bool {
        self.inner.live.load(Ordering::Acquire)
    }

    fn cancelled(&self) -> bool {
        self.cancel.as_ref().is_some_and(|t| !t.is_active())
    }

    pub fn get(&self, path: &str) -> Result<Value> {
        self.send("GET", path, &[])
    }

    pub fn post(&self, path: &str, payload: &Value) -> Result<Value> {
        self.json("POST", path, payload)
    }

    /// 供起播/切音质路径使用：保留 Bridge 在 404/4xx JSON 中返回的真实不可用说明，避免被误报为“不支持此操作”。
    pub fn post_with_error_body(
        &self,
        path: &str,
        payload: &Value,
    ) -> std::result::Result<Value, String> {
        let body = encode(payload).map_err(str::to_owned)?;
        let mut bytes = Vec::new();
        let mut error_body = Vec::new();
        // 覆盖 Bridge 最高 60s 的 resolveTimeoutMs 上限并留 5s 裕量，避免客户端先于桥接切断结构化错误响应。
        match self.read_inner("POST", path, &body, 16 << 20, 65_000, Some(&mut error_body), |chunk| {
            bytes.extend_from_slice(chunk);
            Ok(())
        }) {
            Ok(()) => serde_json::from_slice(&bytes).map_err(|_| "服务响应格式无效".to_owned()),
            Err(fallback) => {
                if let Some(msg) = extract_playback_error_message(&error_body) {
                    Err(msg)
                } else {
                    Err(fallback.to_owned())
                }
            }
        }
    }

    pub fn json(&self, method: &str, path: &str, payload: &Value) -> Result<Value> {
        self.send(method, path, &encode(payload)?)
    }

    pub fn send(&self, method: &str, path: &str, body: &[u8]) -> Result<Value> {
        let bytes = self.download(method, path, body, 16 << 20)?;
        serde_json::from_slice(&bytes).map_err(|_| "服务响应格式无效")
    }

    /// 发送字节请求并在非 2xx 时保留桥接返回的结构化 JSON 错误体，供登录两步挑战与报错透传复用。
    pub fn send_with_error_json(
        &self,
        method: &str,
        path: &str,
        body: &[u8],
    ) -> std::result::Result<Value, (Option<Value>, &'static str)> {
        let mut bytes = Vec::new();
        let mut error_body = Vec::new();
        match self.read_inner(method, path, body, 16 << 20, 35_000, Some(&mut error_body), |chunk| {
            bytes.extend_from_slice(chunk);
            Ok(())
        }) {
            Ok(()) => serde_json::from_slice(&bytes).map_err(|_| (None, "服务响应格式无效")),
            Err(fallback) => {
                let parsed = serde_json::from_slice::<Value>(&error_body).ok();
                Err((parsed, fallback))
            }
        }
    }

    pub fn download(&self, method: &str, path: &str, body: &[u8], limit: usize) -> Result<Vec<u8>> {
        self.download_with_timeout(method, path, body, limit, 35_000)
    }

    pub fn download_with_timeout(
        &self,
        method: &str,
        path: &str,
        body: &[u8],
        limit: usize,
        receive_ms: i32,
    ) -> Result<Vec<u8>> {
        let mut bytes = Vec::new();
        self.read_inner(method, path, body, limit, receive_ms, None, |chunk| {
            bytes.extend_from_slice(chunk);
            Ok(())
        })?;
        Ok(bytes)
    }

    pub fn stream(
        &self,
        path: &str,
        payload: Option<Value>,
        mut deliver: impl FnMut(Value) -> Result<()>,
    ) -> Result<()> {
        let body = payload
            .as_ref()
            .map(encode)
            .transpose()?
            .unwrap_or_default();
        let mut lines = Lines::default();
        self.read_inner(
            if body.is_empty() { "GET" } else { "POST" },
            path,
            &body,
            32 << 20,
            35_000,
            None,
            |chunk| lines.push(chunk, &mut deliver),
        )?;
        lines.push(b"\n", &mut deliver)?;
        if lines.seen == 0 && lines.failed {
            return Err("音乐源未返回有效的数据");
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn read_inner(
        &self,
        method: &str,
        path: &str,
        body: &[u8],
        limit: usize,
        receive_ms: i32,
        error_out: Option<&mut Vec<u8>>,
        mut deliver: impl FnMut(&[u8]) -> Result<()>,
    ) -> Result<()> {
        if self.cancelled() {
            return Err("请求已取消");
        }
        if !self.alive()
            || !path.starts_with("/api/")
            || path.len() > 32760
            || path.contains(['\0', '\r', '\n', '#', '\\'])
        {
            return Err("桥接地址无效或服务已退出");
        }
        let _length = u32::try_from(body.len()).map_err(|_| "上传内容过大")?;
        let start = Instant::now();
        let err = "连接插件服务失败或已超时";
        let cancel_or = |fallback: &'static str| {
            if self.cancelled() {
                "请求已取消"
            } else {
                fallback
            }
        };

        let addr = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), self.inner.port);
        let stream = TcpStream::connect_timeout(&addr, Duration::from_secs(2))
            .map_err(|_| cancel_or(err))?;
        let _ = stream.set_nodelay(true);
        let _ = stream.set_write_timeout(Some(Duration::from_secs(10)));
        // 采用短读切片超时配合总截止时间，保证 Windows 上异步取消在 <=150ms 内可靠中断挂起请求。
        let _ = stream.set_read_timeout(Some(Duration::from_millis(120)));
        let stream = Arc::new(stream);
        if let Some(token) = self.cancel.as_ref() {
            if !token.register(&stream) {
                return Err("请求已取消");
            }
        }
        struct Unregister<'a>(Option<&'a CancelToken>, &'a Arc<TcpStream>);
        impl Drop for Unregister<'_> {
            fn drop(&mut self) {
                if let Some(t) = self.0 {
                    t.unregister(self.1);
                }
            }
        }
        let _unreg = Unregister(self.cancel.as_deref(), &stream);

        let content_type = if path == "/api/plugins/install-zip" {
            "application/octet-stream"
        } else {
            "application/json; charset=utf-8"
        };
        let header = format!(
            "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nConnection: close\r\nContent-Type: {content_type}\r\nX-Coda-Session: {}\r\nContent-Length: {}\r\n\r\n",
            self.inner.port,
            self.inner.session_token,
            body.len()
        );
        (&*stream)
            .write_all(header.as_bytes())
            .map_err(|_| cancel_or(err))?;
        if !body.is_empty() {
            (&*stream).write_all(body).map_err(|_| cancel_or(err))?;
        }
        if !self.alive() || self.cancelled() {
            return Err(cancel_or(err));
        }

        let max_total = if receive_ms < 30_000 {
            Duration::from_millis((receive_ms.max(1000) as u64) + 5_000)
        } else {
            Duration::from_secs(65)
        };
        let mut reader = HttpReader::new(stream.clone(), start, max_total);
        let head = reader
            .read_headers(&|| self.cancelled(), &|| self.alive())
            .map_err(cancel_or)?;

        if !(200..300).contains(&head.status) {
            let mut err_buf = Vec::new();
            let _ = reader.read_body(
                &head,
                MAX_ERROR_BODY_BYTES,
                &|| self.cancelled(),
                &|| self.alive(),
                |chunk| {
                    let room = MAX_ERROR_BODY_BYTES.saturating_sub(err_buf.len());
                    if room > 0 {
                        err_buf.extend_from_slice(&chunk[..chunk.len().min(room)]);
                    }
                    Ok(())
                },
            );
            let mapped = map_http_error(head.status, path, &err_buf);
            if let Some(out) = error_out {
                *out = err_buf;
            }
            return Err(mapped);
        }

        if head.status == 204 || method.eq_ignore_ascii_case("HEAD") {
            return Ok(());
        }
        reader.read_body(
            &head,
            limit,
            &|| self.cancelled(),
            &|| self.alive(),
            &mut deliver,
        )
    }
}

fn extract_playback_error_message(body: &[u8]) -> Option<String> {
    let val: Value = serde_json::from_slice(body).ok()?;
    let is_unavailable = val.get("status").and_then(Value::as_str) == Some("unavailable");
    let reason = val.get("reason").and_then(Value::as_str).unwrap_or("");
    let logged_in = val.get("loggedIn").and_then(Value::as_bool);
    if is_unavailable {
        if let Some(mapped) = map_unavailable_reason(reason, logged_in) {
            return Some(mapped.to_owned());
        }
    }
    let msg = val
        .get("message")
        .and_then(Value::as_str)
        .or_else(|| val.get("error").and_then(Value::as_str))
        .map(str::trim)
        .filter(|s| !s.is_empty())?;
    if !is_unavailable && msg.eq_ignore_ascii_case("Not Found") {
        return None;
    }
    let clean: String = msg.chars().filter(|c| !c.is_control()).take(160).collect();
    let low = clean.to_ascii_lowercase();
    if clean.is_empty() {
        return None;
    }
    let mentions_auth = clean.contains("登录")
        || clean.contains("授权")
        || clean.contains("当前账号")
        || clean.contains("账号")
        || clean.contains("曲目权限")
        || low.contains("unauthorized")
        || low.contains("login");
    if mentions_auth {
        return (logged_in == Some(false)).then(|| "该曲目需登录对应平台播放".to_owned());
    }
    Some(clean)
}

fn map_unavailable_reason(reason: &str, logged_in: Option<bool>) -> Option<&'static str> {
    match reason {
        "vip_required" => Some("该曲目需平台 VIP 权限"),
        "copyright_restricted" | "region_locked" | "geo_blocked" | "removed" => {
            Some("该曲目暂无版权或已下架")
        }
        "network_error" | "timeout" => Some("音频加载超时或网络异常"),
        "drm_protected" => Some("该曲目受数字版权保护，暂无法播放"),
        "login_required" => {
            if logged_in == Some(false) {
                Some("该曲目需登录对应平台播放")
            } else {
                Some("该曲目暂无法播放")
            }
        }
        "quality_unsupported" => Some("当前曲目暂不支持所选音质"),
        "source_not_installed" => Some("该音源未安装或已停用"),
        _ => None,
    }
}

pub(super) fn map_http_error(status: u16, path: &str, body: &[u8]) -> &'static str {
    if path.starts_with("/api/lx-sources") && status == 400 {
        return super::lx::message(body);
    }
    if status == 404 {
        if let Ok(val) = serde_json::from_slice::<Value>(body) {
            if val.get("status").and_then(Value::as_str) == Some("unavailable")
                || path.starts_with("/api/playback/")
                    && (val.get("message").and_then(Value::as_str).is_some_and(|s| !s.trim().is_empty())
                        || val.get("error").and_then(Value::as_str).is_some_and(|s| !s.trim().is_empty()))
            {
                let reason = val.get("reason").and_then(Value::as_str).unwrap_or("");
                let logged_in = val.get("loggedIn").and_then(Value::as_bool);
                return map_unavailable_reason(reason, logged_in).unwrap_or("该曲目暂无法播放");
            }
        }
        return "当前音乐源不支持此操作";
    }
    match status {
        401 | 403 if path == "/api/health" => "本机插件服务验证未通过，请重启应用",
        401 | 403 if path.starts_with("/api/playback/") => "该曲目暂无法播放",
        401 if path.ends_with("/auth/cookie") => "授权未通过或会话已失效，请重新登录",
        409 if path.ends_with("/auth/cookie") => "插件或登录状态已变化，请重新授权",
        401 | 403 => "平台未授权，请先登录或检查权限",
        413 => "上传内容过大",
        429 => "请求频繁，请稍后重试",
        504 if path.starts_with("/api/playback/") => "音频加载超时或网络异常",
        504 => "音乐源响应超时，请稍后重试",
        _ if path.starts_with("/api/playback/") => "该曲目暂无法播放",
        _ => "操作未完成，请检查插件、网络或账号状态",
    }
}

fn encode(payload: &Value) -> Result<Vec<u8>> {
    serde_json::to_vec(payload).map_err(|_| "请求格式无效")
}

pub fn escape(input: &str) -> String {
    use std::fmt::Write;
    let mut encoded = String::new();
    for byte in input.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b'.' | b'~') {
            encoded.push(byte as char);
        } else {
            let _ = write!(encoded, "%{byte:02X}");
        }
    }
    encoded
}

#[cfg(test)]
#[path = "transport_tests.rs"]
mod tests;
