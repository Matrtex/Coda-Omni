// 本地音频 Blob 的 HTTP HEAD/GET 与 206 Range 断点续传流式分发实现。

use axum::body::Body;
use axum::http::{HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use bytes::Bytes;
use futures_util::stream;
use serde_json::json;
use std::path::Path;
use tokio::io::{AsyncReadExt, AsyncSeekExt};

const STREAM_CHUNK_BYTES: usize = 64 * 1024;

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
