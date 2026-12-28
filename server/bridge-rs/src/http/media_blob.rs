// 插件通用本地临时音频 Blob 存储与 HTTP Range 206 流式分发模块（平台无关，支持分块写入、配额回收与跨插件隔离）。

use axum::body::Body;
use axum::http::{HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use bytes::Bytes;
use futures_util::stream;
use serde_json::json;
use std::collections::HashMap;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tokio::io::{AsyncReadExt, AsyncSeekExt};

pub const CODA_BLOB_SCHEME: &str = "coda-blob://";
pub const MAX_SINGLE_BLOB_BYTES: u64 = 512 * 1024 * 1024;
pub const MAX_TOTAL_BLOB_BYTES: u64 = 1024 * 1024 * 1024;
const MAX_STAGING_PER_PLUGIN: usize = 16;
const STAGING_TTL: Duration = Duration::from_secs(5 * 60);
const READY_TTL: Duration = Duration::from_secs(30 * 60);
const STREAM_CHUNK_BYTES: usize = 64 * 1024;

#[derive(Debug, Clone)]
pub struct FinishedBlob {
    pub id: String,
    pub url: String,
    pub mime_type: String,
    pub size: u64,
}

struct StagingBlob {
    owner_plugin_id: String,
    path: PathBuf,
    mime_type: String,
    size: u64,
    updated_at: Instant,
}

struct ReadyBlob {
    owner_plugin_id: String,
    path: PathBuf,
    mime_type: String,
    size: u64,
    last_accessed: Instant,
    expires_at: Instant,
}

#[derive(Default)]
struct BlobStoreInner {
    staging: HashMap<String, StagingBlob>,
    ready: HashMap<String, ReadyBlob>,
}

pub struct MediaBlobStore {
    root_dir: PathBuf,
    inner: Mutex<BlobStoreInner>,
}

fn sanitize_ext(ext: Option<&str>, mime_type: Option<&str>) -> &'static str {
    let raw = ext.unwrap_or("").trim().trim_start_matches('.').to_ascii_lowercase();
    match raw.as_str() {
        "m4a" => "m4a",
        "mp4" => "mp4",
        "mp3" => "mp3",
        "flac" => "flac",
        "ogg" => "ogg",
        "opus" => "opus",
        "wav" => "wav",
        "aac" => "aac",
        _ => match mime_type.unwrap_or("").trim().to_ascii_lowercase().as_str() {
            s if s.contains("mpeg") => "mp3",
            s if s.contains("flac") => "flac",
            s if s.contains("ogg") => "ogg",
            s if s.contains("opus") => "opus",
            s if s.contains("wav") => "wav",
            s if s.contains("aac") => "aac",
            _ => "m4a",
        },
    }
}

fn normalize_mime(mime_type: Option<&str>, ext: &str) -> String {
    let clean = mime_type
        .unwrap_or("")
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    match clean.as_str() {
        "audio/mp4" | "audio/x-m4a" | "audio/m4a" | "audio/x-m4p" => "audio/mp4".to_string(),
        "audio/mpeg" | "audio/mp3" => "audio/mpeg".to_string(),
        "audio/flac" | "audio/x-flac" => "audio/flac".to_string(),
        "audio/ogg" => "audio/ogg".to_string(),
        "audio/opus" => "audio/opus".to_string(),
        "audio/wav" | "audio/x-wav" => "audio/wav".to_string(),
        "audio/aac" => "audio/aac".to_string(),
        _ => match ext {
            "mp3" => "audio/mpeg",
            "flac" => "audio/flac",
            "ogg" => "audio/ogg",
            "opus" => "audio/opus",
            "wav" => "audio/wav",
            "aac" => "audio/aac",
            _ => "audio/mp4",
        }
        .to_string(),
    }
}

fn parse_blob_id(url: &str) -> Option<&str> {
    let id = url.strip_prefix(CODA_BLOB_SCHEME)?.trim();
    if id.len() == 32 && id.bytes().all(|b| b.is_ascii_hexdigit()) {
        Some(id)
    } else {
        None
    }
}

/// 校验单个音频 Blob 字节数是否在有效范围内（非空且不超过 512 MiB 上限）。
pub fn validate_single_blob_size(size: u64) -> Result<(), String> {
    if size == 0 {
        return Err("原生扩展未写入有效音频数据".to_string());
    }
    if size > MAX_SINGLE_BLOB_BYTES {
        return Err(format!(
            "原生扩展输出音频超过上限 ({MAX_SINGLE_BLOB_BYTES} 字节)"
        ));
    }
    Ok(())
}

impl MediaBlobStore {
    pub fn new(data_dir: &Path) -> Result<Self, String> {
        let root_dir = data_dir.join("media-blobs");
        if root_dir.exists() {
            let _ = fs::remove_dir_all(&root_dir);
        }
        fs::create_dir_all(&root_dir).map_err(|e| format!("初始化音频 Blob 目录失败: {e}"))?;
        Ok(Self {
            root_dir,
            inner: Mutex::new(BlobStoreInner::default()),
        })
    }

    fn gc_locked(inner: &mut BlobStoreInner, now: Instant) {
        inner.staging.retain(|_, b| {
            let alive = now.saturating_duration_since(b.updated_at) < STAGING_TTL;
            if !alive {
                let _ = fs::remove_file(&b.path);
            }
            alive
        });
        inner.ready.retain(|_, b| {
            let alive = b.expires_at > now && b.path.is_file();
            if !alive {
                let _ = fs::remove_file(&b.path);
            }
            alive
        });
        let mut total: u64 = inner.ready.values().map(|b| b.size).sum::<u64>()
            + inner.staging.values().map(|b| b.size).sum::<u64>();
        while total > MAX_TOTAL_BLOB_BYTES {
            let Some(oldest_id) = inner
                .ready
                .iter()
                .min_by_key(|(_, b)| b.last_accessed)
                .map(|(k, _)| k.clone())
            else {
                break;
            };
            if let Some(removed) = inner.ready.remove(&oldest_id) {
                total = total.saturating_sub(removed.size);
                let _ = fs::remove_file(&removed.path);
            }
        }
    }

    pub fn create(
        &self,
        plugin_id: &str,
        mime_type: Option<&str>,
        ext: Option<&str>,
    ) -> Result<String, String> {
        self.create_staging_path(plugin_id, mime_type, ext).map(|(id, _)| id)
    }

    /// 分配待写入临时音频 Blob 句柄与宿主隔离路径（供分块写入或隔离原生扩展直写复用）。
    pub fn create_staging_path(
        &self,
        plugin_id: &str,
        mime_type: Option<&str>,
        ext: Option<&str>,
    ) -> Result<(String, PathBuf), String> {
        let now = Instant::now();
        let mut inner = self.inner.lock().map_err(|_| "音频 Blob 锁异常".to_string())?;
        Self::gc_locked(&mut inner, now);
        let active_for_plugin = inner
            .staging
            .values()
            .filter(|b| b.owner_plugin_id == plugin_id)
            .count();
        if active_for_plugin >= MAX_STAGING_PER_PLUGIN {
            return Err("当前插件未提交的音频 Blob 数量已达上限".to_string());
        }
        let safe_ext = sanitize_ext(ext, mime_type);
        let norm_mime = normalize_mime(mime_type, safe_ext);
        let id = uuid::Uuid::new_v4().simple().to_string();
        let path = self.root_dir.join(format!("{id}.{safe_ext}"));
        fs::File::create(&path).map_err(|e| format!("创建临时音频文件失败: {e}"))?;
        inner.staging.insert(
            id.clone(),
            StagingBlob {
                owner_plugin_id: plugin_id.to_string(),
                path: path.clone(),
                mime_type: norm_mime,
                size: 0,
                updated_at: now,
            },
        );
        Ok((id, path))
    }

    pub fn append(&self, plugin_id: &str, handle: &str, chunk: &[u8]) -> Result<u64, String> {
        let now = Instant::now();
        let mut inner = self.inner.lock().map_err(|_| "音频 Blob 锁异常".to_string())?;
        let entry = inner
            .staging
            .get_mut(handle)
            .ok_or_else(|| "音频 Blob 句柄不存在或已提交".to_string())?;
        if entry.owner_plugin_id != plugin_id {
            return Err("无权写入其他插件的音频 Blob".to_string());
        }
        let next_size = entry.size.saturating_add(chunk.len() as u64);
        if next_size > MAX_SINGLE_BLOB_BYTES {
            return Err(format!("单个音频 Blob 超过上限 ({MAX_SINGLE_BLOB_BYTES} 字节)"));
        }
        if !chunk.is_empty() {
            let mut file = OpenOptions::new()
                .append(true)
                .open(&entry.path)
                .map_err(|e| format!("写入音频 Blob 失败: {e}"))?;
            file.write_all(chunk)
                .map_err(|e| format!("写入音频 Blob 失败: {e}"))?;
        }
        entry.size = next_size;
        entry.updated_at = now;
        Self::gc_locked(&mut inner, now);
        Ok(next_size)
    }

    pub fn finish(&self, plugin_id: &str, handle: &str) -> Result<FinishedBlob, String> {
        let now = Instant::now();
        let mut inner = self.inner.lock().map_err(|_| "音频 Blob 锁异常".to_string())?;
        let owned = inner
            .staging
            .get(handle)
            .map(|b| b.owner_plugin_id == plugin_id)
            .ok_or_else(|| "音频 Blob 句柄不存在或已提交".to_string())?;
        if !owned {
            return Err("无权提交其他插件的音频 Blob".to_string());
        }
        let staging = inner.staging.remove(handle).unwrap();
        if staging.size == 0 {
            let _ = fs::remove_file(&staging.path);
            return Err("音频 Blob 内容为空".to_string());
        }
        let mime_type = staging.mime_type.clone();
        let size = staging.size;
        inner.ready.insert(
            handle.to_string(),
            ReadyBlob {
                owner_plugin_id: staging.owner_plugin_id,
                path: staging.path,
                mime_type: staging.mime_type,
                size,
                last_accessed: now,
                expires_at: now + READY_TTL,
            },
        );
        Self::gc_locked(&mut inner, now);
        Ok(FinishedBlob {
            id: handle.to_string(),
            url: format!("{CODA_BLOB_SCHEME}{handle}"),
            mime_type,
            size,
        })
    }

    /// 提交由外部隔离进程直接写入临时路径的音频 Blob，强制校验非空与 512 MiB 单文件上限。
    pub fn finish_external(
        &self,
        plugin_id: &str,
        handle: &str,
        mime_override: Option<&str>,
    ) -> Result<FinishedBlob, String> {
        let now = Instant::now();
        let mut inner = self.inner.lock().map_err(|_| "音频 Blob 锁异常".to_string())?;
        let owned = inner
            .staging
            .get(handle)
            .map(|b| b.owner_plugin_id == plugin_id)
            .ok_or_else(|| "音频 Blob 句柄不存在或已提交".to_string())?;
        if !owned {
            return Err("无权提交其他插件的音频 Blob".to_string());
        }
        let staging = inner.staging.remove(handle).unwrap();
        let size = fs::metadata(&staging.path).map(|m| m.len()).unwrap_or(0);
        if let Err(err) = validate_single_blob_size(size) {
            let _ = fs::remove_file(&staging.path);
            return Err(err);
        }
        let ext = staging
            .path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("m4a");
        let mime_type = if let Some(ov) = mime_override.filter(|s| !s.trim().is_empty()) {
            normalize_mime(Some(ov), ext)
        } else {
            staging.mime_type
        };
        inner.ready.insert(
            handle.to_string(),
            ReadyBlob {
                owner_plugin_id: staging.owner_plugin_id,
                path: staging.path,
                mime_type: mime_type.clone(),
                size,
                last_accessed: now,
                expires_at: now + READY_TTL,
            },
        );
        Self::gc_locked(&mut inner, now);
        Ok(FinishedBlob {
            id: handle.to_string(),
            url: format!("{CODA_BLOB_SCHEME}{handle}"),
            mime_type,
            size,
        })
    }

    pub fn discard(&self, plugin_id: &str, handle: &str) -> bool {
        let Ok(mut inner) = self.inner.lock() else { return false };
        if inner
            .staging
            .get(handle)
            .is_some_and(|b| b.owner_plugin_id == plugin_id)
        {
            if let Some(removed) = inner.staging.remove(handle) {
                let _ = fs::remove_file(&removed.path);
                return true;
            }
        }
        if inner
            .ready
            .get(handle)
            .is_some_and(|b| b.owner_plugin_id == plugin_id)
        {
            if let Some(removed) = inner.ready.remove(handle) {
                let _ = fs::remove_file(&removed.path);
                return true;
            }
        }
        false
    }

    /// 若 URL 属于 `coda-blob://`，校验其是否已提交且归属于当前插件；非该协议返回 None。
    pub fn check_blob_url(&self, plugin_id: &str, url: &str) -> Option<bool> {
        if !url.starts_with(CODA_BLOB_SCHEME) {
            return None;
        }
        Some(self.resolve_for_plugin(plugin_id, url).is_some())
    }

    pub fn resolve_for_plugin(&self, plugin_id: &str, url: &str) -> Option<(PathBuf, String)> {
        let id = parse_blob_id(url)?;
        let now = Instant::now();
        let mut inner = self.inner.lock().ok()?;
        let entry = inner.ready.get_mut(id)?;
        if entry.owner_plugin_id != plugin_id || entry.expires_at <= now || !entry.path.is_file() {
            return None;
        }
        entry.last_accessed = now;
        Some((entry.path.clone(), entry.mime_type.clone()))
    }

    pub fn purge_plugin(&self, plugin_id: &str) {
        let Ok(mut inner) = self.inner.lock() else { return };
        inner.staging.retain(|_, b| {
            let keep = b.owner_plugin_id != plugin_id;
            if !keep {
                let _ = fs::remove_file(&b.path);
            }
            keep
        });
        inner.ready.retain(|_, b| {
            let keep = b.owner_plugin_id != plugin_id;
            if !keep {
                let _ = fs::remove_file(&b.path);
            }
            keep
        });
    }
}

impl Drop for MediaBlobStore {
    fn drop(&mut self) {
        if let Ok(mut inner) = self.inner.lock() {
            for (_, b) in inner.staging.drain() {
                let _ = fs::remove_file(&b.path);
            }
            for (_, b) in inner.ready.drain() {
                let _ = fs::remove_file(&b.path);
            }
        }
    }
}

fn parse_byte_range(header: &str, total: u64) -> Option<Result<(u64, u64), ()>> {
    let spec = header.trim().strip_prefix("bytes=")?;
    let first = spec.split(',').next()?.trim();
    let (start_s, end_s) = first.split_once('-')?;
    if total == 0 {
        return Some(Err(()));
    }
    if start_s.is_empty() {
        let suffix: u64 = end_s.trim().parse().ok()?;
        if suffix == 0 {
            return Some(Err(()));
        }
        let start = total.saturating_sub(suffix);
        return Some(Ok((start, total - 1)));
    }
    let start: u64 = start_s.trim().parse().ok()?;
    if start >= total {
        return Some(Err(()));
    }
    let end = if end_s.trim().is_empty() {
        total - 1
    } else {
        end_s.trim().parse::<u64>().ok()?.min(total - 1)
    };
    if end < start {
        return Some(Err(()));
    }
    Some(Ok((start, end)))
}

fn blob_err(status: StatusCode, code: &str, msg: &str) -> Response {
    (status, axum::Json(json!({ "code": code, "error": msg, "message": msg }))).into_response()
}

/// 为已授权票据绑定的本地音频 Blob 提供标准 HTTP HEAD/GET 与 206 Range 断点续传响应。
pub async fn serve_blob_response(
    path: &Path,
    mime_type: &str,
    req_headers: &HeaderMap,
    is_head: bool,
) -> Response {
    let Ok(meta) = tokio::fs::metadata(path).await else {
        return blob_err(StatusCode::NOT_FOUND, "blob_missing", "临时音频缓存已过期或不存在");
    };
    let total = meta.len();
    let mut headers = HeaderMap::new();
    headers.insert("cache-control", HeaderValue::from_static("no-store"));
    headers.insert("accept-ranges", HeaderValue::from_static("bytes"));
    if let Ok(hv) = HeaderValue::from_str(mime_type) {
        headers.insert("content-type", hv);
    }

    let (status, start, length) = match req_headers.get(reqwest::header::RANGE).and_then(|v| v.to_str().ok()) {
        Some(raw_range) => match parse_byte_range(raw_range, total) {
            Some(Ok((s, e))) => {
                let len = e - s + 1;
                if let Ok(hv) = HeaderValue::from_str(&format!("bytes {s}-{e}/{total}")) {
                    headers.insert("content-range", hv);
                }
                (StatusCode::PARTIAL_CONTENT, s, len)
            }
            Some(Err(())) => {
                if let Ok(hv) = HeaderValue::from_str(&format!("bytes */{total}")) {
                    headers.insert("content-range", hv);
                }
                let mut resp = Response::new(Body::empty());
                *resp.status_mut() = StatusCode::RANGE_NOT_SATISFIABLE;
                *resp.headers_mut() = headers;
                return resp;
            }
            None => (StatusCode::OK, 0, total),
        },
        None => (StatusCode::OK, 0, total),
    };
    if let Ok(hv) = HeaderValue::from_str(&length.to_string()) {
        headers.insert("content-length", hv);
    }
    let body = if is_head || length == 0 {
        Body::empty()
    } else {
        let Ok(mut file) = tokio::fs::File::open(path).await else {
            return blob_err(StatusCode::NOT_FOUND, "blob_missing", "无法打开临时音频缓存");
        };
        if start > 0 && file.seek(std::io::SeekFrom::Start(start)).await.is_err() {
            return blob_err(StatusCode::INTERNAL_SERVER_ERROR, "blob_seek_failed", "读取音频偏移失败");
        }
        let limited = file.take(length);
        let byte_stream = stream::unfold(limited, |mut reader| async move {
            let mut buf = vec![0u8; STREAM_CHUNK_BYTES];
            match reader.read(&mut buf).await {
                Ok(0) => None,
                Ok(n) => {
                    buf.truncate(n);
                    Some((Ok::<Bytes, std::io::Error>(Bytes::from(buf)), reader))
                }
                Err(e) => Some((Err(e), reader)),
            }
        });
        Body::from_stream(byte_stream)
    };
    let mut response = Response::new(body);
    *response.status_mut() = status;
    *response.headers_mut() = headers;
    response
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lossless_blob_limits_support_512mib_single_and_1gib_total() {
        assert_eq!(MAX_SINGLE_BLOB_BYTES, 512 * 1024 * 1024);
        assert_eq!(MAX_TOTAL_BLOB_BYTES, 1024 * 1024 * 1024);
        assert!(validate_single_blob_size(0).is_err());
        assert!(validate_single_blob_size(68_724_270).is_ok());
        assert!(validate_single_blob_size(250 * 1024 * 1024).is_ok());
        assert!(validate_single_blob_size(MAX_SINGLE_BLOB_BYTES).is_ok());
        assert!(validate_single_blob_size(MAX_SINGLE_BLOB_BYTES + 1).is_err());
    }
}
