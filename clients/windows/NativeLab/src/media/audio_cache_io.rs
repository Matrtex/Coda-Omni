// 音频磁盘缓存底层回环流下载与 `.part -> 正式文件` 原子提交实现（仅在后台线程执行）。
use std::{
    collections::HashMap,
    fs::{self, File},
    io::{BufRead, BufReader, Read, Write},
    net::TcpStream,
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};

#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
pub(super) struct PersistedEntryMeta {
    pub(super) source: String,
    pub(super) track_id: String,
    pub(super) quality: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub(super) actual_quality: String,
}

pub(super) fn load_meta(dir: &Path) -> HashMap<String, PersistedEntryMeta> {
    fs::read_to_string(dir.join("cache_meta.json"))
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default()
}

pub(super) fn save_meta_atomic(dir: &Path, meta: &HashMap<String, PersistedEntryMeta>) {
    let path = dir.join("cache_meta.json");
    if meta.is_empty() {
        let _ = fs::remove_file(&path);
        let _ = fs::remove_file(dir.join("actual_quality.json"));
        return;
    }
    if fs::create_dir_all(dir).is_err() {
        return;
    }
    if let Ok(json) = serde_json::to_vec(meta) {
        let tmp = dir.join("cache_meta.json.part");
        if fs::write(&tmp, &json).is_ok() {
            // Windows 上 std::fs::rename 底层调用 MOVEFILE_REPLACE_EXISTING，直接原子覆盖目标文件避免删除窗口。
            if fs::rename(&tmp, &path).is_err() {
                let _ = fs::remove_file(&tmp);
            }
        }
    }
}

const MAX_SINGLE_TRACK_BYTES: u64 = 200 * 1024 * 1024;

fn ext_for_content_type(ct: &str) -> &'static str {
    let clean = ct.split(';').next().unwrap_or("").trim().to_ascii_lowercase();
    match clean.as_str() {
        "audio/flac" | "audio/x-flac" => "flac",
        "audio/mp4" | "audio/x-m4a" | "audio/m4a" | "video/mp4" => "m4a",
        "audio/mpeg" | "audio/mp3" => "mp3",
        "audio/ogg" | "application/ogg" => "ogg",
        "audio/wav" | "audio/x-wav" | "audio/wave" => "wav",
        "audio/aac" | "audio/aacp" => "aac",
        _ => "bin",
    }
}

fn parse_loopback_url(url: &str) -> Option<(u16, &str)> {
    let rest = url.strip_prefix("http://127.0.0.1:")?;
    let slash = rest.find('/')?;
    let port = rest[..slash].parse::<u16>().ok()?;
    Some((port, &rest[slash..]))
}

pub(super) fn download_ticket_atomic(
    dir: &Path,
    key: &str,
    url: &str,
    cancel: &AtomicBool,
) -> Option<(String, u64)> {
    let archive = coda_native::segments::base(url).map(|root| format!("{root}/archive.mp4"));
    let limit = if archive.is_some() { 512 * 1024 * 1024 } else { MAX_SINGLE_TRACK_BYTES };
    let (port, path) = parse_loopback_url(archive.as_deref().unwrap_or(url))?;
    fs::create_dir_all(dir).ok()?;
    let mut stream = TcpStream::connect(("127.0.0.1", port)).ok()?;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(if archive.is_some() { 120 } else { 15 })));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));
    let req = format!(
        "GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\nAccept-Encoding: identity\r\n\r\n"
    );
    stream.write_all(req.as_bytes()).ok()?;

    let mut reader = BufReader::new(stream);
    let mut status_line = String::new();
    reader.read_line(&mut status_line).ok()?;
    let status = status_line
        .split_whitespace()
        .nth(1)?
        .parse::<u16>()
        .ok()?;
    if status != 200 {
        return None;
    }
    let mut content_length: Option<u64> = None;
    let mut content_type = String::new();
    let mut chunked = false;
    loop {
        let mut line = String::new();
        let n = reader.read_line(&mut line).ok()?;
        if n == 0 || line == "\r\n" || line == "\n" {
            break;
        }
        if let Some((k, v)) = line.split_once(':') {
            let kl = k.trim().to_ascii_lowercase();
            let val = v.trim();
            if kl == "content-length" {
                content_length = val.parse::<u64>().ok();
            } else if kl == "content-type" {
                content_type = val.to_owned();
            } else if kl == "transfer-encoding" && val.to_ascii_lowercase().contains("chunked") {
                chunked = true;
            }
        }
    }
    if archive.is_some() && (content_length.is_none() || chunked ||
        !content_type.split(';').next()?.trim().eq_ignore_ascii_case("audio/mp4")) {
        return None;
    }
    if content_length.is_some_and(|n| n == 0 || n > limit) {
        return None;
    }

    let part_path = dir.join(format!("{key}.part"));
    let write_res = (|| -> Option<u64> {
        let mut file = File::create(&part_path).ok()?;
        let mut written = 0u64;
        let mut buf = [0u8; 32 * 1024];
        if chunked {
            loop {
                if cancel.load(Ordering::Acquire) {
                    return None;
                }
                let mut size_line = String::new();
                if reader.read_line(&mut size_line).ok()? == 0 {
                    return None;
                }
                let hex = size_line.trim().split(';').next().unwrap_or("");
                let mut rem = usize::from_str_radix(hex, 16).ok()?;
                if rem == 0 {
                    break;
                }
                while rem > 0 {
                    if cancel.load(Ordering::Acquire) {
                        return None;
                    }
                    let want = rem.min(buf.len());
                    let n = reader.read(&mut buf[..want]).ok()?;
                    if n == 0 {
                        return None;
                    }
                    written = written.saturating_add(n as u64);
                    if written > limit {
                        return None;
                    }
                    file.write_all(&buf[..n]).ok()?;
                    rem -= n;
                }
                let mut crlf = String::new();
                let _ = reader.read_line(&mut crlf);
            }
        } else {
            loop {
                if cancel.load(Ordering::Acquire) {
                    return None;
                }
                let n = reader.read(&mut buf).ok()?;
                if n == 0 {
                    break;
                }
                written = written.saturating_add(n as u64);
                if written > limit {
                    return None;
                }
                file.write_all(&buf[..n]).ok()?;
            }
        }
        file.flush().ok()?;
        if written == 0 || content_length.is_some_and(|cl| written != cl) {
            return None;
        }
        Some(written)
    })();

    let Some(size) = write_res else {
        let _ = fs::remove_file(&part_path);
        return None;
    };
    let ext = ext_for_content_type(&content_type);
    let filename = format!("{key}.{ext}");
    let final_path = dir.join(&filename);
    let _ = fs::remove_file(&final_path);
    if fs::rename(&part_path, &final_path).is_err() {
        let _ = fs::remove_file(&part_path);
        return None;
    }
    Some((filename, size))
}
