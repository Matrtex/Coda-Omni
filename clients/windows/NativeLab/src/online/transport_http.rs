// HTTP/1.1 响应头解析、分块流式解码与 NDJSON 行拆包辅助。
use super::super::Result;
use serde_json::Value;
use std::{
    io::{self, Read},
    net::TcpStream,
    sync::Arc,
    time::{Duration, Instant},
};

const MAX_HEADER_BYTES: usize = 64 * 1024;

pub(super) struct ResponseHead {
    pub(super) status: u16,
    pub(super) content_length: Option<usize>,
    pub(super) chunked: bool,
}

pub(super) struct HttpReader {
    stream: Arc<TcpStream>,
    buf: Vec<u8>,
    pos: usize,
    start: Instant,
    max_total: Duration,
}

impl HttpReader {
    pub(super) fn new(stream: Arc<TcpStream>, start: Instant, max_total: Duration) -> Self {
        Self {
            stream,
            buf: Vec::with_capacity(4096),
            pos: 0,
            start,
            max_total,
        }
    }

    fn fill(&mut self, cancelled: &dyn Fn() -> bool, alive: &dyn Fn() -> bool) -> Result<usize> {
        if cancelled() {
            return Err("请求已取消");
        }
        if !alive() || self.start.elapsed() > self.max_total {
            return Err("连接插件服务失败或已超时");
        }
        if self.pos > 0 {
            if self.pos >= self.buf.len() {
                self.buf.clear();
            } else {
                self.buf.drain(..self.pos);
            }
            self.pos = 0;
        }
        let mut tmp = [0u8; 32768];
        loop {
            if cancelled() {
                return Err("请求已取消");
            }
            if !alive() || self.start.elapsed() > self.max_total {
                return Err("连接插件服务失败或已超时");
            }
            match (&*self.stream).read(&mut tmp) {
                Ok(n) => {
                    if cancelled() {
                        return Err("请求已取消");
                    }
                    self.buf.extend_from_slice(&tmp[..n]);
                    return Ok(n);
                }
                Err(e)
                    if matches!(
                        e.kind(),
                        io::ErrorKind::Interrupted
                            | io::ErrorKind::WouldBlock
                            | io::ErrorKind::TimedOut
                    ) =>
                {
                    continue;
                }
                Err(_) => {
                    return Err(if cancelled() {
                        "请求已取消"
                    } else {
                        "连接插件服务失败或已超时"
                    });
                }
            }
        }
    }

    pub(super) fn read_headers(
        &mut self,
        cancelled: &dyn Fn() -> bool,
        alive: &dyn Fn() -> bool,
    ) -> Result<ResponseHead> {
        loop {
            if let Some(end) = find_crlf2(&self.buf[self.pos..]) {
                let head_end = self.pos + end;
                let head_text = std::str::from_utf8(&self.buf[self.pos..head_end])
                    .map_err(|_| "服务响应格式无效")?;
                let parsed = parse_response_head(head_text)?;
                self.pos = head_end + 4;
                return Ok(parsed);
            }
            if self.buf.len() > MAX_HEADER_BYTES {
                return Err("服务响应格式无效");
            }
            if self.fill(cancelled, alive)? == 0 {
                return Err("连接插件服务失败或已超时");
            }
        }
    }

    fn read_line(
        &mut self,
        cancelled: &dyn Fn() -> bool,
        alive: &dyn Fn() -> bool,
    ) -> Result<String> {
        loop {
            if let Some(rel) = find_crlf(&self.buf[self.pos..]) {
                let end = self.pos + rel;
                let line = std::str::from_utf8(&self.buf[self.pos..end])
                    .map_err(|_| "服务响应格式无效")?
                    .to_owned();
                self.pos = end + 2;
                return Ok(line);
            }
            if self.buf.len().saturating_sub(self.pos) > 4096 {
                return Err("服务响应格式无效");
            }
            if self.fill(cancelled, alive)? == 0 {
                return Err("连接插件服务失败或已超时");
            }
        }
    }

    fn read_exact_to(
        &mut self,
        mut remaining: usize,
        total: &mut usize,
        limit: usize,
        cancelled: &dyn Fn() -> bool,
        alive: &dyn Fn() -> bool,
        deliver: &mut impl FnMut(&[u8]) -> Result<()>,
    ) -> Result<()> {
        while remaining > 0 {
            if self.pos >= self.buf.len() && self.fill(cancelled, alive)? == 0 {
                return Err("连接插件服务失败或已超时");
            }
            let avail = self.buf.len() - self.pos;
            let take = avail.min(remaining);
            *total += take;
            if *total > limit {
                return Err("服务返回内容过大");
            }
            let start = self.pos;
            self.pos += take;
            remaining -= take;
            deliver(&self.buf[start..start + take])?;
        }
        Ok(())
    }

    pub(super) fn read_body(
        &mut self,
        head: &ResponseHead,
        limit: usize,
        cancelled: &dyn Fn() -> bool,
        alive: &dyn Fn() -> bool,
        mut deliver: impl FnMut(&[u8]) -> Result<()>,
    ) -> Result<()> {
        let mut total = 0usize;
        if head.chunked {
            loop {
                let line = self.read_line(cancelled, alive)?;
                let size_hex = line.split(';').next().unwrap_or("").trim();
                let chunk_len =
                    usize::from_str_radix(size_hex, 16).map_err(|_| "服务响应格式无效")?;
                if chunk_len == 0 {
                    break;
                }
                self.read_exact_to(
                    chunk_len,
                    &mut total,
                    limit,
                    cancelled,
                    alive,
                    &mut deliver,
                )?;
                let _ = self.read_line(cancelled, alive)?;
            }
            return Ok(());
        }
        if let Some(len) = head.content_length {
            return self.read_exact_to(len, &mut total, limit, cancelled, alive, &mut deliver);
        }
        loop {
            if self.pos < self.buf.len() {
                let start = self.pos;
                let end = self.buf.len();
                self.pos = end;
                total += end - start;
                if total > limit {
                    return Err("服务返回内容过大");
                }
                deliver(&self.buf[start..end])?;
            }
            if self.fill(cancelled, alive)? == 0 {
                break;
            }
        }
        Ok(())
    }
}

fn find_crlf2(buf: &[u8]) -> Option<usize> {
    buf.windows(4).position(|w| w == b"\r\n\r\n")
}

fn find_crlf(buf: &[u8]) -> Option<usize> {
    buf.windows(2).position(|w| w == b"\r\n")
}

fn parse_response_head(text: &str) -> Result<ResponseHead> {
    let mut lines = text.split("\r\n");
    let status_line = lines.next().ok_or("服务响应格式无效")?;
    let status = status_line
        .split_ascii_whitespace()
        .nth(1)
        .and_then(|s| s.parse::<u16>().ok())
        .ok_or("服务响应格式无效")?;
    let mut content_length = None;
    let mut chunked = false;
    for line in lines {
        let Some((name, val)) = line.split_once(':') else {
            continue;
        };
        if name.eq_ignore_ascii_case("content-length") {
            content_length = val.trim().parse::<usize>().ok();
        } else if name.eq_ignore_ascii_case("transfer-encoding")
            && val.to_ascii_lowercase().contains("chunked")
        {
            chunked = true;
        }
    }
    Ok(ResponseHead {
        status,
        content_length,
        chunked,
    })
}

#[derive(Default)]
pub(super) struct Lines {
    partial: Vec<u8>,
    pub(super) seen: usize,
    pub(super) failed: bool,
}

impl Lines {
    pub(super) fn push(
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
