// 网易云音乐目录扩展适配器：提供歌手/专辑/歌单聚合搜索、歌手主页（热门单曲与专辑）与专辑完整曲目详情。

use super::netease::{build_cookie, format_cn_date_from_ms, netease_cover, parse_track, UA};
use serde_json::{json, Value};
use std::time::Duration;

fn extract_id(node: &Value) -> String {
    node.get("id")
        .and_then(|v| {
            v.as_i64()
                .filter(|&n| n > 0)
                .map(|n| n.to_string())
                .or_else(|| v.as_str().map(|s| s.to_string()))
        })
        .unwrap_or_default()
}

fn parse_artist_summary(item: &Value) -> Option<Value> {
    let id = extract_id(item);
    let name = item.get("name").and_then(|v| v.as_str())?.trim().to_string();
    if id.is_empty() || name.is_empty() {
        return None;
    }
    let aliases: Vec<String> = item
        .get("alias")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|x| x.as_str().map(|s| s.trim().to_string()))
                .filter(|s| !s.is_empty())
                .collect()
        })
        .unwrap_or_default();
    let raw_pic = item
        .get("picUrl")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .or_else(|| item.get("img1v1Url").and_then(|v| v.as_str()))
        .unwrap_or("");
    let cover = netease_cover(raw_pic);
    Some(json!({
        "id": id,
        "sourceId": "netease",
        "sourceName": "网易云音乐",
        "name": name,
        "aliases": aliases,
        "avatarUrl": cover,
        "coverUrl": cover,
        "musicSize": item.get("musicSize").and_then(|v| v.as_i64()).unwrap_or(0),
        "albumSize": item.get("albumSize").and_then(|v| v.as_i64()).unwrap_or(0),
    }))
}

fn parse_album_summary(item: &Value) -> Option<Value> {
    let id = extract_id(item);
    let name = item.get("name").and_then(|v| v.as_str())?.trim().to_string();
    if id.is_empty() || name.is_empty() {
        return None;
    }
    let artist_node = item
        .get("artist")
        .or_else(|| item.get("artists").and_then(|v| v.as_array()).and_then(|a| a.first()));
    let artist_id = artist_node.map(extract_id).unwrap_or_default();
    let artist_name = artist_node
        .and_then(|a| a.get("name"))
        .and_then(|v| v.as_str())
        .unwrap_or("未知歌手")
        .to_string();
    let publish_ms = item.get("publishTime").and_then(|v| v.as_i64()).unwrap_or(0);
    let publish_date = if publish_ms > 0 {
        format_cn_date_from_ms(publish_ms)
    } else {
        String::new()
    };
    let cover = netease_cover(item.get("picUrl").and_then(|v| v.as_str()).unwrap_or(""));
    Some(json!({
        "id": id,
        "sourceId": "netease",
        "sourceName": "网易云音乐",
        "title": name,
        "name": name,
        "artistId": artist_id,
        "artistName": artist_name,
        "artists": [artist_name],
        "coverUrl": cover,
        "publishTime": publish_ms,
        "publishDate": publish_date,
        "company": item.get("company").and_then(|v| v.as_str()).unwrap_or(""),
        "trackCount": item.get("size").and_then(|v| v.as_i64()).unwrap_or(0),
    }))
}

pub async fn search_catalog(
    client: &reqwest::Client,
    keyword: &str,
    search_type: &str,
    limit: u64,
    offset: u64,
    cookie: Option<&str>,
) -> Result<Vec<Value>, String> {
    let type_code = match search_type {
        "artists" => "100",
        "albums" => "10",
        "playlists" => "1000",
        _ => "1",
    };
    let resp = client
        .post("https://music.163.com/api/cloudsearch/pc")
        .header("User-Agent", UA)
        .header("Referer", "https://music.163.com/")
        .header("Cookie", build_cookie(cookie))
        .form(&[
            ("s", keyword.to_string()),
            ("type", type_code.to_string()),
            ("limit", limit.min(30).to_string()),
            ("offset", offset.to_string()),
        ])
        .timeout(Duration::from_secs(10))
        .send()
        .await
        .map_err(|e| format!("网易云目录搜索失败: {e}"))?;
    let data: Value = resp
        .json()
        .await
        .map_err(|e| format!("网易云目录解析失败: {e}"))?;
    let Some(res) = data.get("result") else {
        return Ok(Vec::new());
    };
    let mut out = Vec::new();
    match search_type {
        "artists" => {
            if let Some(arr) = res.get("artists").and_then(|v| v.as_array()) {
                for row in arr {
                    if let Some(item) = parse_artist_summary(row) {
                        out.push(item);
                    }
                }
            }
        }
        "albums" => {
            if let Some(arr) = res.get("albums").and_then(|v| v.as_array()) {
                for row in arr {
                    if let Some(item) = parse_album_summary(row) {
                        out.push(item);
                    }
                }
            }
        }
        "playlists" => {
            if let Some(arr) = res.get("playlists").and_then(|v| v.as_array()) {
                for row in arr {
                    let id = extract_id(row);
                    let name = row.get("name").and_then(|v| v.as_str()).unwrap_or("").trim();
                    if id.is_empty() || name.is_empty() {
                        continue;
                    }
                    out.push(json!({
                        "id": id,
                        "sourceId": "netease",
                        "sourceName": "网易云音乐",
                        "title": name,
                        "name": name,
                        "coverUrl": netease_cover(row.get("coverImgUrl").and_then(|v| v.as_str()).unwrap_or("")),
                        "creatorName": row.get("creator").and_then(|c| c.get("nickname")).and_then(|v| v.as_str()).unwrap_or(""),
                        "trackCount": row.get("trackCount").and_then(|v| v.as_i64()).unwrap_or(0),
                    }));
                }
            }
        }
        _ => {}
    }
    Ok(out)
}

pub async fn get_artist_detail(
    client: &reqwest::Client,
    artist_id: &str,
    fallback_name: Option<&str>,
    cookie: Option<&str>,
) -> Option<Value> {
    let mut resolved_id = artist_id.trim().to_string();
    if resolved_id.is_empty() || !resolved_id.chars().all(|c| c.is_ascii_digit()) {
        let query = fallback_name
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(resolved_id.as_str());
        if query.is_empty() {
            return None;
        }
        let hits = search_catalog(client, query, "artists", 5, 0, cookie).await.ok()?;
        let best = hits
            .iter()
            .find(|h| h.get("name").and_then(|v| v.as_str()).map(|n| n.eq_ignore_ascii_case(query)).unwrap_or(false))
            .or_else(|| hits.first())?;
        resolved_id = best.get("id")?.as_str()?.to_string();
    }

    let detail_fut = client
        .get(format!("https://music.163.com/api/v1/artist/{resolved_id}"))
        .header("User-Agent", UA)
        .header("Referer", "https://music.163.com/")
        .header("Cookie", build_cookie(cookie))
        .timeout(Duration::from_secs(10))
        .send();
    let albums_fut = client
        .get(format!(
            "https://music.163.com/api/artist/albums/{resolved_id}?limit=25&offset=0"
        ))
        .header("User-Agent", UA)
        .header("Referer", "https://music.163.com/")
        .header("Cookie", build_cookie(cookie))
        .timeout(Duration::from_secs(10))
        .send();

    let (detail_res, albums_res) = tokio::join!(detail_fut, albums_fut);
    let data: Value = detail_res.ok()?.json().await.ok()?;
    let artist_node = data.get("artist")?;
    let name = artist_node.get("name").and_then(|v| v.as_str())?.trim().to_string();
    let aliases: Vec<String> = artist_node
        .get("alias")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|x| x.as_str().map(|s| s.trim().to_string()))
                .filter(|s| !s.is_empty())
                .collect()
        })
        .unwrap_or_default();
    let raw_pic = artist_node
        .get("picUrl")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .or_else(|| artist_node.get("img1v1Url").and_then(|v| v.as_str()))
        .unwrap_or("");
    let avatar_url = netease_cover(raw_pic);
    let brief_desc = artist_node
        .get("briefDesc")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    let music_size = artist_node.get("musicSize").and_then(|v| v.as_i64()).unwrap_or(0);
    let album_size = artist_node.get("albumSize").and_then(|v| v.as_i64()).unwrap_or(0);

    let hot_songs: Vec<Value> = data
        .get("hotSongs")
        .and_then(|v| v.as_array())
        .map(|arr| arr.iter().take(36).filter_map(parse_track).collect())
        .unwrap_or_default();

    let mut albums = Vec::new();
    if let Ok(resp) = albums_res {
        if let Ok(al_data) = resp.json::<Value>().await {
            if let Some(arr) = al_data.get("hotAlbums").and_then(|v| v.as_array()) {
                for row in arr.iter().take(25) {
                    if let Some(al) = parse_album_summary(row) {
                        albums.push(al);
                    }
                }
            }
        }
    }

    Some(json!({
        "id": resolved_id,
        "sourceId": "netease",
        "sourceName": "网易云音乐",
        "name": name,
        "aliases": aliases,
        "avatarUrl": avatar_url,
        "coverUrl": avatar_url,
        "musicSize": music_size,
        "albumSize": album_size,
        "briefDesc": brief_desc,
        "artist": {
            "id": resolved_id,
            "name": name,
            "coverUrl": avatar_url,
            "description": brief_desc,
        },
        "hotSongs": hot_songs,
        "songs": hot_songs,
        "albums": albums,
    }))
}

pub async fn get_album_detail(
    client: &reqwest::Client,
    album_id: &str,
    fallback_name: Option<&str>,
    fallback_artist: Option<&str>,
    cookie: Option<&str>,
) -> Option<Value> {
    let mut resolved_id = album_id.trim().to_string();
    if resolved_id.is_empty() || !resolved_id.chars().all(|c| c.is_ascii_digit()) {
        let base = fallback_name.map(str::trim).unwrap_or("");
        let artist = fallback_artist.map(str::trim).unwrap_or("");
        let kw = if !artist.is_empty() && !base.is_empty() {
            format!("{base} {artist}")
        } else if !base.is_empty() {
            base.to_string()
        } else {
            resolved_id.clone()
        };
        if kw.trim().is_empty() {
            return None;
        }
        let hits = search_catalog(client, &kw, "albums", 5, 0, cookie).await.ok()?;
        let best = hits
            .iter()
            .find(|h| h.get("name").and_then(|v| v.as_str()).map(|n| n.eq_ignore_ascii_case(base)).unwrap_or(false))
            .or_else(|| hits.first())?;
        resolved_id = best.get("id")?.as_str()?.to_string();
    }

    let resp = client
        .get(format!("https://music.163.com/api/v1/album/{resolved_id}"))
        .header("User-Agent", UA)
        .header("Referer", "https://music.163.com/")
        .header("Cookie", build_cookie(cookie))
        .timeout(Duration::from_secs(10))
        .send()
        .await
        .ok()?;
    let data: Value = resp.json().await.ok()?;
    let al_node = data.get("album")?;
    let name = al_node.get("name").and_then(|v| v.as_str())?.trim().to_string();
    let cover_url = netease_cover(al_node.get("picUrl").and_then(|v| v.as_str()).unwrap_or(""));
    let artist_node = al_node
        .get("artist")
        .or_else(|| al_node.get("artists").and_then(|v| v.as_array()).and_then(|a| a.first()));
    let artist_id = artist_node.map(extract_id).unwrap_or_default();
    let artist_name = artist_node
        .and_then(|a| a.get("name"))
        .and_then(|v| v.as_str())
        .unwrap_or("未知歌手")
        .to_string();
    let publish_ms = al_node.get("publishTime").and_then(|v| v.as_i64()).unwrap_or(0);
    let publish_date = if publish_ms > 0 {
        format_cn_date_from_ms(publish_ms)
    } else {
        String::new()
    };
    let company = al_node.get("company").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
    let description = al_node.get("description").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
    let songs: Vec<Value> = data
        .get("songs")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|row| {
                    let mut track = parse_track(row)?;
                    if track.get("coverUrl").and_then(|v| v.as_str()).map(|s| s.is_empty()).unwrap_or(true) {
                        if let Some(obj) = track.as_object_mut() {
                            obj.insert("coverUrl".to_string(), Value::String(cover_url.clone()));
                        }
                    }
                    Some(track)
                })
                .collect()
        })
        .unwrap_or_default();

    Some(json!({
        "id": resolved_id,
        "sourceId": "netease",
        "sourceName": "网易云音乐",
        "title": name,
        "name": name,
        "coverUrl": cover_url,
        "artistId": artist_id,
        "artistName": artist_name,
        "artists": [artist_name],
        "publishDate": publish_date,
        "company": company,
        "description": description,
        "trackCount": songs.len(),
        "album": {
            "id": resolved_id,
            "title": name,
            "coverUrl": cover_url,
            "description": description,
        },
        "songs": songs,
        "tracks": songs,
    }))
}
