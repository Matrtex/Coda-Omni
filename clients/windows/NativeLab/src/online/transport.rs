// 仅连接本次拉起的回环服务，复用会话与连接池并支持真正关闭句柄取消，逐行交付 NDJSON。
use super::Result;
use serde_json::Value;
use std::{
    ffi::c_void,
    ptr::null_mut,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc, Mutex, OnceLock,
    },
    thread,
    time::{Duration, Instant},
};
use windows::{
    core::{w, HSTRING, PCWSTR},
    Win32::Networking::WinHttp::*,
};

struct ActiveRequest {
    handle: Mutex<Option<usize>>,
}

impl ActiveRequest {
    fn new(raw: *mut c_void) -> Result<Arc<Self>> {
        if raw.is_null() {
            Err("无法创建本机请求")
        } else {
            Ok(Arc::new(Self {
                handle: Mutex::new(Some(raw as usize)),
            }))
        }
    }

    fn raw(&self) -> Option<*mut c_void> {
        self.handle
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .map(|ptr| ptr as *mut c_void)
    }

    fn close(&self) {
        if let Some(raw) = self.handle.lock().unwrap_or_else(|e| e.into_inner()).take() {
            unsafe {
                let _ = WinHttpCloseHandle(raw as *mut c_void);
            }
        }
    }
}

impl Drop for ActiveRequest {
    fn drop(&mut self) {
        self.close();
    }
}

enum CloseJob {
    Requests(Vec<Arc<ActiveRequest>>),
    Internet(usize),
}

fn close_worker() -> Option<&'static mpsc::Sender<CloseJob>> {
    static TX: OnceLock<Option<mpsc::Sender<CloseJob>>> = OnceLock::new();
    TX.get_or_init(|| {
        let (tx, rx) = mpsc::channel::<CloseJob>();
        thread::Builder::new()
            .name("winhttp-cancel".into())
            .spawn(move || {
                for job in rx {
                    match job {
                        CloseJob::Requests(list) => {
                            for req in list {
                                req.close();
                            }
                        }
                        CloseJob::Internet(raw) => unsafe {
                            let _ = WinHttpCloseHandle(raw as *mut c_void);
                        },
                    }
                }
            })
            .ok()
            .map(|_| tx)
    })
    .as_ref()
}

fn close_requests_async(handles: Vec<Arc<ActiveRequest>>) {
    if handles.is_empty() {
        return;
    }
    if let Some(tx) = close_worker() {
        let _ = tx.send(CloseJob::Requests(handles));
    }
}

fn close_internet_async(raw: *mut c_void) {
    if raw.is_null() {
        return;
    }
    if let Some(tx) = close_worker() {
        if tx.send(CloseJob::Internet(raw as usize)).is_ok() {
            return;
        }
    }
    unsafe {
        let _ = WinHttpCloseHandle(raw);
    }
}

/// 分组取消令牌：标记失效并异步关闭在途 WinHTTP 请求句柄，严禁在 UI 线程同步阻塞等待网络 I/O。
pub struct CancelToken {
    active: AtomicBool,
    in_flight: Mutex<Vec<Arc<ActiveRequest>>>,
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
        let handles = {
            let mut list = self.in_flight.lock().unwrap_or_else(|e| e.into_inner());
            std::mem::take(&mut *list)
        };
        close_requests_async(handles);
    }

    fn register(&self, req: &Arc<ActiveRequest>) -> bool {
        let mut list = self.in_flight.lock().unwrap_or_else(|e| e.into_inner());
        if !self.is_active() {
            drop(list);
            req.close();
            return false;
        }
        list.push(req.clone());
        true
    }

    fn unregister(&self, req: &Arc<ActiveRequest>) {
        let mut list = self.in_flight.lock().unwrap_or_else(|e| e.into_inner());
        list.retain(|item| !Arc::ptr_eq(item, req));
    }
}

struct SharedInternet(*mut c_void);
unsafe impl Send for SharedInternet {}
unsafe impl Sync for SharedInternet {}

impl Drop for SharedInternet {
    fn drop(&mut self) {
        if !self.0.is_null() {
            close_internet_async(self.0);
            self.0 = null_mut();
        }
    }
}

struct ClientInner {
    port: u16,
    session_token: String,
    live: Arc<AtomicBool>,
    // 先释放 connection 再释放 session，保持 WinHTTP 句柄父子关闭顺序。
    connection: Option<SharedInternet>,
    session: Option<SharedInternet>,
}

impl ClientInner {
    fn new(port: u16, live: Arc<AtomicBool>, session_token: String) -> Self {
        let (session, connection) = unsafe {
            let sess = WinHttpOpen(
                w!("Coda-Omni/Windows"),
                WINHTTP_ACCESS_TYPE_NO_PROXY,
                PCWSTR::null(),
                PCWSTR::null(),
                0,
            );
            if sess.is_null() {
                (None, None)
            } else {
                let _ = WinHttpSetTimeouts(sess, 1000, 1000, 10_000, 35_000);
                let conn = WinHttpConnect(sess, w!("127.0.0.1"), port, 0);
                if conn.is_null() {
                    let _ = WinHttpCloseHandle(sess);
                    (None, None)
                } else {
                    (Some(SharedInternet(sess)), Some(SharedInternet(conn)))
                }
            }
        };
        Self {
            port,
            session_token,
            live,
            connection,
            session,
        }
    }
}

#[derive(Clone)]
pub struct Client {
    pub port: u16,
    inner: Arc<ClientInner>,
    cancel: Option<Arc<CancelToken>>,
}

impl Client {
    pub fn new(port: u16, live: Arc<AtomicBool>, session: String) -> Self {
        Self {
            port,
            inner: Arc::new(ClientInner::new(port, live, session)),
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

    pub fn json(&self, method: &str, path: &str, payload: &Value) -> Result<Value> {
        self.send(method, path, &encode(payload)?)
    }

    pub fn send(&self, method: &str, path: &str, body: &[u8]) -> Result<Value> {
        let bytes = self.download(method, path, body, 16 << 20)?;
        serde_json::from_slice(&bytes).map_err(|_| "服务响应格式无效")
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
        self.read(method, path, body, limit, receive_ms, |chunk| {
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
        self.read(
            if body.is_empty() { "GET" } else { "POST" },
            path,
            &body,
            32 << 20,
            35_000,
            |chunk| lines.push(chunk, &mut deliver),
        )?;
        lines.push(b"\n", &mut deliver)?;
        if lines.seen == 0 && lines.failed {
            return Err("音乐源未返回有效的数据");
        }
        Ok(())
    }

    fn read(
        &self,
        method: &str,
        path: &str,
        body: &[u8],
        limit: usize,
        receive_ms: i32,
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
        let length = u32::try_from(body.len()).map_err(|_| "上传内容过大")?;
        let headers = if path == "/api/plugins/install-zip" {
            "Content-Type: application/octet-stream\r\n"
        } else {
            "Content-Type: application/json; charset=utf-8\r\n"
        };
        let headers: Vec<u16> = format!("{headers}X-Coda-Session: {}\r\n", self.inner.session_token)
            .encode_utf16()
            .collect();
        let start = Instant::now();
        let err = "连接插件服务失败或已超时";
        let Some(conn) = self.inner.connection.as_ref() else {
            return Err("无法创建本机请求");
        };
        let _ = self.inner.session.as_ref();
        let _ = self.inner.port;

        let req = unsafe {
            ActiveRequest::new(WinHttpOpenRequest(
                conn.0,
                &HSTRING::from(method),
                &HSTRING::from(path),
                PCWSTR::null(),
                PCWSTR::null(),
                std::ptr::null(),
                WINHTTP_FLAG_ESCAPE_DISABLE | WINHTTP_FLAG_ESCAPE_DISABLE_QUERY,
            ))?
        };
        if let Some(token) = self.cancel.as_ref() {
            if !token.register(&req) {
                return Err("请求已取消");
            }
        }
        struct Unregister<'a>(Option<&'a CancelToken>, &'a Arc<ActiveRequest>);
        impl Drop for Unregister<'_> {
            fn drop(&mut self) {
                if let Some(t) = self.0 {
                    t.unregister(self.1);
                }
            }
        }
        let _unreg = Unregister(self.cancel.as_deref(), &req);

        let cancel_or = |fallback: &'static str| {
            if self.cancelled() {
                "请求已取消"
            } else {
                fallback
            }
        };

        unsafe {
            let Some(hreq) = req.raw() else {
                return Err("请求已取消");
            };
            WinHttpSetTimeouts(hreq, 1000, 1000, 10_000, receive_ms).map_err(|_| cancel_or(err))?;
            let disabled = WINHTTP_DISABLE_REDIRECTS
                | WINHTTP_DISABLE_AUTHENTICATION
                | WINHTTP_DISABLE_COOKIES;
            WinHttpSetOption(
                Some(hreq),
                WINHTTP_OPTION_DISABLE_FEATURE,
                Some(&disabled.to_ne_bytes()),
            )
            .map_err(|_| cancel_or(err))?;
            if !self.alive() || self.cancelled() {
                return Err(cancel_or(err));
            }
            WinHttpSendRequest(
                hreq,
                Some(&headers),
                (!body.is_empty()).then(|| body.as_ptr().cast()),
                length,
                length,
                0,
            )
            .map_err(|_| cancel_or(err))?;
            WinHttpReceiveResponse(hreq, null_mut()).map_err(|_| cancel_or(err))?;
            if self.cancelled() {
                return Err("请求已取消");
            }
            let mut status = 0u32;
            let mut size = 4;
            WinHttpQueryHeaders(
                hreq,
                WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
                PCWSTR::null(),
                Some((&mut status as *mut u32).cast()),
                &mut size,
                null_mut(),
            )
            .map_err(|_| cancel_or(err))?;
            if !(200..300).contains(&status) {
                return Err(match status {
                    401 | 403 if path == "/api/health" => "本机插件服务验证未通过，请重启应用",
                    401 | 403 => "平台未授权，请先登录或检查权限",
                    404 => "当前音乐源不支持此操作",
                    413 => "上传内容过大",
                    429 => "请求频繁，请稍后重试",
                    504 => "音乐源响应超时，请稍后重试",
                    _ => "操作未完成，请检查插件、网络或账号状态",
                });
            }
            let mut buf = [0u8; 32768];
            let mut total = 0usize;
            let max_total = if receive_ms < 30_000 {
                Duration::from_millis((receive_ms.max(1000) as u64) + 5_000)
            } else {
                Duration::from_secs(65)
            };
            loop {
                if self.cancelled() {
                    return Err("请求已取消");
                }
                if !self.alive() || start.elapsed() > max_total {
                    return Err(err);
                }
                let mut available = 0;
                WinHttpQueryDataAvailable(hreq, &mut available).map_err(|_| cancel_or(err))?;
                if available == 0 {
                    break;
                }
                let mut read = 0;
                WinHttpReadData(
                    hreq,
                    buf.as_mut_ptr().cast(),
                    available.min(buf.len() as u32),
                    &mut read,
                )
                .map_err(|_| cancel_or(err))?;
                if read == 0 {
                    break;
                }
                if self.cancelled() {
                    return Err("请求已取消");
                }
                total += read as usize;
                if total > limit {
                    return Err("服务返回内容过大");
                }
                deliver(&buf[..read as usize])?;
            }
        }
        Ok(())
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

#[derive(Default)]
struct Lines {
    partial: Vec<u8>,
    seen: usize,
    failed: bool,
}

impl Lines {
    fn push(
        &mut self,
        mut chunk: &[u8],
        deliver: &mut impl FnMut(Value) -> Result<()>,
    ) -> Result<()> {
        while !chunk.is_empty() {
            let end = chunk
                .iter()
                .position(|&b| b == b'\n')
                .unwrap_or(chunk.len());
            if self.partial.len() + end > 8 << 20 {
                return Err("单个音乐源响应过大");
            }
            self.partial.extend_from_slice(&chunk[..end]);
            if end == chunk.len() {
                break;
            }
            chunk = &chunk[end + 1..];
            if !self.partial.iter().all(u8::is_ascii_whitespace) {
                match serde_json::from_slice::<Value>(&self.partial) {
                    Ok(row) if row.is_object() && row["failed"] != true => {
                        deliver(row)?;
                        self.seen += 1;
                    }
                    _ => self.failed = true,
                }
            }
            self.partial.clear();
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn split_utf8_bad_source_and_missing_newline() {
        let data = "{\"sourceId\":\"中文\"}\r\nbad\n{\"failed\":true}\n{\"sourceId\":\"late\"}";
        let mut lines = Lines::default();
        let mut received = Vec::new();
        for part in data.as_bytes().chunks(2).chain([b"\n".as_slice()]) {
            lines
                .push(part, &mut |v| {
                    received.push(v);
                    Ok(())
                })
                .unwrap();
        }
        assert!(lines.failed);
        assert_eq!(received.len(), 2);
        assert_eq!(received[0]["sourceId"], "中文");
        assert_eq!(received[1]["sourceId"], "late");
        assert_eq!(escape("a/中文?&#"), "a%2F%E4%B8%AD%E6%96%87%3F%26%23");
    }

    #[test]
    fn cancel_token_flips_immediately_and_offloads_cleanup_without_blocking() {
        let token = CancelToken::new();
        assert!(token.is_active());
        let start = Instant::now();
        token.cancel();
        assert!(!token.is_active());
        assert!(start.elapsed() < Duration::from_millis(50));
        assert!(close_worker().is_some());
    }
}
