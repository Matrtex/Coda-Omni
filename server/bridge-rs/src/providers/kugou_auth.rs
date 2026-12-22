// 酷狗音乐官方二维码扫码鉴权模块：实现 Web 端签名（v2/qrcode 与 v2/get_userinfo_qrcode）、轮询确认与账号资料提取。

use md5::{Digest, Md5};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap};
use std::sync::Mutex;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/128.0.0.0 Safari/537.36";
const WEB_SIGN_SALT: &str = "NVPh5oo715z5DIWAeQlhMDsWXXQV4hwt";
const KUGOU_APPID: &str = "1014";
const KUGOU_SRC_APPID: &str = "2919";
const KUGOU_CLIENT_VER: &str = "20000";

#[derive(Debug, Clone)]
pub struct KugouQrSession {
    pub mid: String,
    pub uuid: String,
    pub nickname: Option<String>,
    pub avatar_url: Option<String>,
}

fn now_millis() -> String {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis().to_string())
        .unwrap_or_else(|_| "1700000000000".to_string())
}

fn sign_web_params(params: &BTreeMap<&str, String>) -> String {
    let mut raw = String::with_capacity(256);
    raw.push_str(WEB_SIGN_SALT);
    for (k, v) in params {
        raw.push_str(k);
        raw.push('=');
        raw.push_str(v);
    }
    raw.push_str(WEB_SIGN_SALT);
    let digest = Md5::digest(raw.as_bytes());
    hex::encode_upper(digest)
}

fn build_signed_query(params: &BTreeMap<&str, String>) -> String {
    let sig = sign_web_params(params);
    let mut parts: Vec<String> = params
        .iter()
        .map(|(k, v)| format!("{k}={}", urlencoding::encode(v)))
        .collect();
    parts.push(format!("signature={sig}"));
    parts.join("&")
}

fn strip_data_url_prefix(raw: &str) -> String {
    if let Some(idx) = raw.find("base64,") {
        raw[idx + 7..].trim().to_string()
    } else {
        raw.trim().to_string()
    }
}

pub async fn create_qr(
    client: &reqwest::Client,
    sessions: &Mutex<HashMap<String, KugouQrSession>>,
) -> Result<Value, String> {
    let device_token = uuid::Uuid::new_v4().simple().to_string();
    let qrcode_txt = format!(
        "https://h5.kugou.com/apps/loginQRCode/html/index.html?appid={KUGOU_APPID}&"
    );
    let mut params = BTreeMap::new();
    params.insert("appid", KUGOU_APPID.to_string());
    params.insert("clienttime", now_millis());
    params.insert("clientver", KUGOU_CLIENT_VER.to_string());
    params.insert("mid", device_token.clone());
    params.insert("plat", "4".to_string());
    params.insert("qrcode_txt", qrcode_txt.clone());
    params.insert("srcappid", KUGOU_SRC_APPID.to_string());
    params.insert("type", "1".to_string());
    params.insert("uuid", device_token.clone());

    let url = format!(
        "https://login-user.kugou.com/v2/qrcode?{}",
        build_signed_query(&params)
    );
    let resp = client
        .get(&url)
        .header("User-Agent", UA)
        .header("Referer", "https://www.kugou.com/")
        .timeout(Duration::from_secs(10))
        .send()
        .await
        .map_err(|e| format!("申请酷狗登录二维码失败: {e}"))?;
    let data: Value = resp
        .json()
        .await
        .map_err(|e| format!("解析酷狗二维码响应失败: {e}"))?;

    let qr_key = data
        .get("data")
        .and_then(|d| d.get("qrcode"))
        .and_then(|v| v.as_str())
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| {
            let code = data.get("error_code").and_then(|v| v.as_i64()).unwrap_or(-1);
            format!("酷狗二维码生成失败（错误码 {code}）")
        })?
        .to_string();

    let image_base64 = data
        .get("data")
        .and_then(|d| d.get("qrcode_img"))
        .and_then(|v| v.as_str())
        .filter(|s| !s.trim().is_empty())
        .map(strip_data_url_prefix);

    let qr_url = format!("{qrcode_txt}qrcode={qr_key}");

    if let Ok(mut guard) = sessions.lock() {
        if guard.len() > 32 {
            guard.clear();
        }
        guard.insert(
            qr_key.clone(),
            KugouQrSession {
                mid: device_token.clone(),
                uuid: device_token,
                nickname: None,
                avatar_url: None,
            },
        );
    }

    Ok(json!({
        "key": qr_key,
        "url": qr_url,
        "imageBase64": image_base64,
        "prompt": "请打开手机酷狗音乐 App 扫描二维码并确认登录",
    }))
}

pub async fn poll_qr(
    client: &reqwest::Client,
    sessions: &Mutex<HashMap<String, KugouQrSession>>,
    key: &str,
) -> Result<Value, String> {
    let sess = sessions
        .lock()
        .ok()
        .and_then(|g| g.get(key).cloned())
        .unwrap_or_else(|| KugouQrSession {
            mid: "codaomni_kugou_web".to_string(),
            uuid: "codaomni_kugou_web".to_string(),
            nickname: None,
            avatar_url: None,
        });

    let mut params = BTreeMap::new();
    params.insert("appid", KUGOU_APPID.to_string());
    params.insert("clienttime", now_millis());
    params.insert("clientver", KUGOU_CLIENT_VER.to_string());
    params.insert("mid", sess.mid.clone());
    params.insert("plat", "4".to_string());
    params.insert("qrcode", key.to_string());
    params.insert("srcappid", KUGOU_SRC_APPID.to_string());
    params.insert("uuid", sess.uuid.clone());

    let url = format!(
        "https://login-user.kugou.com/v2/get_userinfo_qrcode?{}",
        build_signed_query(&params)
    );
    let resp = client
        .get(&url)
        .header("User-Agent", UA)
        .header("Referer", "https://www.kugou.com/")
        .timeout(Duration::from_secs(10))
        .send()
        .await
        .map_err(|e| format!("轮询酷狗扫码状态失败: {e}"))?;
    let set_cookies = super::collect_set_cookies(resp.headers());
    let data: Value = resp
        .json()
        .await
        .map_err(|e| format!("解析酷狗扫码状态失败: {e}"))?;

    let inner = data.get("data").unwrap_or(&Value::Null);
    let qr_status = inner.get("status").and_then(|v| v.as_i64()).unwrap_or(0);
    let nickname = inner
        .get("nickname")
        .and_then(|v| v.as_str())
        .filter(|s| !s.trim().is_empty())
        .map(|s| s.trim().to_string())
        .or_else(|| sess.nickname.clone());
    let pic = inner
        .get("pic")
        .and_then(|v| v.as_str())
        .filter(|s| !s.trim().is_empty())
        .map(super::normalize_cover_url)
        .or_else(|| sess.avatar_url.clone());

    match qr_status {
        1 => Ok(json!({
            "status": "waiting",
            "message": "请打开手机酷狗音乐 App 扫描二维码",
        })),
        2 => {
            if let Ok(mut guard) = sessions.lock() {
                if let Some(entry) = guard.get_mut(key) {
                    if nickname.is_some() {
                        entry.nickname = nickname.clone();
                    }
                    if pic.is_some() {
                        entry.avatar_url = pic.clone();
                    }
                }
            }
            Ok(json!({
                "status": "scanned",
                "nickname": nickname,
                "message": "已扫码，请在手机酷狗 App 中点击确认登录",
            }))
        }
        4 => {
            if let Ok(mut guard) = sessions.lock() {
                guard.remove(key);
            }
            let token = inner
                .get("token")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim()
                .to_string();
            let userid = inner
                .get("userid")
                .and_then(|v| {
                    v.as_i64()
                        .map(|n| n.to_string())
                        .or_else(|| v.as_str().map(|s| s.trim().to_string()))
                })
                .unwrap_or_default();

            let mut cookie_parts: Vec<String> = Vec::new();
            if !token.is_empty() {
                cookie_parts.push(format!("token={token}"));
                cookie_parts.push(format!("t={token}"));
            }
            if !userid.is_empty() {
                cookie_parts.push(format!("userid={userid}"));
                cookie_parts.push(format!("KugooID={userid}"));
            }
            if let Some(ref nick) = nickname {
                cookie_parts.push(format!("coda_kg_nick={}", urlencoding::encode(nick)));
            }
            if let Some(ref avatar) = pic {
                cookie_parts.push(format!("coda_kg_avatar={}", urlencoding::encode(avatar)));
            }
            if !set_cookies.is_empty() {
                cookie_parts.push(set_cookies);
            }
            let cookie = cookie_parts.join("; ");
            let final_nick = nickname.unwrap_or_else(|| {
                if userid.is_empty() {
                    "酷狗听友".to_string()
                } else {
                    format!("酷狗用户 {userid}")
                }
            });
            Ok(json!({
                "status": "confirmed",
                "nickname": final_nick,
                "avatarUrl": pic,
                "credentials": { "cookie": cookie },
                "message": "酷狗账号登录成功",
            }))
        }
        _ => {
            if let Ok(mut guard) = sessions.lock() {
                guard.remove(key);
            }
            Ok(json!({
                "status": "expired",
                "message": "二维码已过期，请点击刷新重新生成",
            }))
        }
    }
}

fn extract_cookie_value(cookie: &str, key: &str) -> Option<String> {
    for part in cookie.split(';') {
        if let Some((k, v)) = part.trim().split_once('=') {
            if k.trim().eq_ignore_ascii_case(key) {
                let val = v.trim();
                if !val.is_empty() {
                    return Some(val.to_string());
                }
            }
        }
    }
    None
}

pub async fn get_profile(cookie: &str) -> (Option<Value>, Option<Value>) {
    let userid = extract_cookie_value(cookie, "userid")
        .or_else(|| extract_cookie_value(cookie, "KugooID"))
        .unwrap_or_default();
    let nick = extract_cookie_value(cookie, "coda_kg_nick")
        .and_then(|s| urlencoding::decode(&s).ok().map(|c| c.into_owned()))
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| {
            if userid.is_empty() {
                "酷狗听友".to_string()
            } else {
                format!("酷狗用户 {userid}")
            }
        });
    let avatar = extract_cookie_value(cookie, "coda_kg_avatar")
        .and_then(|s| urlencoding::decode(&s).ok().map(|c| c.into_owned()))
        .filter(|s| s.starts_with("http"))
        .unwrap_or_default();

    let profile = json!({
        "userId": userid,
        "nickname": nick,
        "avatarUrl": avatar,
    });
    (Some(profile), None)
}
