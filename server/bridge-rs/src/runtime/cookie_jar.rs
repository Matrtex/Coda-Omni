// 插件隔离 Cookie 罐、hosts/networkDomains 白名单与 SSRF 外链安全校验器。

use crate::domain::models::now_ms;
use reqwest::dns::{Addrs, Name, Resolve, Resolving};
use serde::{Deserialize, Serialize};
use std::io;
use std::net::{IpAddr, SocketAddr};
use url::{Host, Url};

pub(crate) use super::cookie_store::{CookieCallScope, CookieStage};
pub use super::cookie_store::{CookieDiskAuthority, PluginCookieStore};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PluginCookie {
    pub name: String,
    pub value: String,
    pub domain: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expires: Option<i64>,
}

impl PluginCookie {
    pub(crate) fn same_key(&self, other: &Self) -> bool {
        self.name == other.name
            && self.domain.eq_ignore_ascii_case(&other.domain)
            && self.path.as_deref().unwrap_or("/") == other.path.as_deref().unwrap_or("/")
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CookieKey {
    pub name: String,
    pub domain: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
}

impl CookieKey {
    pub fn from_cookie(c: &PluginCookie) -> Self {
        Self {
            name: c.name.clone(),
            domain: c.domain.to_ascii_lowercase(),
            path: Some(c.path.as_deref().unwrap_or("/").to_string()),
        }
    }

    fn matches(&self, c: &PluginCookie) -> bool {
        self.name == c.name
            && self.domain.eq_ignore_ascii_case(&c.domain)
            && self.path.as_deref().unwrap_or("/") == c.path.as_deref().unwrap_or("/")
    }

    fn same_key(&self, other: &Self) -> bool {
        self.name == other.name
            && self.domain.eq_ignore_ascii_case(&other.domain)
            && self.path.as_deref().unwrap_or("/") == other.path.as_deref().unwrap_or("/")
    }
}

/// 单次登录提交产生的最小 Cookie 差异集，支持幂等重放与多轮未落盘变更合并。
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CookieDelta {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub removed: Vec<CookieKey>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub upserted: Vec<PluginCookie>,
}

impl CookieDelta {
    pub fn diff(base: &PluginCookieJar, staged: &PluginCookieJar) -> Self {
        let mut removed = Vec::new();
        for old in &base.cookies {
            if !staged.cookies.iter().any(|new| new.same_key(old)) {
                let key = CookieKey::from_cookie(old);
                if !removed.iter().any(|k: &CookieKey| k.same_key(&key)) {
                    removed.push(key);
                }
            }
        }
        let mut upserted = Vec::new();
        for cookie in &staged.cookies {
            if !base.cookies.contains(cookie) {
                upserted.push(cookie.clone());
            }
        }
        Self { removed, upserted }
    }

    pub fn is_empty(&self) -> bool {
        self.removed.is_empty() && self.upserted.is_empty()
    }

    pub fn compose(&self, next: &Self) -> Self {
        let mut out = self.clone();
        for key in &next.removed {
            out.upserted.retain(|c| !key.matches(c));
            if !out.removed.iter().any(|k| k.same_key(key)) {
                out.removed.push(key.clone());
            }
        }
        for cookie in &next.upserted {
            let key = CookieKey::from_cookie(cookie);
            out.removed.retain(|k| !k.same_key(&key));
            if let Some(existing) = out.upserted.iter_mut().find(|c| c.same_key(cookie)) {
                *existing = cookie.clone();
            } else {
                out.upserted.push(cookie.clone());
            }
        }
        out
    }
}

/// 随 auth-sessions.json 一并原子落盘的待重放 Cookie 提交记录。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PendingCookieCommit {
    pub plugin_id: String,
    pub seq: u64,
    pub delta: CookieDelta,
}

/// 严格校验目标 IP 是否为允许访问的公网单播地址（拦截回环、私网、链路本地、CGNAT、ULA 与 IPv4 映射地址）。
pub fn is_safe_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => {
            let [a, b, _, _] = v4.octets();
            let is_cgnat = a == 100 && (b & 0xc0) == 64;
            let is_benchmark = a == 198 && (b & 0xfe) == 18;
            let is_zero_net = a == 0;
            let is_reserved = a >= 240;
            !(v4.is_loopback()
                || v4.is_private()
                || v4.is_link_local()
                || v4.is_broadcast()
                || v4.is_unspecified()
                || v4.is_multicast()
                || is_cgnat
                || is_benchmark
                || is_zero_net
                || is_reserved)
        }
        IpAddr::V6(v6) => {
            if let Some(v4) = v6.to_ipv4_mapped() {
                return is_safe_ip(IpAddr::V4(v4));
            }
            #[allow(deprecated)]
            if let Some(v4) = v6.to_ipv4() {
                if !v6.is_loopback() && !v6.is_unspecified() {
                    return is_safe_ip(IpAddr::V4(v4));
                }
            }
            let seg0 = v6.segments()[0];
            let is_ula = (seg0 & 0xfe00) == 0xfc00;
            let is_link_local = (seg0 & 0xffc0) == 0xfe80;
            let is_site_local = (seg0 & 0xffc0) == 0xfec0;
            !(v6.is_loopback()
                || v6.is_unspecified()
                || v6.is_multicast()
                || is_ula
                || is_link_local
                || is_site_local)
        }
    }
}

/// 拦截内网、回环、云元数据与非法协议的 SSRF 地址，同时避免误杀以 fc/fd 开头的合法公网域名。
pub fn is_safe_external_url(raw: &str) -> bool {
    let Ok(u) = Url::parse(raw) else {
        return false;
    };
    if u.scheme() != "http" && u.scheme() != "https" {
        return false;
    }
    match u.host() {
        Some(Host::Ipv4(v4)) => is_safe_ip(IpAddr::V4(v4)),
        Some(Host::Ipv6(v6)) => is_safe_ip(IpAddr::V6(v6)),
        Some(Host::Domain(dom)) => {
            let h = dom.trim_end_matches('.').to_ascii_lowercase();
            if h.is_empty()
                || h == "localhost"
                || h.ends_with(".localhost")
                || h.starts_with("localhost.")
                || h.ends_with(".local")
                || h.ends_with(".internal")
            {
                return false;
            }
            if let Ok(ip) = h.parse::<IpAddr>() {
                return is_safe_ip(ip);
            }
            true
        }
        None => false,
    }
}

/// 校验插件清单 hosts 是否显式声明本机回环 IP `127.0.0.1`（不接受 `*` 通配符或域名）。
pub fn hosts_allow_loopback_ip(hosts: &[String]) -> bool {
    hosts.iter().any(|h| h.trim() == "127.0.0.1")
}

/// 校验目标 URL 是否为受控的本机 127.0.0.1 音频流地址（仅允许显式端口与非桥接自身代理路径）。
pub fn is_controlled_loopback_stream_url(raw: &str) -> bool {
    let Ok(u) = Url::parse(raw) else {
        return false;
    };
    if u.scheme() != "http" && u.scheme() != "https" {
        return false;
    }
    if !u.username().is_empty() || u.password().is_some() {
        return false;
    }
    let Some(Host::Ipv4(v4)) = u.host() else {
        return false;
    };
    if v4 != std::net::Ipv4Addr::LOCALHOST {
        return false;
    }
    if u.port().is_none_or(|p| p == 0) {
        return false;
    }
    !u.path().starts_with("/api/proxy/")
}

/// 校验插件音频地址安全性：默认仅放行公网外链，仅在插件显式声明 127.0.0.1 时放行受控本机流。
pub fn is_safe_plugin_audio_url(raw: &str, allow_loopback_host: bool) -> bool {
    is_safe_external_url(raw) || (allow_loopback_host && is_controlled_loopback_stream_url(raw))
}

/// 为外链 HTTP 客户端构造防 SSRF 的逐跳重定向策略，拒绝任意 3xx 跳转至内网/环回/元数据地址。
pub fn safe_external_redirect_policy() -> reqwest::redirect::Policy {
    reqwest::redirect::Policy::custom(|attempt| {
        if attempt.previous().len() >= 10 {
            return attempt.error("重定向次数过多");
        }
        if !is_safe_external_url(attempt.url().as_str()) {
            return attempt.error("重定向目标地址不允许（SSRF 防护）");
        }
        attempt.follow()
    })
}

/// 校验 DNS 解析后的所有目标地址，拦截任一私网/回环/链路本地/CGNAT/未指定 IP（阻断 nip.io 与 DNS Rebinding）。
pub fn filter_safe_resolved_addrs(addrs: Vec<SocketAddr>) -> io::Result<Vec<SocketAddr>> {
    if addrs.is_empty() {
        return Err(io::Error::new(io::ErrorKind::AddrNotAvailable, "DNS 未返回任何可用地址"));
    }
    if addrs.iter().any(|addr| !is_safe_ip(addr.ip())) {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "DNS 解析目标地址不允许（SSRF 防护）",
        ));
    }
    Ok(addrs)
}

/// 防 SSRF 与 DNS Rebinding 的异步 DNS 解析器：解析后校验所有返回 IP，同时放行用户显式配置的代理主机。
#[derive(Debug, Default, Clone)]
pub struct SafeExternalDnsResolver {
    allowed_proxy_host: Option<String>,
}

impl SafeExternalDnsResolver {
    pub fn new(allowed_proxy_host: Option<String>) -> Self {
        let normalized = allowed_proxy_host
            .map(|h| h.trim().trim_matches(['[', ']']).trim_end_matches('.').to_ascii_lowercase())
            .filter(|h| !h.is_empty());
        Self { allowed_proxy_host: normalized }
    }
}

impl Resolve for SafeExternalDnsResolver {
    fn resolve(&self, name: Name) -> Resolving {
        let host = name.as_str().to_owned();
        let allowed_proxy_host = self.allowed_proxy_host.clone();
        Box::pin(async move {
            let norm = host.trim_end_matches('.').to_ascii_lowercase();
            let resolved: Vec<SocketAddr> = tokio::net::lookup_host((host.as_str(), 0)).await?.collect();
            let addrs = if allowed_proxy_host.as_deref() == Some(norm.as_str()) {
                resolved
            } else {
                filter_safe_resolved_addrs(resolved)?
            };
            let iter: Addrs = Box::new(addrs.into_iter());
            Ok(iter)
        })
    }
}

/// 校验目标 URL 是否符合 plugin.json 的 hosts / networkDomains 白名单。
pub fn is_host_allowed(url_str: &str, allowed_hosts: &[String], qplug_strict_wildcard: bool) -> bool {
    if allowed_hosts.is_empty() {
        return false;
    }
    let Ok(parsed) = Url::parse(url_str) else {
        return false;
    };
    if parsed.scheme() != "http" && parsed.scheme() != "https" {
        return false;
    }
    let Some(hostname) = parsed.host_str().map(|h| h.to_ascii_lowercase()) else {
        return false;
    };

    for raw_pattern in allowed_hosts {
        let pattern = raw_pattern.trim().to_ascii_lowercase();
        if pattern.is_empty() {
            continue;
        }
        if pattern == "*" {
            return true;
        }
        if let Some(suffix) = pattern.strip_prefix("*.") {
            if qplug_strict_wildcard {
                if hostname.ends_with(&format!(".{suffix}")) {
                    return true;
                }
            } else if hostname == suffix || hostname.ends_with(&format!(".{suffix}")) {
                return true;
            }
        } else if hostname == pattern {
            return true;
        }
    }
    false
}

#[derive(Debug, Clone, Default)]
pub struct PluginCookieJar {
    cookies: Vec<PluginCookie>,
}

impl PluginCookieJar {
    pub fn new(initial: Vec<PluginCookie>) -> Self {
        Self { cookies: initial }
    }

    fn prune_expired(&mut self) {
        let now = now_ms();
        self.cookies.retain(|c| c.expires.map(|e| e > now).unwrap_or(true));
    }

    pub fn dump(&mut self) -> Vec<PluginCookie> {
        self.prune_expired();
        self.cookies.clone()
    }

    pub fn list(&mut self, domain: Option<&str>) -> Vec<PluginCookie> {
        self.prune_expired();
        let Some(target_raw) = domain.filter(|d| !d.trim().is_empty()) else {
            return self.cookies.clone();
        };
        let target = target_raw.trim_start_matches('.').to_ascii_lowercase();
        self.cookies
            .iter()
            .filter(|c| {
                let cd = c.domain.trim_start_matches('.').to_ascii_lowercase();
                target == cd
                    || target.ends_with(&format!(".{cd}"))
                    || cd.ends_with(&format!(".{target}"))
            })
            .cloned()
            .collect()
    }

    pub fn get(&mut self, name: &str, domain: Option<&str>) -> Option<PluginCookie> {
        self.list(domain).into_iter().find(|c| c.name == name)
    }

    // 只合入本次登录实际变更的键，保留等待二次验证期间其他来源更新的 Cookie。
    pub(super) fn merge_changes(&mut self, base: &Self, staged: &Self) -> bool {
        self.apply_delta(&CookieDelta::diff(base, staged))
    }

    pub(crate) fn apply_delta(&mut self, delta: &CookieDelta) -> bool {
        let mut changed = false;
        self.cookies.retain(|cookie| {
            let removed = delta.removed.iter().any(|k| k.matches(cookie));
            changed |= removed;
            !removed
        });
        for cookie in &delta.upserted {
            if !self.cookies.contains(cookie) {
                self.set(cookie.clone());
                changed = true;
            }
        }
        changed
    }

    pub fn set(&mut self, mut cookie: PluginCookie) {
        cookie.domain = cookie.domain.to_ascii_lowercase();
        let cpath = cookie.path.clone().unwrap_or_else(|| "/".to_string());
        cookie.path = Some(cpath.clone());
        if let Some(existing) = self.cookies.iter_mut().find(|c| c.same_key(&cookie)) {
            *existing = cookie;
        } else {
            self.cookies.push(cookie);
        }
    }

    pub fn remove(&mut self, name: Option<&str>, domain: Option<&str>) {
        if name.is_none() && domain.is_none() {
            self.cookies.clear();
            return;
        }
        let target_domain = domain.map(|d| d.trim_start_matches('.').to_ascii_lowercase());
        self.cookies.retain(|c| {
            let name_match = name.map(|n| c.name == n).unwrap_or(true);
            let cd = c.domain.trim_start_matches('.').to_ascii_lowercase();
            let domain_match = target_domain.as_deref().map(|td| cd == td).unwrap_or(true);
            !(name_match && domain_match)
        });
    }

    pub fn clear(&mut self) {
        self.cookies.clear();
    }

    pub fn ingest_set_cookie_headers(&mut self, url_str: &str, headers: &[String]) {
        let Ok(parsed) = Url::parse(url_str) else {
            return;
        };
        let default_domain = parsed.host_str().unwrap_or_default().to_ascii_lowercase();
        for raw in headers {
            let parts: Vec<&str> = raw.split(';').map(|s| s.trim()).collect();
            let Some(first) = parts.first() else {
                continue;
            };
            let Some((name, value)) = first.split_once('=') else {
                continue;
            };
            let name = name.trim();
            if name.is_empty() {
                continue;
            }
            let value = value.trim().to_string();
            let mut domain = default_domain.clone();
            let mut cookie_path = "/".to_string();
            let mut expires: Option<i64> = None;

            for attr in parts.iter().skip(1) {
                let (k_raw, v_raw) = attr.split_once('=').unwrap_or((attr, ""));
                let k = k_raw.trim().to_ascii_lowercase();
                let v = v_raw.trim();
                if k == "domain" && !v.is_empty() {
                    domain = v.trim_start_matches('.').to_ascii_lowercase();
                } else if k == "path" && !v.is_empty() {
                    cookie_path = v.to_string();
                } else if k == "max-age" {
                    if let Ok(sec) = v.parse::<i64>() {
                        expires = Some(now_ms() + sec * 1000);
                    }
                }
            }

            if let Some(exp) = expires {
                if exp <= now_ms() {
                    self.remove(Some(name), Some(&domain));
                    continue;
                }
            }
            self.set(PluginCookie {
                name: name.to_string(),
                value,
                domain,
                path: Some(cookie_path),
                expires,
            });
        }
    }

    pub fn header_for_url(&mut self, url_str: &str) -> String {
        self.prune_expired();
        let Ok(parsed) = Url::parse(url_str) else {
            return String::new();
        };
        let host = parsed.host_str().unwrap_or_default().to_ascii_lowercase();
        let pathname = parsed.path();
        self.cookies
            .iter()
            .filter(|c| {
                let cd = c.domain.trim_start_matches('.').to_ascii_lowercase();
                let host_ok = host == cd || host.ends_with(&format!(".{cd}"));
                let path_ok = pathname.starts_with(c.path.as_deref().unwrap_or("/"));
                host_ok && path_ok
            })
            .map(|c| format!("{}={}", c.name, c.value))
            .collect::<Vec<_>>()
            .join("; ")
    }
}
