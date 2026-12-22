// 酷我音乐合规内置适配器：提供热榜推荐、精选歌单、全曲库搜索、官方公开音频流、同步歌词与热搜发现。

use super::normalize_cover_url;
use serde_json::{json, Value};
use std::time::Duration;

const UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/128.0.0.0 Safari/537.36";

fn upgrade_kuwo_cover(short: &str, fallback: &str) -> String {
    let trimmed = short.trim();
    if !trimmed.is_empty() {
        if trimmed.starts_with("http") {
            return normalize_cover_url(trimmed);
        }
        let upgraded = if let Some(rest) = trimmed.strip_prefix("120/") {
            format!("500/{rest}")
        } else {
            trimmed.to_string()
        };
        return format!("https://img1.kuwo.cn/star/albumcover/{upgraded}");
    }
    let fb = fallback.trim();
    if fb.starts_with("http") {
        return normalize_cover_url(fb);
    }
    String::new()
}

fn clean_html_entities(raw: &str) -> String {
    raw.replace("&nbsp;", " ")
        .replace("&amp;", "&")
        .replace("&apos;", "'")
        .replace("&quot;", "\"")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .trim()
        .to_string()
}

fn parse_kuwo_search_song(item: &Value) -> Option<Value> {
    let raw_id = item
        .get("MUSICRID")
        .or_else(|| item.get("DC_TARGETID"))
        .or_else(|| item.get("id"))
        .and_then(|v| {
            v.as_str()
                .map(|s| s.to_string())
                .or_else(|| v.as_i64().map(|n| n.to_string()))
        })?;
    let id = raw_id.trim_start_matches("MUSIC_").trim().to_string();
    if id.is_empty() {
        return None;
    }
    let title = clean_html_entities(
        item.get("SONGNAME")
            .or_else(|| item.get("NAME"))
            .or_else(|| item.get("name"))
            .and_then(|v| v.as_str())
            .unwrap_or(""),
    );
    if title.is_empty() {
        return None;
    }
    let artist_raw = clean_html_entities(
        item.get("ARTIST")
            .or_else(|| item.get("artist"))
            .and_then(|v| v.as_str())
            .unwrap_or("未知歌手"),
    );
    let artists: Vec<String> = artist_raw
        .split('&')
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();
    let artist_id = item
        .get("ARTISTID")
        .or_else(|| item.get("artistid"))
        .and_then(|v| v.as_str().map(|s| s.to_string()).or_else(|| v.as_i64().map(|n| n.to_string())))
        .unwrap_or_default();
    let album = clean_html_entities(
        item.get("ALBUM")
            .or_else(|| item.get("album"))
            .and_then(|v| v.as_str())
            .unwrap_or(""),
    );
    let album_id = item
        .get("ALBUMID")
        .or_else(|| item.get("albumid"))
        .and_then(|v| v.as_str().map(|s| s.to_string()).or_else(|| v.as_i64().map(|n| n.to_string())))
        .unwrap_or_default();
    let dur_sec = item
        .get("DURATION")
        .or_else(|| item.get("duration"))
        .and_then(|v| v.as_i64().or_else(|| v.as_str().and_then(|s| s.parse::<i64>().ok())))
        .unwrap_or(0);
    let short_pic = item
        .get("web_albumpic_short")
        .or_else(|| item.get("albumpic"))
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let fallback_pic = item
        .get("hts_MVPIC")
        .or_else(|| item.get("pic"))
        .and_then(|v| v.as_str())
        .unwrap_or("");

    Some(json!({
        "id": id,
        "sourceId": "kuwo",
        "sourceName": "酷我音乐",
        "title": title,
        "artistId": artist_id,
        "artists": if artists.is_empty() { vec!["未知歌手".to_string()] } else { artists },
        "album": { "id": album_id, "name": album },
        "albumId": album_id,
        "albumName": album,
        "durationMs": dur_sec * 1000,
        "coverUrl": upgrade_kuwo_cover(short_pic, fallback_pic),
    }))
}

pub async fn recommend(client: &reqwest::Client) -> Vec<Value> {
    let mut out = Vec::new();
    // 轮询抓取酷我飙升榜（93）与热歌榜（16）
    for bang_id in [93, 16] {
        let url = format!(
            "http://kbangserver.kuwo.cn/ksong.s?from=pc&fmt=json&pn=0&rn=12&type=bang&data=content&id={bang_id}&show_copyright_off=0&pcmp4=1&isbang=1"
        );
        let Ok(resp) = client
            .get(&url)
            .header("User-Agent", UA)
            .header("Referer", "https://www.kuwo.cn/")
            .timeout(Duration::from_secs(8))
            .send()
            .await
        else {
            continue;
        };
        if let Ok(data) = resp.json::<Value>().await {
            if let Some(arr) = data.get("musiclist").and_then(|v| v.as_array()) {
                for row in arr {
                    if let Some(song) = parse_kuwo_search_song(row) {
                        out.push(song);
                    }
                }
            }
        }
        if out.len() >= 18 {
            break;
        }
    }
    out
}

pub async fn recommend_playlists(client: &reqwest::Client) -> Vec<Value> {
    let url = "http://wapi.kuwo.cn/api/pc/classify/playlist/getRcmPlayList?loginUid=0&loginSid=0&appUid=76039576&pn=1&rn=12&order=hot";
    let Ok(resp) = client
        .get(url)
        .header("User-Agent", UA)
        .header("Referer", "https://www.kuwo.cn/")
        .timeout(Duration::from_secs(8))
        .send()
        .await
    else {
        return Vec::new();
    };
    let Ok(data) = resp.json::<Value>().await else {
        return Vec::new();
    };
    let Some(arr) = data
        .get("data")
        .and_then(|d| d.get("data"))
        .and_then(|v| v.as_array())
    else {
        return Vec::new();
    };
    arr.iter()
        .filter_map(|item| {
            let id = item
                .get("id")
                .and_then(|v| v.as_str().map(|s| s.to_string()).or_else(|| v.as_i64().map(|n| n.to_string())))?;
            let name = clean_html_entities(item.get("name").and_then(|v| v.as_str()).unwrap_or(""));
            if name.is_empty() {
                return None;
            }
            let cover = normalize_cover_url(item.get("img").and_then(|v| v.as_str()).unwrap_or(""));
            let creator = clean_html_entities(item.get("uname").and_then(|v| v.as_str()).unwrap_or("酷我官方"));
            let count = item
                .get("total")
                .and_then(|v| v.as_i64().or_else(|| v.as_str().and_then(|s| s.parse().ok())))
                .unwrap_or(0);
            let play_cnt = item
                .get("listencnt")
                .and_then(|v| v.as_i64().or_else(|| v.as_str().and_then(|s| s.parse().ok())))
                .unwrap_or(0);
            Some(json!({
                "id": id,
                "sourceId": "kuwo",
                "sourceName": "酷我音乐",
                "name": name,
                "title": name,
                "coverUrl": cover,
                "creator": creator,
                "trackCount": count,
                "playCount": play_cnt,
                "description": item.get("desc").and_then(|v| v.as_str()).unwrap_or(""),
            }))
        })
        .collect()
}

pub async fn get_playlist_detail(client: &reqwest::Client, playlist_id: &str) -> Option<Value> {
    let pid = playlist_id.trim();
    if pid.is_empty() {
        return None;
    }
    let url = format!(
        "http://nplserver.kuwo.cn/pl.svc?op=getlistinfo&pid={}&pn=0&rn=60&encode=utf8&keyset=pl2012&identity=kuwo&pcmp4=1&vipver=MUSIC_9.0.5.0_W1&newver=1",
        urlencoding::encode(pid)
    );
    let resp = client
        .get(&url)
        .header("User-Agent", UA)
        .header("Referer", "https://www.kuwo.cn/")
        .timeout(Duration::from_secs(9))
        .send()
        .await
        .ok()?;
    let data: Value = resp.json().await.ok()?;
    let title = clean_html_entities(data.get("title").and_then(|v| v.as_str()).unwrap_or("酷我歌单"));
    let cover = normalize_cover_url(data.get("pic").and_then(|v| v.as_str()).unwrap_or(""));
    let desc = clean_html_entities(data.get("info").and_then(|v| v.as_str()).unwrap_or(""));
    let tracks: Vec<Value> = data
        .get("musiclist")
        .and_then(|v| v.as_array())
        .map(|arr| arr.iter().filter_map(parse_kuwo_search_song).collect())
        .unwrap_or_default();
    Some(json!({
        "id": pid,
        "sourceId": "kuwo",
        "sourceName": "酷我音乐",
        "name": title,
        "title": title,
        "coverUrl": cover,
        "description": desc,
        "trackCount": tracks.len(),
        "tracks": tracks,
        "songs": tracks,
    }))
}

pub async fn search(client: &reqwest::Client, keyword: &str, limit: u64, offset: u64) -> Result<Vec<Value>, String> {
    let rn = limit.clamp(1, 30);
    let pn = offset / rn.max(1);
    let url = format!(
        "http://search.kuwo.cn/r.s?all={}&ft=music&rformat=json&encoding=utf8&pcjson=1&vipver=1&pn={pn}&rn={rn}",
        urlencoding::encode(keyword)
    );
    let resp = client
        .get(&url)
        .header("User-Agent", UA)
        .header("Referer", "https://www.kuwo.cn/")
        .timeout(Duration::from_secs(9))
        .send()
        .await
        .map_err(|e| format!("酷我搜索失败: {e}"))?;
    let data: Value = resp
        .json()
        .await
        .map_err(|e| format!("酷我搜索解析失败: {e}"))?;
    let mut out = Vec::new();
    if let Some(arr) = data.get("abslist").and_then(|v| v.as_array()) {
        for row in arr {
            if let Some(song) = parse_kuwo_search_song(row) {
                out.push(song);
            }
        }
    }
    Ok(out)
}

pub async fn search_artists(client: &reqwest::Client, keyword: &str, limit: u64) -> Result<Vec<Value>, String> {
    let url = format!(
        "http://search.kuwo.cn/r.s?all={}&ft=artist&rformat=json&encoding=utf8&pcjson=1&pn=0&rn={}",
        urlencoding::encode(keyword),
        limit.clamp(1, 15)
    );
    let resp = client
        .get(&url)
        .header("User-Agent", UA)
        .timeout(Duration::from_secs(8))
        .send()
        .await
        .map_err(|e| format!("酷我歌手搜索失败: {e}"))?;
    let data: Value = resp.json().await.map_err(|e| format!("酷我歌手解析失败: {e}"))?;
    let base_pic = data
        .get("BASEPICPATH")
        .and_then(|v| v.as_str())
        .unwrap_or("https://img1.kuwo.cn/star/starheads/");
    let mut out = Vec::new();
    if let Some(arr) = data.get("abslist").and_then(|v| v.as_array()) {
        for row in arr {
            let Some(id) = row.get("ARTISTID").and_then(|v| v.as_str()) else { continue };
            let name = clean_html_entities(row.get("ARTIST").and_then(|v| v.as_str()).unwrap_or(""));
            if name.is_empty() { continue; }
            let pic_rel = row.get("hts_PICPATH").or_else(|| row.get("PICPATH")).and_then(|v| v.as_str()).unwrap_or("");
            let avatar = if pic_rel.starts_with("http") {
                normalize_cover_url(pic_rel)
            } else if !pic_rel.is_empty() {
                normalize_cover_url(&format!("{base_pic}{pic_rel}"))
            } else {
                String::new()
            };
            out.push(json!({
                "id": id,
                "sourceId": "kuwo",
                "sourceName": "酷我音乐",
                "name": name,
                "avatarUrl": avatar,
            }));
        }
    }
    Ok(out)
}

pub async fn search_albums(client: &reqwest::Client, keyword: &str, limit: u64) -> Result<Vec<Value>, String> {
    let url = format!(
        "http://search.kuwo.cn/r.s?all={}&ft=album&rformat=json&encoding=utf8&pcjson=1&pn=0&rn={}",
        urlencoding::encode(keyword),
        limit.clamp(1, 15)
    );
    let resp = client
        .get(&url)
        .header("User-Agent", UA)
        .timeout(Duration::from_secs(8))
        .send()
        .await
        .map_err(|e| format!("酷我专辑搜索失败: {e}"))?;
    let data: Value = resp.json().await.map_err(|e| format!("酷我专辑解析失败: {e}"))?;
    let mut out = Vec::new();
    if let Some(arr) = data.get("albumlist").and_then(|v| v.as_array()) {
        for row in arr {
            let Some(id) = row.get("albumid").or_else(|| row.get("DC_TARGETID")).and_then(|v| v.as_str()) else { continue };
            let title = clean_html_entities(row.get("name").and_then(|v| v.as_str()).unwrap_or(""));
            if title.is_empty() { continue; }
            let artist = clean_html_entities(row.get("artist").and_then(|v| v.as_str()).unwrap_or("酷我音乐"));
            let pic = row.get("pic").and_then(|v| v.as_str()).unwrap_or("");
            let cover = upgrade_kuwo_cover(pic, "");
            out.push(json!({
                "id": id,
                "sourceId": "kuwo",
                "sourceName": "酷我音乐",
                "title": title,
                "name": title,
                "artistName": artist,
                "artists": [artist],
                "coverUrl": cover,
                "publishDate": row.get("pub").and_then(|v| v.as_str()).unwrap_or(""),
            }));
        }
    }
    Ok(out)
}

pub async fn resolve_audio(client: &reqwest::Client, song: &Value, cookie: Option<&str>) -> Option<Value> {
    let id = song.get("id").and_then(|v| v.as_str())?.trim_start_matches("MUSIC_");
    let url = format!("https://antiserver.kuwo.cn/anti.s?type=convert_url3&rid={id}&format=mp3");
    let mut req = client
        .get(&url)
        .header("User-Agent", UA)
        .header("Referer", "https://www.kuwo.cn/")
        .timeout(Duration::from_secs(8));
    if let Some(ck) = cookie.filter(|c| !c.trim().is_empty()) {
        req = req.header("Cookie", ck);
    }
    let data: Value = req.send().await.ok()?.json().await.ok()?;
    let play_url = data
        .get("url")
        .and_then(|v| v.as_str())
        .filter(|s| s.starts_with("http"))?
        .to_string();
    Some(json!({
        "url": play_url,
        "quality": "standard",
        "bitrate": 128000.0,
        "isTrial": false,
        "resolvedBy": "酷我音乐",
    }))
}

pub async fn resolve_lyrics(client: &reqwest::Client, song: &Value) -> Option<Value> {
    let id = song.get("id").and_then(|v| v.as_str())?.trim_start_matches("MUSIC_");
    let url = format!("https://www.kuwo.cn/openapi/v1/www/lyric/getlyric?musicId={id}");
    let data: Value = client
        .get(&url)
        .header("User-Agent", UA)
        .header("Referer", "https://www.kuwo.cn/")
        .timeout(Duration::from_secs(7))
        .send()
        .await
        .ok()?
        .json()
        .await
        .ok()?;
    let list = data.get("data")?.get("lrclist")?.as_array()?;
    if list.is_empty() {
        return None;
    }
    let mut lines = Vec::with_capacity(list.len());
    for item in list {
        let text = item.get("lineLyric").and_then(|v| v.as_str()).unwrap_or("").trim();
        let sec: f64 = item
            .get("time")
            .and_then(|v| v.as_str().and_then(|s| s.parse().ok()).or_else(|| v.as_f64()))
            .unwrap_or(0.0);
        let mins = (sec / 60.0).floor() as u64;
        let rem = sec - (mins as f64) * 60.0;
        lines.push(format!("[{mins:02}:{rem:05.2}]{text}"));
    }
    Some(json!({
        "lrc": lines.join("\n"),
        "provider": "酷我音乐",
    }))
}

pub async fn fetch_hot_keywords(client: &reqwest::Client) -> Vec<String> {
    let url = "http://hotword.kuwo.cn/hotword.s?prod=kwplayer_ar_9.3.0.1&corp=kuwo&newver=2&vipver=9.3.0.1&source=kwplayer_ar_9.3.0.1_40.apk&p2p=1&notrace=0&uid=0&ver=kwplayer_ar_9.3.0.1&plat=ar&rformat=json&encoding=utf8&tabid=1";
    let Ok(resp) = client
        .get(url)
        .header("User-Agent", UA)
        .timeout(Duration::from_secs(6))
        .send()
        .await
    else {
        return Vec::new();
    };
    let Ok(data) = resp.json::<Value>().await else {
        return Vec::new();
    };
    data.get("tagvalue")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|item| item.get("key").and_then(|v| v.as_str()).map(|s| s.to_string()))
                .take(24)
                .collect()
        })
        .unwrap_or_default()
}
