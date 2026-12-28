// 全局网络与代理管理模块：支持跟随系统代理（Windows/macOS/环境变量）、自定义 HTTP/SOCKS5 代理、智能分流与零重启实时生效及测速。

use super::network_sys::{
    build_http_client, build_loopback_direct_client, current_system_proxy_generation,
    detect_system_proxy_on_failure, extract_proxy_host, is_loopback_url, local_loopback_override,
    preflight_proxy_dns, redact_proxy_url,
};
pub use super::network_sys::{
    detect_system_proxy, detect_system_proxy_fresh, is_loopback_url as is_loopback_url_for_catalog,
    is_overseas_host, preflight_proxy_dns_with,
};
use super::{err_resp, ok, BridgeState};
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::Response;
use axum::Json;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::fs;
use std::future::Future;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};

struct AbortOnDrop<T>(tokio::task::JoinHandle<T>);

impl<T> Drop for AbortOnDrop<T> {
    fn drop(&mut self) {
        self.0.abort();
    }
}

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
    #[serde(default, rename = "clearPassword", skip_serializing)]
    pub clear_password: bool,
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
            clear_password: false,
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
    loopback_stream_client: reqwest::Client,
    proxied_client: RwLock<(Option<String>, reqwest::Client)>,
    proxy_rebuild_lock: Mutex<()>,
    io_handle: RwLock<Option<tokio::runtime::Handle>>,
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
        let loopback_stream_client = build_loopback_direct_client(Duration::from_secs(60), true)
            .unwrap_or_else(|_| direct_client.clone());
        let effective = resolve_effective_proxy_url(&loaded);
        let proxied_client = build_http_client(effective.as_deref())
            .unwrap_or_else(|_| direct_client.clone());

        Ok(Self {
            config_path,
            config: RwLock::new(loaded),
            direct_client,
            loopback_stream_client,
            proxied_client: RwLock::new((effective, proxied_client)),
            proxy_rebuild_lock: Mutex::new(()),
            io_handle: RwLock::new(tokio::runtime::Handle::try_current().ok()),
        })
    }

    /// 绑定主多线程 Tokio 运行时句柄，确保所有共享 reqwest 连接都在同一 I/O 运行时上驱动与复用。
    pub fn bind_io_handle(&self, handle: tokio::runtime::Handle) {
        if let Ok(mut guard) = self.io_handle.write() {
            if guard.is_none() {
                *guard = Some(handle);
            }
        }
    }

    /// 在主多线程 Tokio 运行时上执行网络异步任务；调用方取消或丢弃时立即中止对应任务。
    pub async fn run_io<F, T>(&self, fut: F) -> Result<T, String>
    where
        F: Future<Output = T> + Send + 'static,
        T: Send + 'static,
    {
        let handle = self.io_handle.read().ok().and_then(|g| g.clone());
        if let Some(rt) = handle {
            let mut guard = AbortOnDrop(rt.spawn(fut));
            (&mut guard.0)
                .await
                .map_err(|e| format!("网络 I/O 任务中断: {e}"))
        } else {
            Ok(fut.await)
        }
    }

    pub fn current_config(&self) -> NetworkProxyConfig { self.config.read().map(|g| g.clone()).unwrap_or_default() }
    pub fn direct_client(&self) -> reqwest::Client { self.direct_client.clone() }
    pub fn loopback_stream_client(&self) -> reqwest::Client { self.loopback_stream_client.clone() }
    pub fn controlled_loopback_client(&self, follow_redirects: bool) -> Result<reqwest::Client, String> {
        if follow_redirects { Ok(self.loopback_stream_client.clone()) } else { build_loopback_direct_client(Duration::from_secs(20), false) }
    }
    pub fn will_use_proxy(&self, overseas: bool, raw_url: &str) -> bool {
        if !crate::runtime::cookie_jar::is_safe_external_url(raw_url) { return false; }
        let cfg = self.current_config();
        if cfg.mode == "direct" || !(cfg.scope == "global" || overseas || is_overseas_host(raw_url)) { return false; }
        if cfg.mode == "system" { self.sync_system_proxy(false); }
        self.proxied_client.read().map(|g| g.0.is_some()).unwrap_or(false)
    }
    pub async fn preflight_proxy_target_dns(&self, overseas: bool, raw_url: &str) -> Result<(), String> {
        if !self.will_use_proxy(overseas, raw_url) { return Ok(()); }
        preflight_proxy_dns(raw_url).await
    }
    pub fn overseas_client(&self) -> reqwest::Client {
        if self.current_config().mode == "direct" { return self.direct_client.clone(); }
        self.sync_system_proxy(false);
        self.proxied_client.read().map(|g| g.1.clone()).unwrap_or_else(|_| self.direct_client.clone())
    }
    pub fn domestic_client(&self) -> reqwest::Client {
        let cfg = self.current_config();
        if cfg.mode != "direct" && cfg.scope == "global" { return self.overseas_client(); }
        self.direct_client.clone()
    }
    pub fn client_for_source(&self, _source_id: &str) -> reqwest::Client { self.domestic_client() }

    pub fn client_for_plugin(&self, overseas: bool, raw_url: &str) -> reqwest::Client {
        if !crate::runtime::cookie_jar::is_safe_external_url(raw_url) {
            return self.direct_client.clone();
        }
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
            .connect_timeout(Duration::from_secs(10))
            .read_timeout(Duration::from_secs(20))
            .no_proxy();
        if !follow_redirects || insecure_local_tls {
            builder = builder.redirect(reqwest::redirect::Policy::none());
        } else {
            builder = builder.redirect(crate::runtime::cookie_jar::safe_external_redirect_policy());
        }
        if insecure_local_tls {
            // 仅对本机回环自签名 TLS 生效，强制关闭重定向防止跳转至外部主机跳过证书校验。
            builder = builder.danger_accept_invalid_certs(true);
            if let Some((host, addr)) = local_loopback_override(raw_url) {
                builder = builder.resolve(&host, addr);
            }
        } else {
            let mut proxy_host = None;
            if crate::runtime::cookie_jar::is_safe_external_url(raw_url) {
                let cfg = self.current_config();
                let should_proxy = cfg.mode != "direct"
                    && (cfg.scope == "global" || overseas || is_overseas_host(raw_url));
                if should_proxy {
                    if let Some(proxy_url) = resolve_effective_proxy_url(&cfg) {
                        proxy_host = extract_proxy_host(Some(&proxy_url));
                        let mut proxy = reqwest::Proxy::all(&proxy_url)
                            .map_err(|e| format!("代理地址无效 ({}): {e}", redact_proxy_url(&proxy_url)))?;
                        if let Some(no_proxy) =
                            reqwest::NoProxy::from_string("localhost,127.0.0.1,::1,0.0.0.0")
                        {
                            proxy = proxy.no_proxy(Some(no_proxy));
                        }
                        builder = builder.proxy(proxy);
                    }
                }
            }
            builder = builder.dns_resolver(Arc::new(
                crate::runtime::cookie_jar::SafeExternalDnsResolver::new(proxy_host),
            ));
        }
        builder
            .build()
            .map_err(|e| format!("初始化 HTTP 客户端失败: {e}"))
    }

    pub fn client_for_url(&self, raw_url: &str) -> reqwest::Client {
        if !crate::runtime::cookie_jar::is_safe_external_url(raw_url) {
            return self.direct_client.clone();
        }
        if is_overseas_host(raw_url) {
            self.overseas_client()
        } else {
            self.domestic_client()
        }
    }

    pub fn update_config(&self, incoming: NetworkProxyConfig) -> Result<NetworkProxyConfig, String> {
        let prev = self.current_config();
        let cfg = merge_saved_password(incoming, &prev);
        cfg.validate()?;
        if cfg.mode == "system" {
            let _ = detect_system_proxy_fresh();
        }
        let effective = resolve_effective_proxy_url(&cfg);
        let new_client = build_http_client(effective.as_deref())?;
        if let Ok(mut guard) = self.proxied_client.write() {
            *guard = (effective, new_client);
        }
        if let Ok(mut guard) = self.config.write() {
            *guard = cfg.clone();
        }
        if let Ok(text) = serde_json::to_string_pretty(&cfg) {
            let _ = fs::write(&self.config_path, text);
        }
        Ok(cfg)
    }

    fn apply_detected_system_proxy(&self, effective: Option<String>) -> bool {
        if self.proxied_client.read().map(|g| g.0 == effective).unwrap_or(false) { return false; }
        let _rebuild = self.proxy_rebuild_lock.lock().ok();
        if self.proxied_client.read().map(|g| g.0 == effective).unwrap_or(false) { return false; }
        if let Ok(client) = build_http_client(effective.as_deref()) {
            if let Ok(mut guard) = self.proxied_client.write() {
                *guard = (effective, client);
                return true;
            }
        }
        false
    }

    /// 跟随系统代理模式下按 TTL（或强制）同步系统代理，单飞互斥防惊群且仅在变更时重建客户端。
    pub fn sync_system_proxy(&self, force: bool) -> bool {
        if self.current_config().mode != "system" { return false; }
        let effective = if force { detect_system_proxy_fresh() } else { detect_system_proxy() };
        self.apply_detected_system_proxy(effective)
    }

    pub fn refresh_system_proxy(&self) { let _ = self.sync_system_proxy(true); }

    /// 发起 GET：先强制校验外链安全边界（防私网经代理绕过），系统代理故障时合并刷新并重试一次。
    pub async fn get_with_proxy_retry(
        &self,
        raw_url: &str,
        headers: &[(&str, &str)],
        timeout: Duration,
    ) -> Result<reqwest::Response, String> {
        if !crate::runtime::cookie_jar::is_safe_external_url(raw_url) && !is_loopback_url(raw_url) {
            return Err("目标地址不允许（SSRF 防护）".to_string());
        }
        self.preflight_proxy_target_dns(false, raw_url).await?;
        let send_once = |client: reqwest::Client| {
            let mut req = client.get(raw_url).timeout(timeout);
            for (k, v) in headers { req = req.header(*k, *v); }
            req.send()
        };
        let before_gen = current_system_proxy_generation();
        let used_proxy = self.proxied_client.read().ok().and_then(|g| g.0.clone());
        match send_once(self.client_for_url(raw_url)).await {
            Ok(resp) => Ok(resp),
            Err(err) if (err.is_connect() || err.is_timeout()) && self.current_config().mode == "system" => {
                let fresh = tokio::task::spawn_blocking(move || {
                    detect_system_proxy_on_failure(before_gen, Duration::from_millis(500))
                })
                .await
                .unwrap_or(None);
                let _ = self.apply_detected_system_proxy(fresh.clone());
                if fresh == used_proxy { return Err(err.to_string()); }
                self.preflight_proxy_target_dns(false, raw_url).await?;
                send_once(self.client_for_url(raw_url)).await.map_err(|e| e.to_string())
            }
            Err(err) => Err(err.to_string()),
        }
    }
}

/// 合并客户端提交的代理表单与已保存密码：空串或掩码保留原密码，供 PUT 与测速接口共用。
fn merge_saved_password(incoming: NetworkProxyConfig, prev: &NetworkProxyConfig) -> NetworkProxyConfig {
    let mut cfg = incoming.normalized();
    if cfg.clear_password || cfg.username.is_empty() {
        cfg.password.clear();
    } else if (cfg.password.is_empty() || cfg.password == "********")
        && cfg.username == prev.username
        && !prev.password.is_empty()
    {
        cfg.password = prev.password.clone();
    }
    cfg.clear_password = false;
    cfg
}

/// 解析当前生效的代理地址。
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

fn redact_proxy_display(raw: Option<String>) -> String {
    raw.map(|s| redact_proxy_url(&s)).unwrap_or_default()
}

/// 对外响应的脱敏代理配置 DTO：绝不向客户端回传明文 password，改以 hasPassword 与 maskedPassword 表达。
fn redacted_config_json(cfg: &NetworkProxyConfig) -> serde_json::Value {
    let has_password = !cfg.password.is_empty();
    json!({
        "mode": cfg.mode,
        "protocol": cfg.protocol,
        "host": cfg.host,
        "port": cfg.port,
        "username": cfg.username,
        "password": "",
        "hasPassword": has_password,
        "maskedPassword": if has_password { "********" } else { "" },
        "scope": cfg.scope,
    })
}

pub(crate) async fn get_proxy_config(State(st): State<Arc<BridgeState>>) -> Response {
    let net = st.network.clone();
    let (cfg, detected, effective) = tokio::task::spawn_blocking(move || {
        net.refresh_system_proxy();
        let cfg = net.current_config();
        let detected = detect_system_proxy();
        let effective = resolve_effective_proxy_url(&cfg);
        (cfg, detected, effective)
    })
    .await
    .unwrap_or_else(|_| {
        let cfg = st.network.current_config();
        (cfg, None, None)
    });
    let effective_display = redact_proxy_display(effective);
    ok(json!({
        "config": redacted_config_json(&cfg),
        "detectedSystemProxy": redact_proxy_display(detected),
        "effectiveProxy": effective_display,
        "active": !effective_display.is_empty(),
    }))
}

pub(crate) async fn update_proxy_config(
    State(st): State<Arc<BridgeState>>,
    Json(body): Json<NetworkProxyConfig>,
) -> Response {
    let net = st.network.clone();
    let updated = tokio::task::spawn_blocking(move || {
        let saved = net.update_config(body)?;
        let detected = detect_system_proxy();
        let effective = resolve_effective_proxy_url(&saved);
        Ok::<_, String>((saved, detected, effective))
    })
    .await
    .unwrap_or_else(|e| Err(format!("更新代理配置任务中断: {e}")));

    match updated {
        Ok((saved, detected, effective)) => {
            let effective_display = redact_proxy_display(effective);
            ok(json!({
                "ok": true,
                "config": redacted_config_json(&saved),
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
    let prev = st.network.current_config();
    let cfg = body
        .map(|b| merge_saved_password(b.0, &prev))
        .unwrap_or(prev);
    if let Err(msg) = cfg.validate() {
        return err_resp(StatusCode::BAD_REQUEST, msg);
    }
    let cfg_for_resolve = cfg.clone();
    let effective = tokio::task::spawn_blocking(move || resolve_effective_proxy_url(&cfg_for_resolve))
        .await
        .unwrap_or(None);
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn merge_saved_password_preserves_password_on_masked_or_empty_input() {
        let prev = NetworkProxyConfig {
            mode: "custom".into(),
            protocol: "http".into(),
            host: "127.0.0.1".into(),
            port: 7890,
            username: "alice".into(),
            password: "Secret#123".into(),
            clear_password: false,
            scope: "overseas".into(),
        };
        let masked = NetworkProxyConfig { password: "********".into(), ..prev.clone() };
        assert_eq!(merge_saved_password(masked, &prev).password, "Secret#123");

        let omitted = NetworkProxyConfig { password: String::new(), ..prev.clone() };
        assert_eq!(merge_saved_password(omitted, &prev).password, "Secret#123");

        let cleared = NetworkProxyConfig { password: String::new(), clear_password: true, ..prev.clone() };
        assert_eq!(merge_saved_password(cleared, &prev).password, "");
    }
}
