// QQ 音乐双通道扫码鉴权模块：完整实现官方 QQ 互联（xlogin + 动态 ptqrshow + OAuth2 换取 qqmusic_key）与微信开放平台扫码登录。

use super::collect_set_cookies;
use base64::Engine;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/128.0.0.0 Safari/537.36";
const QQ_OAUTH_JUMP: &str = "https://graph.qq.com/oauth2.0/login_jump";
const QQ_OAUTH_REDIRECT: &str = "https://y.qq.com/portal/wx_redirect.html?login_type=1&surl=https://y.qq.com/";
const QQ_APPID: &str = "716027609";
const QQ_3RD_AID: &str = "100497308";
const WX_APPID: &str = "wx48db31d50e334801";

#[derive(Clone, Debug)]
pub enum QqQrSession {
    Qq { qrsig: String, login_sig: String, init_cookies: String, created_ms: u128 },
    Wechat { uuid: String, last_code: u16 },
}

fn now_ms() -> u128 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0)
}

fn dynamic_rand_t() -> String {
    format!("0.{:016}", (uuid::Uuid::new_v4().as_u128() ^ now_ms()) % 10_000_000_000_000_000)
}

fn hash33(seed: i64, text: &str) -> i64 {
    let mut h = seed;
    for ch in text.bytes() {
        h = h.wrapping_add(h << 5).wrapping_add(ch as i64);
    }
    h & 2_147_483_647
}

fn calc_ptqrtoken(qrsig: &str) -> i64 { hash33(0, qrsig) }
fn calc_gtk(skey: &str) -> i64 { hash33(5381, skey) }

fn merge_cookies(base: &str, extra: &str) -> String {
    let mut order: Vec<String> = Vec::new();
    let mut map: HashMap<String, String> = HashMap::new();
    for part in base.split(';').chain(extra.split(';')) {
        let Some((k, v)) = part.trim().split_once('=') else { continue };
        let (key, val) = (k.trim().to_string(), v.trim().to_string());
        if key.is_empty() || val.is_empty() { continue; }
        if !map.contains_key(&key) { order.push(key.clone()); }
        map.insert(key, val);
    }
    order.into_iter().filter_map(|k| map.get(&k).map(|v| format!("{k}={v}"))).collect::<Vec<_>>().join("; ")
}

fn get_cookie_value(cookie: &str, name: &str) -> Option<String> {
    cookie.split(';').find_map(|part| {
        let (k, v) = part.trim().split_once('=')?;
        (k.trim().eq_ignore_ascii_case(name) && !v.trim().is_empty()).then(|| v.trim().to_string())
    })
}

pub fn extract_uin_from_cookie(cookie: Option<&str>) -> String {
    let Some(c) = cookie else {
        return "0".to_string();
    };
    for key in ["uin", "p_uin", "musicid", "wxuin"] {
        if let Some(val) = get_cookie_value(c, key) {
            let digits: String = val.chars().filter(|ch| ch.is_ascii_digit()).collect();
            if !digits.is_empty() && digits != "0" {
                return digits;
            }
        }
    }
    "0".to_string()
}

pub async fn create_qr(
    client: &reqwest::Client,
    sessions: &Mutex<HashMap<String, QqQrSession>>,
    channel: Option<&str>,
) -> Result<Value, String> {
    if matches!(channel, Some("wx" | "wechat")) {
        return create_wechat_qr(client, sessions).await;
    }
    create_qq_oauth_qr(client, sessions).await
}

async fn create_qq_oauth_qr(
    client: &reqwest::Client,
    sessions: &Mutex<HashMap<String, QqQrSession>>,
) -> Result<Value, String> {
    // 1. 先向 xui.ptlogin2.qq.com 初始化官方 OAuth 会话，获取 pt_login_sig 与设备标识 Cookie，避免二维码直接被判过期
    let u1_enc = urlencoding::encode(QQ_OAUTH_JUMP);
    let xlogin_url = format!(
        "https://xui.ptlogin2.qq.com/cgi-bin/xlogin?appid={QQ_APPID}&daid=383&style=33&login_text=%E7%99%BB%E5%BD%95&hide_title_bar=1&hide_border=1&target=self&s_url={u1_enc}&pt_3rd_aid={QQ_3RD_AID}"
    );
    let xlogin_resp = client
        .get(&xlogin_url)
        .header("User-Agent", UA)
        .header("Referer", "https://y.qq.com/")
        .timeout(Duration::from_secs(10))
        .send()
        .await
        .map_err(|e| format!("初始化 QQ 登录会话失败: {e}"))?;
    let init_cookies = collect_set_cookies(xlogin_resp.headers());
    let login_sig = get_cookie_value(&init_cookies, "pt_login_sig").unwrap_or_default();

    // 2. 使用动态随机参数 t 拉取新鲜二维码并绑定同会话 Cookie，杜绝缓存导致的扫码即过期
    let rand_t = dynamic_rand_t();
    let qr_url = format!(
        "https://ssl.ptlogin2.qq.com/ptqrshow?appid={QQ_APPID}&e=2&l=M&s=3&d=72&v=4&t={rand_t}&daid=383&pt_3rd_aid={QQ_3RD_AID}"
    );
    let mut qr_req = client
        .get(&qr_url)
        .header("User-Agent", UA)
        .header("Referer", "https://xui.ptlogin2.qq.com/")
        .timeout(Duration::from_secs(10));
    if !init_cookies.is_empty() {
        qr_req = qr_req.header("Cookie", &init_cookies);
    }
    let resp = qr_req
        .send()
        .await
        .map_err(|e| format!("获取 QQ 二维码失败: {e}"))?;
    let qr_cookies = collect_set_cookies(resp.headers());
    let qrsig = get_cookie_value(&qr_cookies, "qrsig")
        .ok_or_else(|| "QQ 登录接口未返回 qrsig".to_string())?;
    let merged_init = merge_cookies(&init_cookies, &qr_cookies);
    let png_bytes = resp
        .bytes()
        .await
        .map_err(|e| format!("读取 QQ 二维码图像失败: {e}"))?;
    let b64 = base64::engine::general_purpose::STANDARD.encode(png_bytes);
    let key = uuid::Uuid::new_v4().simple().to_string();
    if let Ok(mut map) = sessions.lock() {
        map.insert(
            key.clone(),
            QqQrSession::Qq {
                qrsig,
                login_sig,
                init_cookies: merged_init,
                created_ms: now_ms(),
            },
        );
    }
    Ok(json!({
        "key": key,
        "imageBase64": b64,
        "prompt": "请使用手机 QQ 扫描二维码并确认授权 QQ 音乐登录",
    }))
}

async fn create_wechat_qr(
    client: &reqwest::Client,
    sessions: &Mutex<HashMap<String, QqQrSession>>,
) -> Result<Value, String> {
    let redirect = urlencoding::encode("https://y.qq.com/portal/wx_redirect.html?login_type=2&surl=https://y.qq.com/");
    let page_url = format!(
        "https://open.weixin.qq.com/connect/qrconnect?appid={WX_APPID}&redirect_uri={redirect}&response_type=code&scope=snsapi_login&state=STATE&href=https%3A%2F%2Fy.qq.com%2Fmediastyle%2Fmusic_v17%2Fsrc%2Fcss%2Fpopup_wechat.css#wechat_redirect"
    );
    let html = client
        .get(&page_url)
        .header("User-Agent", UA)
        .header("Referer", "https://y.qq.com/")
        .timeout(Duration::from_secs(10))
        .send()
        .await
        .map_err(|e| format!("获取微信扫码页面失败: {e}"))?
        .text()
        .await
        .map_err(|e| format!("读取微信扫码页面失败: {e}"))?;

    let uuid = extract_between(&html, "/connect/qrcode/", "\"")
        .or_else(|| extract_between(&html, "uuid=", "\""))
        .map(|s| s.split(&['&', '\'', '"', ' '][..]).next().unwrap_or("").to_string())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "未能解析微信扫码凭证 uuid".to_string())?;

    let img_bytes = client
        .get(format!("https://open.weixin.qq.com/connect/qrcode/{uuid}"))
        .header("User-Agent", UA)
        .header("Referer", "https://open.weixin.qq.com/")
        .timeout(Duration::from_secs(10))
        .send()
        .await
        .map_err(|e| format!("获取微信二维码图片失败: {e}"))?
        .bytes()
        .await
        .map_err(|e| format!("读取微信二维码图像失败: {e}"))?;

    let b64 = base64::engine::general_purpose::STANDARD.encode(img_bytes);
    let key = uuid::Uuid::new_v4().simple().to_string();
    if let Ok(mut map) = sessions.lock() {
        map.insert(key.clone(), QqQrSession::Wechat { uuid, last_code: 408 });
    }
    Ok(json!({
        "key": key,
        "imageBase64": b64,
        "prompt": "请使用手机微信扫描二维码并确认授权 QQ 音乐登录",
    }))
}

pub async fn poll_qr(
    client: &reqwest::Client,
    sessions: &Mutex<HashMap<String, QqQrSession>>,
    key: &str,
) -> Result<Value, String> {
    let sess = sessions
        .lock()
        .ok()
        .and_then(|m| m.get(key).cloned())
        .ok_or_else(|| "二维码会话已失效，请重新刷新".to_string())?;
    match sess {
        QqQrSession::Qq {
            qrsig,
            login_sig,
            init_cookies,
            created_ms,
        } => poll_qq_oauth_qr(client, sessions, key, &qrsig, &login_sig, &init_cookies, created_ms).await,
        QqQrSession::Wechat { uuid, last_code } => {
            poll_wechat_qr(client, sessions, key, &uuid, last_code).await
        }
    }
}

async fn poll_qq_oauth_qr(
    client: &reqwest::Client,
    sessions: &Mutex<HashMap<String, QqQrSession>>,
    key: &str,
    qrsig: &str,
    login_sig: &str,
    init_cookies: &str,
    created_ms: u128,
) -> Result<Value, String> {
    let token = calc_ptqrtoken(qrsig);
    let u1_enc = urlencoding::encode(QQ_OAUTH_JUMP);
    let elapsed = now_ms().saturating_sub(created_ms).max(1);
    let url = format!(
        "https://ssl.ptlogin2.qq.com/ptqrlogin?u1={u1_enc}&ptqrtoken={token}&ptredirect=0&h=1&t=1&g=1&from_ui=1&ptlang=2052&action=0-0-{elapsed}&js_ver=23091516&js_type=1&login_sig={login_sig}&pt_uistyle=40&aid={QQ_APPID}&daid=383&pt_3rd_aid={QQ_3RD_AID}&"
    );
    let cookie_hdr = merge_cookies(init_cookies, &format!("qrsig={qrsig}"));
    let resp = client
        .get(&url)
        .header("User-Agent", UA)
        .header("Referer", "https://xui.ptlogin2.qq.com/")
        .header("Cookie", &cookie_hdr)
        .timeout(Duration::from_secs(10))
        .send()
        .await
        .map_err(|e| format!("轮询 QQ 扫码状态失败: {e}"))?;
    let cookie_str = collect_set_cookies(resp.headers());
    let text = resp.text().await.unwrap_or_default();
    let fields = parse_ptui_cb_fields(&text);
    let code = fields.first().map(|s| s.as_str()).unwrap_or("");

    match code {
        "66" => Ok(json!({ "status": "waiting", "message": "等待手机 QQ 扫码" })),
        "67" => Ok(json!({ "status": "scanned", "message": "已扫码，请在手机 QQ 点击确认" })),
        "65" | "68" => {
            if let Ok(mut map) = sessions.lock() {
                map.remove(key);
            }
            let msg = if code == "68" {
                "已取消本次授权，请刷新二维码重试"
            } else {
                "二维码已失效，请点击刷新"
            };
            Ok(json!({ "status": "expired", "message": msg }))
        }
        "0" => {
            if let Ok(mut map) = sessions.lock() {
                map.remove(key);
            }
            let check_sig_url = fields.get(2).map(|s| s.as_str()).unwrap_or("");
            let nickname = fields
                .get(5)
                .filter(|s| !s.trim().is_empty())
                .cloned()
                .unwrap_or_else(|| "QQ 音乐听友".to_string());
            let mut collected = merge_cookies(&cookie_hdr, &cookie_str);
            if check_sig_url.starts_with("http") {
                if let Ok(extra) = follow_check_sig_cookies(check_sig_url, &collected).await {
                    collected = merge_cookies(&collected, &extra);
                }
            }
            if let Ok(music_cookies) = exchange_qq_music_oauth(client, &collected).await {
                collected = merge_cookies(&collected, &music_cookies);
            }
            Ok(json!({
                "status": "confirmed",
                "nickname": nickname,
                "message": "登录成功",
                "credentials": { "cookie": collected },
            }))
        }
        _ => Ok(json!({ "status": "waiting", "message": "等待扫码确认" })),
    }
}

async fn poll_wechat_qr(
    client: &reqwest::Client,
    sessions: &Mutex<HashMap<String, QqQrSession>>,
    key: &str,
    uuid: &str,
    last_code: u16,
) -> Result<Value, String> {
    let ts = now_ms();
    let url = format!(
        "https://lp.open.weixin.qq.com/connect/l/qrconnect?uuid={uuid}&last={last_code}&_={ts}"
    );
    let resp = match client
        .get(&url)
        .header("User-Agent", UA)
        .header("Referer", "https://open.weixin.qq.com/")
        .timeout(Duration::from_millis(2200))
        .send()
        .await
    {
        Ok(r) => r,
        Err(e) if e.is_timeout() => {
            return Ok(json!({ "status": "waiting", "message": "等待手机微信扫码" }));
        }
        Err(e) => return Err(format!("轮询微信扫码状态失败: {e}")),
    };
    let text = resp.text().await.unwrap_or_default();
    let errcode = extract_between(&text, "wx_errcode=", ";")
        .and_then(|s| s.trim().parse::<u16>().ok())
        .unwrap_or(408);

    match errcode {
        408 => Ok(json!({ "status": "waiting", "message": "等待手机微信扫码" })),
        404 => {
            if let Ok(mut map) = sessions.lock() {
                map.insert(
                    key.to_string(),
                    QqQrSession::Wechat {
                        uuid: uuid.to_string(),
                        last_code: 404,
                    },
                );
            }
            Ok(json!({ "status": "scanned", "message": "已扫码，请在微信点击确认登录" }))
        }
        402 | 403 => {
            if let Ok(mut map) = sessions.lock() {
                map.remove(key);
            }
            Ok(json!({ "status": "expired", "message": "微信二维码已失效，请点击刷新" }))
        }
        405 => {
            if let Ok(mut map) = sessions.lock() {
                map.remove(key);
            }
            let wx_code = extract_between(&text, "wx_code='", "'")
                .or_else(|| extract_between(&text, "wx_code=\"", "\""))
                .unwrap_or_default();
            if wx_code.is_empty() {
                return Ok(json!({ "status": "expired", "message": "未获取到微信授权码，请刷新重试" }));
            }
            let (cookies, nickname) = exchange_wechat_qqmusic_login(client, &wx_code).await?;
            Ok(json!({
                "status": "confirmed",
                "nickname": nickname.unwrap_or_else(|| "QQ 音乐听友".to_string()),
                "message": "登录成功",
                "credentials": { "cookie": cookies },
            }))
        }
        _ => Ok(json!({ "status": "waiting", "message": "等待扫码确认" })),
    }
}

async fn exchange_qq_music_oauth(
    client: &reqwest::Client,
    cookies: &str,
) -> Result<String, String> {
    let p_skey = get_cookie_value(cookies, "p_skey")
        .or_else(|| get_cookie_value(cookies, "skey"))
        .unwrap_or_default();
    if p_skey.is_empty() {
        return Ok(String::new());
    }
    let gtk = calc_gtk(&p_skey);
    let no_redirect = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(10))
        .build()
        .map_err(|e| e.to_string())?;
    let auth_time = now_ms().to_string();
    let ui = uuid::Uuid::new_v4().to_string().to_uppercase();
    let form = [
        ("response_type", "code"),
        ("client_id", QQ_3RD_AID),
        ("redirect_uri", QQ_OAUTH_REDIRECT),
        ("scope", "get_user_info"),
        ("state", "state"),
        ("switch", ""),
        ("from_ptlogin", "1"),
        ("src", "1"),
        ("update_auth", "1"),
        ("openapi", "80901010_1030"),
        ("g_tk", &gtk.to_string()),
        ("auth_time", &auth_time),
        ("ui", &ui),
    ];
    let resp = no_redirect
        .post("https://graph.qq.com/oauth2.0/authorize")
        .header("User-Agent", UA)
        .header("Referer", "https://graph.qq.com/oauth2.0/show")
        .header("Cookie", cookies)
        .form(&form)
        .send()
        .await
        .map_err(|e| e.to_string())?;
    let location = resp
        .headers()
        .get(reqwest::header::LOCATION)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    let code = extract_query_param(location, "code").unwrap_or_default();
    if code.is_empty() {
        return Ok(String::new());
    }
    let payload = json!({
        "comm": { "g_tk": gtk, "platform": "yqq", "ct": 24, "cv": 0 },
        "req": {
            "module": "QQConnectLogin.LoginServer",
            "method": "QQLogin",
            "param": { "code": code }
        }
    });
    let login_resp = client
        .post("https://u.y.qq.com/cgi-bin/musicu.fcg")
        .header("User-Agent", UA)
        .header("Referer", "https://y.qq.com/")
        .header("Cookie", cookies)
        .json(&payload)
        .timeout(Duration::from_secs(10))
        .send()
        .await
        .map_err(|e| e.to_string())?;
    let mut out_cookies = collect_set_cookies(login_resp.headers());
    if let Ok(data) = login_resp.json::<Value>().await {
        let (extra, _) = extract_musicu_login_fields(&data, false);
        if !extra.is_empty() {
            out_cookies = merge_cookies(&out_cookies, &extra);
        }
    }
    Ok(out_cookies)
}

async fn exchange_wechat_qqmusic_login(
    client: &reqwest::Client,
    wx_code: &str,
) -> Result<(String, Option<String>), String> {
    let payload = json!({
        "comm": { "g_tk": 5381, "platform": "yqq", "ct": 24, "cv": 0 },
        "req": {
            "module": "music.login.LoginServer",
            "method": "Login",
            "param": { "strAppid": WX_APPID, "code": wx_code, "tmeLoginType": 1 }
        }
    });
    let resp = client
        .post("https://u.y.qq.com/cgi-bin/musicu.fcg")
        .header("User-Agent", UA)
        .header("Referer", "https://y.qq.com/")
        .json(&payload)
        .timeout(Duration::from_secs(10))
        .send()
        .await
        .map_err(|e| format!("换取 QQ 音乐微信凭据失败: {e}"))?;
    let mut cookies = collect_set_cookies(resp.headers());
    let mut nick = None;
    if let Ok(data) = resp.json::<Value>().await {
        let (extra, n) = extract_musicu_login_fields(&data, true);
        if !extra.is_empty() {
            cookies = merge_cookies(&cookies, &extra);
        }
        nick = n;
    }
    Ok((cookies, nick))
}

fn extract_musicu_login_fields(data: &Value, include_wxuin: bool) -> (String, Option<String>) {
    let Some(d) = data.get("req").and_then(|r| r.get("data")) else {
        return (String::new(), None);
    };
    let mut extra = Vec::new();
    if let Some(mk) = d.get("musickey").and_then(|v| v.as_str()).filter(|s| !s.is_empty()) {
        extra.push(format!("qqmusic_key={mk}"));
        extra.push(format!("qm_keyst={mk}"));
    }
    if let Some(uid) = d.get("musicid").and_then(|v| v.as_i64()).filter(|n| *n > 0) {
        extra.push(format!("uin={uid}"));
        if include_wxuin {
            extra.push(format!("wxuin={uid}"));
        }
    }
    let nick = d
        .get("nick")
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    (extra.join("; "), nick)
}

fn parse_ptui_cb_fields(raw: &str) -> Vec<String> {
    let (Some(start), Some(end)) = (raw.find('('), raw.rfind(')')) else {
        return Vec::new();
    };
    if end <= start {
        return Vec::new();
    }
    raw[start + 1..end]
        .split(',')
        .map(|p| p.trim().trim_matches('\'').trim_matches('"').to_string())
        .collect()
}

fn extract_between(text: &str, start_marker: &str, end_marker: &str) -> Option<String> {
    let idx = text.find(start_marker)? + start_marker.len();
    let rest = &text[idx..];
    Some(rest[..rest.find(end_marker)?].to_string())
}

fn extract_query_param(url: &str, key: &str) -> Option<String> {
    url.split_once('?')?.1.split('#').next()?.split('&').find_map(|pair| {
        let (k, v) = pair.split_once('=')?;
        (k == key && !v.is_empty()).then(|| v.to_string())
    })
}

async fn follow_check_sig_cookies(start_url: &str, init_cookie: &str) -> Result<String, String> {
    let no_redirect = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(10))
        .build()
        .map_err(|e| e.to_string())?;
    let mut url = start_url.to_string();
    let mut collected = init_cookie.to_string();
    for _ in 0..5 {
        let mut req = no_redirect.get(&url).header("User-Agent", UA);
        if !collected.is_empty() {
            req = req.header("Cookie", &collected);
        }
        let Ok(resp) = req.send().await else { break };
        let extra = collect_set_cookies(resp.headers());
        if !extra.is_empty() {
            collected = merge_cookies(&collected, &extra);
        }
        match resp.headers().get(reqwest::header::LOCATION).and_then(|v| v.to_str().ok()).filter(|s| s.starts_with("http")) {
            Some(n) => url = n.to_string(),
            None => break,
        }
    }
    Ok(collected)
}

pub async fn get_profile(_client: &reqwest::Client, cookie: &str) -> (Option<Value>, Option<Value>) {
    let uin = extract_uin_from_cookie(Some(cookie));
    if uin == "0" && cookie.trim().is_empty() {
        return (None, None);
    }
    let nick = if uin != "0" { format!("QQ 听友 ({uin})") } else { "QQ 音乐听友".to_string() };
    let avatar = if uin != "0" { format!("https://q1.qlogo.cn/g?b=qq&nk={uin}&s=100") } else { String::new() };
    (Some(json!({ "id": uin, "nickname": nick, "avatarUrl": avatar })), None)
}
