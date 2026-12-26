// 插件与沙盒日志源头脱敏：入队 `/api/logs` 前剥离 URL 用户信息/查询串/片段，并清除 Cookie、Token 与转义 JSON 凭据。

use url::Url;

const MAX_LOG_MESSAGE_CHARS: usize = 4096;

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

fn is_sensitive_key(key: &str) -> bool {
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

/// 剥离 URL 中的用户信息、查询参数与片段，仅保留 scheme://host[:port]/path 用于安全日志定位。
pub fn sanitize_url_for_log(raw_url: &str) -> String {
    let trimmed = raw_url.trim();
    if let Ok(mut parsed) = Url::parse(trimmed) {
        let _ = parsed.set_username("");
        let _ = parsed.set_password(None);
        parsed.set_query(None);
        parsed.set_fragment(None);
        return parsed.to_string();
    }
    let without_qf = trimmed
        .split(['?', '#'])
        .next()
        .unwrap_or(trimmed);
    if let Some(idx) = without_qf.find("://") {
        let after = &without_qf[idx + 3..];
        let auth_end = after.find('/').unwrap_or(after.len());
        let auth = &after[..auth_end];
        if let Some(at) = auth.rfind('@') {
            return format!(
                "{}{}{}",
                &without_qf[..idx + 3],
                &auth[at + 1..],
                &after[auth_end..]
            );
        }
    }
    without_qf.to_string()
}

fn strip_urls_in_line(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut rest = line;
    while let Some(idx) = rest.find("://") {
        // 向前定位 scheme 起点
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
        let raw_url = &url_tail[..end];
        out.push_str(&sanitize_url_for_log(raw_url));
        rest = &url_tail[end..];
    }
    out.push_str(rest);
    out
}

fn redact_headers_and_bearer(line: &str) -> String {
    let mut current = line.to_owned();
    // 1. 逐项清除常见敏感请求/响应头值（支持单行 JSON 内多处出现）
    let mut out = String::with_capacity(current.len());
    let mut pos = 0usize;
    while pos < current.len() {
        let low = current[pos..].to_ascii_lowercase();
        let mut best: Option<(usize, usize)> = None;
        for header in SENSITIVE_HEADERS {
            let needle = format!("{header}:");
            if let Some(rel) = low.find(&needle) {
                let abs = pos + rel;
                let boundary_ok = abs == 0 || !is_key_char(current.as_bytes()[abs - 1]);
                if boundary_ok && best.is_none_or(|(b, _)| abs < b) {
                    best = Some((abs, needle.len()));
                }
            }
        }
        let Some((abs, nlen)) = best else {
            out.push_str(&current[pos..]);
            break;
        };
        let after_colon = abs + nlen;
        // 避免误杀 JSON 键（如 "cookie": "..." 留给 JSON 脱敏器保留引号结构）
        if abs > 0 && current.as_bytes()[abs - 1] == b'"' {
            out.push_str(&current[pos..after_colon]);
            pos = after_colon;
            continue;
        }
        out.push_str(&current[pos..after_colon]);
        out.push_str(" [REDACTED]");
        let bytes = current.as_bytes();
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
    current = out;

    // 2. 独立 Bearer / Basic 认证片段脱敏（无需前缀头名）
    let mut bearer_out = String::with_capacity(current.len());
    let bytes = current.as_bytes();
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
                bearer_out.push_str(&current[i..v_start]);
                bearer_out.push_str("[REDACTED]");
                i = v_end;
                continue;
            }
        }
        let ch = current[i..].chars().next().unwrap();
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
                            } else if p < bytes.len() && (bytes[p].is_ascii_digit() || bytes[p] == b'-')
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

/// 在写入插件日志缓存前执行全链路脱敏：剥离 URL 凭据与查询串、清除敏感头/Bearer、脱敏普通及转义 JSON 凭据键。
pub fn sanitize_log_message(input: &str) -> String {
    let mut result = String::with_capacity(input.len().min(MAX_LOG_MESSAGE_CHARS));
    for (idx, raw_line) in input.split('\n').enumerate() {
        if idx > 0 {
            result.push('\n');
        }
        let step1 = strip_urls_in_line(raw_line);
        let step2 = redact_headers_and_bearer(&step1);
        let step3 = redact_kv_and_json(&step2);
        result.push_str(&step3);
    }
    if result.chars().count() > MAX_LOG_MESSAGE_CHARS {
        let mut truncated: String = result.chars().take(MAX_LOG_MESSAGE_CHARS).collect();
        truncated.push_str("...[truncated]");
        truncated
    } else {
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_url_strips_userinfo_query_and_fragment() {
        assert_eq!(
            sanitize_url_for_log("https://user:pass@cdn.example.test:8443/a/b.flac?vkey=SYN_VKEY&custom=SYN_CUSTOM#frag"),
            "https://cdn.example.test:8443/a/b.flac"
        );
        assert_eq!(
            sanitize_url_for_log("http://127.0.0.1:4318/api/proxy/audio?ticket=0123456789abcdef0123456789abcdef"),
            "http://127.0.0.1:4318/api/proxy/audio"
        );
    }

    #[test]
    fn sanitize_log_message_eliminates_synthetic_secrets_in_all_formats() {
        let raw = concat!(
            "host-denied: evil.test 不在白名单中 (https://alice:SYN_PASS@evil.test/play?sig=SYN_SIG&foo=SYN_FOO&ptsigx=SYN_PT)\n",
            r#"payload={"accessToken":"SYN_AT","refreshToken":"SYN_RT","mediaUserToken":"SYN_MUT","qplugCredential":"SYN_QC","uin":987654321,"title":"晴天"}"#,
            "\n",
            r#"escaped="{\"accessToken\":\"SYN_ESC_AT\",\"csrfToken\":\"SYN_ESC_CSRF\"}""#,
            "\n",
            r#"double_escaped="{\\"cookie\\":\\"MUSIC_U=SYN_DBL_COOKIE; p_skey=SYN_PSKEY\\"}"#,
            "\n",
            "header Cookie: MUSIC_U=SYN_HDR_COOKIE; qm_keyst=SYN_QM\n",
            "standalone Bearer SYN_BEARER_JWT and Basic SYN_BASIC_AUTH\n",
            "kv musickey=SYN_MK&skey=SYN_SKEY&p_skey=SYN_PS2&quality=lossless"
        );
        let clean = sanitize_log_message(raw);
        for secret in [
            "SYN_PASS",
            "SYN_SIG",
            "SYN_FOO",
            "SYN_PT",
            "SYN_AT",
            "SYN_RT",
            "SYN_MUT",
            "SYN_QC",
            "987654321",
            "SYN_ESC_AT",
            "SYN_ESC_CSRF",
            "SYN_DBL_COOKIE",
            "SYN_PSKEY",
            "SYN_HDR_COOKIE",
            "SYN_QM",
            "SYN_BEARER_JWT",
            "SYN_BASIC_AUTH",
            "SYN_MK",
            "SYN_SKEY",
            "SYN_PS2",
        ] {
            assert!(!clean.contains(secret), "脱敏后仍残留 {secret}:\n{clean}");
        }
        assert!(clean.contains("https://evil.test/play"));
        assert!(clean.contains(r#""title":"晴天""#));
        assert!(clean.contains("quality=lossless"));
    }
}
