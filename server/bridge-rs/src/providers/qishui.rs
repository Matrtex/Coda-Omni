// 汽水音乐（字节跳动 Luna）合规内置适配器：提供热门榜单、精选歌单、全曲库检索、VOD 公开流、逐字歌词与真实听友热评。

use super::normalize_cover_url;
use serde_json::{json, Value};
use std::time::Duration;

const UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/128.0.0.0 Safari/537.36";
const PC_QUERY_TAIL: &str = "aid=386088&app_name=luna_pc&device_platform=web";

fn build_qishui_image(obj: &Value) -> String {
    let uri = obj.get("uri").and_then(|v| v.as_str()).unwrap_or("").trim();
    let base = obj
        .get("urls")
        .and_then(|v| v.as_array())
        .and_then(|a| a.first())
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim();
    if uri.is_empty() || base.is_empty() {
        return String::new();
    }
    normalize_cover_url(&format!("{base}{uri}~c5_500x500.jpeg"))
}

fn parse_qishui_track(track: &Value) -> Option<Value> {
    let id = track.get("id").and_then(|v| v.as_str()).filter(|s| !s.is_empty())?;
    let title = track.get("name").and_then(|v| v.as_str()).unwrap_or("").trim();
    if title.is_empty() {
        return None;
    }
    let artists_arr = track.get("artists").and_then(|v| v.as_array());
    let mut artists: Vec<String> = Vec::new();
    let mut artist_id = String::new();
    if let Some(arr) = artists_arr {
        for a in arr {
            if artist_id.is_empty() {
                if let Some(aid) = a.get("id").and_then(|v| v.as_str()) {
                    artist_id = aid.to_string();
                }
            }
            if let Some(n) = a.get("name").and_then(|v| v.as_str()).filter(|s| !s.trim().is_empty()) {
                artists.push(n.trim().to_string());
            }
        }
    }
    if artists.is_empty() {
        artists.push("汽水音乐人".to_string());
    }
    let album_obj = track.get("album").unwrap_or(&Value::Null);
    let album_id = album_obj.get("id").and_then(|v| v.as_str()).unwrap_or("").to_string();
    let album_name = album_obj.get("name").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
    let cover = album_obj
        .get("url_cover")
        .map(build_qishui_image)
        .unwrap_or_default();
    let duration_ms = track.get("duration").and_then(|v| v.as_i64()).unwrap_or(0);

    Some(json!({
        "id": id,
        "sourceId": "qishui",
        "sourceName": "汽水音乐",
        "title": title,
        "artistId": artist_id,
        "artists": artists,
        "album": { "id": album_id, "name": album_name },
        "albumId": album_id,
        "albumName": album_name,
        "durationMs": duration_ms,
        "coverUrl": cover,
    }))
}

fn parse_qishui_playlist(pl: &Value) -> Option<Value> {
    let id = pl.get("id").and_then(|v| v.as_str()).filter(|s| !s.is_empty())?;
    let title = pl.get("title").and_then(|v| v.as_str()).unwrap_or("").trim();
    if title.is_empty() {
        return None;
    }
    let cover = pl.get("url_cover").map(build_qishui_image).unwrap_or_default();
    let creator = pl
        .get("owner")
        .and_then(|o| o.get("nickname"))
        .and_then(|v| v.as_str())
        .unwrap_or("汽水音乐");
    let count = pl.get("count_tracks").and_then(|v| v.as_i64()).unwrap_or(0);
    let play_cnt = pl
        .get("stats")
        .and_then(|s| s.get("count_played"))
        .and_then(|v| v.as_i64())
        .unwrap_or(0);
    Some(json!({
        "id": id,
        "sourceId": "qishui",
        "sourceName": "汽水音乐",
        "name": title,
        "title": title,
        "coverUrl": cover,
        "creator": creator,
        "trackCount": count,
        "playCount": play_cnt,
        "description": pl.get("desc").and_then(|v| v.as_str()).unwrap_or(""),
    }))
}

async fn fetch_seo_track(client: &reqwest::Client, track_id: &str) -> Option<Value> {
    let url = format!(
        "https://beta-luna.douyin.com/luna/h5/seo_track?track_id={}&device_platform=web",
        urlencoding::encode(track_id)
    );
    client
        .get(&url)
        .header("User-Agent", UA)
        .header("Referer", "https://music.douyin.com/")
        .timeout(Duration::from_secs(9))
        .send()
        .await
        .ok()?
        .json::<Value>()
        .await
        .ok()
}

pub async fn recommend_playlists(client: &reqwest::Client) -> Vec<Value> {
    let url = format!(
        "https://api.qishui.com/luna/pc/search/playlist?q={}&cursor=0&{PC_QUERY_TAIL}",
        urlencoding::encode("汽水热歌榜")
    );
    let Ok(resp) = client
        .get(&url)
        .header("User-Agent", UA)
        .header("Referer", "https://music.douyin.com/")
        .timeout(Duration::from_secs(9))
        .send()
        .await
    else {
        return Vec::new();
    };
    let Ok(data) = resp.json::<Value>().await else {
        return Vec::new();
    };
    let mut out = Vec::new();
    if let Some(groups) = data.get("result_groups").and_then(|v| v.as_array()) {
        for g in groups {
            if let Some(items) = g.get("data").and_then(|v| v.as_array()) {
                for it in items {
                    if let Some(pl) = it.get("entity").and_then(|e| e.get("playlist")).and_then(parse_qishui_playlist) {
                        out.push(pl);
                    }
                    if out.len() >= 12 {
                        return out;
                    }
                }
            }
        }
    }
    out
}

pub async fn get_playlist_detail(client: &reqwest::Client, playlist_id: &str) -> Option<Value> {
    let pid = playlist_id.trim();
    if pid.is_empty() {
        return None;
    }
    let url = format!(
        "https://api.qishui.com/luna/pc/playlist/detail?playlist_id={}&{PC_QUERY_TAIL}",
        urlencoding::encode(pid)
    );
    let data: Value = client
        .get(&url)
        .header("User-Agent", UA)
        .header("Referer", "https://music.douyin.com/")
        .timeout(Duration::from_secs(10))
        .send()
        .await
        .ok()?
        .json()
        .await
        .ok()?;
    let pl = data.get("playlist").unwrap_or(&Value::Null);
    let title = pl.get("title").and_then(|v| v.as_str()).unwrap_or("汽水歌单").trim();
    let cover = pl.get("url_cover").map(build_qishui_image).unwrap_or_default();
    let desc = pl.get("desc").and_then(|v| v.as_str()).unwrap_or("").trim();
    let mut tracks = Vec::new();
    if let Some(arr) = data.get("media_resources").and_then(|v| v.as_array()) {
        for row in arr.iter().take(60) {
            let t = row
                .get("entity")
                .and_then(|e| e.get("track_wrapper"))
                .and_then(|w| w.get("track"))
                .or_else(|| row.get("entity").and_then(|e| e.get("track")));
            if let Some(song) = t.and_then(parse_qishui_track) {
                tracks.push(song);
            }
        }
    }
    Some(json!({
        "id": pid,
        "sourceId": "qishui",
        "sourceName": "汽水音乐",
        "name": title,
        "title": title,
        "coverUrl": cover,
        "description": desc,
        "trackCount": tracks.len(),
        "tracks": tracks,
        "songs": tracks,
    }))
}

pub async fn recommend(client: &reqwest::Client) -> Vec<Value> {
    let playlists = recommend_playlists(client).await;
    for pl in playlists.iter().take(2) {
        if let Some(pid) = pl.get("id").and_then(|v| v.as_str()) {
            if let Some(detail) = get_playlist_detail(client, pid).await {
                if let Some(arr) = detail.get("tracks").and_then(|v| v.as_array()) {
                    if !arr.is_empty() {
                        return arr.iter().take(20).cloned().collect();
                    }
                }
            }
        }
    }
    search(client, "热歌", 16).await.unwrap_or_default()
}

pub async fn search(client: &reqwest::Client, keyword: &str, limit: u64) -> Result<Vec<Value>, String> {
    let url = format!(
        "https://api.qishui.com/luna/pc/search/all?q={}&cursor=0&count={}&{PC_QUERY_TAIL}",
        urlencoding::encode(keyword),
        limit.clamp(1, 25)
    );
    let resp = client
        .get(&url)
        .header("User-Agent", UA)
        .header("Referer", "https://music.douyin.com/")
        .timeout(Duration::from_secs(9))
        .send()
        .await
        .map_err(|e| format!("汽水音乐搜索失败: {e}"))?;
    let data: Value = resp
        .json()
        .await
        .map_err(|e| format!("汽水音乐搜索解析失败: {e}"))?;

    let mut out = Vec::new();
    let mut first_playlist_id: Option<String> = None;
    if let Some(groups) = data.get("result_groups").and_then(|v| v.as_array()) {
        for g in groups {
            if let Some(items) = g.get("data").and_then(|v| v.as_array()) {
                for it in items {
                    if let Some(t) = it.get("entity").and_then(|e| e.get("track")) {
                        if let Some(song) = parse_qishui_track(t) {
                            out.push(song);
                        }
                    } else if first_playlist_id.is_none() {
                        if let Some(pid) = it
                            .get("entity")
                            .and_then(|e| e.get("playlist"))
                            .and_then(|p| p.get("id"))
                            .and_then(|v| v.as_str())
                        {
                            first_playlist_id = Some(pid.to_string());
                        }
                    }
                }
            }
        }
    }
    // 补充同主题歌单中的高相关曲目，避免仅返回 4 首
    if out.len() < 8 {
        if let Some(pid) = first_playlist_id {
            if let Some(detail) = get_playlist_detail(client, &pid).await {
                if let Some(arr) = detail.get("tracks").and_then(|v| v.as_array()) {
                    for s in arr.iter().take(12) {
                        let sid = s.get("id").and_then(|v| v.as_str()).unwrap_or("");
                        if !sid.is_empty() && !out.iter().any(|x| x.get("id").and_then(|v| v.as_str()) == Some(sid)) {
                            out.push(s.clone());
                        }
                        if out.len() >= limit as usize {
                            break;
                        }
                    }
                }
            }
        }
    }
    out.truncate(limit.clamp(1, 25) as usize);
    Ok(out)
}

pub async fn search_catalog(
    client: &reqwest::Client,
    keyword: &str,
    search_type: &str,
    limit: u64,
) -> Result<Vec<Value>, String> {
    let endpoint = match search_type {
        "artists" => "artist",
        "albums" => "album",
        "playlists" => "playlist",
        _ => return search(client, keyword, limit).await,
    };
    let url = format!(
        "https://api.qishui.com/luna/pc/search/{endpoint}?q={}&cursor=0&{PC_QUERY_TAIL}",
        urlencoding::encode(keyword)
    );
    let resp = client
        .get(&url)
        .header("User-Agent", UA)
        .header("Referer", "https://music.douyin.com/")
        .timeout(Duration::from_secs(9))
        .send()
        .await
        .map_err(|e| format!("汽水分类搜索失败: {e}"))?;
    let data: Value = resp.json().await.map_err(|e| format!("汽水分类解析失败: {e}"))?;
    let mut out = Vec::new();
    let Some(groups) = data.get("result_groups").and_then(|v| v.as_array()) else {
        return Ok(out);
    };
    for g in groups {
        let Some(items) = g.get("data").and_then(|v| v.as_array()) else { continue };
        for it in items {
            let ent = it.get("entity").unwrap_or(&Value::Null);
            match search_type {
                "artists" => {
                    if let Some(ar) = ent.get("artist") {
                        let Some(id) = ar.get("id").and_then(|v| v.as_str()) else { continue };
                        let name = ar.get("name").and_then(|v| v.as_str()).unwrap_or("").trim();
                        if name.is_empty() { continue; }
                        let avatar = ar.get("url_avatar").map(build_qishui_image).unwrap_or_default();
                        out.push(json!({
                            "id": id,
                            "sourceId": "qishui",
                            "sourceName": "汽水音乐",
                            "name": name,
                            "avatarUrl": avatar,
                        }));
                    }
                }
                "albums" => {
                    if let Some(al) = ent.get("album") {
                        let Some(id) = al.get("id").and_then(|v| v.as_str()) else { continue };
                        let title = al.get("name").and_then(|v| v.as_str()).unwrap_or("").trim();
                        if title.is_empty() { continue; }
                        let artist = al
                            .get("artists")
                            .and_then(|v| v.as_array())
                            .and_then(|a| a.first())
                            .and_then(|x| x.get("name"))
                            .and_then(|v| v.as_str())
                            .unwrap_or("汽水音乐");
                        let cover = al.get("url_cover").map(build_qishui_image).unwrap_or_default();
                        out.push(json!({
                            "id": id,
                            "sourceId": "qishui",
                            "sourceName": "汽水音乐",
                            "title": title,
                            "name": title,
                            "artistName": artist,
                            "artists": [artist],
                            "coverUrl": cover,
                        }));
                    }
                }
                "playlists" => {
                    if let Some(pl) = ent.get("playlist").and_then(parse_qishui_playlist) {
                        out.push(pl);
                    }
                }
                _ => {}
            }
            if out.len() >= limit.clamp(1, 20) as usize {
                return Ok(out);
            }
        }
    }
    Ok(out)
}

pub async fn resolve_audio(client: &reqwest::Client, song: &Value) -> Option<Value> {
    let id = song.get("id").and_then(|v| v.as_str())?;
    let seo = fetch_seo_track(client, id).await?;
    let vod_url = seo
        .get("track_player")
        .and_then(|tp| tp.get("url_player_info"))
        .and_then(|v| v.as_str())
        .filter(|s| s.starts_with("http"))?;
    let vod: Value = client
        .get(vod_url)
        .header("User-Agent", UA)
        .timeout(Duration::from_secs(9))
        .send()
        .await
        .ok()?
        .json()
        .await
        .ok()?;
    let plist = vod
        .get("Result")
        .and_then(|r| r.get("Data"))
        .and_then(|d| d.get("PlayInfoList"))
        .and_then(|v| v.as_array())?;
    let best = plist
        .iter()
        .filter(|p| {
            p.get("MainPlayUrl")
                .and_then(|v| v.as_str())
                .map(|s| s.starts_with("http"))
                .unwrap_or(false)
        })
        .max_by_key(|p| p.get("Bitrate").and_then(|v| v.as_i64()).unwrap_or(0))?;
    let play_url = best.get("MainPlayUrl").and_then(|v| v.as_str())?;
    let br = best.get("Bitrate").and_then(|v| v.as_f64()).unwrap_or(128000.0);
    let vod_dur_s = best.get("Duration").and_then(|v| v.as_f64()).unwrap_or(0.0);
    let song_dur_ms = song.get("durationMs").and_then(|v| v.as_i64()).unwrap_or(0);
    let is_trial = vod_dur_s > 0.0 && vod_dur_s <= 45.0 && song_dur_ms > 90_000;
    let quality = if br >= 250_000.0 { "higher" } else { "standard" };
    Some(json!({
        "url": play_url,
        "quality": quality,
        "bitrate": br,
        "isTrial": is_trial,
        "resolvedBy": "汽水音乐",
    }))
}

pub async fn resolve_lyrics(client: &reqwest::Client, song: &Value) -> Option<Value> {
    let id = song.get("id").and_then(|v| v.as_str())?;
    let seo = fetch_seo_track(client, id).await?;
    let content = seo
        .get("lyric")
        .and_then(|l| l.get("content"))
        .and_then(|v| v.as_str())
        .filter(|s| !s.trim().is_empty())?;
    if content.contains('<') && content.contains('[') {
        Some(json!({
            "yrc": content,
            "lrc": content,
            "provider": "汽水音乐",
        }))
    } else {
        Some(json!({
            "lrc": content,
            "provider": "汽水音乐",
        }))
    }
}

pub async fn fetch_comments(client: &reqwest::Client, song: &Value, limit: u64) -> (Vec<Value>, u64) {
    let Some(id) = song.get("id").and_then(|v| v.as_str()) else {
        return (Vec::new(), 0);
    };
    let Some(seo) = fetch_seo_track(client, id).await else {
        return (Vec::new(), 0);
    };
    let Some(arr) = seo
        .get("comments")
        .and_then(|c| c.get("comments"))
        .and_then(|v| v.as_array())
    else {
        return (Vec::new(), 0);
    };
    let total = seo
        .get("seo_track")
        .and_then(|s| s.get("track"))
        .and_then(|t| t.get("stats"))
        .and_then(|st| st.get("count_comment"))
        .and_then(|v| v.as_u64())
        .unwrap_or(arr.len() as u64);
    let items: Vec<Value> = arr
        .iter()
        .take(limit.clamp(1, 30) as usize)
        .filter_map(|c| {
            let content = c.get("content").and_then(|v| v.as_str())?.trim();
            if content.is_empty() {
                return None;
            }
            let user = c.get("user").unwrap_or(&Value::Null);
            let nickname = user.get("nickname").and_then(|v| v.as_str()).unwrap_or("汽水听友");
            let avatar = user
                .get("medium_avatar_url")
                .map(build_qishui_image)
                .unwrap_or_default();
            Some(json!({
                "id": c.get("id").and_then(|v| v.as_str()).unwrap_or(""),
                "content": content,
                "likedCount": c.get("count_digged").and_then(|v| v.as_u64()).unwrap_or(0),
                "time": c.get("time_created").and_then(|v| v.as_u64()).unwrap_or(0) * 1000,
                "user": {
                    "nickname": nickname,
                    "avatarUrl": avatar,
                }
            }))
        })
        .collect();
    let count = total.max(items.len() as u64);
    (items, count)
}

pub async fn fetch_hot_keywords(client: &reqwest::Client) -> Vec<String> {
    let tracks = recommend(client).await;
    let mut out = Vec::new();
    for t in tracks.iter().take(16) {
        if let Some(title) = t.get("title").and_then(|v| v.as_str()) {
            out.push(title.to_string());
        }
        if let Some(artist) = t.get("artists").and_then(|v| v.as_array()).and_then(|a| a.first()).and_then(|v| v.as_str()) {
            if artist != "汽水音乐人" {
                out.push(artist.to_string());
            }
        }
    }
    out
}
