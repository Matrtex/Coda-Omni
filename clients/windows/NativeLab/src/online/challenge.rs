// HTTPS 授权挑战限定原点、时限和一次性状态，拒绝经过重定向的回调。
use super::Result;
use std::time::{Duration, Instant};
use windows::Win32::Security::Cryptography::{BCryptGenRandom, BCRYPT_USE_SYSTEM_PREFERRED_RNG};

pub fn origin(url: &str) -> Option<String> {
    if url.len() > 8192 || url.contains('#') {
        return None;
    }
    navigation(url)
}

pub fn navigation(url: &str) -> Option<String> {
    if url.len() > 32768
        || url.contains('\\')
        || url.chars().any(|c| c.is_control() || c.is_whitespace())
    {
        return None;
    }
    let host = url
        .strip_prefix("https://")?
        .split(['/', '?', '#'])
        .next()?;
    if !host.is_ascii() || host.contains(['@', '%']) || host.is_empty() {
        return None;
    }
    let (name, port) = if host.starts_with('[') {
        let end = host.find(']')?;
        let ip = host[1..end].parse::<std::net::Ipv6Addr>().ok()?;
        let rest = &host[end + 1..];
        (
            format!("[{ip}]"),
            if rest.is_empty() {
                443
            } else {
                rest.strip_prefix(':')?.parse::<u16>().ok()?
            },
        )
    } else {
        let (name, port) = match host.split_once(':') {
            Some((name, p)) if p.bytes().all(|c| c.is_ascii_digit()) => {
                (name, p.parse::<u16>().ok()?)
            }
            Some(_) => return None,
            None => (host, 443),
        };
        if name.len() > 253
            || name.split('.').any(|s| {
                s.is_empty()
                    || s.len() > 63
                    || s.starts_with('-')
                    || s.ends_with('-')
                    || !s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
            })
        {
            return None;
        }
        (name.to_ascii_lowercase(), port)
    };
    match port {
        0 => None,
        443 => Some(format!("https://{name}")),
        _ => Some(format!("https://{name}:{port}")),
    }
}

pub fn nonce() -> Result<String> {
    let mut bytes = [0u8; 16];
    unsafe { BCryptGenRandom(None, &mut bytes, BCRYPT_USE_SYSTEM_PREFERRED_RNG) }
        .ok()
        .map_err(|_| "无法初始化授权会话")?;
    Ok(format!("{:032x}", u128::from_be_bytes(bytes)))
}

pub struct Challenge {
    pub site: String,
    state: String,
    start: Instant,
    used: std::cell::Cell<bool>,
}

impl Challenge {
    pub fn new(entry: &str) -> Result<Self> {
        Ok(Self {
            site: origin(entry).ok_or("无效的插件授权页")?,
            state: nonce()?,
            start: Instant::now(),
            used: Default::default(),
        })
    }
    pub fn launch(&self, entry: &str) -> String {
        format!("{entry}#state={}&client=native", self.state)
    }
    pub fn expired(&self) -> bool {
        self.start.elapsed() >= Duration::from_secs(300)
    }
    pub fn complete(&self, site: &str, callback: &str, redirected: bool) -> Result<String> {
        let err = "无法校验授权回调，请重新登录";
        if self.used.replace(true)
            || self.expired()
            || redirected
            || navigation(site).as_ref() != Some(&self.site)
            || callback.len() > 25000
        {
            return Err(err);
        }
        let params = callback
            .strip_prefix("codaomni-auth://complete#")
            .ok_or(err)?;
        let (a, b) = params.split_once('&').ok_or(err)?;
        let required = format!("state={}", self.state);
        let pair = if a == required {
            b
        } else if b == required {
            a
        } else {
            return Err(err);
        };
        if pair == "error=cancelled" {
            return Err("已取消授权");
        }
        let raw = pair.strip_prefix("credential=").ok_or(err)?;
        let mut value = Vec::new();
        let mut bytes = raw.bytes();
        while let Some(c) = bytes.next() {
            match c {
                b'%' => {
                    let hi = (bytes.next().ok_or(err)? as char).to_digit(16).ok_or(err)?;
                    let lo = (bytes.next().ok_or(err)? as char).to_digit(16).ok_or(err)?;
                    value.push((hi * 16 + lo) as u8);
                }
                b'+' => value.push(b' '),
                b if b.is_ascii_alphanumeric() || b"*_.~-".contains(&b) => value.push(b),
                _ => return Err(err),
            }
        }
        let text = String::from_utf8(value).map_err(|_| err)?;
        if text.len() > 8192
            || text.is_empty()
            || text.trim() != text
            || text.contains('\u{fffd}')
            || text.chars().any(char::is_control)
        {
            return Err(err);
        }
        Ok(text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const PAGE: &str = "https://demo.invalid/auth";
    #[test]
    fn cancelled_expired_and_mismatched_challenges_never_authorize() {
        for case in ["cancel", "timeout", "state"] {
            let mut c = Challenge::new(PAGE).unwrap();
            let valid = format!("codaomni-auth://complete#state={}&credential=sample", c.state);
            if case == "timeout" {
                c.start -= Duration::from_secs(301);
            }
            let callback = match case {
                "cancel" => valid.replace("credential=sample", "error=cancelled"),
                "state" => valid.replace(&c.state, "other"),
                _ => valid.clone(),
            };
            assert!(c.complete(PAGE, &callback, false).is_err());
            assert!(c.complete(PAGE, &valid, false).is_err());
        }
    }
    #[test]
    fn strict_origin_and_single_use() {
        assert_eq!(
            origin("https://DEMO.invalid:443/auth"),
            Some("https://demo.invalid".into())
        );
        for bad in [
            "http://demo.invalid",
            "https://a@demo.invalid",
            "https://demo.invalid\\a",
            "https://demo.invalid#state=test",
            "https://a%2fb.invalid",
            "https://demo.invalid:0",
            "https://demo.invalid:65536",
            "https://demo.invalid:/a",
        ] {
            assert_eq!(origin(bad), None);
        }
        let c = Challenge::new(PAGE).unwrap();
        let callback = format!(
            "codaomni-auth://complete#credential=test%2Bonce&state={}",
            c.state
        );
        assert_eq!(c.complete(PAGE, &callback, false), Ok("test+once".into()));
        assert!(c.complete(PAGE, &callback, false).is_err());
    }
    #[test]
    fn reject_wrong_origin_redirects_and_malformed_values() {
        for (src, redirected, value) in [
            ("https://other.invalid", false, "ok"),
            (PAGE, true, "ok"),
            (PAGE, false, "bad%zz"),
            (PAGE, false, "bad%20"),
            (PAGE, false, "bad%00"),
            (PAGE, false, "bad&state=extra"),
            (PAGE, false, "bad%ff"),
        ] {
            let c = Challenge::new(PAGE).unwrap();
            let callback = format!(
                "codaomni-auth://complete#state={}&credential={value}",
                c.state
            );
            assert!(c.complete(src, &callback, redirected).is_err());
        }
    }
}
