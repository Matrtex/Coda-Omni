// 内置多平台合规首页货架发现模块：优先拉取已登录用户的每日推荐与专属歌单，并支持多平台公开推荐歌单、新碟与歌单详情。

use super::{netease, normalize_cover_url};
use serde_json::{json, Value};
use std::collections::HashSet;
use std::time::Duration;

const UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/128.0.0.0 Safari/537.36";

fn has_netease_login(cookie: Option<&str>) -> bool {
    cookie.map(|c| c.contains("MUSIC_U=")).unwrap_or(false)
}

fn format_publish_date(ms: i64) -> String {
    if ms <= 0 {
        return String::new();
    }
    let days = ms / 86_400_000;
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if m <= 2 { y + 1 } else { y };
    format!("{year:04}-{m:02}-{d:02}")
}

/// 拉取已登录网易云用户的真实「每日歌曲推荐」（仅在用户本人已登录 MUSIC_U 时触发）。
pub async fn netease_daily_recommend_songs(
    client: &reqwest::Client,
    cookie: Option<&str>,
) -> Vec<Value> {
    if !has_netease_login(cookie) {
        return Vec::new();
    }
    let Ok(resp) = client
        .post("https://music.163.com/api/v3/discovery/recommend/songs")
        .header("User-Agent", UA)
        .header("Referer", "https://music.163.com/")
        .header("Cookie", netease::build_cookie(cookie))
        .header("Content-Type", "application/x-www-form-urlencoded")
        .body("")
        .timeout(Duration::from_secs(9))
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
        .and_then(|d| d.get("dailySongs"))
        .and_then(|v| v.as_array())
        .or_else(|| data.get("recommend").and_then(|v| v.as_array()))
    else {
        return Vec::new();
    };

    let mut out = Vec::new();
    for row in arr.iter().take(30) {
        if let Some(mut track) = netease::parse_track(row) {
            let reason = row
                .get("reason")
                .and_then(|v| v.as_str())
                .map(|s| s.trim())
                .filter(|s| !s.is_empty())
                .unwrap_or("每日歌曲推荐");
            if let Some(obj) = track.as_object_mut() {
                obj.insert("eyebrowLabel".to_string(), Value::String(format!("每日推荐 · {reason}")));
            }
            out.push(track);
        }
    }
    out
}

/// 拉取网易云推荐歌单：已登录用户优先置顶「每日歌曲推荐」与本人专属 recommend/resource 歌单，再补齐精选歌单。
pub async fn netease_recommend_playlists(
    client: &reqwest::Client,
    cookie: Option<&str>,
) -> Vec<Value> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();

    if has_netease_login(cookie) {
        let daily_songs = netease_daily_recommend_songs(client, cookie).await;
        if !daily_songs.is_empty() {
            let cover = daily_songs
                .first()
                .and_then(|s| s.get("coverUrl"))
                .and_then(|v| v.as_str())
                .unwrap_or("");
            seen.insert("netease-daily-recommend".to_string());
            out.push(json!({
                "id": "netease-daily-recommend",
                "sourceId": "netease",
                "sourceName": "网易云音乐",
                "name": "每日歌曲推荐",
                "title": "每日歌曲推荐",
                "coverUrl": cover,
                "copywriter": "根据你的音乐口味每日专属生成",
                "playCount": 0,
                "trackCount": daily_songs.len(),
                "isPersonalized": true,
            }));
        }

        if let Ok(resp) = client
            .post("https://music.163.com/api/v1/discovery/recommend/resource")
            .header("User-Agent", UA)
            .header("Referer", "https://music.163.com/")
            .header("Cookie", netease::build_cookie(cookie))
            .header("Content-Type", "application/x-www-form-urlencoded")
            .body("")
            .timeout(Duration::from_secs(9))
            .send()
            .await
        {
            if let Ok(data) = resp.json::<Value>().await {
                if let Some(arr) = data.get("recommend").and_then(|v| v.as_array()) {
                    for row in arr {
                        if let Some(pl) = parse_netease_playlist_card(row, true) {
                            let pid = pl.get("id").and_then(|v| v.as_str()).unwrap_or("").to_string();
                            if !pid.is_empty() && seen.insert(pid) {
                                out.push(pl);
                            }
                        }
                    }
                }
            }
        }
    }

    if let Ok(resp) = client
        .get("https://music.163.com/api/personalized/playlist?limit=16")
        .header("User-Agent", UA)
        .header("Referer", "https://music.163.com/")
        .header("Cookie", netease::build_cookie(cookie))
        .timeout(Duration::from_secs(9))
        .send()
        .await
    {
        if let Ok(data) = resp.json::<Value>().await {
            if let Some(arr) = data.get("result").and_then(|v| v.as_array()) {
                for row in arr {
                    if let Some(pl) = parse_netease_playlist_card(row, false) {
                        let pid = pl.get("id").and_then(|v| v.as_str()).unwrap_or("").to_string();
                        if !pid.is_empty() && seen.insert(pid) {
                            out.push(pl);
                        }
                    }
                }
            }
        }
    }
    out
}

fn parse_netease_playlist_card(row: &Value, is_personalized: bool) -> Option<Value> {
    let id = row
        .get("id")
        .and_then(|v| v.as_i64().map(|n| n.to_string()).or_else(|| v.as_str().map(|s| s.to_string())))
        .unwrap_or_default();
    let name = row.get("name").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
    if id.is_empty() || name.is_empty() {
        return None;
    }
    let pic = row
        .get("picUrl")
        .or_else(|| row.get("coverImgUrl"))
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let copywriter = row.get("copywriter").and_then(|v| v.as_str()).unwrap_or("").trim();
    let play_count = row
        .get("playCount")
        .or_else(|| row.get("playcount"))
        .and_then(|v| v.as_f64().map(|f| f as i64).or_else(|| v.as_i64()))
        .unwrap_or(0);
    let track_count = row.get("trackCount").and_then(|v| v.as_i64()).unwrap_or(0);
    Some(json!({
        "id": id,
        "sourceId": "netease",
        "sourceName": "网易云音乐",
        "name": name,
        "title": name,
        "coverUrl": netease::netease_cover(pic),
        "copywriter": copywriter,
        "playCount": play_count,
        "trackCount": track_count,
        "isPersonalized": is_personalized,
    }))
}

/// 获取「每日歌曲推荐」虚拟歌单的完整曲目列表。
pub async fn netease_daily_playlist_detail(
    client: &reqwest::Client,
    cookie: Option<&str>,
) -> Option<Value> {
    let tracks = netease_daily_recommend_songs(client, cookie).await;
    if tracks.is_empty() {
        return None;
    }
    let cover = tracks
        .first()
        .and_then(|s| s.get("coverUrl"))
        .and_then(|v| v.as_str())
        .unwrap_or("");
    Some(json!({
        "id": "netease-daily-recommend",
        "sourceId": "netease",
        "sourceName": "网易云音乐",
        "name": "每日歌曲推荐",
        "coverUrl": cover,
        "description": "根据你的音乐口味每日专属生成",
        "trackCount": tracks.len(),
        "tracks": tracks,
    }))
}

/// 拉取 QQ 音乐公开精选推荐歌单（免登录可用，点击可展开完整歌单曲目）。
pub async fn qq_recommend_playlists(client: &reqwest::Client) -> Vec<Value> {
    let mut out = Vec::new();
    let url = "https://c.y.qq.com/splcloud/fcgi-bin/fcg_get_diss_by_tag.fcg?picmid=1&rnd=0.5&g_tk=5381&loginUin=0&hostUin=0&format=json&inCharset=utf8&outCharset=utf-8&notice=0&platform=yqq.json&needNewCode=0&categoryId=10000000&sortId=5&sin=0&ein=15";
    let Ok(resp) = client
        .get(url)
        .header("User-Agent", UA)
        .header("Referer", "https://y.qq.com/")
        .timeout(Duration::from_secs(9))
        .send()
        .await
    else {
        return out;
    };
    let Ok(data) = resp.json::<Value>().await else {
        return out;
    };
    let Some(arr) = data.get("data").and_then(|d| d.get("list")).and_then(|v| v.as_array()) else {
        return out;
    };
    for row in arr {
        let id = row
            .get("dissid")
            .and_then(|v| v.as_str().map(|s| s.to_string()).or_else(|| v.as_i64().map(|n| n.to_string())))
            .unwrap_or_default();
        let name = row.get("dissname").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
        if id.is_empty() || name.is_empty() {
            continue;
        }
        let pic = row.get("imgurl").and_then(|v| v.as_str()).unwrap_or("");
        let listen = row.get("listennum").and_then(|v| v.as_i64()).unwrap_or(0);
        let creator = row
            .get("creator")
            .and_then(|c| c.get("name"))
            .and_then(|v| v.as_str())
            .unwrap_or("QQ 音乐精选");
        out.push(json!({
            "id": id,
            "sourceId": "qqmusic",
            "sourceName": "QQ 音乐",
            "name": name,
            "title": name,
            "coverUrl": normalize_cover_url(pic),
            "copywriter": creator,
            "playCount": listen,
            "trackCount": 0,
            "isPersonalized": false,
        }));
    }
    out
}

/// 获取 QQ 音乐歌单详情与曲目列表（点击推荐歌单直接展开播放）。
pub async fn qq_get_playlist_detail(client: &reqwest::Client, id: &str) -> Option<Value> {
    let disstid: i64 = id.trim().parse().ok()?;
    let body = json!({
        "comm": { "ct": 24, "cv": 0 },
        "req": {
            "module": "music.srfDissInfo.aiDissInfo",
            "method": "uniform_get_Dissinfo",
            "param": { "disstid": disstid, "userinfo": 1, "tag": 1, "song_begin": 0, "song_num": 80 }
        }
    });
    let resp = client
        .post("https://u.y.qq.com/cgi-bin/musicu.fcg")
        .header("User-Agent", UA)
        .header("Referer", "https://y.qq.com/")
        .json(&body)
        .timeout(Duration::from_secs(9))
        .send()
        .await
        .ok()?;
    let data: Value = resp.json().await.ok()?;
    let node = data.get("req")?.get("data")?;
    let dir = node.get("dirinfo");
    let name = dir
        .and_then(|d| d.get("title"))
        .and_then(|v| v.as_str())
        .unwrap_or("QQ 音乐歌单");
    let cover = dir
        .and_then(|d| d.get("picurl"))
        .and_then(|v| v.as_str())
        .map(normalize_cover_url)
        .unwrap_or_default();
    let desc = dir.and_then(|d| d.get("desc")).and_then(|v| v.as_str()).unwrap_or("");
    let mut tracks = Vec::new();
    if let Some(arr) = node.get("songlist").and_then(|v| v.as_array()) {
        for s in arr {
            let mid = s.get("mid").and_then(|v| v.as_str()).unwrap_or("");
            let title = s.get("title").or_else(|| s.get("name")).and_then(|v| v.as_str()).unwrap_or("").trim();
            if mid.is_empty() || title.is_empty() {
                continue;
            }
            let artists: Vec<String> = s
                .get("singer")
                .and_then(|v| v.as_array())
                .map(|a| a.iter().filter_map(|x| x.get("name").and_then(|n| n.as_str()).map(|t| t.to_string())).collect())
                .unwrap_or_default();
            let al_mid = s.get("album").and_then(|a| a.get("mid")).and_then(|v| v.as_str()).unwrap_or("");
            let al_name = s.get("album").and_then(|a| a.get("name")).and_then(|v| v.as_str()).unwrap_or("");
            let dur_sec = s.get("interval").and_then(|v| v.as_i64()).unwrap_or(0);
            tracks.push(json!({
                "id": mid,
                "sourceId": "qqmusic",
                "sourceName": "QQ 音乐",
                "title": title,
                "artists": if artists.is_empty() { vec!["未知歌手".to_string()] } else { artists },
                "album": { "id": al_mid, "name": al_name },
                "albumId": al_mid,
                "albumName": al_name,
                "durationMs": dur_sec * 1000,
                "coverUrl": if al_mid.is_empty() { String::new() } else { format!("https://y.gtimg.cn/music/photo_new/T002R500x500M000{al_mid}.jpg") },
            }));
        }
    }
    Some(json!({
        "id": id,
        "sourceId": "qqmusic",
        "sourceName": "QQ 音乐",
        "name": name,
        "coverUrl": cover,
        "description": desc,
        "trackCount": tracks.len(),
        "tracks": tracks,
    }))
}

/// 拉取网易云音乐公开新碟上架专辑（点击直达专辑详情页）。
pub async fn netease_recommend_albums(
    client: &reqwest::Client,
    cookie: Option<&str>,
) -> Vec<Value> {
    let mut out = Vec::new();
    let Ok(resp) = client
        .get("https://music.163.com/api/album/new?area=ALL&limit=14&offset=0")
        .header("User-Agent", UA)
        .header("Referer", "https://music.163.com/")
        .header("Cookie", netease::build_cookie(cookie))
        .timeout(Duration::from_secs(9))
        .send()
        .await
    else {
        return out;
    };
    let Ok(data) = resp.json::<Value>().await else {
        return out;
    };
    let Some(arr) = data.get("albums").and_then(|v| v.as_array()) else {
        return out;
    };
    for al in arr {
        let id = al
            .get("id")
            .and_then(|v| v.as_i64().map(|n| n.to_string()).or_else(|| v.as_str().map(|s| s.to_string())))
            .unwrap_or_default();
        let name = al.get("name").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
        if id.is_empty() || name.is_empty() {
            continue;
        }
        let artist_obj = al.get("artist");
        let artist_id = artist_obj
            .and_then(|a| a.get("id"))
            .and_then(|v| v.as_i64().filter(|&n| n > 0).map(|n| n.to_string()))
            .unwrap_or_default();
        let artist_name = artist_obj
            .and_then(|a| a.get("name"))
            .and_then(|v| v.as_str())
            .unwrap_or("未知歌手")
            .to_string();
        let pic = al.get("picUrl").and_then(|v| v.as_str()).unwrap_or("");
        let size = al.get("size").and_then(|v| v.as_i64()).unwrap_or(0);
        let pub_ms = al.get("publishTime").and_then(|v| v.as_i64()).unwrap_or(0);
        out.push(json!({
            "id": id,
            "sourceId": "netease",
            "sourceName": "网易云音乐",
            "name": name,
            "artistId": artist_id,
            "artistName": artist_name,
            "coverUrl": netease::netease_cover(pic),
            "trackCount": size,
            "publishDate": format_publish_date(pub_ms),
        }));
    }
    out
}

/// 拉取 QQ 音乐公开新碟首发专辑（点击直达专辑详情页）。
pub async fn qq_recommend_albums(client: &reqwest::Client) -> Vec<Value> {
    let mut out = Vec::new();
    let payload = json!({
        "comm": { "ct": 24, "cv": 0 },
        "new_album": {
            "module": "newalbum.NewAlbumServer",
            "method": "get_new_album_info",
            "param": { "area": 1, "sin": 0, "num": 14 }
        }
    });
    let Ok(resp) = client
        .post("https://u.y.qq.com/cgi-bin/musicu.fcg")
        .header("User-Agent", UA)
        .header("Referer", "https://y.qq.com/")
        .json(&payload)
        .timeout(Duration::from_secs(9))
        .send()
        .await
    else {
        return out;
    };
    let Ok(data) = resp.json::<Value>().await else {
        return out;
    };
    let Some(arr) = data
        .get("new_album")
        .and_then(|v| v.get("data"))
        .and_then(|v| v.get("albums"))
        .and_then(|v| v.as_array())
    else {
        return out;
    };
    for al in arr {
        let mid = al.get("mid").and_then(|v| v.as_str()).unwrap_or("").trim();
        let name = al.get("name").and_then(|v| v.as_str()).unwrap_or("").trim();
        if mid.is_empty() || name.is_empty() {
            continue;
        }
        let singers = al.get("singers").and_then(|v| v.as_array());
        let artist_id = singers
            .and_then(|a| a.first())
            .and_then(|s| s.get("mid"))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let artist_name: String = singers
            .map(|a| {
                a.iter()
                    .filter_map(|s| s.get("name").and_then(|v| v.as_str()))
                    .collect::<Vec<_>>()
                    .join(" / ")
            })
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "未知歌手".to_string());
        let pub_date = al
            .get("release_time")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        out.push(json!({
            "id": mid,
            "sourceId": "qqmusic",
            "sourceName": "QQ 音乐",
            "name": name,
            "artistId": artist_id,
            "artistName": artist_name,
            "coverUrl": format!("https://y.gtimg.cn/music/photo_new/T002R500x500M000{mid}.jpg"),
            "trackCount": 0,
            "publishDate": pub_date,
        }));
    }
    out
}
