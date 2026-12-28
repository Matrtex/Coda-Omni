// 歌单 JSON 安全清洗：拦截 URL userinfo、敏感查询与签名路径，递归剔除凭据/路径/音频，并支持同步原子写盘。

use serde_json::{Map, Value};
use std::{
    fs::{self, File},
    io::{self, Write},
    path::Path,
    sync::atomic::{AtomicU64, Ordering},
};

pub const PLAYLIST_EXCHANGE_MAX_BYTES: usize = 16 * 1024 * 1024;
pub const PLAYLIST_EXCHANGE_MAX_DEPTH: usize = 64;

fn norm_token(key: &str) -> String {
    key.chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

pub(super) fn is_sensitive_key(key: &str) -> bool {
    let norm = norm_token(key);
    matches!(
        norm.as_str(),
        "cookie" | "cookies" | "setcookie" | "authorization" | "auth" | "authkey" | "bearer"
            | "credential" | "credentials" | "password" | "passwd" | "secret" | "session"
            | "sessionid" | "sid" | "headers" | "ticket" | "token" | "accesstoken"
            | "refreshtoken" | "idtoken" | "authtoken" | "csrf" | "csrftoken" | "apikey"
            | "privatekey" | "proxypassword" | "proxyusername" | "proxy" | "proxyhost"
            | "proxyport" | "proxyurl" | "url" | "audiourl" | "streamurl" | "playurl"
            | "downloadurl" | "previewurl" | "proxiedurl" | "mediaurl" | "signedurl" | "src"
            | "uri" | "audio" | "audiodata" | "audiobase64" | "blob" | "bytes" | "encryption"
            | "localpath" | "localuri" | "locallrcpath" | "filepath" | "fullpath" | "abspath"
            | "realpath" | "fspath" | "temppath" | "cachepath" | "lrcpath" | "lyricpath"
            | "path" | "dir" | "folder" | "directory" | "filename" | "file" | "sig" | "sign"
            | "signature" | "vkey" | "hmac" | "mac" | "digest" | "jwt" | "policy" | "expires"
            | "expire" | "wssecret" | "wstime" | "hdnts" | "hdnea" | "uin" | "guid" | "referer"
            | "referrer" | "coverreferer" | "origin" | "useragent" | "oauth" | "nonce" | "key"
            | "ossaccesskeyid" | "qsignature" | "qkeytime" | "qak" | "xamzsignature"
            | "xamzcredential" | "xamzsecuritytoken" | "xamzdate" | "xamzexpires"
            | "xgoogsignature" | "xgoogcredential"
    ) || norm.starts_with("xamz")
        || norm.starts_with("xgoog")
        || norm.starts_with("qsign")
        || norm.ends_with("cookie")
        || norm.ends_with("cookies")
        || norm.ends_with("password")
        || norm.ends_with("secret")
        || norm.ends_with("token")
        || norm.ends_with("signature")
        || norm.ends_with("authkey")
        || norm.ends_with("path")
        || norm.ends_with("uri")
}

fn is_sensitive_query_key(key: &str) -> bool {
    let norm = norm_token(key);
    matches!(
        norm.as_str(),
        "sig" | "sign" | "signature" | "vkey" | "ticket" | "token" | "accesstoken"
            | "refreshtoken" | "idtoken" | "authtoken" | "auth" | "authkey" | "key" | "apikey"
            | "secret" | "cookie" | "cookies" | "setcookie" | "session" | "sessionid" | "sid"
            | "password" | "passwd" | "credential" | "credentials" | "policy" | "expires"
            | "expire" | "hmac" | "mac" | "digest" | "jwt" | "bearer" | "csrf" | "csrftoken"
            | "ossaccesskeyid" | "xamzsignature" | "xamzcredential" | "xamzsecuritytoken"
            | "xamzdate" | "xamzexpires" | "xgoogsignature" | "xgoogcredential" | "qsignature"
            | "qkeytime" | "qak" | "wssecret" | "wstime" | "hdnts" | "hdnea" | "uin" | "guid"
            | "authorization" | "proxy" | "oauth" | "nonce"
    ) || norm.starts_with("xamz")
        || norm.starts_with("xgoog")
        || norm.starts_with("qsign")
        || norm.starts_with("oss")
        || norm.ends_with("cookie")
        || norm.ends_with("cookies")
        || norm.ends_with("token")
        || norm.ends_with("secret")
        || norm.ends_with("password")
        || norm.ends_with("signature")
        || norm.ends_with("authkey")
}

fn percent_decode_lossy(raw: &str) -> String {
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(hi), Some(lo)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2])) {
                out.push((hi << 4) | lo);
                i += 3;
                continue;
            }
        }
        out.push(if bytes[i] == b'+' { b' ' } else { bytes[i] });
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

fn looks_like_jwt(value: &str) -> bool {
    for part in value.split(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))) {
        let mut segs = part.split('.');
        if let (Some(a), Some(b), Some(c), None) = (segs.next(), segs.next(), segs.next(), segs.next()) {
            if a.starts_with("eyJ") && b.starts_with("eyJ") && a.len() >= 7 && b.len() >= 7 && c.len() >= 4 {
                return true;
            }
        }
    }
    false
}

fn has_sensitive_text_marker(value: &str) -> bool {
    let lower = value.to_ascii_lowercase();
    [
        "bearer ", "basic ", "ticket=", "cookie=", "access_token=", "refresh_token=",
        "authorization=", "x-amz-signature=", "x-goog-signature=", "ossaccesskeyid=",
        "wssecret=", "hdnts=", "hdnea=", "vkey=", "auth_key=", "/api/proxy/",
    ]
    .iter()
    .any(|needle| lower.contains(needle))
        || looks_like_jwt(value)
}

fn has_sensitive_params(params: &str) -> bool {
    let stripped = params.trim_start_matches(['?', '#']);
    if stripped.is_empty() {
        return false;
    }
    for pair in stripped.split('&') {
        if pair.is_empty() {
            continue;
        }
        let (rk, rv) = pair.split_once('=').unwrap_or((pair, ""));
        let key = percent_decode_lossy(rk);
        let val = percent_decode_lossy(rv);
        if is_sensitive_query_key(&key) || has_sensitive_text_marker(&val) {
            return true;
        }
    }
    false
}

fn looks_like_local_path(value: &str) -> bool {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return false;
    }
    let lower = trimmed.to_ascii_lowercase();
    if ["file://", "content://", "blob:", "data:audio/", "data:application/"]
        .iter()
        .any(|p| lower.starts_with(p))
    {
        return true;
    }
    let bytes = trimmed.as_bytes();
    if bytes.len() >= 3 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' && matches!(bytes[2], b'\\' | b'/') {
        return true;
    }
    if trimmed.starts_with(r"\\") || trimmed.starts_with("~/") || trimmed.contains("../") || trimmed.contains(r"..\") {
        return true;
    }
    [
        "/users/", "/home/", "/storage/", "/data/", "/sdcard/", "/var/", "/tmp/", "/etc/",
        "/mnt/", "/opt/", "/private/", "/volumes/", "/proc/", "/sys/", "/root/", "/library/",
        "/system/", "/applications/",
    ]
    .iter()
    .any(|prefix| lower.starts_with(prefix))
}

fn has_audio_extension(url: &str) -> bool {
    let path_only = url.split(['?', '#']).next().unwrap_or(url).to_ascii_lowercase();
    [".mp3", ".flac", ".m4a", ".wav", ".ogg", ".aac", ".wma", ".m3u8", ".mpd"]
        .iter()
        .any(|ext| path_only.ends_with(ext))
}

pub(super) fn clean_text(raw: &str, max_chars: usize) -> String {
    raw.chars().filter(|c| !c.is_control()).take(max_chars).collect::<String>().trim().to_owned()
}

/// 仅允许无 userinfo、无敏感查询/签名参数与无代理路径的纯净 HTTP(S) URL。
pub fn sanitize_portable_cover_url(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.len() > 2048
        || trimmed.contains('\\')
        || trimmed.chars().any(char::is_control)
    {
        return None;
    }
    let lower = trimmed.to_ascii_lowercase();
    let rest = if lower.starts_with("https://") {
        &trimmed[8..]
    } else if lower.starts_with("http://") {
        &trimmed[7..]
    } else {
        return None;
    };
    let auth_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let authority = &rest[..auth_end];
    if authority.is_empty()
        || authority.contains('@')
        || authority.to_ascii_lowercase().contains("%40")
        || authority.chars().any(char::is_whitespace)
    {
        return None;
    }
    let host = if authority.starts_with('[') {
        let end = authority.find(']')?;
        &authority[..=end]
    } else {
        authority.split(':').next().unwrap_or("")
    };
    if host.is_empty() || host.starts_with('.') || host.ends_with('.') {
        return None;
    }
    let tail = &rest[auth_end..];
    let (path_and_query, fragment) = match tail.find('#') {
        Some(idx) => (&tail[..idx], &tail[idx + 1..]),
        None => (tail, ""),
    };
    let (raw_path, query) = match path_and_query.find('?') {
        Some(idx) => (&path_and_query[..idx], &path_and_query[idx + 1..]),
        None => (path_and_query, ""),
    };
    let decoded_path = percent_decode_lossy(raw_path);
    let path_lower = decoded_path.to_ascii_lowercase();
    if path_lower.contains("/api/proxy/")
        || path_lower.contains(";jsessionid=")
        || path_lower.contains(";token=")
        || ["/sig/", "/signature/", "/token/", "/ticket/"]
            .iter()
            .any(|seg| path_lower.contains(seg))
        || has_sensitive_text_marker(&decoded_path)
    {
        return None;
    }
    if has_sensitive_params(query) || has_sensitive_params(fragment) || has_sensitive_text_marker(trimmed) {
        return None;
    }
    Some(trimmed.to_owned())
}

fn is_sensitive_string_value(value: &str) -> bool {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return false;
    }
    if looks_like_local_path(trimmed) || has_sensitive_text_marker(trimmed) {
        return true;
    }
    let lower = trimmed.to_ascii_lowercase();
    if lower.starts_with("http://") || lower.starts_with("https://") {
        if has_audio_extension(trimmed) || sanitize_portable_cover_url(trimmed).is_none() {
            return true;
        }
    }
    false
}

fn sanitize_json_value(val: &Value, depth: usize) -> Option<Value> {
    if depth > 12 {
        return None;
    }
    match val {
        Value::Null | Value::Bool(_) => Some(val.clone()),
        Value::Number(n) => (n.is_i64() || n.is_u64() || n.as_f64().is_some_and(f64::is_finite))
            .then(|| val.clone()),
        Value::String(s) => (s.len() <= 4096 && !is_sensitive_string_value(s)).then(|| val.clone()),
        Value::Array(items) => {
            let cleaned: Vec<Value> = items.iter().filter_map(|v| sanitize_json_value(v, depth + 1)).collect();
            (!cleaned.is_empty()).then_some(Value::Array(cleaned))
        }
        Value::Object(map) => {
            let mut out = Map::new();
            for (k, v) in map {
                if !is_sensitive_key(k) {
                    if let Some(cleaned) = sanitize_json_value(v, depth + 1) {
                        out.insert(k.clone(), cleaned);
                    }
                }
            }
            (!out.is_empty()).then_some(Value::Object(out))
        }
    }
}

pub fn sanitize_data_map(raw: Option<&Value>) -> Option<Map<String, Value>> {
    let Value::Object(map) = raw? else { return None };
    let mut out = Map::new();
    for (k, v) in map {
        if !is_sensitive_key(k) {
            if let Some(cleaned) = sanitize_json_value(v, 1) {
                out.insert(k.clone(), cleaned);
            }
        }
    }
    (!out.is_empty()).then_some(out)
}

/// 在解析前将未加引号的整数型 id 字段转为字符串，确保超大整数零精度损失且保留浮点拒绝语义。
pub(super) fn quote_large_integer_id_fields(raw: &str) -> String {
    let bytes = raw.as_bytes();
    let len = bytes.len();
    let mut out = String::with_capacity(len + 32);
    let mut i = 0;
    while i < len {
        if bytes[i] != b'"' {
            let ch = raw[i..].chars().next().unwrap();
            out.push(ch);
            i += ch.len_utf8();
            continue;
        }
        let start = i;
        i += 1;
        let mut escaped = false;
        while i < len {
            let b = bytes[i];
            i += 1;
            if escaped {
                escaped = false;
            } else if b == b'\\' {
                escaped = true;
            } else if b == b'"' {
                break;
            }
        }
        let token = &raw[start..i];
        out.push_str(token);
        let key = &token[1..token.len().saturating_sub(1)];
        if !(key.eq_ignore_ascii_case("id")
            || key.eq_ignore_ascii_case("albumid")
            || key.eq_ignore_ascii_case("artistid"))
        {
            continue;
        }
        let mut j = i;
        while j < len && bytes[j].is_ascii_whitespace() {
            j += 1;
        }
        if j >= len || bytes[j] != b':' {
            continue;
        }
        j += 1;
        while j < len && bytes[j].is_ascii_whitespace() {
            j += 1;
        }
        let num_start = j;
        if j < len && bytes[j] == b'-' {
            j += 1;
        }
        let digit_start = j;
        while j < len && bytes[j].is_ascii_digit() {
            j += 1;
        }
        if j > digit_start && (j >= len || !matches!(bytes[j], b'.' | b'e' | b'E')) {
            out.push_str(&raw[i..num_start]);
            out.push('"');
            out.push_str(&raw[num_start..j]);
            out.push('"');
            i = j;
        }
    }
    out
}

pub(super) fn check_raw_limits(raw: &str) -> Result<&str, String> {
    if raw.len() > PLAYLIST_EXCHANGE_MAX_BYTES {
        return Err("歌单 JSON 文件超过 16 MB 限制".into());
    }
    let stripped = raw.strip_prefix('\u{feff}').unwrap_or(raw);
    let (mut depth, mut quoted, mut escaped) = (0usize, false, false);
    for ch in stripped.chars() {
        if escaped {
            escaped = false;
        } else if quoted && ch == '\\' {
            escaped = true;
        } else if ch == '"' {
            quoted = !quoted;
        } else if !quoted {
            if ch == '{' || ch == '[' {
                depth += 1;
                if depth > PLAYLIST_EXCHANGE_MAX_DEPTH {
                    return Err("JSON 嵌套深度超过安全上限".into());
                }
            } else if ch == '}' || ch == ']' {
                depth = depth.checked_sub(1).ok_or_else(|| "JSON 括号不匹配".to_owned())?;
            }
        }
    }
    if depth != 0 || quoted {
        return Err("JSON 结构不完整".into());
    }
    Ok(stripped)
}

/// 同目录唯一临时文件写入 + sync_all 落盘 + 原子替换，失败时自动清理临时文件并保全原件。
pub fn write_atomic_file_synced(path: &Path, bytes: &[u8]) -> io::Result<()> {
    static SEQ: AtomicU64 = AtomicU64::new(1);
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "无效目标路径"))?;
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "无效文件名"))?;
    let seq = SEQ.fetch_add(1, Ordering::Relaxed);
    let tmp = parent.join(format!(".{name}.{}.{seq}.tmp", std::process::id()));
    let write_res = (|| -> io::Result<()> {
        let mut f = File::create_new(&tmp)?;
        f.write_all(bytes)?;
        f.flush()?;
        f.sync_all()?;
        Ok(())
    })();
    if let Err(err) = write_res {
        let _ = fs::remove_file(&tmp);
        return Err(err);
    }
    if let Err(err) = fs::rename(&tmp, path) {
        let _ = fs::remove_file(&tmp);
        return Err(err);
    }
    Ok(())
}
