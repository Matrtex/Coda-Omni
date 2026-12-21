// 网易云音乐 EAPI (AES-128-ECB) 桌面端扫码登录协议模块：使用持久化 52 位设备标识、type=3 桌面端参数与会话 Cookie 连续性避免 8821 风控报错。

use super::collect_set_cookies;
use aes::cipher::{block_padding::Pkcs7, BlockDecryptMut, BlockEncryptMut, KeyInit};
use aes::Aes128;
use md5::{Digest, Md5};
use rand::Rng;
use serde_json::{json, Map, Value};
use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::sync::Mutex;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const EAPI_KEY: &[u8; 16] = b"e82ckenh8dichen8";
const DESKTOP_UA: &str = "Mozilla/5.0 (Windows NT 10.0; WOW64) AppleWebKit/537.36 (KHTML, like Gecko) Safari/537.36 Chrome/91.0.4472.164 NeteaseMusicDesktop/3.0.18.203152";
const DESKTOP_APPVER: &str = "3.0.18.203152";
const DESKTOP_OSVER: &str = "Microsoft-Windows-10-Professional-build-19045-64bit";

#[derive(Debug, Clone)]
pub struct NeteaseQrSession {
    pub cookie: String,
    pub qr_type: u8,
}

/// 读取或生成当前安装固定的 52 位十六进制设备标识，避免每次扫码请求伪造随机指纹触发风控。
pub fn load_or_create_device_id(data_dir: &Path) -> String {
    let path = data_dir.join("netease-device-id");
    if let Ok(raw) = fs::read_to_string(&path) {
        let trimmed = raw.trim().to_string();
        if trimmed.len() == 52 && trimmed.chars().all(|c| c.is_ascii_hexdigit()) {
            return trimmed;
        }
    }
    let mut rng = rand::thread_rng();
    let mut bytes = [0u8; 26];
    rng.fill(&mut bytes);
    let generated = hex::encode_upper(bytes);
    let _ = fs::write(&path, &generated);
    generated
}

/// 按标准 EAPI 规范执行 `nobody{path}use{json}md5forencrypt` 摘要拼接与 AES-128-ECB-PKCS7 大写十六进制加密。
pub fn encrypt_eapi_params(api_path: &str, payload_json: &str) -> String {
    let digest_input = format!("nobody{api_path}use{payload_json}md5forencrypt");
    let digest = hex::encode(Md5::digest(digest_input.as_bytes()));
    let message = format!("{api_path}-36cd479b6b5-{payload_json}-36cd479b6b5-{digest}");
    let encryptor = ecb::Encryptor::<Aes128>::new_from_slice(EAPI_KEY)
        .expect("16-byte EAPI AES-128 key is valid");
    let encrypted = encryptor.encrypt_padded_vec_mut::<Pkcs7>(message.as_bytes());
    hex::encode_upper(encrypted)
}

/// 若服务端返回 AES-128-ECB 密文字节流则自动解密为明文 UTF-8 JSON。
pub fn decode_eapi_response(raw: &[u8]) -> Result<Value, String> {
    if let Ok(v) = serde_json::from_slice::<Value>(raw) {
        return Ok(v);
    }
    let decryptor = ecb::Decryptor::<Aes128>::new_from_slice(EAPI_KEY)
        .expect("16-byte EAPI AES-128 key is valid");
    let plain = decryptor
        .decrypt_padded_vec_mut::<Pkcs7>(raw)
        .map_err(|_| "EAPI 响应解密失败".to_string())?;
    serde_json::from_slice::<Value>(&plain).map_err(|e| format!("EAPI JSON 解析失败: {e}"))
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn build_eapi_header_json(device_id: &str) -> String {
    let ts = now_ms();
    let req_suffix: u16 = rand::thread_rng().gen_range(1000..9999);
    json!({
        "osver": DESKTOP_OSVER,
        "deviceId": device_id,
        "os": "pc",
        "appver": DESKTOP_APPVER,
        "versioncode": "140",
        "mobilename": "",
        "buildver": (ts / 1000).to_string(),
        "resolution": "1920x1080",
        "__csrf": "",
        "channel": "netease",
        "requestId": format!("{ts}_{req_suffix}"),
    })
    .to_string()
}

fn merge_cookie_strings(base: &str, incoming: &str) -> String {
    let mut map: HashMap<String, String> = HashMap::new();
    for src in [base, incoming] {
        for part in src.split(';') {
            let trimmed = part.trim();
            if let Some((k, v)) = trimmed.split_once('=') {
                let key = k.trim();
                let val = v.trim();
                if !key.is_empty() && !val.is_empty() {
                    map.insert(key.to_string(), val.to_string());
                }
            }
        }
    }
    map.into_iter()
        .map(|(k, v)| format!("{k}={v}"))
        .collect::<Vec<_>>()
        .join("; ")
}

async fn post_eapi(
    client: &reqwest::Client,
    api_path: &str,
    mut body: Map<String, Value>,
    device_id: &str,
    session_cookie: &str,
) -> Result<(Value, String), String> {
    let header_str = build_eapi_header_json(device_id);
    body.insert("header".to_string(), Value::String(header_str));
    body.insert("e_r".to_string(), Value::Bool(false));
    let payload_json = Value::Object(body).to_string();
    let params = encrypt_eapi_params(api_path, &payload_json);

    let eapi_path = api_path.strip_prefix("/api/").unwrap_or(api_path);
    let url = format!("https://interface.music.163.com/eapi/{eapi_path}");

    let base_cookie = format!(
        "os=pc; appver={DESKTOP_APPVER}; osver={DESKTOP_OSVER}; channel=netease; deviceId={device_id}"
    );
    let full_cookie = merge_cookie_strings(&base_cookie, session_cookie);

    let resp = client
        .post(&url)
        .header("User-Agent", DESKTOP_UA)
        .header("Referer", "https://music.163.com/")
        .header("Origin", "https://music.163.com")
        .header("Cookie", full_cookie)
        .form(&[("params", params)])
        .timeout(Duration::from_secs(10))
        .send()
        .await
        .map_err(|e| format!("网易云 EAPI 请求失败: {e}"))?;

    let set_cookies = collect_set_cookies(resp.headers());
    let bytes = resp
        .bytes()
        .await
        .map_err(|e| format!("读取网易云响应失败: {e}"))?;
    let json_val = decode_eapi_response(&bytes)?;
    Ok((json_val, set_cookies))
}

pub async fn create_qr(
    client: &reqwest::Client,
    device_id: &str,
    sessions: &Mutex<HashMap<String, NeteaseQrSession>>,
) -> Result<Value, String> {
    // 优先使用 PC 桌面端标准 type=3（配合 EAPI 与固定设备指纹解决 8821 拦截）
    let mut body = Map::new();
    body.insert("type".to_string(), json!(3));

    let (data, set_cookies) = post_eapi(
        client,
        "/api/login/qrcode/unikey",
        body,
        device_id,
        "",
    )
    .await?;

    let key = data
        .get("unikey")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| {
            let msg = data
                .get("message")
                .and_then(|v| v.as_str())
                .unwrap_or("网易云未返回有效二维码 key");
            msg.to_string()
        })?
        .to_string();

    if let Ok(mut guard) = sessions.lock() {
        if guard.len() > 32 {
            guard.clear();
        }
        guard.insert(
            key.clone(),
            NeteaseQrSession {
                cookie: set_cookies,
                qr_type: 3,
            },
        );
    }

    Ok(json!({
        "key": key,
        "url": format!("https://music.163.com/login?codekey={key}"),
        "prompt": "请打开手机「网易云音乐」扫描二维码并确认登录",
    }))
}

pub async fn poll_qr(
    client: &reqwest::Client,
    device_id: &str,
    sessions: &Mutex<HashMap<String, NeteaseQrSession>>,
    key: &str,
) -> Result<Value, String> {
    let session = sessions
        .lock()
        .ok()
        .and_then(|m| m.get(key).cloned())
        .unwrap_or(NeteaseQrSession {
            cookie: String::new(),
            qr_type: 3,
        });

    let mut body = Map::new();
    body.insert("key".to_string(), Value::String(key.to_string()));
    body.insert("type".to_string(), json!(session.qr_type));

    let (data, set_cookies) = post_eapi(
        client,
        "/api/login/qrcode/client/login",
        body,
        device_id,
        &session.cookie,
    )
    .await?;

    let merged_cookie = merge_cookie_strings(&session.cookie, &set_cookies);
    if !set_cookies.is_empty() {
        if let Ok(mut guard) = sessions.lock() {
            if let Some(entry) = guard.get_mut(key) {
                entry.cookie = merged_cookie.clone();
            }
        }
    }

    let code = data.get("code").and_then(|v| v.as_i64()).unwrap_or(801);
    let nickname = data.get("nickname").and_then(|v| v.as_str());
    let msg = data.get("message").and_then(|v| v.as_str());

    match code {
        800 => {
            if let Ok(mut guard) = sessions.lock() {
                guard.remove(key);
            }
            Ok(json!({ "status": "expired", "message": "二维码已过期，请刷新重试" }))
        }
        801 => Ok(json!({ "status": "waiting", "message": "等待手机扫码" })),
        802 => Ok(json!({ "status": "scanned", "nickname": nickname, "message": "已扫码，请在手机上点击确认" })),
        803 => {
            if let Ok(mut guard) = sessions.lock() {
                guard.remove(key);
            }
            Ok(json!({
                "status": "confirmed",
                "nickname": nickname,
                "message": "登录成功",
                "credentials": { "cookie": merged_cookie },
            }))
        }
        8821 => Ok(json!({
            "status": "error",
            "message": "网易云触发账号安全核验（8821），请刷新二维码或改用网页版 Cookie 登录",
        })),
        _ => Ok(json!({ "status": "error", "message": msg.unwrap_or("扫码状态异常") })),
    }
}
