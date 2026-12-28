// QuickJS 同步宿主 RPC 操作实现：承载三生态的密码学、编解码、存储、Cookie、本地模块加载与源注册。

use crate::domain::models::{now_ms, NativeAddonApproval, NativeAddonDecl, PluginFormat, PluginLogEntry};
use crate::http::media_blob::MediaBlobStore;
use crate::http::network::NetworkProxyManager;
use crate::runtime::cookie_jar::{PluginCookie, PluginCookieJar};
use crate::runtime::crypto_host::{
    compress_bytes, decode_b64_flexible, decode_input, decompress_bytes, encode_output,
    hash_bytes, hmac_bytes, mod_pow_hex, random_bytes, rsa_encrypt, symmetric_cipher,
    x25519_shared,
};
use base64::{engine::general_purpose::{STANDARD as B64_STD, URL_SAFE_NO_PAD as B64_URL}, Engine};
use serde_json::{json, Map, Value};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, RwLock};
use url::Url;

const MAX_STORAGE_BYTES: usize = 4 * 1024 * 1024;

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct RegisteredSourceMeta {
    pub id: String,
    pub capabilities: Vec<String>,
    pub foreign_songs: bool,
}

pub struct SandboxState {
    pub plugin_id: String,
    pub format: PluginFormat,
    pub name: String,
    pub version: String,
    pub description: String,
    pub author: String,
    pub main_entry: String,
    pub raw_script: String,
    pub directory: PathBuf,
    pub permissions: HashSet<String>,
    pub hosts: Vec<String>,
    pub allowed_secrets: Option<HashSet<String>>,
    pub locales: HashMap<String, String>,
    pub storage_file: PathBuf,
    pub secrets_file: PathBuf,
    pub cookies_file: PathBuf,
    pub storage: Mutex<Map<String, Value>>,
    pub secrets: Mutex<HashMap<String, String>>,
    pub cookie_jar: Mutex<PluginCookieJar>,
    pub registered_sources: Mutex<Vec<RegisteredSourceMeta>>,
    pub lx_platforms: Mutex<std::collections::BTreeMap<String, Vec<String>>>,
    pub logs: Arc<Mutex<Vec<PluginLogEntry>>>,
    pub(crate) body_budget: super::http_body::BodyBudget,
    pub network: Arc<NetworkProxyManager>,
    pub media_blobs: Option<Arc<MediaBlobStore>>,
    pub package_sha256: String,
    pub native_addons: HashMap<String, NativeAddonDecl>,
    pub native_addon_approvals: Arc<RwLock<HashMap<String, NativeAddonApproval>>>,
    pub overseas: bool,
    pub device_id: String,
}

impl SandboxState {
    pub fn is_native_addon_approved_for(&self, binary_sha256: &str) -> bool {
        if self.package_sha256.is_empty() || binary_sha256.is_empty() {
            return false;
        }
        self.native_addon_approvals
            .read()
            .ok()
            .and_then(|map| map.get(&self.plugin_id).cloned())
            .is_some_and(|rec| {
                rec.plugin_id == self.plugin_id
                    && rec.package_sha256.eq_ignore_ascii_case(&self.package_sha256)
                    && rec.native_binary_sha256.eq_ignore_ascii_case(binary_sha256)
            })
    }
    pub fn push_log(&self, level: &str, message: String) {
        let clean = crate::runtime::log_sanitize::sanitize_log_message(&message);
        if let Ok(mut logs) = self.logs.lock() {
            logs.insert(
                0,
                PluginLogEntry {
                    timestamp: now_ms(),
                    plugin_id: self.plugin_id.clone(),
                    level: level.to_string(),
                    message: clean,
                },
            );
            if logs.len() > 300 {
                logs.truncate(300);
            }
        }
    }

    fn persist_storage(&self, map: &Map<String, Value>) -> Result<(), String> {
        let serialized = serde_json::to_string(map).map_err(|e| e.to_string())?;
        if serialized.len() > MAX_STORAGE_BYTES {
            return Err("插件 storage 超过 4MB 配额上限".to_string());
        }
        fs::write(&self.storage_file, serialized).map_err(|e| e.to_string())
    }

    fn persist_secrets(&self, map: &HashMap<String, String>) -> Result<(), String> {
        let serialized = serde_json::to_string_pretty(map).map_err(|e| e.to_string())?;
        fs::write(&self.secrets_file, serialized).map_err(|e| e.to_string())
    }

    pub fn persist_cookies(&self, jar: &mut PluginCookieJar) -> Result<(), String> {
        let serialized = serde_json::to_string_pretty(&jar.dump()).map_err(|e| e.to_string())?;
        fs::write(&self.cookies_file, serialized).map_err(|e| e.to_string())
    }
}

fn ok_json(v: Value) -> String {
    json!({ "ok": v }).to_string()
}

fn err_json(code: &str, msg: impl Into<String>) -> String {
    json!({ "__err": true, "code": code, "message": msg.into() }).to_string()
}

/// 同步宿主 RPC 调度：密码学、编解码、存储、Cookie、本地模块读取与源注册。
pub fn handle_sync_op(state: &SandboxState, op: &str, args_json: &str) -> String {
    let args: Value = serde_json::from_str(args_json).unwrap_or(Value::Null);
    match dispatch_sync(state, op, &args) {
        Ok(val) => ok_json(val),
        Err((code, msg)) => err_json(code, msg),
    }
}

fn dispatch_sync(state: &SandboxState, op: &str, args: &Value) -> Result<Value, (&'static str, String)> {
    match op {
        "get_manifest_info" => Ok(json!({
            "id": state.plugin_id,
            "name": state.name,
            "version": state.version,
            "description": state.description,
            "author": state.author,
            "mainEntry": state.main_entry,
            "rawScript": state.raw_script,
            "deviceId": state.device_id,
            "platform": std::env::consts::OS,
            "locales": state.locales,
        })),
        "log" => {
            let level = args.get("level").and_then(|v| v.as_str()).unwrap_or("info");
            let msg = args
                .get("args")
                .and_then(|v| v.as_array())
                .map(|a| {
                    a.iter()
                        .map(|x| x.as_str().map(|s| s.to_string()).unwrap_or_else(|| x.to_string()))
                        .collect::<Vec<_>>()
                        .join(" ")
                })
                .unwrap_or_default();
            state.push_log(level, msg);
            Ok(Value::Null)
        }
        "register_source" => {
            let id = args.get("id").and_then(|v| v.as_str()).unwrap_or("").to_string();
            let caps: Vec<String> = args
                .get("capabilities")
                .and_then(|v| v.as_array())
                .map(|a| a.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect())
                .unwrap_or_default();
            let foreign = args.get("foreignSongs").and_then(|v| v.as_bool()).unwrap_or(false);
            if let Ok(mut list) = state.registered_sources.lock() {
                list.retain(|s| s.id != id);
                list.push(RegisteredSourceMeta { id, capabilities: caps, foreign_songs: foreign });
            }
            Ok(Value::Bool(true))
        }
        "read_module" => {
            let rel = args.get("path").and_then(|v| v.as_str()).unwrap_or("");
            if rel.is_empty() || rel.starts_with('/') || rel.contains("..") || rel.contains(':') {
                return Err(("permission-denied", format!("非法模块路径: {rel}")));
            }
            let target = state.directory.join(rel);
            let canon_root = fs::canonicalize(&state.directory).unwrap_or_else(|_| state.directory.clone());
            let canon_target = fs::canonicalize(&target)
                .map_err(|_| ("not-found", format!("模块文件不存在: {rel}")))?;
            if !canon_target.starts_with(&canon_root) {
                return Err(("permission-denied", format!("模块路径越界: {rel}")));
            }
            let code = fs::read_to_string(&canon_target)
                .map_err(|e| ("io-error", format!("读取模块失败: {e}")))?;
            Ok(json!({ "code": code }))
        }
        "parse_url" => {
            let raw = args.get("url").and_then(|v| v.as_str()).unwrap_or("");
            let u = Url::parse(raw).map_err(|e| ("invalid-url", format!("URL 解析失败: {e}")))?;
            let host_str = u.host_str().unwrap_or("");
            let host = match u.port() {
                Some(p) => format!("{host_str}:{p}"),
                None => host_str.to_string(),
            };
            Ok(json!({
                "protocol": format!("{}:", u.scheme()),
                "hostname": host_str,
                "host": host,
                "port": u.port().map(|p| p.to_string()).unwrap_or_default(),
                "pathname": u.path(),
                "search": u.query().map(|q| format!("?{q}")).unwrap_or_default(),
                "hash": u.fragment().map(|f| format!("#{f}")).unwrap_or_default(),
                "origin": format!("{}://{}", u.scheme(), host),
            }))
        }
        "codec_utf8_encode_arr" => {
            let t = args.get("text").and_then(|v| v.as_str()).unwrap_or("");
            Ok(Value::Array(t.as_bytes().iter().map(|&b| Value::from(b)).collect()))
        }
        "codec_utf8_decode" => {
            let bytes = decode_input(args.get("data").unwrap_or(&Value::Null), None)
                .map_err(|e| ("codec", e))?;
            Ok(Value::String(String::from_utf8_lossy(&bytes).into_owned()))
        }
        "codec_b64_encode" => {
            let latin1 = args.get("latin1").and_then(|v| v.as_str()).unwrap_or("");
            let bytes: Vec<u8> = latin1.chars().map(|c| (c as u32 & 0xff) as u8).collect();
            let url = args.get("url").and_then(|v| v.as_bool()).unwrap_or(false);
            Ok(Value::String(if url { B64_URL.encode(&bytes) } else { B64_STD.encode(&bytes) }))
        }
        "codec_b64_bytes" => {
            let bytes = decode_input(args.get("data").unwrap_or(&Value::Null), None)
                .map_err(|e| ("codec", e))?;
            let url = args.get("url").and_then(|v| v.as_bool()).unwrap_or(false);
            Ok(Value::String(if url { B64_URL.encode(&bytes) } else { B64_STD.encode(&bytes) }))
        }
        "codec_b64_decode_arr" => {
            let t = args.get("text").and_then(|v| v.as_str()).unwrap_or("");
            let bytes = decode_b64_flexible(t).map_err(|e| ("codec", e))?;
            Ok(Value::Array(bytes.into_iter().map(Value::from).collect()))
        }
        "codec_hex_encode" => {
            let bytes = decode_input(args.get("data").unwrap_or(&Value::Null), None)
                .map_err(|e| ("codec", e))?;
            Ok(Value::String(hex::encode(bytes)))
        }
        "codec_hex_decode_arr" => {
            let t = args.get("text").and_then(|v| v.as_str()).unwrap_or("");
            let bytes = hex::decode(t.replace([' ', '\n', '\r', '\t'], ""))
                .map_err(|e| ("codec", format!("hex 解码失败: {e}")))?;
            Ok(Value::Array(bytes.into_iter().map(Value::from).collect()))
        }
        "codec_atob" => {
            let t = args.get("text").and_then(|v| v.as_str()).unwrap_or("");
            let bytes = decode_b64_flexible(t).map_err(|e| ("codec", e))?;
            Ok(Value::String(bytes.into_iter().map(|b| b as char).collect()))
        }
        "codec_btoa" => {
            let t = args.get("text").and_then(|v| v.as_str()).unwrap_or("");
            let bytes: Vec<u8> = t.chars().map(|c| (c as u32 & 0xff) as u8).collect();
            Ok(Value::String(B64_STD.encode(bytes)))
        }
        "codec_inflate" => {
            let bytes = decode_input(args.get("data").unwrap_or(&Value::Null), None)
                .map_err(|e| ("codec", e))?;
            let fmt = args.get("format").and_then(|v| v.as_str()).unwrap_or("auto");
            let out = decompress_bytes(&bytes, fmt).map_err(|e| ("codec", e))?;
            Ok(json!({ "base64": B64_STD.encode(out) }))
        }
        "codec_deflate" => {
            let bytes = decode_input(args.get("data").unwrap_or(&Value::Null), None)
                .map_err(|e| ("codec", e))?;
            let fmt = args.get("format").and_then(|v| v.as_str()).unwrap_or("zlib");
            let out = compress_bytes(&bytes, fmt).map_err(|e| ("codec", e))?;
            Ok(json!({ "base64": B64_STD.encode(out) }))
        }
        "crypto_hash" => {
            let alg = args.get("alg").and_then(|v| v.as_str()).unwrap_or("sha256");
            let data = decode_input(args.get("data").unwrap_or(&Value::Null), None)
                .map_err(|e| ("crypto", e))?;
            let out = hash_bytes(alg, &data).map_err(|e| ("crypto", e))?;
            Ok(encode_output(&out, args.get("output").and_then(|v| v.as_str()).unwrap_or("hex")))
        }
        "crypto_hmac" => {
            let alg = args.get("alg").and_then(|v| v.as_str()).unwrap_or("sha256");
            let key = decode_input(args.get("key").unwrap_or(&Value::Null), None)
                .map_err(|e| ("crypto", e))?;
            let data = decode_input(args.get("data").unwrap_or(&Value::Null), None)
                .map_err(|e| ("crypto", e))?;
            let out = hmac_bytes(alg, &key, &data).map_err(|e| ("crypto", e))?;
            Ok(encode_output(&out, args.get("output").and_then(|v| v.as_str()).unwrap_or("hex")))
        }
        "crypto_sym" => {
            let family = args.get("family").and_then(|v| v.as_str()).unwrap_or("aes");
            let encrypt = args.get("encrypt").and_then(|v| v.as_bool()).unwrap_or(true);
            let mode = args.get("mode").and_then(|v| v.as_str()).unwrap_or("cbc");
            let padded = args.get("padding").and_then(|v| v.as_bool()).unwrap_or(true);
            let data = decode_input(args.get("data").unwrap_or(&Value::Null), None).map_err(|e| ("crypto", e))?;
            let key = decode_input(args.get("key").unwrap_or(&Value::Null), None).map_err(|e| ("crypto", e))?;
            let iv = match args.get("iv") {
                Some(v) if !v.is_null() => Some(decode_input(v, None).map_err(|e| ("crypto", e))?),
                _ => None,
            };
            let aad = match args.get("aad") {
                Some(v) if !v.is_null() => Some(decode_input(v, None).map_err(|e| ("crypto", e))?),
                _ => None,
            };
            let tag = match args.get("tag") {
                Some(v) if !v.is_null() => Some(decode_input(v, None).map_err(|e| ("crypto", e))?),
                _ => None,
            };
            let out = symmetric_cipher(
                family,
                encrypt,
                mode,
                padded,
                &key,
                iv.as_deref(),
                aad.as_deref(),
                tag.as_deref(),
                &data,
            )
            .map_err(|e| ("crypto", e))?;
            Ok(encode_output(&out, args.get("output").and_then(|v| v.as_str()).unwrap_or("bytes")))
        }
        "crypto_rsa" => {
            let data = decode_input(args.get("data").unwrap_or(&Value::Null), None).map_err(|e| ("crypto", e))?;
            let pub_key = args.get("publicKey").and_then(|v| v.as_str()).unwrap_or("");
            let padding = args.get("padding").and_then(|v| v.as_str()).unwrap_or("pkcs1");
            let out = rsa_encrypt(&data, pub_key, padding).map_err(|e| ("crypto", e))?;
            Ok(encode_output(&out, args.get("output").and_then(|v| v.as_str()).unwrap_or("bytes")))
        }
        "crypto_random" => {
            let len = args.get("len").and_then(|v| v.as_u64()).unwrap_or(16) as usize;
            Ok(json!({ "base64": B64_STD.encode(random_bytes(len)) }))
        }
        "crypto_uuid" => Ok(Value::String(uuid::Uuid::new_v4().to_string())),
        "qplug_digest" => {
            let alg = args.get("algorithm").and_then(|v| v.as_str()).unwrap_or("SHA-256");
            let enc = args.get("dataEncoding").and_then(|v| v.as_str());
            let data = decode_input(args.get("data").unwrap_or(&Value::Null), enc).map_err(|e| ("crypto", e))?;
            let out = hash_bytes(alg, &data).map_err(|e| ("crypto", e))?;
            Ok(encode_output(&out, args.get("outputEncoding").and_then(|v| v.as_str()).unwrap_or("base64")))
        }
        "qplug_random" => {
            let len = args.get("length").and_then(|v| v.as_u64()).unwrap_or(16).clamp(1, 1024) as usize;
            let out = random_bytes(len);
            Ok(encode_output(&out, args.get("outputEncoding").and_then(|v| v.as_str()).unwrap_or("base64")))
        }
        "qplug_hmac" => {
            let alg = args.get("algorithm").and_then(|v| v.as_str()).unwrap_or("HmacSHA256");
            let key = decode_input(args.get("key").unwrap_or(&Value::Null), args.get("keyEncoding").and_then(|v| v.as_str()).or(Some("base64")))
                .map_err(|e| ("crypto", e))?;
            let data = decode_input(args.get("data").unwrap_or(&Value::Null), args.get("dataEncoding").and_then(|v| v.as_str()))
                .map_err(|e| ("crypto", e))?;
            let out = hmac_bytes(alg, &key, &data).map_err(|e| ("crypto", e))?;
            Ok(encode_output(&out, args.get("outputEncoding").and_then(|v| v.as_str()).unwrap_or("base64")))
        }
        "qplug_aes" => {
            let tf = args.get("transformation").and_then(|v| v.as_str()).unwrap_or("AES/CBC/PKCS5Padding");
            let parts: Vec<&str> = tf.split('/').collect();
            let mode = parts.get(1).copied().unwrap_or("CBC").to_ascii_lowercase();
            let padded = !parts.get(2).copied().unwrap_or("PKCS5Padding").eq_ignore_ascii_case("NoPadding");
            let encrypt = !args.get("operation").and_then(|v| v.as_str()).unwrap_or("encrypt").eq_ignore_ascii_case("decrypt");
            let key = decode_input(args.get("key").unwrap_or(&Value::Null), args.get("keyEncoding").and_then(|v| v.as_str()).or(Some("base64")))
                .map_err(|e| ("crypto", e))?;
            let iv = match args.get("iv") {
                Some(v) if !v.is_null() => Some(decode_input(v, args.get("ivEncoding").and_then(|e| e.as_str()).or(Some("base64"))).map_err(|e| ("crypto", e))?),
                _ => None,
            };
            let aad = match args.get("aad") {
                Some(v) if !v.is_null() => Some(decode_input(v, args.get("aadEncoding").and_then(|e| e.as_str()).or(Some("base64"))).map_err(|e| ("crypto", e))?),
                _ => None,
            };
            let data = decode_input(args.get("data").unwrap_or(&Value::Null), args.get("dataEncoding").and_then(|v| v.as_str()))
                .map_err(|e| ("crypto", e))?;
            let out = symmetric_cipher("aes", encrypt, &mode, padded, &key, iv.as_deref(), aad.as_deref(), None, &data)
                .map_err(|e| ("crypto", e))?;
            Ok(encode_output(&out, args.get("outputEncoding").and_then(|v| v.as_str()).unwrap_or("base64")))
        }
        "qplug_modpow" => {
            let b = args.get("baseHex").and_then(|v| v.as_str()).unwrap_or("0");
            let e = args.get("exponentHex").and_then(|v| v.as_str()).unwrap_or("1");
            let m = args.get("modulusHex").and_then(|v| v.as_str()).unwrap_or("2");
            let w = args.get("width").and_then(|v| v.as_u64()).map(|n| n as usize);
            Ok(Value::String(mod_pow_hex(b, e, m, w).map_err(|err| ("crypto", err))?))
        }
        "qplug_x25519" => {
            let scalar = decode_input(args.get("scalar").unwrap_or(&Value::Null), args.get("scalarEncoding").and_then(|v| v.as_str()).or(Some("base64")))
                .map_err(|e| ("crypto", e))?;
            let point = match args.get("point") {
                Some(v) if !v.is_null() => Some(decode_input(v, args.get("pointEncoding").and_then(|e| e.as_str()).or(Some("base64"))).map_err(|e| ("crypto", e))?),
                _ => None,
            };
            let out = x25519_shared(&scalar, point.as_deref()).map_err(|e| ("crypto", e))?;
            Ok(encode_output(&out, args.get("outputEncoding").and_then(|v| v.as_str()).unwrap_or("base64")))
        }
        "qplug_gunzip" => {
            let data = decode_input(args.get("data").unwrap_or(&Value::Null), args.get("dataEncoding").and_then(|v| v.as_str()).or(Some("base64")))
                .map_err(|e| ("codec", e))?;
            let out = decompress_bytes(&data, "gzip").map_err(|e| ("codec", e))?;
            Ok(encode_output(&out, args.get("outputEncoding").and_then(|v| v.as_str()).unwrap_or("utf8")))
        }
        "storage_get" => {
            let key = args.get("key").and_then(|v| v.as_str()).unwrap_or("");
            let map = state.storage.lock().map_err(|_| ("internal", "lock".to_string()))?;
            match map.get(key) {
                Some(v) => Ok(json!({ "found": true, "value": v })),
                None => Ok(json!({ "found": false, "value": null })),
            }
        }
        "storage_set" => {
            if state.format == PluginFormat::Coda && !state.permissions.contains("storage") {
                return Err(("permission-denied", "插件未声明 storage 权限".to_string()));
            }
            let key = args.get("key").and_then(|v| v.as_str()).unwrap_or("").to_string();
            let val = args.get("value").cloned().unwrap_or(Value::Null);
            let mut map = state.storage.lock().map_err(|_| ("internal", "lock".to_string()))?;
            map.insert(key, val);
            state.persist_storage(&map).map_err(|e| ("storage", e))?;
            Ok(Value::Bool(true))
        }
        "storage_remove" => {
            let key = args.get("key").and_then(|v| v.as_str()).unwrap_or("");
            let mut map = state.storage.lock().map_err(|_| ("internal", "lock".to_string()))?;
            let removed = map.remove(key).is_some();
            let _ = state.persist_storage(&map);
            Ok(Value::Bool(removed))
        }
        "storage_keys" => {
            let map = state.storage.lock().map_err(|_| ("internal", "lock".to_string()))?;
            let keys: Vec<Value> = map
                .keys()
                .filter(|k| !k.starts_with("__coda_"))
                .map(|k| Value::String(k.clone()))
                .collect();
            Ok(Value::Array(keys))
        }
        "secret_get" => {
            let slot = args.get("slot").and_then(|v| v.as_str()).unwrap_or("");
            let map = state.secrets.lock().map_err(|_| ("internal", "lock".to_string()))?;
            Ok(map.get(slot).cloned().map(Value::String).unwrap_or(Value::Null))
        }
        "secret_set" => {
            let need_perm = if state.format == PluginFormat::Coda { "secrets" } else { "credentials" };
            if !state.permissions.contains(need_perm) {
                return Err(("permission-denied", format!("插件未声明 {need_perm} 权限")));
            }
            let slot = args.get("slot").and_then(|v| v.as_str()).unwrap_or("").to_string();
            if let Some(allowed) = &state.allowed_secrets {
                if !allowed.contains(&slot) {
                    return Err(("permission-denied", format!("未声明的密钥槽位: {slot}")));
                }
            }
            let mut map = state.secrets.lock().map_err(|_| ("internal", "lock".to_string()))?;
            match args.get("value").and_then(|v| v.as_str()) {
                Some(s) => { map.insert(slot, s.to_string()); }
                None => { map.remove(&slot); }
            }
            state.persist_secrets(&map).map_err(|e| ("secrets", e))?;
            Ok(Value::Bool(true))
        }
        "secret_remove" => {
            let slot = args.get("slot").and_then(|v| v.as_str()).unwrap_or("");
            let mut map = state.secrets.lock().map_err(|_| ("internal", "lock".to_string()))?;
            map.remove(slot);
            let _ = state.persist_secrets(&map);
            Ok(Value::Bool(true))
        }
        "cookie_list" => {
            let domain = args.get("domain").and_then(|v| v.as_str());
            let mut jar = state.cookie_jar.lock().map_err(|_| ("internal", "lock".to_string()))?;
            serde_json::to_value(jar.list(domain)).map_err(|e| ("internal", e.to_string()))
        }
        "cookie_get" => {
            let name = args.get("name").and_then(|v| v.as_str()).unwrap_or("");
            let domain = args.get("domain").and_then(|v| v.as_str());
            let mut jar = state.cookie_jar.lock().map_err(|_| ("internal", "lock".to_string()))?;
            serde_json::to_value(jar.get(name, domain)).map_err(|e| ("internal", e.to_string()))
        }
        "cookie_set" => {
            let cookie: PluginCookie = serde_json::from_value(args.get("cookie").cloned().unwrap_or(Value::Null))
                .map_err(|e| ("cookie", e.to_string()))?;
            let mut jar = state.cookie_jar.lock().map_err(|_| ("internal", "lock".to_string()))?;
            jar.set(cookie);
            let _ = state.persist_cookies(&mut jar);
            Ok(Value::Bool(true))
        }
        "cookie_remove" => {
            let name = args.get("name").and_then(|v| v.as_str());
            let domain = args.get("domain").and_then(|v| v.as_str());
            let mut jar = state.cookie_jar.lock().map_err(|_| ("internal", "lock".to_string()))?;
            jar.remove(name, domain);
            let _ = state.persist_cookies(&mut jar);
            Ok(Value::Bool(true))
        }
        "cookie_clear" => {
            let mut jar = state.cookie_jar.lock().map_err(|_| ("internal", "lock".to_string()))?;
            jar.clear();
            let _ = state.persist_cookies(&mut jar);
            Ok(Value::Bool(true))
        }
        "net_multipart" => {
            let boundary = format!("----CodaOmniBoundary{}", hex::encode(random_bytes(8)));
            let mut out = Vec::new();
            if let Some(fields) = args.get("fields").and_then(|v| v.as_array()) {
                for f in fields {
                    let name = f.get("name").and_then(|v| v.as_str()).unwrap_or("field");
                    let filename = f.get("filename").and_then(|v| v.as_str());
                    let ctype = f.get("contentType").and_then(|v| v.as_str());
                    let data = decode_input(f.get("value").unwrap_or(&Value::Null), None).map_err(|e| ("codec", e))?;
                    out.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
                    if let Some(fnm) = filename {
                        out.extend_from_slice(format!("Content-Disposition: form-data; name=\"{name}\"; filename=\"{fnm}\"\r\n").as_bytes());
                    } else {
                        out.extend_from_slice(format!("Content-Disposition: form-data; name=\"{name}\"\r\n").as_bytes());
                    }
                    if let Some(ct) = ctype {
                        out.extend_from_slice(format!("Content-Type: {ct}\r\n").as_bytes());
                    }
                    out.extend_from_slice(b"\r\n");
                    out.extend_from_slice(&data);
                    out.extend_from_slice(b"\r\n");
                }
            }
            out.extend_from_slice(format!("--{boundary}--\r\n").as_bytes());
            Ok(json!({ "base64": B64_STD.encode(out), "boundary": boundary }))
        }
        "media_blob_create" => {
            let store = state.media_blobs.as_ref().ok_or(("unsupported", "当前沙盒未启用本地音频通道".to_string()))?;
            let mime = args.get("mimeType").and_then(|v| v.as_str());
            let ext = args.get("ext").and_then(|v| v.as_str());
            let id = store.create(&state.plugin_id, mime, ext).map_err(|e| ("media", e))?;
            Ok(Value::String(id))
        }
        "media_blob_append" => {
            let store = state.media_blobs.as_ref().ok_or(("unsupported", "当前沙盒未启用本地音频通道".to_string()))?;
            let handle = args.get("handle").and_then(|v| v.as_str()).unwrap_or("");
            let chunk = decode_input(args.get("data").unwrap_or(&Value::Null), None).map_err(|e| ("media", e))?;
            let total = store.append(&state.plugin_id, handle, &chunk).map_err(|e| ("media", e))?;
            Ok(json!({ "size": total }))
        }
        "media_blob_finish" => {
            let store = state.media_blobs.as_ref().ok_or(("unsupported", "当前沙盒未启用本地音频通道".to_string()))?;
            let handle = args.get("handle").and_then(|v| v.as_str()).unwrap_or("");
            let done = store.finish(&state.plugin_id, handle).map_err(|e| ("media", e))?;
            Ok(json!({ "url": done.url, "mimeType": done.mime_type, "size": done.size }))
        }
        "media_blob_discard" => {
            let store = state.media_blobs.as_ref().ok_or(("unsupported", "当前沙盒未启用本地音频通道".to_string()))?;
            let handle = args.get("handle").and_then(|v| v.as_str()).unwrap_or("");
            Ok(Value::Bool(store.discard(&state.plugin_id, handle)))
        }
        "media_blob_publish_local" => {
            let store = state.media_blobs.as_ref().ok_or(("unsupported", "当前沙盒未启用本地音频通道".to_string()))?;
            let rel = args.get("relativePath").and_then(|v| v.as_str()).unwrap_or("");
            let mime = args.get("mimeType").and_then(|v| v.as_str());
            let ttl_ms = args.get("ttlMs").and_then(|v| v.as_u64());
            let (done, expires_at) = store
                .publish_local_file(&state.plugin_id, rel, mime, ttl_ms)
                .map_err(|e| ("media", e))?;
            Ok(json!({
                "url": done.url,
                "mimeType": done.mime_type,
                "size": done.size,
                "expiresAt": expires_at,
            }))
        }
        other => Err(("unsupported", format!("未知宿主同步调用: {other}"))),
    }
}
