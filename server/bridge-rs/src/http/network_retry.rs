// 外链 GET 与大体积插件包二进制下载：支持系统/应用代理、≤2 次瞬时退避重试及代理不可用/超时时的稳健回退。
use crate::http::network_sys::{
    current_system_proxy_generation, detect_system_proxy_on_failure, is_loopback_url,
    is_retryable_reqwest_error,
};
use super::NetworkProxyManager;
use std::time::Duration;

const TRANSIENT_BACKOFFS_MS: [u64; 2] = [300, 900];

impl NetworkProxyManager {
    fn build_get_request(
        client: reqwest::Client,
        raw_url: &str,
        headers: &[(&str, &str)],
        timeout: Duration,
        close_conn: bool,
    ) -> reqwest::RequestBuilder {
        let mut req = client.get(raw_url).timeout(timeout);
        for (k, v) in headers {
            req = req.header(*k, *v);
        }
        if close_conn {
            req = req.header(reqwest::header::CONNECTION, "close");
        }
        req
    }

    async fn refresh_proxy_or_backoff(
        &self,
        raw_url: &str,
        attempt: usize,
        before_gen: u64,
        used_proxy: &mut bool,
        used_proxy_url: &mut Option<String>,
    ) -> Result<(), String> {
        let mut proxy_changed = false;
        if attempt == 0 && self.current_config().mode == "system" {
            let fresh = tokio::task::spawn_blocking(move || {
                detect_system_proxy_on_failure(before_gen, Duration::from_millis(500))
            })
            .await
            .unwrap_or(None);
            let _ = self.apply_detected_system_proxy(fresh.clone());
            if fresh != *used_proxy_url {
                proxy_changed = true;
                *used_proxy_url = fresh;
                *used_proxy = self.will_use_proxy(false, raw_url);
            }
        }
        if !proxy_changed {
            tokio::time::sleep(Duration::from_millis(TRANSIENT_BACKOFFS_MS[attempt])).await;
        }
        if !(attempt + 1 == TRANSIENT_BACKOFFS_MS.len() && *used_proxy) {
            self.preflight_proxy_target_dns(false, raw_url).await?;
        }
        Ok(())
    }

    fn client_for_attempt(&self, raw_url: &str, attempt: usize, used_proxy: bool) -> reqwest::Client {
        let use_direct_fallback = attempt == TRANSIENT_BACKOFFS_MS.len()
            && used_proxy
            && crate::runtime::cookie_jar::is_safe_external_url(raw_url);
        if use_direct_fallback {
            self.direct_client()
        } else {
            self.client_for_url(raw_url)
        }
    }

    /// 发起 GET：先强制校验外链安全边界（防私网经代理绕过），瞬时连接/超时故障自动退避重试（≤2 次）并在代理不可用时稳健回退。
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
        let mut last_err = String::new();
        let mut used_proxy = self.will_use_proxy(false, raw_url);
        let mut used_proxy_url = self.current_effective_proxy_url();
        for attempt in 0..=TRANSIENT_BACKOFFS_MS.len() {
            let before_gen = current_system_proxy_generation();
            let client = self.client_for_attempt(raw_url, attempt, used_proxy);
            match Self::build_get_request(client, raw_url, headers, timeout, attempt > 0)
                .send()
                .await
            {
                Ok(resp) => return Ok(resp),
                Err(err) => {
                    last_err = err.to_string();
                    if attempt == TRANSIENT_BACKOFFS_MS.len() || !is_retryable_reqwest_error(&err) {
                        return Err(last_err);
                    }
                    self.refresh_proxy_or_backoff(
                        raw_url,
                        attempt,
                        before_gen,
                        &mut used_proxy,
                        &mut used_proxy_url,
                    )
                    .await?;
                }
            }
        }
        Err(last_err)
    }

    /// 下载完整二进制响应体（供插件包等 2–5MB 资产使用）：覆盖请求发送与响应体读取的瞬时故障退避重试（≤2 次）及代理回退。
    pub async fn get_bytes_with_proxy_retry(
        &self,
        raw_url: &str,
        headers: &[(&str, &str)],
        timeout: Duration,
    ) -> Result<(reqwest::StatusCode, reqwest::Url, Vec<u8>), String> {
        if !crate::runtime::cookie_jar::is_safe_external_url(raw_url) && !is_loopback_url(raw_url) {
            return Err("目标地址不允许（SSRF 防护）".to_string());
        }
        self.preflight_proxy_target_dns(false, raw_url).await?;
        let mut last_err = String::new();
        let mut used_proxy = self.will_use_proxy(false, raw_url);
        let mut used_proxy_url = self.current_effective_proxy_url();
        for attempt in 0..=TRANSIENT_BACKOFFS_MS.len() {
            let before_gen = current_system_proxy_generation();
            let client = self.client_for_attempt(raw_url, attempt, used_proxy);
            match Self::build_get_request(client, raw_url, headers, timeout, attempt > 0)
                .send()
                .await
            {
                Ok(resp) => {
                    let status = resp.status();
                    let final_url = resp.url().clone();
                    if status.is_server_error() || status.as_u16() == 429 {
                        last_err = format!("HTTP {}", status.as_u16());
                        if attempt == TRANSIENT_BACKOFFS_MS.len() {
                            return Ok((status, final_url, Vec::new()));
                        }
                        tokio::time::sleep(Duration::from_millis(TRANSIENT_BACKOFFS_MS[attempt])).await;
                        continue;
                    }
                    match resp.bytes().await {
                        Ok(bytes) => return Ok((status, final_url, bytes.to_vec())),
                        Err(err) => {
                            last_err = format!("读取响应体失败: {err}");
                            if attempt == TRANSIENT_BACKOFFS_MS.len() || !is_retryable_reqwest_error(&err) {
                                return Err(last_err);
                            }
                            tokio::time::sleep(Duration::from_millis(TRANSIENT_BACKOFFS_MS[attempt])).await;
                        }
                    }
                }
                Err(err) => {
                    last_err = err.to_string();
                    if attempt == TRANSIENT_BACKOFFS_MS.len() || !is_retryable_reqwest_error(&err) {
                        return Err(last_err);
                    }
                    self.refresh_proxy_or_backoff(
                        raw_url,
                        attempt,
                        before_gen,
                        &mut used_proxy,
                        &mut used_proxy_url,
                    )
                    .await?;
                }
            }
        }
        Err(last_err)
    }
}
