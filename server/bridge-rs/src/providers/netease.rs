// 网易云音乐合规内置适配器：提供访客热歌推荐、全网搜歌、合法试听/账号流解析、双语歌词、听友热评与官方扫码登录。

use super::normalize_cover_url;
use serde_json::{json, Value};
use std::time::Duration;

pub(crate) const UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/128.0.0.0 Safari/537.36";

pub(crate) fn build_cookie(user_cookie: Option<&str>) -> String {
    match user_cookie.filter(|c| !c.trim().is_empty()) {
        Some(c) => format!("os=pc; appver=3.0.18.203152; {c}"),
        None => "os=pc; appver=3.0.18.203152".to_string(),
    }
}

pub(crate) fn netease_cover(raw: &str) -> String {
    let url = normalize_cover_url(raw);
    if url.is_empty() {
        return url;
    }
    if url.contains("music.126.net") && !url.contains("param=") {
        format!("{url}?param=500y500")
    } else {
        url
    }
}

pub(crate) fn parse_track(item: &Value) -> Option<Value> {
    let id = item
        .get("id")
        .and_then(|v| v.as_i64().map(|n| n.to_string()).or_else(|| v.as_str().map(|s| s.to_string())))?;
    let title = item.get("name").and_then(|v| v.as_str())?.trim().to_string();
    if title.is_empty() {
        return None;
    }

    let artist_arr = item.get("ar").or_else(|| item.get("artists")).and_then(|v| v.as_array());
    let first_artist_id = artist_arr
        .and_then(|arr| arr.first())
        .and_then(|a| a.get("id"))
        .and_then(|v| v.as_i64().filter(|&n| n > 0).map(|n| n.to_string()).or_else(|| v.as_str().map(|s| s.to_string())))
        .unwrap_or_default();
    let artists: Vec<String> = artist_arr
        .map(|arr| {
            arr.iter()
                .filter_map(|a| a.get("name").and_then(|n| n.as_str()).map(|s| s.to_string()))
                .collect()
        })
        .unwrap_or_default();
    let album_obj = item.get("al").or_else(|| item.get("album"));
    let album_id = album_obj
        .and_then(|a| a.get("id"))
        .and_then(|v| v.as_i64().filter(|&n| n > 0).map(|n| n.to_string()).or_else(|| v.as_str().map(|s| s.to_string())))
        .unwrap_or_default();
    let album_name = album_obj
        .and_then(|a| a.get("name"))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let raw_pic = album_obj
        .and_then(|a| a.get("picUrl"))
        .and_then(|v| v.as_str())
        .or_else(|| item.get("picUrl").and_then(|v| v.as_str()))
        .unwrap_or("");
    let duration_ms = item
        .get("dt")
        .or_else(|| item.get("duration"))
        .and_then(|v| v.as_i64())
        .unwrap_or(0);

    Some(json!({
        "id": id,
        "sourceId": "netease",
        "sourceName": "网易云音乐",
        "title": title,
        "artistId": first_artist_id,
        "artists": if artists.is_empty() { vec!["未知歌手".to_string()] } else { artists },
        "album": { "id": album_id, "name": album_name },
        "albumId": album_id,
        "albumName": album_name,
        "durationMs": duration_ms,
        "coverUrl": netease_cover(raw_pic),
    }))
}

pub async fn recommend(client: &reqwest::Client, cookie: Option<&str>) -> Vec<Value> {
    let mut out = super::discover::netease_daily_recommend_songs(client, cookie).await;
    if !out.is_empty() {
        return out;
    }
    let res = client
        .get("https://music.163.com/api/personalized/newsong?limit=18")
        .header("User-Agent", UA)
        .header("Referer", "https://music.163.com/")
        .header("Cookie", build_cookie(cookie))
        .timeout(Duration::from_secs(9))
        .send()
        .await;

    if let Ok(resp) = res {
        if let Ok(data) = resp.json::<Value>().await {
            if let Some(arr) = data.get("result").and_then(|v| v.as_array()) {
                for row in arr {
                    let song_node = row.get("song").unwrap_or(row);
                    if let Some(mut track) = parse_track(song_node) {
                        if track
                            .get("coverUrl")
                            .and_then(|v| v.as_str())
                            .map(|s| s.is_empty())
                            .unwrap_or(true)
                        {
                            if let Some(pic) = row.get("picUrl").and_then(|v| v.as_str()) {
                                if let Some(obj) = track.as_object_mut() {
                                    obj.insert("coverUrl".to_string(), Value::String(netease_cover(pic)));
                                }
                            }
                        }
                        out.push(track);
                    }
                }
            }
        }
    }

    if !out.is_empty() {
        return out;
    }

    // 备用：拉取热歌榜公开曲目
    if let Ok(resp) = client
        .get("https://music.163.com/api/playlist/detail?id=3778678")
        .header("User-Agent", UA)
        .header("Referer", "https://music.163.com/")
        .header("Cookie", build_cookie(cookie))
        .timeout(Duration::from_secs(9))
        .send()
        .await
    {
        if let Ok(data) = resp.json::<Value>().await {
            if let Some(arr) = data
                .get("result")
                .and_then(|r| r.get("tracks"))
                .and_then(|v| v.as_array())
            {
                for row in arr.iter().take(18) {
                    if let Some(track) = parse_track(row) {
                        out.push(track);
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
    let resp = client
        .post("https://music.163.com/api/cloudsearch/pc")
        .header("User-Agent", UA)
        .header("Referer", "https://music.163.com/")
        .header("Cookie", build_cookie(cookie))
        .form(&[
            ("s", keyword.to_string()),
            ("type", "1".to_string()),
            ("limit", limit.min(30).to_string()),
            ("offset", offset.to_string()),
        ])
        .timeout(Duration::from_secs(10))
        .send()
        .await
        .map_err(|e| format!("网易云搜索请求失败: {e}"))?;

    let data: Value = resp
        .json()
        .await
        .map_err(|e| format!("网易云搜索解析失败: {e}"))?;
    let mut tracks = Vec::new();
    if let Some(arr) = data
        .get("result")
        .and_then(|r| r.get("songs"))
        .and_then(|v| v.as_array())
    {
        for row in arr {
            if let Some(t) = parse_track(row) {
                tracks.push(t);
            }
        }
    }
    Ok(tracks)
}

pub async fn resolve_audio(
    client: &reqwest::Client,
    song: &Value,
    quality: &str,
    cookie: Option<&str>,
) -> Option<Value> {
    let id = song.get("id").and_then(|v| v.as_str())?;
    let level = match quality {
        "jymaster" | "hires" => "hires",
        "lossless" => "lossless",
        "exhigh" => "exhigh",
        "higher" => "higher",
        _ => "standard",
    };

    let resp = client
        .post("https://music.163.com/api/song/enhance/player/url/v1")
        .header("User-Agent", UA)
        .header("Referer", "https://music.163.com/")
        .header("Cookie", build_cookie(cookie))
        .form(&[
            ("ids", format!("[{id}]")),
            ("level", level.to_string()),
            ("encodeType", "mp3".to_string()),
        ])
        .timeout(Duration::from_secs(10))
        .send()
        .await
        .ok()?;

    let data: Value = resp.json().await.ok()?;
    let item = data.get("data").and_then(|v| v.as_array()).and_then(|a| a.first())?;
    let raw_url = item.get("url").and_then(|v| v.as_str()).filter(|s| !s.is_empty())?;
    let url = normalize_cover_url(raw_url);
    let br = item.get("br").and_then(|v| v.as_f64()).unwrap_or(128000.0);
    let actual_level = item
        .get("level")
        .and_then(|v| v.as_str())
        .unwrap_or(if br >= 700_000.0 {
            "lossless"
        } else if br >= 300_000.0 {
            "exhigh"
        } else {
            "standard"
        });
    let returned_ms = item.get("time").and_then(|v| v.as_i64()).unwrap_or(0);
    let is_trial = item
        .get("freeTrialInfo")
        .map(|v| !v.is_null())
        .unwrap_or(false)
        || (returned_ms > 0 && returned_ms <= 65_000);

    Some(json!({
        "url": url,
        "quality": actual_level,
        "bitrate": br,
        "durationMs": returned_ms,
        "isTrial": is_trial,
        "resolvedBy": "网易云音乐",
    }))
}

pub async fn resolve_lyrics(
    client: &reqwest::Client,
    song: &Value,
    cookie: Option<&str>,
) -> Option<Value> {
    let id = song.get("id").and_then(|v| v.as_str())?;
    let resp = client
        .get(format!("https://music.163.com/api/song/lyric?id={id}&lv=1&tv=1&yv=1&rv=1"))
        .header("User-Agent", UA)
        .header("Referer", "https://music.163.com/")
        .header("Cookie", build_cookie(cookie))
        .timeout(Duration::from_secs(8))
        .send()
        .await
        .ok()?;
    let data: Value = resp.json().await.ok()?;
    let lrc = data.get("lrc").and_then(|v| v.get("lyric")).and_then(|v| v.as_str()).unwrap_or("");
    let trans = data.get("tlyric").and_then(|v| v.get("lyric")).and_then(|v| v.as_str());
    let roma = data.get("romalrc").and_then(|v| v.get("lyric")).and_then(|v| v.as_str());
    if lrc.trim().is_empty() {
        return None;
    }
    Some(json!({
        "lrc": lrc,
        "translation": trans,
        "romanization": roma,
        "provider": "网易云音乐",
    }))
}

pub async fn fetch_comments(
    client: &reqwest::Client,
    song: &Value,
    sort: &str,
    limit: u64,
    offset: u64,
) -> (Vec<Value>, u64) {
    let Some(id) = song.get("id").and_then(|v| v.as_str()) else {
        return (Vec::new(), 0);
    };
    let Ok(resp) = client
        .get(format!(
            "https://music.163.com/api/v1/resource/comments/R_SO_4_{id}?limit={}&offset={offset}",
            limit.min(30)
        ))
        .header("User-Agent", UA)
        .header("Referer", "https://music.163.com/")
        .timeout(Duration::from_secs(8))
        .send()
        .await
    else {
        return (Vec::new(), 0);
    };
    let Ok(data) = resp.json::<Value>().await else {
        return (Vec::new(), 0);
    };
    let total = data.get("total").and_then(|v| v.as_u64()).unwrap_or(0);
    let prefer_latest = sort.eq_ignore_ascii_case("latest") || sort.eq_ignore_ascii_case("new");
    let raw_list = if prefer_latest {
        data.get("comments")
            .and_then(|v| v.as_array())
            .filter(|a| !a.is_empty())
            .or_else(|| data.get("hotComments").and_then(|v| v.as_array()))
    } else {
        data.get("hotComments")
            .and_then(|v| v.as_array())
            .filter(|a| !a.is_empty())
            .or_else(|| data.get("comments").and_then(|v| v.as_array()))
    };
    let Some(arr) = raw_list else {
        return (Vec::new(), total);
    };
    let items: Vec<Value> = arr.iter()
        .take(limit as usize)
        .map(|c| {
            let time_ms = c.get("time").and_then(|v| v.as_i64()).unwrap_or(0);
            let time_str = if time_ms > 0 {
                format_cn_date_from_ms(time_ms)
            } else {
                c.get("timeStr")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .trim()
                    .to_string()
            };
            let avatar_raw = c
                .get("user")
                .and_then(|u| u.get("avatarUrl"))
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let avatar_url = if avatar_raw.is_empty() {
                String::new()
            } else {
                let norm = normalize_cover_url(avatar_raw);
                if norm.contains('?') {
                    norm
                } else {
                    format!("{norm}?param=96y96")
                }
            };
            json!({
                "id": c.get("commentId").map(|v| v.to_string()).unwrap_or_default(),
                "content": c.get("content").and_then(|v| v.as_str()).unwrap_or(""),
                "likedCount": c.get("likedCount").and_then(|v| v.as_i64()).unwrap_or(0),
                "time": time_ms,
                "timeStr": time_str,
                "user": {
                    "nickname": c.get("user").and_then(|u| u.get("nickname")).and_then(|v| v.as_str()).unwrap_or("听友"),
                    "avatarUrl": avatar_url,
                }
            })
        })
        .collect();
    let effective_total = total.max(items.len() as u64);
    (items, effective_total)
}

/// 将 Unix 毫秒时间戳转换为东八区中文日期（YYYY年M月D日），零外部时区依赖。
pub(crate) fn format_cn_date_from_ms(ms: i64) -> String {
    if ms <= 0 {
        return String::new();
    }
    let secs = ms / 1000 + 8 * 3600;
    let days = secs.div_euclid(86_400);
    // Howard Hinnant 公历日期算法（1970-01-01 起算）
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if m <= 2 { y + 1 } else { y };
    format!("{year}年{m}月{d}日")
}

pub async fn get_profile(client: &reqwest::Client, cookie: &str) -> (Option<Value>, Option<Value>) {
    let Ok(resp) = client
        .post("https://music.163.com/api/nuser/account/get")
        .header("User-Agent", UA)
        .header("Referer", "https://music.163.com/")
        .header("Cookie", build_cookie(Some(cookie)))
        .timeout(Duration::from_secs(8))
        .send()
        .await
    else {
        return (None, None);
    };
    let Ok(data) = resp.json::<Value>().await else {
        return (None, None);
    };
    let Some(prof) = data.get("profile").filter(|v| v.is_object()) else {
        return (None, None);
    };
    let nickname = prof
        .get("nickname")
        .and_then(|v| v.as_str())
        .unwrap_or("网易云听友");
    let uid = prof.get("userId").and_then(|v| v.as_i64()).unwrap_or(0);
    let avatar = prof
        .get("avatarUrl")
        .and_then(|v| v.as_str())
        .map(normalize_cover_url)
        .unwrap_or_default();
    let vip_type = data
        .get("account")
        .and_then(|a| a.get("vipType"))
        .and_then(|v| v.as_i64())
        .unwrap_or(0);
    let membership = if vip_type > 0 {
        Some(json!({ "label": "黑胶 VIP" }))
    } else {
        None
    };
    (
        Some(json!({ "id": uid.to_string(), "nickname": nickname, "avatarUrl": avatar })),
        membership,
    )
}

pub async fn get_library(client: &reqwest::Client, cookie: &str) -> Value {
    let (profile, _) = get_profile(client, cookie).await;
    let uid = profile
        .as_ref()
        .and_then(|p| p.get("id"))
        .and_then(|v| v.as_str())
        .unwrap_or("");
    if uid.is_empty() || uid == "0" {
        return json!({
            "sourceId": "netease",
            "playlists": [],
            "likedSongs": [],
            "albums": [],
            "artists": [],
            "recentSongs": [],
        });
    }

    let mut playlists = Vec::new();
    let mut liked_songs = Vec::new();
    if let Ok(resp) = client
        .get(format!("https://music.163.com/api/user/playlist?uid={uid}&limit=30"))
        .header("User-Agent", UA)
        .header("Referer", "https://music.163.com/")
        .header("Cookie", build_cookie(Some(cookie)))
        .timeout(Duration::from_secs(9))
        .send()
        .await
    {
        if let Ok(data) = resp.json::<Value>().await {
            if let Some(arr) = data.get("playlist").and_then(|v| v.as_array()) {
                for pl in arr {
                    let pid = pl.get("id").and_then(|v| v.as_i64()).unwrap_or(0);
                    playlists.push(json!({
                        "id": pid.to_string(),
                        "sourceId": "netease",
                        "sourceName": "网易云音乐",
                        "name": pl.get("name").and_then(|v| v.as_str()).unwrap_or("歌单"),
                        "coverUrl": netease_cover(pl.get("coverImgUrl").and_then(|v| v.as_str()).unwrap_or("")),
                        "trackCount": pl.get("trackCount").and_then(|v| v.as_i64()).unwrap_or(0),
                    }));
                }
                if let Some(first_id) = arr.first().and_then(|p| p.get("id")).and_then(|v| v.as_i64()) {
                    if let Some(detail) = get_playlist_detail(client, &first_id.to_string(), Some(cookie)).await {
                        if let Some(tracks) = detail.get("tracks").and_then(|v| v.as_array()) {
                            liked_songs.extend(tracks.iter().take(100).cloned());
                        }
                    }
                }
            }
        }
    }

    json!({
        "sourceId": "netease",
        "playlists": playlists,
        "likedSongs": liked_songs,
        "albums": [],
        "artists": [],
        "recentSongs": [],
    })
}

pub async fn get_playlist_detail(
    client: &reqwest::Client,
    id: &str,
    cookie: Option<&str>,
) -> Option<Value> {
    let resp = client
        .get(format!("https://music.163.com/api/playlist/detail?id={id}"))
        .header("User-Agent", UA)
        .header("Referer", "https://music.163.com/")
        .header("Cookie", build_cookie(cookie))
        .timeout(Duration::from_secs(9))
        .send()
        .await
        .ok()?;
    let data: Value = resp.json().await.ok()?;
    let node = data.get("result").or_else(|| data.get("playlist"))?;
    let tracks: Vec<Value> = node
        .get("tracks")
        .and_then(|v| v.as_array())
        .map(|arr| arr.iter().take(150).filter_map(parse_track).collect())
        .unwrap_or_default();
    Some(json!({
        "id": id,
        "sourceId": "netease",
        "sourceName": "网易云音乐",
        "name": node.get("name").and_then(|v| v.as_str()).unwrap_or("歌单"),
        "coverUrl": netease_cover(node.get("coverImgUrl").and_then(|v| v.as_str()).unwrap_or("")),
        "description": node.get("description").and_then(|v| v.as_str()).unwrap_or(""),
        "trackCount": node.get("trackCount").and_then(|v| v.as_i64()).unwrap_or(tracks.len() as i64),
        "tracks": tracks,
    }))
}
