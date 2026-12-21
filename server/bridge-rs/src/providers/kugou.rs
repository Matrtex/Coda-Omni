// 酷狗音乐合规内置适配器：提供 TOP500 榜单、公开搜索、音频元数据解析与同步歌词。

use super::normalize_cover_url;
use base64::Engine;
use serde_json::{json, Value};
use std::time::Duration;

const UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/128.0.0.0 Safari/537.36";

fn parse_filename(filename: &str) -> (String, String) {
    if let Some((artist, title)) = filename.split_once(" - ") {
        (title.trim().to_string(), artist.trim().to_string())
    } else {
        (filename.trim().to_string(), "未知歌手".to_string())
    }
}

fn parse_kugou_row(item: &Value) -> Option<Value> {
    let hash = item
        .get("hash")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())?
        .to_string();
    let filename = item
        .get("filename")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let (fallback_title, fallback_artist) = parse_filename(filename);
    let title = item
        .get("songname")
        .and_then(|v| v.as_str())
        .filter(|s| !s.trim().is_empty())
        .map(|s| s.trim().to_string())
        .unwrap_or(fallback_title);
    if title.is_empty() {
        return None;
    }
    let artist = item
        .get("singername")
        .and_then(|v| v.as_str())
        .filter(|s| !s.trim().is_empty())
        .map(|s| s.trim().to_string())
        .unwrap_or(fallback_artist);
    let album = item
        .get("album_name")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let dur_sec = item.get("duration").and_then(|v| v.as_i64()).unwrap_or(0);
    let raw_cover = item
        .get("album_sizable_cover")
        .or_else(|| item.get("trans_param").and_then(|t| t.get("union_cover")))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .replace("{size}", "400");

    Some(json!({
        "id": hash,
        "sourceId": "kugou",
        "sourceName": "酷狗音乐",
        "title": title,
        "artists": [artist],
        "album": { "name": album },
        "albumName": album,
        "durationMs": dur_sec * 1000,
        "coverUrl": normalize_cover_url(&raw_cover),
    }))
}

pub async fn recommend(client: &reqwest::Client) -> Vec<Value> {
    let mut out = Vec::new();
    let Ok(resp) = client
        .get("http://mobilecdn.kugou.com/api/v3/rank/song?rankid=8888&page=1&pagesize=16&json=true")
        .header("User-Agent", UA)
        .timeout(Duration::from_secs(8))
        .send()
        .await
    else {
        return out;
    };
    if let Ok(data) = resp.json::<Value>().await {
        if let Some(arr) = data
            .get("data")
            .and_then(|d| d.get("info"))
            .and_then(|v| v.as_array())
        {
            for row in arr {
                if let Some(song) = parse_kugou_row(row) {
                    out.push(song);
                }
            }
        }
    }
    out
}

pub async fn search(client: &reqwest::Client, keyword: &str, limit: u64) -> Result<Vec<Value>, String> {
    let url = format!(
        "http://mobilecdn.kugou.com/api/v3/search/song?format=json&keyword={}&page=1&pagesize={}",
        urlencoding::encode(keyword),
        limit.clamp(1, 25)
    );
    let resp = client
        .get(&url)
        .header("User-Agent", UA)
        .timeout(Duration::from_secs(9))
        .send()
        .await
        .map_err(|e| format!("酷狗搜索失败: {e}"))?;
    let data: Value = resp
        .json()
        .await
        .map_err(|e| format!("酷狗搜索解析失败: {e}"))?;
    let mut out = Vec::new();
    if let Some(arr) = data
        .get("data")
        .and_then(|d| d.get("info"))
        .and_then(|v| v.as_array())
    {
        for row in arr {
            if let Some(song) = parse_kugou_row(row) {
                out.push(song);
            }
        }
    }
    Ok(out)
}

pub async fn resolve_audio(client: &reqwest::Client, song: &Value) -> Option<Value> {
    let hash = song.get("id").and_then(|v| v.as_str())?;
    let resp = client
        .get(format!("https://m.kugou.com/app/i/getSongInfo.php?cmd=playInfo&hash={hash}"))
        .header("User-Agent", UA)
        .timeout(Duration::from_secs(8))
        .send()
        .await
        .ok()?;
    let data: Value = resp.json().await.ok()?;
    let url = data
        .get("url")
        .or_else(|| data.get("backup_url").and_then(|v| v.as_array()).and_then(|a| a.first()))
        .and_then(|v| v.as_str())
        .filter(|s| s.starts_with("http"))?;
    let br = data.get("bitRate").and_then(|v| v.as_f64()).unwrap_or(128.0) * 1000.0;
    let time_len_s = data.get("timeLength").and_then(|v| v.as_i64()).unwrap_or(0);
    let song_dur_ms = song.get("durationMs").and_then(|v| v.as_i64()).unwrap_or(0);
    let is_free_part = data.get("is_free_part").and_then(|v| v.as_i64()).unwrap_or(0) == 1;
    let is_trial = is_free_part || (time_len_s > 0 && time_len_s <= 65 && song_dur_ms > 90_000);
    Some(json!({
        "url": url,
        "quality": "standard",
        "bitrate": br,
        "isTrial": is_trial,
        "resolvedBy": "酷狗音乐",
    }))
}

pub async fn resolve_lyrics(client: &reqwest::Client, song: &Value) -> Option<Value> {
    let hash = song.get("id").and_then(|v| v.as_str())?;
    let title = song.get("title").and_then(|v| v.as_str()).unwrap_or("");
    let dur = song.get("durationMs").and_then(|v| v.as_i64()).unwrap_or(0);
    let search_url = format!(
        "http://krcs.kugou.com/search?ver=1&man=yes&client=mobi&keyword={}&duration={dur}&hash={hash}",
        urlencoding::encode(title)
    );
    let search_res: Value = client
        .get(&search_url)
        .header("User-Agent", UA)
        .timeout(Duration::from_secs(7))
        .send()
        .await
        .ok()?
        .json()
        .await
        .ok()?;
    let cand = search_res.get("candidates")?.as_array()?.first()?;
    let cid = cand.get("id")?.as_str()?;
    let ak = cand.get("accesskey")?.as_str()?;

    let dl_res: Value = client
        .get(format!(
            "http://lyrics.kugou.com/download?ver=1&client=pc&id={cid}&accesskey={ak}&fmt=lrc&charset=utf8"
        ))
        .header("User-Agent", UA)
        .timeout(Duration::from_secs(7))
        .send()
        .await
        .ok()?
        .json()
        .await
        .ok()?;
    let b64 = dl_res.get("content")?.as_str()?;
    let bytes = base64::engine::general_purpose::STANDARD.decode(b64.trim()).ok()?;
    let lrc = String::from_utf8(bytes).ok()?;
    if lrc.trim().is_empty() {
        return None;
    }
    Some(json!({
        "lrc": lrc,
        "provider": "酷狗音乐",
    }))
}
