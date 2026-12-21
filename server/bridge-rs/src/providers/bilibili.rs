// 哔哩哔哩音乐区合规内置适配器：提供音乐区热榜、公开搜索、高清 DASH 音频流直连与 B 站官方扫码登录。

use super::{collect_set_cookies, normalize_cover_url};
use serde_json::{json, Value};
use std::time::Duration;

const UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/128.0.0.0 Safari/537.36";

fn strip_html_tags(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut inside = false;
    for ch in input.chars() {
        match ch {
            '<' => inside = true,
            '>' => inside = false,
            _ if !inside => out.push(ch),
            _ => {}
        }
    }
    out.replace("&amp;", "&")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
}

fn parse_duration_text(text: &str) -> i64 {
    let parts: Vec<i64> = text
        .split(':')
        .filter_map(|p| p.trim().parse::<i64>().ok())
        .collect();
    match parts.as_slice() {
        [m, s] => (m * 60 + s) * 1000,
        [h, m, s] => (h * 3600 + m * 60 + s) * 1000,
        [s] => s * 1000,
        _ => 0,
    }
}

fn proxied_bili_cover(raw: &str) -> String {
    let url = normalize_cover_url(raw);
    if url.is_empty() {
        return url;
    }
    format!(
        "/api/proxy/image?url={}&referer={}",
        urlencoding::encode(&url),
        urlencoding::encode("https://www.bilibili.com/")
    )
}

pub async fn recommend(client: &reqwest::Client, cookie: Option<&str>) -> Vec<Value> {
    let merged_cookie = match cookie.filter(|s| !s.trim().is_empty()) {
        Some(c) => c.to_string(),
        None => fetch_buvid3(client).await.unwrap_or_default(),
    };
    let mut req = client
        .get("https://api.bilibili.com/x/web-interface/ranking/v2?rid=3&type=all")
        .header("User-Agent", UA)
        .header("Referer", "https://www.bilibili.com/")
        .timeout(Duration::from_secs(9));
    if !merged_cookie.is_empty() {
        req = req.header("Cookie", &merged_cookie);
    }

    let mut out = Vec::new();
    if let Ok(resp) = req.send().await {
        if let Ok(data) = resp.json::<Value>().await {
            if let Some(arr) = data
                .get("data")
                .and_then(|d| d.get("list"))
                .and_then(|v| v.as_array())
            {
                for item in arr.iter().take(16) {
                    let Some(bvid) = item.get("bvid").and_then(|v| v.as_str()) else {
                        continue;
                    };
                    let title = item.get("title").and_then(|v| v.as_str()).unwrap_or("").trim();
                    if title.is_empty() {
                        continue;
                    }
                    let author = item
                        .get("owner")
                        .and_then(|o| o.get("name"))
                        .and_then(|v| v.as_str())
                        .unwrap_or("UP 主");
                    let cid = item.get("cid").and_then(|v| v.as_i64()).unwrap_or(0);
                    let dur_sec = item.get("duration").and_then(|v| v.as_i64()).unwrap_or(0);
                    let pic = item.get("pic").and_then(|v| v.as_str()).unwrap_or("");
                    let tname = item.get("tname").and_then(|v| v.as_str()).unwrap_or("B站音乐区");

                    out.push(json!({
                        "id": bvid,
                        "sourceId": "bilibili",
                        "sourceName": "哔哩哔哩音乐",
                        "title": title,
                        "artists": [author],
                        "album": { "name": tname },
                        "albumName": tname,
                        "durationMs": dur_sec * 1000,
                        "coverUrl": proxied_bili_cover(pic),
                        "data": { "bvid": bvid, "cid": cid },
                    }));
                }
            }
        }
    }
    if out.is_empty() {
        if let Ok(fallback) = search(client, "热门歌曲 现场", 12, cookie).await {
            return fallback;
        }
    }
    out
}

async fn fetch_buvid3(client: &reqwest::Client) -> Option<String> {
    let resp = client
        .get("https://api.bilibili.com/x/frontend/finger/spi")
        .header("User-Agent", UA)
        .header("Referer", "https://www.bilibili.com/")
        .timeout(Duration::from_secs(6))
        .send()
        .await
        .ok()?;
    let data: Value = resp.json().await.ok()?;
    data.get("data")?
        .get("b_3")?
        .as_str()
        .map(|s| format!("buvid3={s}"))
}

pub async fn search(
    client: &reqwest::Client,
    keyword: &str,
    limit: u64,
    cookie: Option<&str>,
) -> Result<Vec<Value>, String> {
    let merged_cookie = match cookie.filter(|s| !s.trim().is_empty()) {
        Some(c) => c.to_string(),
        None => fetch_buvid3(client).await.unwrap_or_default(),
    };
    let url = format!(
        "https://api.bilibili.com/x/web-interface/search/type?search_type=video&tids=3&keyword={}&page_size={}",
        urlencoding::encode(keyword),
        limit.clamp(1, 25)
    );
    let mut req = client
        .get(&url)
        .header("User-Agent", UA)
        .header("Referer", "https://www.bilibili.com/")
        .timeout(Duration::from_secs(10));
    if !merged_cookie.is_empty() {
        req = req.header("Cookie", merged_cookie);
    }
    let resp = req
        .send()
        .await
        .map_err(|e| format!("B 站音乐搜索失败: {e}"))?;
    let data: Value = resp
        .json()
        .await
        .map_err(|e| format!("B 站搜索结果解析失败: {e}"))?;

    let mut out = Vec::new();
    if let Some(arr) = data
        .get("data")
        .and_then(|d| d.get("result"))
        .and_then(|v| v.as_array())
    {
        for item in arr {
            let Some(bvid) = item.get("bvid").and_then(|v| v.as_str()).filter(|s| !s.is_empty()) else {
                continue;
            };
            let title = strip_html_tags(item.get("title").and_then(|v| v.as_str()).unwrap_or(""));
            if title.trim().is_empty() {
                continue;
            }
            let author = item.get("author").and_then(|v| v.as_str()).unwrap_or("UP 主");
            let pic = item.get("pic").and_then(|v| v.as_str()).unwrap_or("");
            let dur_str = item.get("duration").and_then(|v| v.as_str()).unwrap_or("0:00");
            let typename = item.get("typename").and_then(|v| v.as_str()).unwrap_or("B站音乐");
            out.push(json!({
                "id": bvid,
                "sourceId": "bilibili",
                "sourceName": "哔哩哔哩音乐",
                "title": title,
                "artists": [author],
                "album": { "name": typename },
                "albumName": typename,
                "durationMs": parse_duration_text(dur_str),
                "coverUrl": proxied_bili_cover(pic),
                "data": { "bvid": bvid },
            }));
        }
    }
    Ok(out)
}

pub async fn resolve_audio(
    client: &reqwest::Client,
    song: &Value,
    cookie: Option<&str>,
) -> Option<Value> {
    let bvid = song.get("id").and_then(|v| v.as_str())?;
    let mut cid = song
        .get("data")
        .and_then(|d| d.get("cid"))
        .and_then(|v| v.as_i64())
        .unwrap_or(0);

    if cid <= 0 {
        let view_resp = client
            .get(format!("https://api.bilibili.com/x/web-interface/view?bvid={bvid}"))
            .header("User-Agent", UA)
            .header("Referer", "https://www.bilibili.com/")
            .timeout(Duration::from_secs(8))
            .send()
            .await
            .ok()?;
        let view_json: Value = view_resp.json().await.ok()?;
        cid = view_json
            .get("data")
            .and_then(|d| d.get("cid"))
            .and_then(|v| v.as_i64())
            .unwrap_or(0);
    }
    if cid <= 0 {
        return None;
    }

    let mut req = client
        .get(format!(
            "https://api.bilibili.com/x/player/playurl?bvid={bvid}&cid={cid}&fnval=16&fourk=0"
        ))
        .header("User-Agent", UA)
        .header("Referer", "https://www.bilibili.com/")
        .timeout(Duration::from_secs(10));
    if let Some(c) = cookie.filter(|s| !s.trim().is_empty()) {
        req = req.header("Cookie", c);
    }
    let resp = req.send().await.ok()?;
    let data: Value = resp.json().await.ok()?;
    let audio_arr = data
        .get("data")
        .and_then(|d| d.get("dash"))
        .and_then(|dash| dash.get("audio"))
        .and_then(|v| v.as_array())?;

    let best = audio_arr
        .iter()
        .max_by_key(|a| a.get("bandwidth").and_then(|v| v.as_i64()).unwrap_or(0))?;
    let url = best
        .get("baseUrl")
        .or_else(|| best.get("base_url"))
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())?;
    let bw = best.get("bandwidth").and_then(|v| v.as_f64()).unwrap_or(192000.0);

    Some(json!({
        "url": url,
        "quality": if bw >= 280_000.0 { "exhigh" } else { "higher" },
        "bitrate": bw,
        "headers": {
            "Referer": "https://www.bilibili.com/",
            "User-Agent": UA,
        },
        "resolvedBy": "哔哩哔哩音乐",
    }))
}

pub async fn create_qr(client: &reqwest::Client) -> Result<Value, String> {
    let resp = client
        .get("https://passport.bilibili.com/x/passport-login/web/qrcode/generate")
        .header("User-Agent", UA)
        .header("Referer", "https://www.bilibili.com/")
        .timeout(Duration::from_secs(10))
        .send()
        .await
        .map_err(|e| format!("获取 B 站二维码失败: {e}"))?;
    let data: Value = resp
        .json()
        .await
        .map_err(|e| format!("解析 B 站二维码失败: {e}"))?;
    let qr_data = data
        .get("data")
        .ok_or_else(|| "B 站二维码接口返回为空".to_string())?;
    let key = qr_data
        .get("qrcode_key")
        .and_then(|v| v.as_str())
        .ok_or_else(|| "缺少 qrcode_key".to_string())?;
    let url = qr_data
        .get("url")
        .and_then(|v| v.as_str())
        .ok_or_else(|| "缺少二维码 url".to_string())?;
    Ok(json!({
        "key": key,
        "url": url,
        "prompt": "请打开手机「哔哩哔哩」扫描二维码并确认登录",
    }))
}

pub async fn poll_qr(client: &reqwest::Client, key: &str) -> Result<Value, String> {
    let resp = client
        .get(format!(
            "https://passport.bilibili.com/x/passport-login/web/qrcode/poll?qrcode_key={}",
            urlencoding::encode(key)
        ))
        .header("User-Agent", UA)
        .header("Referer", "https://www.bilibili.com/")
        .timeout(Duration::from_secs(10))
        .send()
        .await
        .map_err(|e| format!("轮询 B 站扫码状态失败: {e}"))?;
    let cookie_str = collect_set_cookies(resp.headers());
    let data: Value = resp
        .json()
        .await
        .map_err(|e| format!("解析 B 站扫码状态失败: {e}"))?;
    let code = data
        .get("data")
        .and_then(|d| d.get("code"))
        .and_then(|v| v.as_i64())
        .unwrap_or(86101);
    match code {
        0 => {
            let mut final_cookie = cookie_str;
            if !final_cookie.contains("SESSDATA=") {
                if let Some(cross_url) = data.get("data").and_then(|d| d.get("url")).and_then(|v| v.as_str()) {
                    if let Ok(parsed) = url::Url::parse(cross_url) {
                        let pairs: Vec<String> = parsed
                            .query_pairs()
                            .filter(|(k, _)| matches!(k.as_ref(), "DedeUserID" | "DedeUserID__ckMd5" | "SESSDATA" | "bili_jct"))
                            .map(|(k, v)| format!("{k}={v}"))
                            .collect();
                        if !pairs.is_empty() {
                            final_cookie = pairs.join("; ");
                        }
                    }
                }
            }
            Ok(json!({
                "status": "confirmed",
                "message": "B 站登录成功",
                "credentials": { "cookie": final_cookie },
            }))
        }
        86090 => Ok(json!({ "status": "scanned", "message": "已扫码，请在手机 B 站点击确认" })),
        86038 => Ok(json!({ "status": "expired", "message": "二维码已过期，请刷新" })),
        _ => Ok(json!({ "status": "waiting", "message": "等待手机 B 站扫码" })),
    }
}

pub async fn get_profile(client: &reqwest::Client, cookie: &str) -> (Option<Value>, Option<Value>) {
    let Ok(resp) = client
        .get("https://api.bilibili.com/x/web-interface/nav")
        .header("User-Agent", UA)
        .header("Referer", "https://www.bilibili.com/")
        .header("Cookie", cookie)
        .timeout(Duration::from_secs(8))
        .send()
        .await
    else {
        return (None, None);
    };
    let Ok(data) = resp.json::<Value>().await else {
        return (None, None);
    };
    let Some(nav) = data.get("data") else {
        return (None, None);
    };
    if nav.get("isLogin").and_then(|v| v.as_bool()) != Some(true) {
        return (None, None);
    }
    let uname = nav.get("uname").and_then(|v| v.as_str()).unwrap_or("B站听友");
    let mid = nav.get("mid").and_then(|v| v.as_i64()).unwrap_or(0);
    let face = nav
        .get("face")
        .and_then(|v| v.as_str())
        .map(normalize_cover_url)
        .unwrap_or_default();
    let vip = nav
        .get("vip")
        .and_then(|v| v.get("label"))
        .and_then(|l| l.get("text"))
        .and_then(|t| t.as_str())
        .filter(|s| !s.is_empty())
        .map(|lbl| json!({ "label": lbl }));
    (
        Some(json!({ "id": mid.to_string(), "nickname": uname, "avatarUrl": face })),
        vip,
    )
}
