// QQ 音乐合规内置适配器：提供公开热歌榜推荐、聚合搜索、同步歌词与合法试听/账号流解析（双通道扫码鉴权位于 qqmusic_auth）。

use super::qqmusic_auth;
use base64::Engine;
use serde_json::{json, Value};
use std::time::Duration;

const UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/128.0.0.0 Safari/537.36";

fn qq_cover(album_mid: &str) -> String {
    if album_mid.trim().is_empty() {
        String::new()
    } else {
        format!("https://y.gtimg.cn/music/photo_new/T002R500x500M000{album_mid}.jpg")
    }
}

fn parse_musicu_song(item: &Value) -> Option<Value> {
    let mid = item
        .get("mid")
        .or_else(|| item.get("songmid"))
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())?
        .to_string();
    let title = item
        .get("title")
        .or_else(|| item.get("name"))
        .or_else(|| item.get("songname"))
        .and_then(|v| v.as_str())?
        .trim()
        .to_string();
    if title.is_empty() {
        return None;
    }

    let artists: Vec<String> = item
        .get("singer")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|s| s.get("name").and_then(|n| n.as_str()).map(|x| x.to_string()))
                .collect()
        })
        .unwrap_or_default();
    let album_name = item
        .get("album")
        .and_then(|a| a.get("name"))
        .and_then(|v| v.as_str())
        .or_else(|| item.get("albumname").and_then(|v| v.as_str()))
        .unwrap_or("")
        .to_string();
    let album_mid = item
        .get("album")
        .and_then(|a| a.get("mid"))
        .and_then(|v| v.as_str())
        .or_else(|| item.get("albummid").and_then(|v| v.as_str()))
        .unwrap_or("");
    let duration_sec = item
        .get("interval")
        .and_then(|v| v.as_i64())
        .unwrap_or(0);

    Some(json!({
        "id": mid,
        "sourceId": "qqmusic",
        "sourceName": "QQ 音乐",
        "title": title,
        "artists": if artists.is_empty() { vec!["未知歌手".to_string()] } else { artists },
        "album": { "name": album_name },
        "albumName": album_name,
        "durationMs": duration_sec * 1000,
        "coverUrl": qq_cover(album_mid),
    }))
}

pub async fn recommend(client: &reqwest::Client, cookie: Option<&str>) -> Vec<Value> {
    let payload = json!({
        "comm": { "ct": 24, "cv": 0 },
        "toplist": {
            "module": "musicToplist.ToplistInfoServer",
            "method": "GetDetail",
            "param": { "topId": 26, "offset": 0, "num": 18, "period": "" }
        }
    });
    let mut req = client
        .post("https://u.y.qq.com/cgi-bin/musicu.fcg")
        .header("User-Agent", UA)
        .header("Referer", "https://y.qq.com/")
        .json(&payload)
        .timeout(Duration::from_secs(9));
    if let Some(c) = cookie.filter(|s| !s.trim().is_empty()) {
        req = req.header("Cookie", c);
    }

    let mut out = Vec::new();
    if let Ok(resp) = req.send().await {
        if let Ok(data) = resp.json::<Value>().await {
            if let Some(arr) = data
                .get("toplist")
                .and_then(|t| t.get("data"))
                .and_then(|d| d.get("songInfoList"))
                .and_then(|v| v.as_array())
            {
                for row in arr {
                    if let Some(song) = parse_musicu_song(row) {
                        out.push(song);
                    }
                }
            }
        }
    }
    out
}

pub async fn search(
    client: &reqwest::Client,
    keyword: &str,
    limit: u64,
    offset: u64,
    cookie: Option<&str>,
) -> Result<Vec<Value>, String> {
    let page_size = limit.clamp(1, 30);
    let page_num = (offset / page_size) + 1;
    let payload = json!({
        "comm": { "ct": 24, "cv": 0 },
        "req": {
            "module": "music.search.SearchCgiService",
            "method": "DoSearchForQQMusicDesktop",
            "param": {
                "query": keyword,
                "page_num": page_num,
                "num_per_page": page_size,
                "search_type": 0
            }
        }
    });
    let mut req = client
        .post("https://u.y.qq.com/cgi-bin/musicu.fcg")
        .header("User-Agent", UA)
        .header("Referer", "https://y.qq.com/")
        .json(&payload)
        .timeout(Duration::from_secs(10));
    if let Some(c) = cookie.filter(|s| !s.trim().is_empty()) {
        req = req.header("Cookie", c);
    }
    let resp = req
        .send()
        .await
        .map_err(|e| format!("QQ 音乐搜索失败: {e}"))?;
    let data: Value = resp
        .json()
        .await
        .map_err(|e| format!("QQ 音乐搜索解析失败: {e}"))?;
    let mut tracks = Vec::new();
    if let Some(arr) = data
        .get("req")
        .and_then(|r| r.get("data"))
        .and_then(|d| d.get("body"))
        .and_then(|b| b.get("song"))
        .and_then(|s| s.get("list"))
        .and_then(|v| v.as_array())
    {
        for row in arr {
            if let Some(song) = parse_musicu_song(row) {
                tracks.push(song);
            }
        }
    }
    if !tracks.is_empty() {
        return Ok(tracks);
    }

    // 访客未登录时自动回退至 QQ 音乐公开智能检索接口
    let smart_url = format!(
        "https://c.y.qq.com/splcloud/fcgi-bin/smartbox_new.fcg?key={}&format=json",
        urlencoding::encode(keyword)
    );
    if let Ok(smart_resp) = client
        .get(&smart_url)
        .header("User-Agent", UA)
        .header("Referer", "https://y.qq.com/")
        .timeout(Duration::from_secs(8))
        .send()
        .await
    {
        if let Ok(smart_data) = smart_resp.json::<Value>().await {
            if let Some(arr) = smart_data
                .get("data")
                .and_then(|d| d.get("song"))
                .and_then(|s| s.get("itemlist"))
                .and_then(|v| v.as_array())
            {
                for row in arr.iter().take(limit as usize) {
                    let Some(mid) = row.get("mid").and_then(|v| v.as_str()).filter(|s| !s.is_empty()) else {
                        continue;
                    };
                    let title = row.get("name").and_then(|v| v.as_str()).unwrap_or("").trim();
                    if title.is_empty() {
                        continue;
                    }
                    let singer = row.get("singer").and_then(|v| v.as_str()).unwrap_or("未知歌手");
                    tracks.push(json!({
                        "id": mid,
                        "sourceId": "qqmusic",
                        "sourceName": "QQ 音乐",
                        "title": title,
                        "artists": [singer],
                        "album": { "name": "QQ 音乐" },
                        "albumName": "QQ 音乐",
                        "durationMs": 0,
                        "coverUrl": "",
                    }));
                }
            }
        }
    }
    Ok(tracks)
}

pub async fn resolve_audio(
    client: &reqwest::Client,
    song: &Value,
    cookie: Option<&str>,
) -> Option<Value> {
    let mid = song.get("id").and_then(|v| v.as_str())?;
    let uin = qqmusic_auth::extract_uin_from_cookie(cookie);
    let payload = json!({
        "comm": { "uin": uin, "format": "json", "ct": 24, "cv": 0 },
        "req": {
            "module": "vkey.GetVkeyServer",
            "method": "CgiGetVkey",
            "param": {
                "guid": "codaomni001",
                "songmid": [mid],
                "songtype": [0],
                "uin": uin,
                "loginflag": if uin != "0" { 1 } else { 0 },
                "platform": "20"
            }
        }
    });
    let mut req = client
        .post("https://u.y.qq.com/cgi-bin/musicu.fcg")
        .header("User-Agent", UA)
        .header("Referer", "https://y.qq.com/")
        .json(&payload)
        .timeout(Duration::from_secs(10));
    if let Some(c) = cookie.filter(|s| !s.trim().is_empty()) {
        req = req.header("Cookie", c);
    }
    let resp = req.send().await.ok()?;
    let data: Value = resp.json().await.ok()?;
    let req_data = data.get("req")?.get("data")?;
    let purl = req_data
        .get("midurlinfo")
        .and_then(|v| v.as_array())
        .and_then(|a| a.first())
        .and_then(|i| i.get("purl"))
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())?;
    let sip = req_data
        .get("sip")
        .and_then(|v| v.as_array())
        .and_then(|a| a.first())
        .and_then(|v| v.as_str())
        .filter(|s| s.starts_with("http"))
        .unwrap_or("https://ws.stream.qqmusic.qq.com/");
    let full_url = if purl.starts_with("http") {
        purl.to_string()
    } else {
        format!("{sip}{purl}")
    };
    Some(json!({
        "url": full_url,
        "quality": "higher",
        "resolvedBy": "QQ 音乐",
    }))
}

pub async fn resolve_lyrics(client: &reqwest::Client, song: &Value) -> Option<Value> {
    let mid = song.get("id").and_then(|v| v.as_str())?;
    let resp = client
        .get(format!(
            "https://c.y.qq.com/lyric/fcgi-bin/fcg_query_lyric_new.fcg?songmid={mid}&format=json&nobase64=0"
        ))
        .header("User-Agent", UA)
        .header("Referer", "https://y.qq.com/")
        .timeout(Duration::from_secs(8))
        .send()
        .await
        .ok()?;
    let data: Value = resp.json().await.ok()?;
    let decode_b64 = |field: &str| -> Option<String> {
        let raw = data.get(field)?.as_str()?;
        if raw.trim().is_empty() {
            return None;
        }
        let bytes = base64::engine::general_purpose::STANDARD.decode(raw.trim()).ok()?;
        String::from_utf8(bytes).ok().filter(|s| !s.trim().is_empty())
    };
    let lrc = decode_b64("lyric")?;
    let trans = decode_b64("trans");
    Some(json!({
        "lrc": lrc,
        "translation": trans,
        "provider": "QQ 音乐",
    }))
}
