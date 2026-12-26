// 封面共享下载与内存缓存，按 URL 和 Referer 隔离，只接收可复用的完整图片。

use crate::runtime::zip_util::sha256_hex;
use axum::body::Body;
use axum::http::{header, HeaderMap, HeaderValue, StatusCode};
use axum::response::Response;
use bytes::{Bytes, BytesMut};
use futures_util::stream::{self, StreamExt};
use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;
use tokio::sync::{Mutex as AsyncMutex, OwnedMutexGuard};
use tokio::time::Instant;

const MAX_IMAGE_BYTES: usize = 2 * 1024 * 1024;
const CACHE_BYTES: usize = 24 * 1024 * 1024;
const MAX_ENTRIES: usize = 256;
const MAX_LOADING: usize = 16;
const MAX_AGE: u64 = 600;

struct Entry {
    key: String,
    bytes: Bytes,
    headers: HeaderMap,
    expires: Instant,
}

#[derive(Default)]
struct Index {
    entries: VecDeque<Entry>,
    used: usize,
    loading: HashMap<String, Weak<AsyncMutex<()>>>,
}

impl Index {
    fn get(&mut self, key: &str) -> Option<Response> {
        let position = self.entries.iter().position(|item| item.key == key)?;
        let entry = self.entries.remove(position)?;
        let remaining = entry.expires.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            self.used -= entry.bytes.len();
            return None;
        }
        let mut response = Response::new(Body::from(entry.bytes.clone()));
        *response.headers_mut() = entry.headers.clone();
        set_client_lifetime(response.headers_mut(), remaining.as_secs());
        self.entries.push_back(entry);
        Some(response)
    }
}

pub(super) enum ImageRequest<'a> {
    Hit(Response),
    Download(Download<'a>),
    Bypass,
}

#[derive(Default)]
pub(super) struct ImageCache(Mutex<Index>);

pub(super) struct Download<'a> {
    cache: &'a ImageCache,
    key: String,
    _guard: OwnedMutexGuard<()>,
}

fn max_age(headers: &HeaderMap) -> Option<u64> {
    let mime = headers.get(header::CONTENT_TYPE)?.to_str().ok()?.to_ascii_lowercase();
    if !mime.starts_with("image/")
        || headers.contains_key(header::SET_COOKIE)
        || headers.contains_key(header::CONTENT_RANGE)
    {
        return None;
    }
    for vary in headers.get_all(header::VARY) {
        for name in vary.to_str().ok()?.split(',') {
            // 网关对上游不转发客户端 Accept 协商头，因此 Vary: Accept 返回的是固定格式，允许安全缓存。
            if !matches!(
                name.trim().to_ascii_lowercase().as_str(),
                "accept" | "accept-encoding" | "referer" | "origin"
            ) {
                return None;
            }
        }
    }
    let mut lifetime = MAX_AGE;
    let mut explicit = false;
    for value in headers.get_all(header::CACHE_CONTROL) {
        for part in value.to_str().ok()?.split(',') {
            let (name, value) = part.trim().split_once('=').unwrap_or((part, ""));
            match name.trim().to_ascii_lowercase().as_str() {
                "private" | "no-store" | "no-cache" => return None,
                "max-age" | "s-maxage" => {
                    explicit = true;
                    lifetime = lifetime.min(value.trim().trim_matches('"').parse::<u64>().ok()?);
                }
                _ => {}
            }
        }
    }
    if !explicit && headers.contains_key(header::EXPIRES) {
        lifetime = lifetime.min(300);
    }
    if let Some(value) = headers.get(header::AGE) {
        lifetime = lifetime.saturating_sub(value.to_str().ok()?.parse::<u64>().ok()?);
    }
    (lifetime > 0).then_some(lifetime)
}

fn set_client_lifetime(headers: &mut HeaderMap, seconds: u64) {
    if let Ok(value) = HeaderValue::from_str(&format!("private, max-age={seconds}")) {
        headers.insert(header::CACHE_CONTROL, value);
    }
}

impl ImageCache {
    pub async fn start(
        &self,
        url: &str,
        referer: Option<&str>,
        size: Option<u32>,
        headers: &HeaderMap,
    ) -> ImageRequest<'_> {
        if [
            header::RANGE,
            header::AUTHORIZATION,
            header::COOKIE,
            header::IF_NONE_MATCH,
            header::IF_MODIFIED_SINCE,
            header::CACHE_CONTROL,
            header::PRAGMA,
        ]
        .iter()
        .any(|name| headers.contains_key(name))
        {
            return ImageRequest::Bypass;
        }
        if url::Url::parse(url).map_or(true, |u| !u.username().is_empty() || u.password().is_some()) {
            return ImageRequest::Bypass;
        }
        let size_tag = size.map(|s| s.to_string()).unwrap_or_default();
        let key = sha256_hex(
            format!("{url}\0{}\0{size_tag}", referer.unwrap_or_default()).as_bytes(),
        );
        let gate = {
            let Ok(mut index) = self.0.lock() else {
                return ImageRequest::Bypass;
            };
            if let Some(response) = index.get(&key) {
                return ImageRequest::Hit(response);
            }
            index.loading.retain(|_, gate| gate.strong_count() > 0);
            if let Some(gate) = index.loading.get(&key).and_then(Weak::upgrade) {
                gate
            } else {
                if index.loading.len() >= MAX_LOADING {
                    return ImageRequest::Bypass;
                }
                let gate = Arc::new(AsyncMutex::new(()));
                index.loading.insert(key.clone(), Arc::downgrade(&gate));
                gate
            }
        };
        // 取消、上游失败或响应不可缓存时，锁随请求释放，等候者可以重试。
        let guard = gate.lock_owned().await;
        let Ok(mut index) = self.0.lock() else {
            return ImageRequest::Bypass;
        };
        if let Some(response) = index.get(&key) {
            return ImageRequest::Hit(response);
        }
        ImageRequest::Download(Download {
            cache: self,
            key,
            _guard: guard,
        })
    }
}

impl Download<'_> {
    pub async fn body(self, mut upstream: reqwest::Response, headers: &mut HeaderMap) -> Result<Body, reqwest::Error> {
        let Some(age) = max_age(upstream.headers()) else {
            return Ok(Body::from_stream(upstream.bytes_stream()));
        };
        if upstream.status() != StatusCode::OK || upstream.content_length().is_some_and(|n| n > MAX_IMAGE_BYTES as u64)
        {
            return Ok(Body::from_stream(upstream.bytes_stream()));
        }
        let mut buffer = BytesMut::new();
        while let Some(chunk) = upstream.chunk().await? {
            if buffer.len() + chunk.len() > MAX_IMAGE_BYTES {
                // 分块响应中途超过预算时，保留已读前缀并切回流式透传。
                let first = stream::iter([Ok(buffer.freeze()), Ok(chunk)]);
                return Ok(Body::from_stream(first.chain(upstream.bytes_stream())));
            }
            buffer.extend_from_slice(&chunk);
        }
        let bytes = buffer.freeze();
        if !bytes.is_empty() {
            if let Ok(mut index) = self.cache.0.lock() {
                while index.entries.len() >= MAX_ENTRIES || index.used + bytes.len() > CACHE_BYTES {
                    let Some(old) = index.entries.pop_front() else { break };
                    index.used -= old.bytes.len();
                }
                set_client_lifetime(headers, age);
                index.used += bytes.len();
                index.entries.push_back(Entry {
                    key: self.key,
                    bytes: bytes.clone(),
                    headers: headers.clone(),
                    expires: Instant::now() + Duration::from_secs(age),
                });
            }
        }
        Ok(Body::from(bytes))
    }
}
