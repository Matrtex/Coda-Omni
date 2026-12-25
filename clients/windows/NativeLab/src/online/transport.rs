// 仅连接本次拉起的回环服务，禁止重定向、环境代理和自动认证，逐行交付 NDJSON。
use super::Result;
use serde_json::Value;
use std::{
    ffi::c_void,
    ptr::null_mut,
    time::{Duration, Instant},
};
use windows::{
    core::{w, HSTRING, PCWSTR},
    Win32::Networking::WinHttp::*,
};

pub struct Client {
    pub port: u16,
    session: String,
    live: std::sync::Arc<std::sync::atomic::AtomicBool>,
}

impl Client {
    pub fn new(
        port: u16,
        live: std::sync::Arc<std::sync::atomic::AtomicBool>,
        session: String,
    ) -> Self {
        Self {
            port,
            live,
            session,
        }
    }

    pub fn alive(&self) -> bool {
        self.live.load(std::sync::atomic::Ordering::Acquire)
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
        let headers: Vec<u16> = format!("{headers}X-Coda-Session: {}\r\n", self.session)
            .encode_utf16()
            .collect();
        let start = Instant::now();
        let err = "连接插件服务失败或已超时";
        unsafe {
            let session = Internet::new(WinHttpOpen(
                w!("Coda-Omni/Windows"),
                WINHTTP_ACCESS_TYPE_NO_PROXY,
                PCWSTR::null(),
                PCWSTR::null(),
                0,
            ))?;
            WinHttpSetTimeouts(session.0, 1000, 1000, 10000, receive_ms).map_err(|_| err)?;
            let connection =
                Internet::new(WinHttpConnect(session.0, w!("127.0.0.1"), self.port, 0))?;
            let request = Internet::new(WinHttpOpenRequest(
                connection.0,
                &HSTRING::from(method),
                &HSTRING::from(path),
                PCWSTR::null(),
                PCWSTR::null(),
                std::ptr::null(),
                WINHTTP_FLAG_ESCAPE_DISABLE | WINHTTP_FLAG_ESCAPE_DISABLE_QUERY,
            ))?;
            let disabled = WINHTTP_DISABLE_REDIRECTS
                | WINHTTP_DISABLE_AUTHENTICATION
                | WINHTTP_DISABLE_COOKIES;
            WinHttpSetOption(
                Some(request.0),
                WINHTTP_OPTION_DISABLE_FEATURE,
                Some(&disabled.to_ne_bytes()),
            )
            .map_err(|_| err)?;
            if !self.alive() {
                return Err(err);
            }
            WinHttpSendRequest(
                request.0,
                Some(&headers),
                (!body.is_empty()).then(|| body.as_ptr().cast()),
                length,
                length,
                0,
            )
            .map_err(|_| err)?;
            WinHttpReceiveResponse(request.0, null_mut()).map_err(|_| err)?;
            let mut status = 0u32;
            let mut size = 4;
            WinHttpQueryHeaders(
                request.0,
                WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
                PCWSTR::null(),
                Some((&mut status as *mut u32).cast()),
                &mut size,
                null_mut(),
            )
            .map_err(|_| err)?;
            if !(200..300).contains(&status) {
                return Err(match status {
                    401 | 403 if path == "/api/health" => "本机插件服务验证未通过，请重启应用",
                    401 | 403 => "平台未授权，请先登录或检查权限",
                    404 => "当前音乐源不支持此操作",
                    413 => "上传内容过大",
                    429 => "请求频繁，请稍后重试",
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
                if !self.alive() || start.elapsed() > max_total {
                    return Err(err);
                }
                let mut available = 0;
                WinHttpQueryDataAvailable(request.0, &mut available).map_err(|_| err)?;
                if available == 0 {
                    break;
                }
                let mut read = 0;
                WinHttpReadData(
                    request.0,
                    buf.as_mut_ptr().cast(),
                    available.min(buf.len() as u32),
                    &mut read,
                )
                .map_err(|_| err)?;
                if read == 0 {
                    break;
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

struct Internet(*mut c_void);
impl Internet {
    fn new(raw: *mut c_void) -> Result<Self> {
        if raw.is_null() {
            Err("无法创建本机请求")
        } else {
            Ok(Self(raw))
        }
    }
}
impl Drop for Internet {
    fn drop(&mut self) {
        unsafe {
            let _ = WinHttpCloseHandle(self.0);
        }
    }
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
}
