// QuickJS 异步网络宿主回调：实现 Coda (coda.net.fetch)、QPlayer (http.request) 与洛雪 (lx.request) 非阻塞 HTTP。

use crate::domain::models::{NativeAddonApproval, ParsedManifest, PluginLogEntry};
use crate::http::media_blob::MediaBlobStore;
use crate::http::network::NetworkProxyManager;
use crate::runtime::cookie_jar::{is_host_allowed, PluginCookie, PluginCookieJar};
use crate::runtime::crypto_host::decode_b64_flexible;
use crate::runtime::host_ops::SandboxState;
use base64::{engine::general_purpose::STANDARD as B64_STD, Engine};
use reqwest::header::{HeaderMap, HeaderName, HeaderValue};
use serde_json::{json, Map, Value};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::Path;
use std::sync::{Arc, Mutex, RwLock};
use std::time::Duration;
use url::Url;

fn load_json_map(path: &Path) -> Map<String, Value> {
    fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str::<Value>(&s).ok())
        .and_then(|v| v.as_object().cloned())
        .unwrap_or_default()
}

fn load_string_map(path: &Path) -> HashMap<String, String> {
    fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn load_cookies(path: &Path) -> Vec<PluginCookie> {
    fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

/// 根据已解析插件清单构造独立隔离的沙盒持久化状态。
pub fn build_plugin_sandbox_state(
    parsed: &ParsedManifest,
    dir: &Path,
    storage_dir: &Path,
    secrets_dir: &Path,
    cookies_dir: &Path,
    logs: Arc<Mutex<Vec<PluginLogEntry>>>,
    network: Arc<NetworkProxyManager>,
    media_blobs: Arc<MediaBlobStore>,
    package_sha256: String,
    native_addon_approvals: Arc<RwLock<HashMap<String, NativeAddonApproval>>>,
) -> Arc<SandboxState> {
    let storage_file = storage_dir.join(format!("{}.json", parsed.id));
    let secrets_file = secrets_dir.join(format!("{}.json", parsed.id));
    let cookies_file = cookies_dir.join(format!("{}.json", parsed.id));

    let mut storage_map = load_json_map(&storage_file);
    let device_id = storage_map
        .get("__coda_device_id")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .unwrap_or_else(|| {
            let id = uuid::Uuid::new_v4().to_string();
            storage_map.insert("__coda_device_id".to_string(), Value::String(id.clone()));
            if let Ok(s) = serde_json::to_string(&storage_map) {
                let _ = fs::write(&storage_file, s);
            }
            id
        });

    let mut locales = HashMap::new();
    if let Some(loc_rel) = &parsed.locales {
        let loc_dir = dir.join(loc_rel);
        for cand in ["zh-Hans.json", "zh.json", "en.json"] {
            let p = loc_dir.join(cand);
            if p.exists() {
                if let Ok(text) = fs::read_to_string(&p) {
                    if let Ok(map) = serde_json::from_str::<HashMap<String, String>>(&text) {
                        locales = map;
                        break;
                    }
                }
            }
        }
    }

    Arc::new(SandboxState {
        plugin_id: parsed.id.clone(),
        format: parsed.format,
        name: parsed.name.clone(),
        version: parsed.version.clone(),
        description: String::new(),
        author: String::new(),
        main_entry: parsed.main_entry.clone(),
        raw_script: String::new(),
        directory: dir.to_path_buf(),
        permissions: parsed.permissions.iter().cloned().collect(),
        hosts: parsed.hosts.clone(),
        allowed_secrets: parsed
            .secrets
            .as_ref()
            .map(|list| list.iter().cloned().collect::<HashSet<_>>()),
        locales,
        storage_file,
        secrets_file: secrets_file.clone(),
        cookies_file: cookies_file.clone(),
        storage: Mutex::new(storage_map),
        secrets: Mutex::new(load_string_map(&secrets_file)),
        cookie_jar: Mutex::new(PluginCookieJar::new(load_cookies(&cookies_file))),
        registered_sources: Mutex::new(Vec::new()),
        lx_platforms: Default::default(),
        logs,
        body_budget: Default::default(),
        network,
        media_blobs: Some(media_blobs),
        package_sha256,
        native_addons: parsed.native_addons.clone(),
        native_addon_approvals,
        overseas: parsed.overseas,
        device_id,
    })
}

fn ok_json(v: Value) -> String {
    json!({ "ok": v }).to_string()
}

fn err_json(code: &str, msg: impl Into<String>) -> String {
    json!({ "__err": true, "code": code, "message": msg.into() }).to_string()
}

/// 异步宿主 RPC 调度：QPlayer 与洛雪网络请求及定时休眠。
pub async fn handle_async_op(state: Arc<SandboxState>, op: String, args_json: String) -> String {
    let args: Value = serde_json::from_str(&args_json).unwrap_or(Value::Null);
    match dispatch_async(state, &op, args).await {
        Ok(val) => ok_json(val),
        Err((code, msg)) => err_json(code, msg),
    }
}

async fn dispatch_async(
    state: Arc<SandboxState>,
    op: &str,
    args: Value,
) -> Result<Value, (&'static str, String)> {
    match op {
        "sleep" => {
            let ms = args.get("ms").and_then(|v| v.as_u64()).unwrap_or(0).min(30_000);
            tokio::time::sleep(Duration::from_millis(ms)).await;
            Ok(Value::Null)
        }
        "qplug_http" => run_qplug_http(state, args).await,
        "lx_http" => run_lx_http(state, args).await,
        "native_info" => crate::runtime::native_addon::handle_native_info(state).await,
        "native_invoke" => crate::runtime::native_addon::handle_native_invoke(state, args, false).await,
        "native_invoke_blob" => crate::runtime::native_addon::handle_native_invoke(state, args, true).await,
        other => Err(("unsupported", format!("未知宿主异步调用: {other}"))),
    }
}

/// 通过闭包绑定单个响应，按需向 QuickJS 交付字符串或独立的可写二进制副本。
pub(super) fn coda_fetch<'js>(
    ctx: rquickjs::Ctx<'js>,
    state: Arc<SandboxState>,
) -> rquickjs::Result<rquickjs::Function<'js>> {
    use rquickjs::{prelude::Func, Ctx, Exception, Function, Promise, TypedArray};

    Function::new(
        ctx,
        move |ctx: Ctx<'js>, request: String| -> rquickjs::Result<Promise<'js>> {
            let state = state.clone();
            let cancel = super::js_runtime::current_call_cancel();
            let (promise, resolve, reject) = Promise::new(&ctx)?;
            let ctx_spawn = ctx.clone();
            ctx.spawn(async move {
                let response = if let Some(ref token) = cancel {
                    if token.is_cancelled() {
                        Err(("cancelled", "当前曲目请求已取消".to_string()))
                    } else {
                        let args = serde_json::from_str(&request).unwrap_or(Value::Null);
                        let fetch = run_coda_fetch(state, args);
                        // 取消优先，阻止旧曲目在 catch 中继续访问备用地址。
                        tokio::select! {
                            biased;
                            _ = token.cancelled() => Err(("cancelled", "当前曲目请求已取消".to_string())),
                            result = fetch => result,
                        }
                    }
                } else {
                    let args = serde_json::from_str(&request).unwrap_or(Value::Null);
                    run_coda_fetch(state, args).await
                };
                // 先排空无关微任务，再在当前调用取消令牌下交付结果并排空其续体，确保重试不串台。
                super::js_runtime::drain_ctx_jobs(&ctx_spawn);
                let _guard = super::js_runtime::CallCancelGuard::enter(cancel);
                match response {
                    Ok((meta, body)) => {
                        let built = (|| -> rquickjs::Result<rquickjs::Object<'js>> {
                            let result = ctx_spawn
                                .json_parse(meta.to_string())?
                                .into_object()
                                .ok_or(rquickjs::Error::Unknown)?;
                            let data = Arc::new(body);
                            let text = data.clone();
                            result.set(
                                "readText",
                                Func::from(move |ctx: Ctx<'js>| {
                                    rquickjs::String::from_str(
                                        ctx,
                                        &String::from_utf8_lossy(&text.bytes),
                                    )
                                }),
                            )?;
                            result.set(
                                "readBytes",
                                Func::from(move |ctx: Ctx<'js>| {
                                    TypedArray::<u8>::new_copy(ctx, &data.bytes)
                                }),
                            )?;
                            Ok(result)
                        })();
                        match built {
                            Ok(result) => {
                                let _ = resolve.call::<_, ()>((result,));
                            }
                            Err(e) => {
                                let _ = reject.call::<_, ()>((e.to_string(),));
                            }
                        }
                    }
                    Err((code, message)) => {
                        if let Ok(error) = Exception::from_message(ctx_spawn.clone(), &message) {
                            let _ = error.set("code", code);
                            let _ = reject.call::<_, ()>((error,));
                        }
                    }
                }
                super::js_runtime::drain_ctx_jobs(&ctx_spawn);
            });
            Ok(promise)
        },
    )
}

async fn run_coda_fetch(
    state: Arc<SandboxState>,
    args: Value,
) -> Result<(Value, super::http_body::HttpBody), (&'static str, String)> {
    if !state.permissions.contains("net") {
        return Err(("permission-denied", "插件未声明 net 权限".to_string()));
    }
    let raw_url = args.get("url").and_then(|v| v.as_str()).unwrap_or("");
    let mut parsed = Url::parse(raw_url).map_err(|e| ("invalid-url", e.to_string()))?;
    if let Some(q) = args.get("query").and_then(|v| v.as_object()) {
        let mut pairs = parsed.query_pairs_mut();
        for (k, v) in q {
            let s = v.as_str().map(|x| x.to_string()).unwrap_or_else(|| v.to_string());
            pairs.append_pair(k, &s);
        }
    }
    let final_url = parsed.to_string();
    if !is_host_allowed(&final_url, &state.hosts, false) {
        let host = parsed.host_str().unwrap_or("");
        let safe_url = crate::runtime::log_sanitize::sanitize_url_for_log(&final_url);
        state.push_log("warn", format!("host-denied: {host} 不在 plugin.json 白名单中 ({safe_url})"));
        return Err((
            "host-denied",
            format!("目标主机不在 plugin.json 白名单中: {host}"),
        ));
    }

    let method = reqwest::Method::from_bytes(
        args.get("method")
            .and_then(|v| v.as_str())
            .unwrap_or("GET")
            .to_ascii_uppercase()
            .as_bytes(),
    )
    .unwrap_or(reqwest::Method::GET);
    let mut headers = HeaderMap::new();
    if let Some(hmap) = args.get("headers").and_then(|v| v.as_object()) {
        for (k, v) in hmap {
            if let (Ok(hn), Some(vs)) = (HeaderName::from_bytes(k.as_bytes()), v.as_str()) {
                if let Ok(hv) = HeaderValue::from_str(vs) {
                    headers.insert(hn, hv);
                }
            }
        }
    }
    if let Some(ua) = args.get("userAgent").and_then(|v| v.as_str()) {
        if let Ok(hv) = HeaderValue::from_str(ua) {
            headers.insert(reqwest::header::USER_AGENT, hv);
        }
    }
    let use_cookies = args.get("cookies").and_then(|v| v.as_bool()).unwrap_or(true);
    if use_cookies && !headers.contains_key(reqwest::header::COOKIE) {
        if let Ok(mut jar) = state.cookie_jar.lock() {
            let ch = jar.header_for_url(&final_url);
            if !ch.is_empty() {
                if let Ok(hv) = HeaderValue::from_str(&ch) {
                    headers.insert(reqwest::header::COOKIE, hv);
                }
            }
        }
    }

    let timeout_ms = args
        .get("timeout")
        .and_then(|v| v.as_u64())
        .unwrap_or(20_000)
        .clamp(1000, 60_000);
    let follow_redirects = !args
        .get("redirect")
        .and_then(|v| v.as_str())
        .map(|s| s.eq_ignore_ascii_case("manual"))
        .unwrap_or(false);
    let req_insecure_local = args
        .get("insecureLocalTls")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let insecure_local = req_insecure_local && is_insecure_local_tls_url(&parsed);
    let allow_loopback = insecure_local
        || (crate::runtime::cookie_jar::hosts_allow_loopback_ip(&state.hosts)
            && crate::runtime::cookie_jar::is_controlled_loopback_stream_url(&final_url));
    if !crate::runtime::cookie_jar::is_safe_external_url(&final_url) && !allow_loopback {
        return Err(("ssrf-blocked", "目标地址不允许（SSRF 防护）".to_string()));
    }
    let client = if insecure_local {
        state.network.build_specialized_client(state.overseas, &final_url, follow_redirects, true).map_err(|e| ("network", e))?
    } else if allow_loopback {
        state.network.controlled_loopback_client(follow_redirects).map_err(|e| ("network", e))?
    } else {
        state.network.preflight_proxy_target_dns(state.overseas, &final_url).await.map_err(|e| ("ssrf-blocked", e))?;
        if !follow_redirects {
            state.network.build_specialized_client(state.overseas, &final_url, false, false).map_err(|e| ("network", e))?
        } else {
            state.network.client_for_plugin(state.overseas, &final_url)
        }
    };
    let mut req = client
        .request(method, &final_url)
        .headers(headers)
        .timeout(Duration::from_millis(timeout_ms));

    if let Some(j) = args.get("json") {
        req = req.json(j);
    } else if let Some(f) = args.get("form") {
        if let Some(s) = f.as_str() {
            req = req
                .header(reqwest::header::CONTENT_TYPE, "application/x-www-form-urlencoded")
                .body(s.to_string());
        } else if let Some(obj) = f.as_object() {
            let pairs: Vec<(String, String)> = obj
                .iter()
                .map(|(k, v)| (k.clone(), v.as_str().map(|s| s.to_string()).unwrap_or_else(|| v.to_string())))
                .collect();
            req = req.form(&pairs);
        }
    } else if let Some(b64) = args.get("bodyBase64").and_then(|v| v.as_str()) {
        let bytes = decode_b64_flexible(b64).map_err(|e| ("codec", e))?;
        req = req.body(bytes);
    }

    let state_io = state.clone();
    let final_url_io = final_url.clone();
    let (status, status_text, res_url, out_headers, set_cookies, body) = state
        .network
        .run_io(async move {
            let res = req
                .send()
                .await
                .map_err(|e| ("network", format!("网络请求失败: {e}")))?;
            let status = res.status().as_u16();
            let status_text = res.status().canonical_reason().unwrap_or("").to_string();
            let res_url = res.url().to_string();
            let mut out_headers = Map::new();
            let mut set_cookies = Vec::new();
            for (k, v) in res.headers() {
                if let Ok(vs) = v.to_str() {
                    if k.as_str().eq_ignore_ascii_case("set-cookie") {
                        set_cookies.push(vs.to_string());
                    }
                    out_headers.insert(k.as_str().to_ascii_lowercase(), Value::String(vs.to_string()));
                }
            }
            let body = state_io.body_budget.read(res).await?;
            Ok((status, status_text, res_url, out_headers, set_cookies, body))
        })
        .await
        .map_err(|e| ("network", e))??;
    let redirected = res_url != final_url_io;
    if use_cookies && !set_cookies.is_empty() {
        if let Ok(mut jar) = state.cookie_jar.lock() {
            jar.ingest_set_cookie_headers(&res_url, &set_cookies);
            let _ = state.persist_cookies(&mut jar);
        }
    }

    Ok((json!({
        "status": status,
        "statusText": status_text,
        "url": res_url,
        "redirected": redirected,
        "headers": out_headers,
        "setCookies": set_cookies,
    }), body))
}

async fn run_qplug_http(state: Arc<SandboxState>, args: Value) -> Result<Value, (&'static str, String)> {
    if !state.permissions.contains("network") {
        return Err(("permission-denied", "QPlayer 插件未声明 network 权限".to_string()));
    }
    let raw_url = args.get("url").and_then(|v| v.as_str()).unwrap_or("");
    if !is_host_allowed(raw_url, &state.hosts, true) {
        let safe_url = crate::runtime::log_sanitize::sanitize_url_for_log(raw_url);
        state.push_log("warn", format!("host-denied: {safe_url} 不在 networkDomains 白名单中"));
        return Err(("host-denied", format!("目标地址不在 networkDomains 白名单中: {safe_url}")));
    }
    let allow_loopback = crate::runtime::cookie_jar::hosts_allow_loopback_ip(&state.hosts)
        && crate::runtime::cookie_jar::is_controlled_loopback_stream_url(raw_url);
    if !crate::runtime::cookie_jar::is_safe_external_url(raw_url) && !allow_loopback {
        return Err(("ssrf-blocked", "目标地址不允许（SSRF 防护）".to_string()));
    }
    let method = reqwest::Method::from_bytes(
        args.get("method").and_then(|v| v.as_str()).unwrap_or("GET").to_ascii_uppercase().as_bytes(),
    )
    .unwrap_or(reqwest::Method::GET);
    let mut headers = HeaderMap::new();
    if let Some(hmap) = args.get("headers").and_then(|v| v.as_object()) {
        for (k, v) in hmap {
            if matches!(k.to_ascii_lowercase().as_str(), "host" | "content-length" | "connection") { continue; }
            if let (Ok(hn), Some(vs)) = (HeaderName::from_bytes(k.as_bytes()), v.as_str()) {
                if let Ok(hv) = HeaderValue::from_str(vs) { headers.insert(hn, hv); }
            }
        }
    }
    let timeout_ms = args.get("timeoutMs").and_then(|v| v.as_u64()).unwrap_or(10_000).clamp(1000, 30_000);
    let q_client = if allow_loopback {
        state.network.controlled_loopback_client(true).map_err(|e| ("network", e))?
    } else {
        state.network.preflight_proxy_target_dns(state.overseas, raw_url).await.map_err(|e| ("ssrf-blocked", e))?;
        state.network.client_for_plugin(state.overseas, raw_url)
    };
    let mut req = q_client.request(method, raw_url).headers(headers).timeout(Duration::from_millis(timeout_ms));
    if let Some(b) = args.get("body").and_then(|v| v.as_str()) {
        req = req.body(b.to_string());
    } else if let Some(b64) = args.get("bodyBase64").and_then(|v| v.as_str()) {
        let bytes = decode_b64_flexible(b64).map_err(|e| ("codec", e))?;
        req = req.body(bytes);
    }

    let state_io = state.clone();
    let (status, final_url, out_headers, set_cookies, body) = state
        .network
        .run_io(async move {
            let res = req
                .send()
                .await
                .map_err(|e| ("network", format!("QPlayer HTTP 请求失败: {e}")))?;
            let status = res.status().as_u16();
            let final_url = res.url().to_string();
            let mut out_headers = Map::new();
            let mut set_cookies = Vec::new();
            for (k, v) in res.headers() {
                if let Ok(vs) = v.to_str() {
                    if k.as_str().eq_ignore_ascii_case("set-cookie") {
                        set_cookies.push(Value::String(vs.to_string()));
                    } else {
                        out_headers.insert(k.as_str().to_ascii_lowercase(), Value::String(vs.to_string()));
                    }
                }
            }
            let body = state_io.body_budget.read(res).await?;
            Ok((status, final_url, out_headers, set_cookies, body))
        })
        .await
        .map_err(|e| ("network", e))??;
    let bytes = &body.bytes;
    let include_b64 = args.get("includeBase64").and_then(|v| v.as_bool()).unwrap_or(false);
    let mut payload = json!({
        "status": status,
        "finalUrl": final_url,
        "body": String::from_utf8_lossy(bytes),
        "headers": out_headers,
        "setCookies": set_cookies,
    });
    if include_b64 {
        payload["bodyBase64"] = Value::String(B64_STD.encode(bytes));
    }
    Ok(payload)
}

async fn run_lx_http(state: Arc<SandboxState>, args: Value) -> Result<Value, (&'static str, String)> {
    let raw_url = args.get("url").and_then(|v| v.as_str()).unwrap_or("");
    if !super::lx_manager::valid_url(raw_url) {
        return Err(("permission", "LX 只允许公网 HTTP(S) 请求".into()));
    }
    let method = match args["method"].as_str().unwrap_or("GET").to_ascii_uppercase().as_str() {
        "GET" => reqwest::Method::GET,
        "POST" => reqwest::Method::POST,
        "HEAD" => reqwest::Method::HEAD,
        _ => return Err(("permission", "LX 请求方法不受支持".into())),
    };
    let mut headers = HeaderMap::new();
    if let Some(hmap) = args["headers"].as_object() {
        for (k,v) in hmap {
            if matches!(k.to_ascii_lowercase().as_str(), "host" | "connection" | "content-length" | "transfer-encoding"
                | "cookie" | "authorization" | "proxy-authorization" | "x-coda-session" | "upgrade") { continue; }
            if let (Ok(hn),Some(vs)) = (HeaderName::from_bytes(k.as_bytes()),v.as_str()) {
                if let Ok(hv) = HeaderValue::from_str(vs) { headers.insert(hn,hv); }
            }
        }
    }
    let timeout_ms = args["timeout"].as_u64().unwrap_or(6000).clamp(100, 7000);
    let mut req = state.network.direct_client().request(method, raw_url).headers(headers)
        .timeout(Duration::from_millis(timeout_ms));
    if args["form"].is_object() {
        req = req.form(&args["form"]);
    } else if let Some(text) = args["body"].as_str() {
        req = req.body(text.to_owned());
    } else if !args["body"].is_null() {
        req = req.json(&args["body"]);
    }
    let state_io = state.clone();
    let (status, out_headers, body) = state
        .network
        .run_io(async move {
            let res = req
                .send()
                .await
                .map_err(|e| ("network", format!("LX 请求失败: {}", e.without_url())))?;
            let status = res.status().as_u16();
            let mut out_headers = Map::new();
            for (k, v) in res.headers() {
                if let Ok(vs) = v.to_str() {
                    out_headers.insert(k.as_str().to_ascii_lowercase(), Value::String(vs.to_string()));
                }
            }
            let body = state_io.body_budget.read(res).await?;
            if body.bytes.len() > 2 << 20 { return Err(("network", "LX 响应过大".into())); }
            Ok((status, out_headers, body))
        })
        .await
        .map_err(|e| ("network", e))??;
    let text = String::from_utf8_lossy(&body.bytes);
    let parsed: Value = serde_json::from_str(&text).unwrap_or_else(|_| Value::String(text.into_owned()));
    Ok(json!({ "statusCode": status, "headers": out_headers, "body": parsed }))
}

/// 仅对 HTTPS 回环地址（localhost、127.0.0.1、[::1]、localhost.*）允许本机自签名 TLS。
fn is_insecure_local_tls_url(parsed: &Url) -> bool {
    if parsed.scheme() != "https" {
        return false;
    }
    let host = parsed.host_str().unwrap_or("").to_ascii_lowercase();
    host == "localhost"
        || host == "127.0.0.1"
        || host == "::1"
        || host == "[::1]"
        || host.starts_with("localhost.")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn insecure_local_tls_requires_https_and_matches_ipv6_loopback() {
        for ok in [
            "https://localhost:4301/check",
            "https://localhost.ptlogin2.example:4301/check",
            "https://127.0.0.1:4301/check",
            "https://[::1]:4301/check",
        ] {
            let parsed = Url::parse(ok).unwrap();
            assert!(is_insecure_local_tls_url(&parsed), "expected ok for {ok}");
        }
        for bad in [
            "http://[::1]:4301/check",
            "http://127.0.0.1:4301/check",
            "http://localhost:4301/check",
            "https://example.invalid:4301/check",
        ] {
            let parsed = Url::parse(bad).unwrap();
            assert!(!is_insecure_local_tls_url(&parsed), "expected reject for {bad}");
        }
    }
}
