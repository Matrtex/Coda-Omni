// 系统代理探测缓存、回环直连绕过、海外媒体域名识别与底层 reqwest 客户端构建工具。

use std::sync::Mutex;
use std::time::{Duration, Instant};

const SYS_PROXY_CACHE_TTL: Duration = Duration::from_secs(20);
const HTTP_CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
const HTTP_READ_TIMEOUT: Duration = Duration::from_secs(20);
const LOOPBACK_NO_PROXY: &str = "localhost,127.0.0.1,::1,0.0.0.0";

struct SysProxyCacheState {
    generation: u64,
    refreshed_at: Instant,
    proxy: Option<String>,
    last_failure_probe: Option<Instant>,
}

static SYS_PROXY_CACHE: Mutex<Option<SysProxyCacheState>> = Mutex::new(None);
static SYS_PROXY_REFRESH_LOCK: Mutex<()> = Mutex::new(());

fn host_matches_domain(host: &str, domain: &str) -> bool {
    host == domain
        || (host.len() > domain.len()
            && host.ends_with(domain)
            && host.as_bytes()[host.len() - domain.len() - 1] == b'.')
}

/// 判断目标地址是否指向本机回环或本地地址，严格绕过一切代理。
pub fn is_loopback_url(raw_url: &str) -> bool {
    let Ok(parsed) = reqwest::Url::parse(raw_url) else {
        return false;
    };
    let Some(host) = parsed.host_str() else {
        return false;
    };
    let low = host
        .trim_matches(|c| c == '[' || c == ']')
        .trim_end_matches('.')
        .to_ascii_lowercase();
    if low == "localhost" || low.starts_with("localhost.") || low == "::1" || low == "0.0.0.0" {
        return true;
    }
    if let Ok(ip) = low.parse::<std::net::IpAddr>() {
        return ip.is_loopback() || ip.is_unspecified();
    }
    false
}

/// 识别需优先走代理通道的海外平台与媒体 CDN 域名（封面/音频/更新源），归一化去除尾部点。
pub fn is_overseas_host(raw_url: &str) -> bool {
    if is_loopback_url(raw_url) {
        return false;
    }
    let Ok(parsed) = reqwest::Url::parse(raw_url) else {
        return false;
    };
    let host = parsed
        .host_str()
        .unwrap_or("")
        .trim_matches(|c| c == '[' || c == ']')
        .trim_end_matches('.')
        .to_ascii_lowercase();
    const DOMAINS: &[&str] = &[
        "github.com",
        "githubusercontent.com",
        "github.io",
        "githubassets.com",
        "jsdelivr.net",
        "cloudflare.com",
        "pages.dev",
        "fastly.net",
        "mzstatic.com",
        "apple.com",
        "scdn.co",
        "spotify.com",
        "spotifycdn.com",
        "ytimg.com",
        "ggpht.com",
        "googleusercontent.com",
        "googlevideo.com",
        "youtube.com",
        "sndcdn.com",
        "soundcloud.com",
        "tidal.com",
        "dzcdn.net",
        "deezer.com",
    ];
    DOMAINS.iter().any(|d| host_matches_domain(&host, d))
}

/// 脱敏代理 URL 中的认证密码，避免在接口返回值或错误文案中泄露明文凭据。
pub fn redact_proxy_url(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    if let Ok(mut parsed) = reqwest::Url::parse(trimmed) {
        if parsed.password().is_some() {
            let _ = parsed.set_password(Some("***"));
        }
        return parsed.to_string().trim_end_matches('/').to_string();
    }
    if let Some((scheme, rest)) = trimmed.split_once("://") {
        if let Some((userinfo, host)) = rest.rsplit_once('@') {
            let user = userinfo.split(':').next().unwrap_or("");
            if user.is_empty() {
                return format!("{scheme}://***@{host}");
            }
            return format!("{scheme}://{user}:***@{host}");
        }
    }
    trimmed.to_string()
}

/// 提取代理 URL 的主机名，供防 SSRF DNS 解析器在连接用户显式代理时放行该代理主机。
pub fn extract_proxy_host(raw: Option<&str>) -> Option<String> {
    let trimmed = raw?.trim();
    if trimmed.is_empty() {
        return None;
    }
    reqwest::Url::parse(trimmed)
        .ok()
        .and_then(|u| u.host_str().map(str::to_owned))
}

/// 构建带连接超时、单次读取空闲超时、DNS 后置 IP 校验与逐跳 SSRF 重定向防护的客户端（不设总请求时长上限，避免长音频流中途断流）。
pub fn build_http_client(proxy_url: Option<&str>) -> Result<reqwest::Client, String> {
    build_http_client_with_read_timeout(proxy_url, HTTP_READ_TIMEOUT)
}

/// 为已通过白名单与安全边界校验的受控本机回环流构建专用直连客户端（不走代理、不挂外链 DNS 拦截器）。
pub fn build_loopback_direct_client(
    read_timeout: Duration,
    follow_redirects: bool,
) -> Result<reqwest::Client, String> {
    let redirect = if follow_redirects {
        crate::runtime::cookie_jar::safe_external_redirect_policy()
    } else {
        reqwest::redirect::Policy::none()
    };
    reqwest::Client::builder()
        .user_agent("Coda-Omni/0.1 (Noncommercial)")
        .connect_timeout(HTTP_CONNECT_TIMEOUT)
        .read_timeout(read_timeout)
        .redirect(redirect)
        .no_proxy()
        .build()
        .map_err(|e| format!("初始化本机回环 HTTP 客户端失败: {e}"))
}

/// 代理路径 DNS 预检（可注入解析器便于单测）。
/// 策略边界：本地 DNS 成功返回时，空解析结果或任一私网/回环/保留 IP 一律 fail-closed 拒绝；
/// 仅在代理模式且本地 DNS 不可达或超时（如国内直连 DNS 无法解析海外域名）时交由上游代理处理，不宣称全场景 DNS fail-closed。
pub async fn preflight_proxy_dns_with<F, Fut>(raw_url: &str, lookup: F) -> Result<(), String>
where
    F: FnOnce(String, u16) -> Fut,
    Fut: std::future::Future<Output = std::io::Result<Vec<std::net::SocketAddr>>>,
{
    if !crate::runtime::cookie_jar::is_safe_external_url(raw_url) {
        return Err("目标地址不允许（SSRF 防护）".to_string());
    }
    let parsed = reqwest::Url::parse(raw_url).map_err(|_| "无效的目标地址".to_string())?;
    let Some(url::Host::Domain(domain)) = parsed.host() else {
        return Ok(());
    };
    let host = domain.trim_end_matches('.').to_string();
    let port = parsed.port_or_known_default().unwrap_or(80);
    if let Ok(Ok(addrs)) = tokio::time::timeout(Duration::from_secs(2), lookup(host, port)).await {
        if addrs.is_empty() {
            return Err("目标域名 DNS 解析结果为空，已拒绝通过代理转发（SSRF 防护）".to_string());
        }
        crate::runtime::cookie_jar::filter_safe_resolved_addrs(addrs)
            .map_err(|_| "目标域名解析到内网或受限地址（SSRF 防护）".to_string())?;
    }
    Ok(())
}

/// 在通过上游代理转发前对目标域名执行安全 DNS 预检，阻断解析至私网/回环的 DNS 绕过。
pub async fn preflight_proxy_dns(raw_url: &str) -> Result<(), String> {
    preflight_proxy_dns_with(raw_url, |host, port| async move {
        let iter = tokio::net::lookup_host((host.as_str(), port)).await?;
        Ok(iter.collect())
    })
    .await
}

pub(crate) fn is_retryable_reqwest_error(err: &reqwest::Error) -> bool {
    if err.is_builder() {
        return false;
    }
    let msg = err.to_string();
    if msg.contains("SSRF") || msg.contains("不允许") || msg.contains("重定向") {
        return false;
    }
    err.is_connect() || err.is_timeout() || err.is_request() || err.is_body()
}

/// 支持自定义读空闲超时的防 SSRF 客户端构建器（供本机解码流放宽首包等待时间）。
pub fn build_http_client_with_read_timeout(
    proxy_url: Option<&str>,
    read_timeout: Duration,
) -> Result<reqwest::Client, String> {
    let proxy_host = extract_proxy_host(proxy_url);
    let mut builder = reqwest::Client::builder()
        .user_agent("Coda-Omni/0.1 (Noncommercial)")
        .connect_timeout(HTTP_CONNECT_TIMEOUT)
        .read_timeout(read_timeout)
        .pool_idle_timeout(Duration::from_secs(30))
        .tcp_keepalive(Duration::from_secs(30))
        .redirect(crate::runtime::cookie_jar::safe_external_redirect_policy())
        .dns_resolver(std::sync::Arc::new(
            crate::runtime::cookie_jar::SafeExternalDnsResolver::new(proxy_host),
        ))
        .no_proxy();
    if let Some(raw) = proxy_url.filter(|s| !s.trim().is_empty()) {
        let mut proxy = reqwest::Proxy::all(raw)
            .map_err(|e| format!("代理地址无效 ({}): {e}", redact_proxy_url(raw)))?;
        if let Some(no_proxy) = reqwest::NoProxy::from_string(LOOPBACK_NO_PROXY) {
            proxy = proxy.no_proxy(Some(no_proxy));
        }
        builder = builder.proxy(proxy);
    }
    builder
        .build()
        .map_err(|e| format!("初始化 HTTP 客户端失败: {e}"))
}

pub fn normalize_detected_proxy(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    if trimmed.contains("://") {
        return Some(trimmed.to_string());
    }
    // 处理 Windows 多协议格式："http=127.0.0.1:7890;https=127.0.0.1:7890;socks=127.0.0.1:7891"
    if trimmed.contains('=') {
        let mut chosen_https = None;
        let mut chosen_http = None;
        let mut chosen_socks = None;
        for part in trimmed.split(';') {
            let Some((k, v)) = part.trim().split_once('=') else {
                continue;
            };
            let val = v.trim();
            if val.is_empty() {
                continue;
            }
            match k.trim().to_ascii_lowercase().as_str() {
                "https" => chosen_https = Some(format!("http://{val}")),
                "http" => chosen_http = Some(format!("http://{val}")),
                "socks" | "socks5" => chosen_socks = Some(format!("socks5h://{val}")),
                _ => {}
            }
        }
        return chosen_https.or(chosen_http).or(chosen_socks);
    }
    Some(format!("http://{trimmed}"))
}

fn detect_system_proxy_uncached() -> Option<String> {
    for key in [
        "HTTPS_PROXY",
        "https_proxy",
        "ALL_PROXY",
        "all_proxy",
        "HTTP_PROXY",
        "http_proxy",
    ] {
        if let Ok(val) = std::env::var(key) {
            if let Some(norm) = normalize_detected_proxy(&val) {
                return Some(norm);
            }
        }
    }
    #[cfg(target_os = "windows")]
    {
        if let Some(win_proxy) = detect_windows_registry_proxy() {
            return Some(win_proxy);
        }
    }
    None
}

/// 读取当前系统代理缓存代数，供故障重试按代数合并并发探测。
pub fn current_system_proxy_generation() -> u64 {
    SYS_PROXY_CACHE
        .lock()
        .ok()
        .and_then(|g| g.as_ref().map(|s| s.generation))
        .unwrap_or(0)
}

/// 带短时 TTL 缓存与单飞互斥的系统代理探测，避免并发缓存失效惊群重复调用 reg.exe。
pub fn detect_system_proxy() -> Option<String> {
    detect_system_proxy_coalesced(SYS_PROXY_CACHE_TTL)
}

/// 按最小刷新间隔合并并发代理探测。
pub fn detect_system_proxy_coalesced(min_age: Duration) -> Option<String> {
    let now = Instant::now();
    if let Ok(guard) = SYS_PROXY_CACHE.lock() {
        if let Some(ref state) = *guard {
            if now.duration_since(state.refreshed_at) < min_age {
                return state.proxy.clone();
            }
        }
    }
    let _singleflight = SYS_PROXY_REFRESH_LOCK.lock().ok();
    let now = Instant::now();
    if let Ok(guard) = SYS_PROXY_CACHE.lock() {
        if let Some(ref state) = *guard {
            if now.duration_since(state.refreshed_at) < min_age {
                return state.proxy.clone();
            }
        }
    }
    let fresh = detect_system_proxy_uncached();
    if let Ok(mut guard) = SYS_PROXY_CACHE.lock() {
        let next_gen = guard.as_ref().map_or(1, |s| s.generation.wrapping_add(1).max(1));
        *guard = Some(SysProxyCacheState {
            generation: next_gen,
            refreshed_at: Instant::now(),
            proxy: fresh.clone(),
            last_failure_probe: None,
        });
    }
    fresh
}

/// 连接故障触发的单飞系统代理刷新：若已有并发请求刷新至更新代数则直接复用；
/// 否则立即重测一次（不受正常启动缓存 500ms 遮蔽），仅在同一死代理连续失败时按 `cooldown` 节流防惊群。
pub fn detect_system_proxy_on_failure(before_gen: u64, cooldown: Duration) -> Option<String> {
    if let Ok(guard) = SYS_PROXY_CACHE.lock() {
        if let Some(ref state) = *guard {
            if state.generation > before_gen {
                return state.proxy.clone();
            }
        }
    }
    let _singleflight = SYS_PROXY_REFRESH_LOCK.lock().ok();
    let now = Instant::now();
    if let Ok(guard) = SYS_PROXY_CACHE.lock() {
        if let Some(ref state) = *guard {
            if state.generation > before_gen {
                return state.proxy.clone();
            }
            if state
                .last_failure_probe
                .is_some_and(|at| now.duration_since(at) < cooldown)
            {
                return state.proxy.clone();
            }
        }
    }
    let fresh = detect_system_proxy_uncached();
    if let Ok(mut guard) = SYS_PROXY_CACHE.lock() {
        let prev_proxy = guard.as_ref().and_then(|s| s.proxy.clone());
        let next_gen = guard.as_ref().map_or(1, |s| s.generation.wrapping_add(1).max(1));
        let unchanged = prev_proxy == fresh;
        *guard = Some(SysProxyCacheState {
            generation: next_gen,
            refreshed_at: Instant::now(),
            proxy: fresh.clone(),
            last_failure_probe: unchanged.then(Instant::now),
        });
    }
    fresh
}

/// 强制重新探测系统代理并刷新缓存（受单飞互斥保护）。
pub fn detect_system_proxy_fresh() -> Option<String> {
    let _singleflight = SYS_PROXY_REFRESH_LOCK.lock().ok();
    let fresh = detect_system_proxy_uncached();
    if let Ok(mut guard) = SYS_PROXY_CACHE.lock() {
        let next_gen = guard.as_ref().map_or(1, |s| s.generation.wrapping_add(1).max(1));
        *guard = Some(SysProxyCacheState {
            generation: next_gen,
            refreshed_at: Instant::now(),
            proxy: fresh.clone(),
            last_failure_probe: None,
        });
    }
    fresh
}

#[cfg(target_os = "windows")]
fn detect_windows_registry_proxy() -> Option<String> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let out = std::process::Command::new("reg")
        .args([
            "query",
            r"HKCU\Software\Microsoft\Windows\CurrentVersion\Internet Settings",
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let mut enabled = false;
    let mut server = String::new();
    for line in text.lines() {
        let t = line.trim();
        if t.starts_with("ProxyEnable") && (t.contains("0x1") || t.ends_with(" 1")) {
            enabled = true;
        } else if t.starts_with("ProxyServer") {
            let parts: Vec<&str> = t.split_whitespace().collect();
            if parts.len() >= 3 {
                server = parts[2..].join(" ");
            }
        }
    }
    if enabled && !server.is_empty() {
        normalize_detected_proxy(&server)
    } else {
        None
    }
}

/// 强制将 HTTPS `localhost` 与 `localhost.*` 的本机快捷协议域名直连到 127.0.0.1，避免 Fake-IP 代理干扰或 DNS 重绑定风险。
pub fn local_loopback_override(raw_url: &str) -> Option<(String, std::net::SocketAddr)> {
    let parsed = reqwest::Url::parse(raw_url).ok()?;
    if parsed.scheme() != "https" {
        return None;
    }
    let host = parsed.host_str()?.to_ascii_lowercase();
    if host == "localhost" || host.starts_with("localhost.") {
        let port = parsed.port_or_known_default().unwrap_or(443);
        let addr = std::net::SocketAddr::from(([127, 0, 0, 1], port));
        return Some((host, addr));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loopback_and_overseas_media_hosts_are_classified_cleanly() {
        assert!(is_loopback_url("http://127.0.0.1:4318/api/health"));
        assert!(is_loopback_url("http://localhost:4318/test"));
        assert!(is_loopback_url("https://[::1]:8443/local"));
        assert!(!is_loopback_url("https://is1-ssl.mzstatic.com/image/thumb/a.jpg"));

        assert!(is_overseas_host("https://is1-ssl.mzstatic.com/image/thumb/a.jpg"));
        assert!(is_overseas_host("https://api.music.apple.com/v1/catalog/us/songs"));
        assert!(is_overseas_host("https://i.scdn.co/image/abc"));
        assert!(is_overseas_host("https://cdn.jsdelivr.net/gh/demo/pack@main/dist/catalog.json"));
        assert!(is_overseas_host("https://fastly.jsdelivr.net/gh/demo/pack@main/dist/catalog.json"));
        assert!(is_overseas_host("https://gcore.jsdelivr.net/gh/demo/pack@main/dist/catalog.json"));
        assert!(is_overseas_host("https://demo.github.io/pack/catalog.json"));
        assert!(is_overseas_host("https://demo.pages.dev/catalog.json"));
        assert!(is_overseas_host("https://github.com./owner/repo"));
        assert!(is_overseas_host("https://cdn.jsdelivr.net./gh/demo/pack@main/dist/catalog.json"));
        assert!(!is_overseas_host("https://evil-github.com/owner/repo"));
        assert!(!is_overseas_host("https://github.com.evil.test/owner/repo"));
        assert!(!is_overseas_host("https://evil-jsdelivr.net/gh/demo/pack"));
        assert!(!is_overseas_host("http://127.0.0.1:10808/api"));
        assert!(!is_overseas_host("https://p1.music.126.net/cover.jpg"));
    }

    #[test]
    fn local_loopback_override_pins_https_localhost_subdomains_only() {
        let (host, addr) = local_loopback_override("https://localhost.example.test:4301/check")
            .expect("should pin localhost subdomain");
        assert_eq!(host, "localhost.example.test");
        assert_eq!(addr, std::net::SocketAddr::from(([127, 0, 0, 1], 4301)));

        let (plain_host, plain_addr) =
            local_loopback_override("https://localhost/ping").expect("should pin localhost");
        assert_eq!(plain_host, "localhost");
        assert_eq!(plain_addr.port(), 443);

        assert!(local_loopback_override("http://localhost:4301/check").is_none());
        assert!(local_loopback_override("http://localhost.example.test:4301/check").is_none());
        assert!(local_loopback_override("https://example.test:4301/check").is_none());
        assert!(local_loopback_override("https://127.0.0.1:4301/check").is_none());
    }

    #[tokio::test]
    async fn proxied_client_connects_through_loopback_proxy_with_safe_dns_resolver() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let proxy_server = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut buf = [0u8; 1024];
            let n = socket.read(&mut buf).await.unwrap();
            let req = String::from_utf8_lossy(&buf[..n]);
            assert!(
                req.contains("audio-ssl.itunes.apple.com"),
                "代理服务端应收到海外目标请求: {req}"
            );
            let resp = "HTTP/1.1 206 Partial Content\r\nContent-Type: audio/x-m4p\r\nContent-Range: bytes 0-3/4\r\nContent-Length: 4\r\nConnection: close\r\n\r\nftyp";
            let _ = socket.write_all(resp.as_bytes()).await;
        });

        let proxy_url = format!("http://127.0.0.1:{}", addr.port());
        let client = build_http_client(Some(&proxy_url)).unwrap();
        let resp = client
            .get("http://audio-ssl.itunes.apple.com/preview.m4a")
            .header("Range", "bytes=0-3")
            .send()
            .await
            .expect("带 SafeExternalDnsResolver 的代理客户端应正常连通本机 127.0.0.1 代理");
        assert_eq!(resp.status().as_u16(), 206);
        assert_eq!(resp.bytes().await.unwrap().as_ref(), b"ftyp");
        let _ = proxy_server.await;
    }

    #[tokio::test]
    async fn safe_dns_resolver_still_blocks_direct_loopback_without_proxy() {
        let client = build_http_client(None).unwrap();
        let err = client
            .get("http://localhost:1/blocked")
            .send()
            .await
            .unwrap_err();
        assert!(err.is_connect() || err.to_string().contains("SSRF"), "直连回环域名必须被拦截: {err}");
    }

    #[test]
    fn failure_refresh_probes_immediately_after_fresh_detect_and_coalesces_by_generation() {
        let prev = std::env::var("HTTPS_PROXY").ok();
        std::env::set_var("HTTPS_PROXY", "http://127.0.0.1:49101");
        assert_eq!(detect_system_proxy_fresh().as_deref(), Some("http://127.0.0.1:49101"));
        let gen1 = current_system_proxy_generation();

        // 模拟 Linux 毫秒级 ECONNREFUSED：距上次 fresh 探测不足 1ms，代理已切换时故障刷新必须立即读到新代理。
        std::env::set_var("HTTPS_PROXY", "http://127.0.0.1:49102");
        let refreshed = detect_system_proxy_on_failure(gen1, Duration::from_millis(500));
        assert_eq!(refreshed.as_deref(), Some("http://127.0.0.1:49102"));
        let gen2 = current_system_proxy_generation();
        assert!(gen2 > gen1);

        // 同批并发请求仍携带旧代数 gen1 进入故障刷新时，直接复用 gen2 结果而不重复探测。
        std::env::set_var("HTTPS_PROXY", "http://127.0.0.1:49103");
        assert_eq!(
            detect_system_proxy_on_failure(gen1, Duration::from_millis(500)).as_deref(),
            Some("http://127.0.0.1:49102")
        );

        match prev {
            Some(v) => std::env::set_var("HTTPS_PROXY", v),
            None => std::env::remove_var("HTTPS_PROXY"),
        }
        let _ = detect_system_proxy_fresh();
    }
}
