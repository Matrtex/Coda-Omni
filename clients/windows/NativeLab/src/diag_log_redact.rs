// 离线诊断日志敏感凭据自动脱敏：清除 Cookie、Authorization、代理密码、Token 与签名查询参数。

const SENSITIVE_HEADERS: &[&str] = &[
    "cookie",
    "set-cookie",
    "authorization",
    "proxy-authorization",
    "x-coda-session",
];

const SENSITIVE_KEYS: &[&str] = &[
    "music_u",
    "sessdata",
    "bili_jct",
    "qm_keyst",
    "qqmusic_key",
    "kg_mid",
    "token",
    "access_token",
    "refresh_token",
    "password",
    "passwd",
    "pwd",
    "secret",
    "cookie",
    "authorization",
    "session",
    "csrf",
    "ticket",
    "sign",
    "sig",
    "signature",
    "auth",
    "auth_key",
    "vkey",
    "wssecret",
    "wstime",
    "hdntl",
    "policy",
    "key-pair-id",
    "x-oss-signature",
    "x-oss-security-token",
    "x-amz-signature",
    "x-amz-credential",
    "x-cos-security-token",
    "q-signature",
    "q-sign-time",
    "expires",
    "expire",
];

fn is_key_char(b: u8) -> bool {
    b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-')
}

fn is_val_stop(b: u8) -> bool {
    b.is_ascii_whitespace()
        || matches!(b, b'&' | b';' | b'"' | b'\'' | b',' | b')' | b']' | b'}' | b'>')
}

fn is_sensitive_key(key: &str) -> bool {
    let low = key.to_ascii_lowercase();
    SENSITIVE_KEYS.iter().any(|&k| k == low)
}

fn redact_url_userinfo(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(idx) = rest.find("://") {
        let after = &rest[idx + 3..];
        let auth_end = after
            .find(['/', '?', '#', ' ', '\t', '\r', '\n', '"', '\''])
            .unwrap_or(after.len());
        let auth = &after[..auth_end];
        if let Some(at) = auth.rfind('@') {
            out.push_str(&rest[..idx + 3]);
            out.push_str("***:***@");
            out.push_str(&after[at + 1..auth_end]);
            rest = &after[auth_end..];
        } else {
            out.push_str(&rest[..idx + 3 + auth_end]);
            rest = &after[auth_end..];
        }
    }
    out.push_str(rest);
    out
}

fn redact_headers_in_line(line: &str) -> String {
    let low = line.to_ascii_lowercase();
    for header in SENSITIVE_HEADERS {
        let needle = format!("{header}:");
        if let Some(pos) = low.find(&needle) {
            let boundary_ok = pos == 0 || !is_key_char(low.as_bytes()[pos - 1]);
            if boundary_ok {
                let mut out = String::with_capacity(pos + needle.len() + 12);
                out.push_str(&line[..pos + needle.len()]);
                out.push_str(" [REDACTED]");
                return out;
            }
        }
    }
    line.to_owned()
}

fn redact_kv_and_json(line: &str) -> String {
    let bytes = line.as_bytes();
    let mut out = String::with_capacity(line.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'"' {
            if let Some(end_q) = bytes[i + 1..].iter().position(|&b| b == b'"') {
                let key = &line[i + 1..i + 1 + end_q];
                let after_key = i + 2 + end_q;
                if is_sensitive_key(key) {
                    let mut p = after_key;
                    while p < bytes.len() && bytes[p].is_ascii_whitespace() {
                        p += 1;
                    }
                    if p < bytes.len() && bytes[p] == b':' {
                        p += 1;
                        while p < bytes.len() && bytes[p].is_ascii_whitespace() {
                            p += 1;
                        }
                        if p < bytes.len() && bytes[p] == b'"' {
                            let mut end_v = p + 1;
                            let mut esc = false;
                            while end_v < bytes.len() {
                                let b = bytes[end_v];
                                if esc {
                                    esc = false;
                                } else if b == b'\\' {
                                    esc = true;
                                } else if b == b'"' {
                                    break;
                                }
                                end_v += 1;
                            }
                            out.push_str(&line[i..p + 1]);
                            out.push_str("[REDACTED]");
                            if end_v < bytes.len() {
                                out.push('"');
                                i = end_v + 1;
                            } else {
                                i = end_v;
                            }
                            continue;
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

/// 严格自动脱敏：清除 Cookie、Authorization、代理密码、Token 与各类签名查询参数。
pub fn redact(input: &str) -> String {
    let mut result = String::with_capacity(input.len());
    for (idx, raw_line) in input.split('\n').enumerate() {
        if idx > 0 {
            result.push('\n');
        }
        let step1 = redact_url_userinfo(raw_line);
        let step2 = redact_headers_in_line(&step1);
        let step3 = redact_kv_and_json(&step2);
        result.push_str(&step3);
    }
    result
}
