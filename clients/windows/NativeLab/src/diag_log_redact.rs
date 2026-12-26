// 离线诊断日志敏感凭据自动脱敏：清除 Cookie、Authorization、代理密码、驼峰/转义 JSON 凭据键与 URL 查询参数。

use serde_json::Value;

const SENSITIVE_HEADERS: &[&str] = &[
    "cookie",
    "set-cookie",
    "authorization",
    "proxy-authorization",
    "x-coda-session",
    "x-csrf-token",
    "x-xsrf-token",
    "media-user-token",
];

const SENSITIVE_NORMALIZED_KEYS: &[&str] = &[
    "cookie",
    "cookies",
    "setcookie",
    "authorization",
    "proxyauthorization",
    "xcodasession",
    "token",
    "accesstoken",
    "refreshtoken",
    "sessiontoken",
    "mediausertoken",
    "idtoken",
    "authtoken",
    "apitoken",
    "bearertoken",
    "usertoken",
    "musictoken",
    "logintoken",
    "pttoken",
    "pt4token",
    "csrf",
    "csrftoken",
    "xsrf",
    "xsrftoken",
    "secret",
    "clientsecret",
    "appsecret",
    "wssecret",
    "password",
    "passwd",
    "pwd",
    "musickey",
    "qqmusickey",
    "qmkeyst",
    "musicu",
    "sessdata",
    "bilijct",
    "kgmid",
    "session",
    "sessionid",
    "sid",
    "sig",
    "signature",
    "sign",
    "key",
    "apikey",
    "appkey",
    "authkey",
    "accesskey",
    "secretkey",
    "privatekey",
    "auth",
    "ticket",
    "ptsigx",
    "ptwebqq",
    "superkey",
    "skey",
    "pskey",
    "uin",
    "vkey",
    "wstime",
    "hdntl",
    "policy",
    "keypairid",
    "xosssignature",
    "xosssecuritytoken",
    "xamzsignature",
    "xamzcredential",
    "xcossecuritytoken",
    "qsignature",
    "qsigntime",
    "expires",
    "expire",
    "credential",
    "credentials",
    "qplugcredential",
    "devicetoken",
    "deviceticket",
    "stoken",
    "ltoken",
    "ctoken",
    "buvid3",
    "dedeuserid",
    "dedeuseridckmd5",
    "actimevalue",
];

const SENSITIVE_SUFFIXES: &[&str] = &[
    "token",
    "secret",
    "password",
    "passwd",
    "cookie",
    "credential",
    "credentials",
    "signature",
    "apikey",
    "authkey",
    "musickey",
    "sessionid",
    "skey",
];

/// 允许在诊断日志 URL 查询串中保留的少量纯业务排查参数（其余未知参数值默认全部脱敏）。
const SAFE_URL_QUERY_KEYS: &[&str] = &[
    "quality", "offset", "limit", "sort", "page", "size", "format", "type", "lang", "refresh",
    "summary", "delta",
];

fn is_key_char(b: u8) -> bool {
    b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-')
}

fn is_val_stop(b: u8) -> bool {
    b.is_ascii_whitespace()
        || matches!(
            b,
            b'&' | b';' | b'"' | b'\'' | b',' | b')' | b']' | b'}' | b'>' | b'\\'
        )
}

pub(crate) fn is_sensitive_key(key: &str) -> bool {
    let mut norm = String::with_capacity(key.len());
    for b in key.bytes() {
        if b != b'_' && b != b'-' {
            norm.push(b.to_ascii_lowercase() as char);
        }
    }
    if norm.is_empty() {
        return false;
    }
    SENSITIVE_NORMALIZED_KEYS.iter().any(|&k| k == norm)
        || SENSITIVE_SUFFIXES.iter().any(|&suf| norm.ends_with(suf))
}

fn is_safe_query_pair(key: &str, val: &str) -> bool {
    let low = key.to_ascii_lowercase();
    SAFE_URL_QUERY_KEYS.iter().any(|&k| k == low)
        && val.len() <= 24
        && val
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.'))
}

fn redact_single_url(raw_url: &str) -> String {
    let Some(scheme_sep) = raw_url.find("://") else {
        return raw_url.to_owned();
    };
    let mut out = String::with_capacity(raw_url.len());
    out.push_str(&raw_url[..scheme_sep + 3]);
    let after = &raw_url[scheme_sep + 3..];
    let auth_end = after.find(['/', '?', '#']).unwrap_or(after.len());
    let auth = &after[..auth_end];
    if let Some(at) = auth.rfind('@') {
        out.push_str("***:***@");
        out.push_str(&auth[at + 1..]);
    } else {
        out.push_str(auth);
    }
    let tail = &after[auth_end..];
    let (before_frag, _frag) = match tail.find('#') {
        Some(pos) => (&tail[..pos], Some(&tail[pos..])),
        None => (tail, None),
    };
    if let Some(q_pos) = before_frag.find('?') {
        out.push_str(&before_frag[..q_pos + 1]);
        let query = &before_frag[q_pos + 1..];
        for (idx, part) in query.split('&').enumerate() {
            if idx > 0 {
                out.push('&');
            }
            if let Some((k, v)) = part.split_once('=') {
                if is_safe_query_pair(k, v) {
                    out.push_str(part);
                } else {
                    out.push_str(k);
                    out.push_str("=[REDACTED]");
                }
            } else if !part.is_empty() {
                out.push_str("[REDACTED]");
            }
        }
    } else {
        out.push_str(before_frag);
    }
    out
}

fn redact_urls_in_line(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut rest = line;
    while let Some(idx) = rest.find("://") {
        let prefix = &rest[..idx];
        let scheme_start = prefix
            .rfind(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.')))
            .map_or(0, |p| p + 1);
        let scheme = &prefix[scheme_start..];
        let is_net_scheme = matches!(
            scheme.to_ascii_lowercase().as_str(),
            "http" | "https" | "ws" | "wss" | "socks5" | "socks5h" | "ftp"
        );
        if !is_net_scheme {
            out.push_str(&rest[..idx + 3]);
            rest = &rest[idx + 3..];
            continue;
        }
        out.push_str(&rest[..scheme_start]);
        let url_tail = &rest[scheme_start..];
        let mut end = 0usize;
        let bytes = url_tail.as_bytes();
        while end < bytes.len() {
            let b = bytes[end];
            if b.is_ascii_whitespace()
                || matches!(b, b'"' | b'\'' | b')' | b']' | b'}' | b'>' | b'<' | b',')
            {
                break;
            }
            if b == b'\\' && end + 1 < bytes.len() && matches!(bytes[end + 1], b'"' | b'\\') {
                break;
            }
            end += 1;
        }
        out.push_str(&redact_single_url(&url_tail[..end]));
        rest = &url_tail[end..];
    }
    out.push_str(rest);
    out
}

fn redact_headers_and_bearer(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut pos = 0usize;
    while pos < line.len() {
        let low = line[pos..].to_ascii_lowercase();
        let mut best: Option<(usize, usize)> = None;
        for header in SENSITIVE_HEADERS {
            let needle = format!("{header}:");
            if let Some(rel) = low.find(&needle) {
                let abs = pos + rel;
                let boundary_ok = abs == 0 || !is_key_char(line.as_bytes()[abs - 1]);
                if boundary_ok && best.is_none_or(|(b, _)| abs < b) {
                    best = Some((abs, needle.len()));
                }
            }
        }
        let Some((abs, nlen)) = best else {
            out.push_str(&line[pos..]);
            break;
        };
        let after_colon = abs + nlen;
        if abs > 0 && line.as_bytes()[abs - 1] == b'"' {
            out.push_str(&line[pos..after_colon]);
            pos = after_colon;
            continue;
        }
        out.push_str(&line[pos..after_colon]);
        out.push_str(" [REDACTED]");
        let bytes = line.as_bytes();
        let mut end = after_colon;
        while end < bytes.len() {
            if bytes[end] == b'"' || bytes[end] == b'\r' || bytes[end] == b'\n' {
                break;
            }
            if bytes[end] == b'\\' && end + 1 < bytes.len() && bytes[end + 1] == b'"' {
                break;
            }
            end += 1;
        }
        pos = end;
    }

    let mut bearer_out = String::with_capacity(out.len());
    let bytes = out.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        let matched = if i == 0 || !is_key_char(bytes[i - 1]) {
            if bytes[i..].get(..7).is_some_and(|s| s.eq_ignore_ascii_case(b"bearer ")) {
                Some(7usize)
            } else if bytes[i..].get(..6).is_some_and(|s| s.eq_ignore_ascii_case(b"basic ")) {
                Some(6usize)
            } else {
                None
            }
        } else {
            None
        };
        if let Some(plen) = matched {
            let mut v_start = i + plen;
            while v_start < bytes.len() && bytes[v_start] == b' ' {
                v_start += 1;
            }
            let mut v_end = v_start;
            while v_end < bytes.len() && !is_val_stop(bytes[v_end]) {
                v_end += 1;
            }
            if v_end > v_start {
                bearer_out.push_str(&out[i..v_start]);
                bearer_out.push_str("[REDACTED]");
                i = v_end;
                continue;
            }
        }
        let ch = out[i..].chars().next().unwrap();
        bearer_out.push(ch);
        i += ch.len_utf8();
    }
    bearer_out
}

fn match_quote_token(bytes: &[u8], pos: usize) -> Option<(usize, usize)> {
    let mut bs = 0usize;
    while pos + bs < bytes.len() && bytes[pos + bs] == b'\\' && bs < 8 {
        bs += 1;
    }
    if pos + bs < bytes.len() && bytes[pos + bs] == b'"' {
        Some((bs, bs + 1))
    } else {
        None
    }
}

fn scan_quoted_value_end(bytes: &[u8], start: usize, bs_depth: usize) -> (usize, usize) {
    if bs_depth == 0 {
        let mut p = start;
        let mut esc = false;
        while p < bytes.len() {
            let b = bytes[p];
            if esc {
                esc = false;
            } else if b == b'\\' {
                esc = true;
            } else if b == b'"' {
                return (p, p + 1);
            }
            p += 1;
        }
        return (p, p);
    }
    let mut p = start;
    while p < bytes.len() {
        if bytes[p] == b'"' {
            return (p, p);
        }
        if bytes[p] == b'\\' {
            let mut count = 0usize;
            while p + count < bytes.len() && bytes[p + count] == b'\\' {
                count += 1;
            }
            if p + count < bytes.len() && bytes[p + count] == b'"' {
                if count == bs_depth {
                    return (p, p + count + 1);
                }
                p += count + 1;
                continue;
            }
            p += count;
            continue;
        }
        p += 1;
    }
    (p, p)
}

fn redact_kv_and_json(line: &str) -> String {
    let bytes = line.as_bytes();
    let mut out = String::with_capacity(line.len());
    let mut i = 0usize;
    while i < bytes.len() {
        if let Some((bs, tok_len)) = match_quote_token(bytes, i) {
            let k_start = i + tok_len;
            let mut k_end = k_start;
            while k_end < bytes.len() && is_key_char(bytes[k_end]) {
                k_end += 1;
            }
            if k_end > k_start {
                if let Some((close_bs, close_len)) = match_quote_token(bytes, k_end) {
                    if close_bs == bs && is_sensitive_key(&line[k_start..k_end]) {
                        let mut p = k_end + close_len;
                        while p < bytes.len() && bytes[p].is_ascii_whitespace() {
                            p += 1;
                        }
                        if p < bytes.len() && bytes[p] == b':' {
                            p += 1;
                            while p < bytes.len() && bytes[p].is_ascii_whitespace() {
                                p += 1;
                            }
                            if let Some((v_bs, v_tok_len)) = match_quote_token(bytes, p) {
                                let val_inner = p + v_tok_len;
                                let (val_end, next_i) =
                                    scan_quoted_value_end(bytes, val_inner, v_bs);
                                out.push_str(&line[i..val_inner]);
                                out.push_str("[REDACTED]");
                                out.push_str(&line[val_end..next_i]);
                                i = next_i;
                                continue;
                            } else if p < bytes.len()
                                && (bytes[p].is_ascii_digit() || bytes[p] == b'-')
                            {
                                let mut n_end = p + 1;
                                while n_end < bytes.len()
                                    && (bytes[n_end].is_ascii_digit() || bytes[n_end] == b'.')
                                {
                                    n_end += 1;
                                }
                                out.push_str(&line[i..p]);
                                out.push_str("\"[REDACTED]\"");
                                i = n_end;
                                continue;
                            }
                        }
                    }
                }
            }
        }
        if is_key_char(bytes[i]) && (i == 0 || !is_key_char(bytes[i - 1])) {
            let mut k_end = i;
            while k_end < bytes.len() && is_key_char(bytes[k_end]) {
                k_end += 1;
            }
            if k_end < bytes.len() && bytes[k_end] == b'=' {
                let key = &line[i..k_end];
                if is_sensitive_key(key) {
                    let mut v_end = k_end + 1;
                    while v_end < bytes.len() && !is_val_stop(bytes[v_end]) {
                        v_end += 1;
                    }
                    out.push_str(&line[i..=k_end]);
                    out.push_str("[REDACTED]");
                    i = v_end;
                    continue;
                }
            }
        }
        let ch = line[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

/// 递归脱敏结构化 JSON 值（含敏感键覆盖与字符串叶节点内嵌 JSON / 文本脱敏）。
pub fn redact_json_value(val: &mut Value) {
    redact_json_depth(val, 0);
}

fn redact_json_depth(val: &mut Value, depth: u8) {
    if depth >= 8 {
        *val = Value::String("[REDACTED]".into());
        return;
    }
    match val {
        Value::Object(map) => {
            for (k, v) in map.iter_mut() {
                if is_sensitive_key(k) {
                    *v = Value::String("[REDACTED]".into());
                } else {
                    redact_json_depth(v, depth + 1);
                }
            }
        }
        Value::Array(items) => {
            for item in items.iter_mut() {
                redact_json_depth(item, depth + 1);
            }
        }
        Value::String(s) => {
            let trimmed = s.trim();
            if (trimmed.starts_with('{') && trimmed.ends_with('}'))
                || (trimmed.starts_with('[') && trimmed.ends_with(']'))
            {
                if let Ok(mut nested) = serde_json::from_str::<Value>(trimmed) {
                    redact_json_depth(&mut nested, depth + 1);
                    if let Ok(re_encoded) = serde_json::to_string(&nested) {
                        *s = redact(&re_encoded);
                        return;
                    }
                }
            }
            *s = redact(s);
        }
        _ => {}
    }
}

/// 严格自动脱敏：清除 Cookie、Authorization、代理密码、驼峰/转义 JSON 凭据与 URL 查询参数。
pub fn redact(input: &str) -> String {
    let mut result = String::with_capacity(input.len());
    for (idx, raw_line) in input.split('\n').enumerate() {
        if idx > 0 {
            result.push('\n');
        }
        let step1 = redact_urls_in_line(raw_line);
        let step2 = redact_headers_and_bearer(&step1);
        let step3 = redact_kv_and_json(&step2);
        result.push_str(&step3);
    }
    result
}
