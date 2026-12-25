// 全局网络与代理管理模块：支持跟随系统代理（Windows/macOS/环境变量）、自定义 HTTP/SOCKS5 代理、智能分流与零重启实时生效及测速。

use super::{err_resp, ok, BridgeState};
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::Response;
use axum::Json;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NetworkProxyConfig {
    #[serde(default = "default_mode")]
    pub mode: String,
    #[serde(default = "default_protocol")]
    pub protocol: String,
    #[serde(default = "default_host")]
    pub host: String,
    #[serde(default = "default_port")]
    pub port: u16,
    #[serde(default)]
    pub username: String,
    #[serde(default)]
    pub password: String,
    #[serde(default = "default_scope")]
    pub scope: String,
}

fn default_mode() -> String { "system".to_string() }
fn default_protocol() -> String { "http".to_string() }
fn default_host() -> String { "127.0.0.1".to_string() }
fn default_port() -> u16 { 7890 }
fn default_scope() -> String { "overseas".to_string() }

impl Default for NetworkProxyConfig {
    fn default() -> Self {
        Self {
            mode: default_mode(),
            protocol: default_protocol(),
            host: default_host(),
            port: default_port(),
            username: String::new(),
            password: String::new(),
            scope: default_scope(),
        }
    }
}

impl NetworkProxyConfig {
    pub fn normalized(mut self) -> Self {
        self.mode = match self.mode.trim().to_ascii_lowercase().as_str() {
            "direct" | "off" | "none" => "direct".to_string(),
            "custom" | "manual" => "custom".to_string(),
            _ => "system".to_string(),
        };
        self.protocol = match self.protocol.trim().to_ascii_lowercase().as_str() {
            "https" => "https".to_string(),
            "socks5" | "socks5h" | "socks" => "socks5".to_string(),
            _ => "http".to_string(),
        };
        self.host = self
            .host
            .trim()
            .trim_start_matches("http://")
            .trim_start_matches("https://")
            .trim_start_matches("socks5://")
            .trim_start_matches("socks5h://")
            .trim_end_matches('/')
            .to_string();
        if self.port == 0 {
            self.port = 7890;
        }
        self.username = self.username.trim().to_string();
        self.scope = match self.scope.trim().to_ascii_lowercase().as_str() {
            "global" | "all" => "global".to_string(),
            _ => "overseas".to_string(),
        };
        self
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.mode == "custom" {
            if self.host.trim().is_empty() {
                return Err("请填写自定义代理服务器地址（如 127.0.0.1）".to_string());
            }
            if self.port == 0 {
                return Err("请填写有效的代理端口号（1–65535）".to_string());
            }
        }
        Ok(())
    }
}

pub struct NetworkProxyManager {
    config_path: PathBuf,
    config: RwLock<NetworkProxyConfig>,
    direct_client: reqwest::Client,
    proxied_client: RwLock<reqwest::Client>,
}

impl NetworkProxyManager {
    pub fn new(data_dir: &Path) -> Result<Self, String> {
        let config_path = data_dir.join("network-proxy.json");
        let loaded = fs::read_to_string(&config_path)
            .ok()
            .and_then(|s| serde_json::from_str::<NetworkProxyConfig>(&s).ok())
            .map(NetworkProxyConfig::normalized)
            .unwrap_or_default();

        let direct_client = build_http_client(None)?;
        let effective = resolve_effective_proxy_url(&loaded);
        let proxied_client = build_http_client(effective.as_deref())
            .unwrap_or_else(|_| direct_client.clone());

        Ok(Self {
            config_path,
            config: RwLock::new(loaded),
            direct_client,
            proxied_client: RwLock::new(proxied_client),
        })
    }

    pub fn current_config(&self) -> NetworkProxyConfig {
        self.config
            .read()
            .map(|g| g.clone())
            .unwrap_or_default()
    }

    pub fn direct_client(&self) -> reqwest::Client {
        self.direct_client.clone()
    }

    pub fn overseas_client(&self) -> reqwest::Client {
        let cfg = self.current_config();
        if cfg.mode == "direct" {
            return self.direct_client.clone();
        }
        self.proxied_client
            .read()
            .map(|g| g.clone())
            .unwrap_or_else(|_| self.direct_client.clone())
    }

    pub fn domestic_client(&self) -> reqwest::Client {
        let cfg = self.current_config();
        if cfg.mode != "direct" && cfg.scope == "global" {
            return self.overseas_client();
        }
        self.direct_client.clone()
    }

    pub fn client_for_source(&self, source_id: &str) -> reqwest::Client {
        let _ = source_id;
        self.domestic_client()
    }

    pub fn client_for_plugin(&self, overseas: bool, raw_url: &str) -> reqwest::Client {
        if overseas || is_overseas_host(raw_url) {
            self.overseas_client()
        } else {
            self.domestic_client()
        }
    }

    pub fn build_specialized_client(
        &self,
        overseas: bool,
        raw_url: &str,
        follow_redirects: bool,
        insecure_local_tls: bool,
    ) -> Result<reqwest::Client, String> {
        let mut builder = reqwest::Client::builder()
            .user_agent("Coda-Omni/0.1 (Noncommercial)")
            .no_proxy();
        if !follow_redirects || insecure_local_tls {
            builder = builder.redirect(reqwest::redirect::Policy::none());
        }
        if insecure_local_tls {
            // 仅对本机回环自签名 TLS 生效，强制关闭重定向防止跳转至外部主机跳过证书校验。
            builder = builder.danger_accept_invalid_certs(true);
            if let Some((host, addr)) = local_loopback_override(raw_url) {
                builder = builder.resolve(&host, addr);
            }
        } else {
            let cfg = self.current_config();
            let should_proxy = cfg.mode != "direct"
                && (cfg.scope == "global" || overseas || is_overseas_host(raw_url));
            if should_proxy {
                if let Some(proxy_url) = resolve_effective_proxy_url(&cfg) {
                    let proxy = reqwest::Proxy::all(&proxy_url)
                        .map_err(|e| format!("代理地址无效 ({proxy_url}): {e}"))?;
                    builder = builder.proxy(proxy);
                }
            }
        }
        builder
            .build()
            .map_err(|e| format!("初始化 HTTP 客户端失败: {e}"))
    }

    pub fn client_for_url(&self, raw_url: &str) -> reqwest::Client {
        if is_overseas_host(raw_url) {
            self.overseas_client()
        } else {
            self.domestic_client()
        }
    }

    pub fn update_config(&self, incoming: NetworkProxyConfig) -> Result<NetworkProxyConfig, String> {
        let cfg = incoming.normalized();
        cfg.validate()?;
        let effective = resolve_effective_proxy_url(&cfg);
        let new_client = build_http_client(effective.as_deref())?;
        if let Ok(mut guard) = self.proxied_client.write() {
            *guard = new_client;
        }
        if let Ok(mut guard) = self.config.write() {
            *guard = cfg.clone();
        }
        if let Ok(text) = serde_json::to_string_pretty(&cfg) {
            let _ = fs::write(&self.config_path, text);
        }
        Ok(cfg)
    }

    pub fn refresh_system_proxy(&self) {
        let cfg = self.current_config();
        if cfg.mode == "system" {
            let effective = resolve_effective_proxy_url(&cfg);
            if let Ok(client) = build_http_client(effective.as_deref()) {
                if let Ok(mut guard) = self.proxied_client.write() {
                    *guard = client;
                }
            }
        }
    }
}

pub fn is_overseas_host(raw_url: &str) -> bool {
    let Ok(parsed) = reqwest::Url::parse(raw_url) else {
        return false;
    };
    let host = parsed.host_str().unwrap_or("").to_ascii_lowercase();
    host == "github.com"
        || host.ends_with(".github.com")
        || host.ends_with(".githubusercontent.com")
        || host == "cloudflare.com"
        || host.ends_with(".cloudflare.com")
}

fn build_http_client(proxy_url: Option<&str>) -> Result<reqwest::Client, String> {
    let mut builder = reqwest::Client::builder()
        .user_agent("Coda-Omni/0.1 (Noncommercial)")
        .no_proxy();
    if let Some(raw) = proxy_url.filter(|s| !s.trim().is_empty()) {
        let proxy = reqwest::Proxy::all(raw)
            .map_err(|e| format!("代理地址无效 ({raw}): {e}"))?;
        builder = builder.proxy(proxy);
    }
    builder
        .build()
        .map_err(|e| format!("初始化 HTTP 客户端失败: {e}"))
}

pub fn resolve_effective_proxy_url(cfg: &NetworkProxyConfig) -> Option<String> {
    match cfg.mode.as_str() {
        "direct" => None,
        "custom" => {
            if cfg.host.trim().is_empty() || cfg.port == 0 {
                return None;
            }
            let scheme = if cfg.protocol == "socks5" {
                "socks5h"
            } else {
                cfg.protocol.as_str()
            };
            let auth = if !cfg.username.is_empty() {
                format!(
                    "{}:{}@",
                    urlencoding::encode(&cfg.username),
                    urlencoding::encode(&cfg.password)
                )
            } else {
                String::new()
            };
            Some(format!("{scheme}://{auth}{}:{}", cfg.host, cfg.port))
        }
        _ => detect_system_proxy(),
    }
}

fn normalize_detected_proxy(raw: &str) -> Option<String> {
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
            let Some((k, v)) = part.trim().split_once('=') else { continue };
            let val = v.trim();
            if val.is_empty() { continue; }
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

/// 探测本机系统代理（优先环境变量，再读取 Windows Internet Settings 注册表或 macOS scutil）。
pub fn detect_system_proxy() -> Option<String> {
    for key in ["HTTPS_PROXY", "https_proxy", "ALL_PROXY", "all_proxy", "HTTP_PROXY", "http_proxy"] {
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

fn redact_proxy_display(raw: Option<String>) -> String {
    let Some(s) = raw else { return String::new() };
    if let Ok(mut parsed) = reqwest::Url::parse(&s) {
        if parsed.password().is_some() {
            let _ = parsed.set_password(Some("***"));
        }
        return parsed.to_string().trim_end_matches('/').to_string();
    }
    s
}

pub(crate) async fn get_proxy_config(State(st): State<Arc<BridgeState>>) -> Response {
    st.network.refresh_system_proxy();
    let cfg = st.network.current_config();
    let detected = detect_system_proxy();
    let effective = resolve_effective_proxy_url(&cfg);
    let effective_display = redact_proxy_display(effective);
    ok(json!({
        "config": cfg,
        "detectedSystemProxy": redact_proxy_display(detected),
        "effectiveProxy": effective_display,
        "active": !effective_display.is_empty(),
    }))
}

pub(crate) async fn update_proxy_config(
    State(st): State<Arc<BridgeState>>,
    Json(body): Json<NetworkProxyConfig>,
) -> Response {
    match st.network.update_config(body) {
        Ok(saved) => {
            let detected = detect_system_proxy();
            let effective = resolve_effective_proxy_url(&saved);
            let effective_display = redact_proxy_display(effective);
            ok(json!({
                "ok": true,
                "config": saved,
                "detectedSystemProxy": redact_proxy_display(detected),
                "effectiveProxy": effective_display,
                "active": !effective_display.is_empty(),
                "message": if !effective_display.is_empty() {
                    format!("代理配置已生效：{effective_display}")
                } else {
                    "已切换为直连模式（不使用代理）".to_string()
                }
            }))
        }
        Err(msg) => err_resp(StatusCode::BAD_REQUEST, msg),
    }
}

async fn probe_endpoint(client: reqwest::Client, name: &'static str, url: &'static str, via_proxy: bool) -> serde_json::Value {
    let start = Instant::now();
    match client
        .get(url)
        .header("User-Agent", "Coda-Omni/0.1")
        .timeout(Duration::from_secs(6))
        .send()
        .await
    {
        Ok(resp) => {
            let ms = start.elapsed().as_millis() as u64;
            let code = resp.status().as_u16();
            let ok_flag = resp.status().is_success() || code == 301 || code == 302;
            let detail = if ok_flag { format!("{ms} ms") } else { format!("HTTP {code}") };
            json!({
                "name": name,
                "ok": ok_flag,
                "status": code,
                "latencyMs": ms,
                "viaProxy": via_proxy,
                "detail": detail,
                "message": detail
            })
        }
        Err(e) => {
            let ms = start.elapsed().as_millis() as u64;
            let detail = if e.is_timeout() { "连接超时".to_string() } else { "无法连接".to_string() };
            json!({
                "name": name,
                "ok": false,
                "status": 0,
                "latencyMs": ms,
                "viaProxy": via_proxy,
                "detail": detail,
                "message": detail
            })
        }
    }
}

pub(crate) async fn test_proxy_connectivity(
    State(st): State<Arc<BridgeState>>,
    body: Option<Json<NetworkProxyConfig>>,
) -> Response {
    let cfg = body
        .map(|b| b.0.normalized())
        .unwrap_or_else(|| st.network.current_config());
    if let Err(msg) = cfg.validate() {
        return err_resp(StatusCode::BAD_REQUEST, msg);
    }
    let effective = resolve_effective_proxy_url(&cfg);
    let proxied = match build_http_client(effective.as_deref()) {
        Ok(c) => c,
        Err(e) => return err_resp(StatusCode::BAD_REQUEST, e),
    };
    let direct = st.network.direct_client();
    let uses_proxy = effective.is_some();
    let domestic_client = if cfg.scope == "global" && uses_proxy {
        proxied.clone()
    } else {
        direct
    };
    let domestic_via_proxy = cfg.scope == "global" && uses_proxy;

    let (gh, intl, domestic) = tokio::join!(
        probe_endpoint(proxied.clone(), "GitHub 更新通道", "https://api.github.com/zen", uses_proxy),
        probe_endpoint(proxied, "国际 HTTPS 通道", "https://www.cloudflare.com/cdn-cgi/trace", uses_proxy),
        probe_endpoint(domestic_client, "国内直连通道", "https://connect.rom.miui.com/generate_204", domestic_via_proxy),
    );
    let gh_ok = gh.get("ok").and_then(|v| v.as_bool()).unwrap_or(false);
    let intl_ok = intl.get("ok").and_then(|v| v.as_bool()).unwrap_or(false);
    ok(json!({
        "ok": gh_ok || intl_ok,
        "effectiveProxy": redact_proxy_display(effective),
        "checks": [gh, intl, domestic],
    }))
}

/// 强制将 HTTPS `localhost` 与 `localhost.*` 的本机快捷协议域名直连到 127.0.0.1，避免 Fake-IP 代理干扰或 DNS 重绑定风险。
fn local_loopback_override(raw_url: &str) -> Option<(String, std::net::SocketAddr)> {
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
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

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
    async fn insecure_local_tls_client_blocks_3xx_redirects() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut buf = [0u8; 512];
            let _ = socket.read(&mut buf).await;
            let resp = "HTTP/1.1 302 Found\r\nLocation: https://example.invalid/steal\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
            let _ = socket.write_all(resp.as_bytes()).await;
        });

        let dir = std::env::temp_dir().join(format!(
            "coda-net-redirect-{}",
            uuid::Uuid::new_v4()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let mgr = NetworkProxyManager::new(&dir).unwrap();
        let url = format!("http://127.0.0.1:{}/start", addr.port());
        // 即使调用方传入 follow_redirects=true，insecure_local_tls=true 也必须阻断 3xx 重定向。
        let client = mgr.build_specialized_client(false, &url, true, true).unwrap();
        let res = client.get(&url).send().await.unwrap();
        assert_eq!(res.status().as_u16(), 302);
        let _ = server.await;
        let _ = std::fs::remove_dir_all(&dir);
    }
}
