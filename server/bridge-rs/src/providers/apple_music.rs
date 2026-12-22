// Apple Music 官方 AMP API 与 Apple ID 登录凭据校验、iCloud 资料库歌单同步及官方榜单/推荐模块。

use serde_json::{json, Value};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

const UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/128.0.0.0 Safari/537.36";

pub const APPLE_OFFICIAL_LOGIN_URL: &str = "https://music.apple.com/cn/login";

struct CachedDevToken {
    token: String,
    fetched_at: Instant,
}

static DEV_TOKEN_CACHE: OnceLock<Mutex<Option<CachedDevToken>>> = OnceLock::new();

fn token_cache() -> &'static Mutex<Option<CachedDevToken>> {
    DEV_TOKEN_CACHE.get_or_init(|| Mutex::new(None))
}

/// 从用户输入的原始令牌或 Cookie 字符串中提取 Apple Music 官方 Media-User-Token。
pub fn extract_media_user_token(raw: &str) -> Option<String> {
    let trimmed = raw.trim().trim_matches('"').trim_matches('\'');
    if trimmed.is_empty() {
        return None;
    }
    for part in trimmed.split(';') {
        if let Some((k, v)) = part.trim().split_once('=') {
            if k.trim().eq_ignore_ascii_case("media-user-token")
                || k.trim().eq_ignore_ascii_case("music-user-token")
            {
                let val = v.trim().trim_matches('"');
                if val.len() >= 20 {
                    return Some(val.to_string());
                }
            }
        }
    }
    if !trimmed.contains(';') && trimmed.len() >= 20 {
        return Some(trimmed.to_string());
    }
    None
}

/// 动态从 music.apple.com 官方 Web 入口读取并缓存公开 AMP Web 令牌（12 小时有效）。
pub async fn get_amp_developer_token(client: &reqwest::Client) -> Option<String> {
    if let Ok(guard) = token_cache().lock() {
        if let Some(ref cached) = *guard {
            if cached.fetched_at.elapsed() < Duration::from_secs(12 * 3600) {
                return Some(cached.token.clone());
            }
        }
    }

    let html = client
        .get("https://music.apple.com/cn/new")
        .header("User-Agent", UA)
        .timeout(Duration::from_secs(9))
        .send()
        .await
        .ok()?
        .text()
        .await
        .ok()?;

    let js_path = find_asset_js_path(&html)?;
    let js_text = client
        .get(format!("https://music.apple.com/{js_path}"))
        .header("User-Agent", UA)
        .header("Referer", "https://music.apple.com/")
        .timeout(Duration::from_secs(10))
        .send()
        .await
        .ok()?
        .text()
        .await
        .ok()?;

    let token = extract_jwt_from_bundle(&js_text)?;
    if let Ok(mut guard) = token_cache().lock() {
        *guard = Some(CachedDevToken {
            token: token.clone(),
            fetched_at: Instant::now(),
        });
    }
    Some(token)
}

fn find_asset_js_path(html: &str) -> Option<String> {
    let needle = "assets/index~";
    let start = html.find(needle)?;
    let rest = &html[start..];
    let end = rest.find(".js")? + 3;
    Some(rest[..end].to_string())
}

fn extract_jwt_from_bundle(js: &str) -> Option<String> {
    let marker = "eyJ0eXAiOiJKV1QiLCJhbGciOiJFUzI1NiIs";
    let start = js.find(marker)?;
    let rest = &js[start..];
    let end = rest.find('"').or_else(|| rest.find('\''))?;
    let tok = &rest[..end];
    if tok.len() > 80 && tok.matches('.').count() == 2 {
        Some(tok.to_string())
    } else {
        None
    }
}

async fn amp_get_json(
    client: &reqwest::Client,
    path_and_query: &str,
    mut_token: Option<&str>,
) -> Result<Value, String> {
    let dev_token = get_amp_developer_token(client)
        .await
        .ok_or_else(|| "无法连接 Apple Music 官方服务".to_string())?;
    let url = format!("https://amp-api.music.apple.com{path_and_query}");
    let mut req = client
        .get(&url)
        .header("User-Agent", UA)
        .header("Authorization", format!("Bearer {dev_token}"))
        .header("Origin", "https://music.apple.com")
        .header("Referer", "https://music.apple.com/")
        .timeout(Duration::from_secs(10));
    if let Some(mut_val) = mut_token.filter(|s| !s.trim().is_empty()) {
        req = req.header("Media-User-Token", mut_val);
    }
    let resp = req
        .send()
        .await
        .map_err(|e| format!("请求 Apple Music 接口失败: {e}"))?;
    let status = resp.status();
    if status.as_u16() == 401 || status.as_u16() == 403 {
        return Err("Apple Music 令牌无效或已过期，请重新在 Apple 官方页面登录后获取 media-user-token".to_string());
    }
    if !status.is_success() {
        return Err(format!("Apple Music 返回状态码 {}", status.as_u16()));
    }
    resp.json::<Value>()
        .await
        .map_err(|e| format!("解析 Apple Music 响应失败: {e}"))
}

fn format_amp_artwork(attr: &Value) -> String {
    let raw = attr
        .get("artwork")
        .and_then(|a| a.get("url"))
        .and_then(|v| v.as_str())
        .unwrap_or("");
    if raw.is_empty() {
        return String::new();
    }
    raw.replace("{w}", "600")
        .replace("{h}", "600")
        .replace("{f}", "jpg")
        .replace("{c}", "bb")
}

pub fn parse_amp_song(item: &Value) -> Option<Value> {
    let id = item.get("id").and_then(|v| v.as_str()).filter(|s| !s.is_empty())?;
    let attr = item.get("attributes")?;
    let title = attr.get("name").and_then(|v| v.as_str()).unwrap_or("").trim();
    if title.is_empty() {
        return None;
    }
    let artist = attr.get("artistName").and_then(|v| v.as_str()).unwrap_or("Apple Music");
    let album = attr.get("albumName").and_then(|v| v.as_str()).unwrap_or("");
    let dur = attr.get("durationInMillis").and_then(|v| v.as_i64()).unwrap_or(0);
    let cover = format_amp_artwork(attr);
    let preview = attr
        .get("previews")
        .and_then(|v| v.as_array())
        .and_then(|a| a.first())
        .and_then(|p| p.get("url"))
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let catalog_id = attr
        .get("playParams")
        .and_then(|p| p.get("catalogId").or_else(|| p.get("id")))
        .and_then(|v| v.as_str())
        .unwrap_or(id);

    Some(json!({
        "id": catalog_id,
        "sourceId": "itunes",
        "sourceName": "Apple Music",
        "title": title,
        "artists": [artist],
        "album": { "name": album },
        "albumName": album,
        "durationMs": dur,
        "coverUrl": cover,
        "data": { "previewUrl": preview, "appleCatalogId": catalog_id },
    }))
}

fn parse_amp_playlist(item: &Value, is_library: bool) -> Option<Value> {
    let id = item.get("id").and_then(|v| v.as_str()).filter(|s| !s.is_empty())?;
    let attr = item.get("attributes")?;
    let name = attr.get("name").and_then(|v| v.as_str()).unwrap_or("").trim();
    if name.is_empty() {
        return None;
    }
    let cover = format_amp_artwork(attr);
    let creator = attr
        .get("curatorName")
        .and_then(|v| v.as_str())
        .unwrap_or(if is_library { "我的资料库" } else { "Apple Music" });
    let desc = attr
        .get("description")
        .and_then(|d| d.get("standard").or_else(|| d.get("short")))
        .and_then(|v| v.as_str())
        .unwrap_or("");
    Some(json!({
        "id": id,
        "sourceId": "itunes",
        "sourceName": "Apple Music",
        "name": name,
        "title": name,
        "coverUrl": cover,
        "creator": creator,
        "description": desc,
        "isPersonalized": is_library,
    }))
}

fn parse_amp_album(item: &Value) -> Option<Value> {
    let id = item.get("id").and_then(|v| v.as_str()).filter(|s| !s.is_empty())?;
    let attr = item.get("attributes")?;
    let name = attr.get("name").and_then(|v| v.as_str()).unwrap_or("").trim();
    if name.is_empty() {
        return None;
    }
    let artist = attr.get("artistName").and_then(|v| v.as_str()).unwrap_or("Apple Music");
    let cover = format_amp_artwork(attr);
    let release = attr.get("releaseDate").and_then(|v| v.as_str()).unwrap_or("");
    let track_cnt = attr.get("trackCount").and_then(|v| v.as_i64()).unwrap_or(0);
    Some(json!({
        "id": id,
        "sourceId": "itunes",
        "sourceName": "Apple Music",
        "title": name,
        "name": name,
        "artistName": artist,
        "artists": [artist],
        "coverUrl": cover,
        "publishDate": release,
        "trackCount": track_cnt,
    }))
}

/// 真实验证 Apple ID 登录态（v1/me/storefront），失败返回明确错误绝不伪造登录。
pub async fn verify_and_get_profile(
    client: &reqwest::Client,
    raw_cookie: &str,
) -> Result<(Value, Option<Value>), String> {
    let mut_token = extract_media_user_token(raw_cookie).ok_or_else(|| {
        "未检测到有效的 media-user-token，请先在 Apple Music 官方页面登录并复制令牌".to_string()
    })?;
    let data = amp_get_json(client, "/v1/me/storefront?l=zh-Hans-CN", Some(&mut_token)).await?;
    let sf = data
        .get("data")
        .and_then(|v| v.as_array())
        .and_then(|a| a.first())
        .ok_or_else(|| "无法读取 Apple Music 账号区域信息，请重新登录获取令牌".to_string())?;
    let sf_id = sf.get("id").and_then(|v| v.as_str()).unwrap_or("cn").to_uppercase();
    let sf_name = sf
        .get("attributes")
        .and_then(|a| a.get("name"))
        .and_then(|v| v.as_str())
        .unwrap_or("Apple Music");

    let profile = json!({
        "userId": format!("apple-{sf_id}"),
        "nickname": format!("Apple Music ({sf_name})"),
        "storefront": sf_id.to_lowercase(),
    });
    let membership = Some(json!({
        "isVip": true,
        "label": format!("Apple ID · {sf_id}"),
    }));
    Ok((profile, membership))
}

pub async fn get_profile(
    client: &reqwest::Client,
    cookie: &str,
) -> (Option<Value>, Option<Value>) {
    match verify_and_get_profile(client, cookie).await {
        Ok((p, m)) => (Some(p), m),
        Err(_) => (None, None),
    }
}

pub async fn get_library(client: &reqwest::Client, cookie: &str) -> Value {
    let Some(mut_token) = extract_media_user_token(cookie) else {
        return empty_library();
    };
    let mut playlists = Vec::new();
    if let Ok(pl_data) = amp_get_json(client, "/v1/me/library/playlists?limit=50&l=zh-Hans-CN", Some(&mut_token)).await {
        if let Some(arr) = pl_data.get("data").and_then(|v| v.as_array()) {
            for item in arr {
                if let Some(pl) = parse_amp_playlist(item, true) {
                    playlists.push(pl);
                }
            }
        }
    }
    let mut liked_songs = Vec::new();
    if let Ok(song_data) = amp_get_json(client, "/v1/me/library/songs?limit=50&l=zh-Hans-CN", Some(&mut_token)).await {
        if let Some(arr) = song_data.get("data").and_then(|v| v.as_array()) {
            for item in arr {
                if let Some(song) = parse_amp_song(item) {
                    liked_songs.push(song);
                }
            }
        }
    }
    json!({
        "sourceId": "itunes",
        "playlists": playlists,
        "likedSongs": liked_songs,
        "albums": [],
        "artists": [],
        "recentSongs": [],
    })
}

fn empty_library() -> Value {
    json!({
        "sourceId": "itunes",
        "playlists": [],
        "likedSongs": [],
        "albums": [],
        "artists": [],
        "recentSongs": [],
    })
}

pub async fn recommend_charts_songs(client: &reqwest::Client, cookie: Option<&str>) -> Vec<Value> {
    let mut_tok = cookie.and_then(extract_media_user_token);
    // 已登录优先拉取最近播放与个人库热曲
    if let Some(ref mt) = mut_tok {
        if let Ok(recent) = amp_get_json(client, "/v1/me/recent/played/tracks?limit=16&l=zh-Hans-CN", Some(mt)).await {
            if let Some(arr) = recent.get("data").and_then(|v| v.as_array()) {
                let songs: Vec<Value> = arr.iter().filter_map(parse_amp_song).collect();
                if !songs.is_empty() {
                    return songs;
                }
            }
        }
    }
    if let Ok(data) = amp_get_json(
        client,
        "/v1/catalog/cn/charts?types=songs&limit=18&l=zh-Hans-CN",
        mut_tok.as_deref(),
    )
    .await
    {
        if let Some(arr) = data
            .get("results")
            .and_then(|r| r.get("songs"))
            .and_then(|v| v.as_array())
            .and_then(|a| a.first())
            .and_then(|c| c.get("data"))
            .and_then(|v| v.as_array())
        {
            return arr.iter().filter_map(parse_amp_song).collect();
        }
    }
    Vec::new()
}

pub async fn recommend_playlists(client: &reqwest::Client, cookie: Option<&str>) -> Vec<Value> {
    let mut out = Vec::new();
    let mut_tok = cookie.and_then(extract_media_user_token);
    if let Some(ref mt) = mut_tok {
        if let Ok(recs) = amp_get_json(client, "/v1/me/recommendations?limit=8&l=zh-Hans-CN", Some(mt)).await {
            if let Some(groups) = recs.get("data").and_then(|v| v.as_array()) {
                for g in groups {
                    if let Some(contents) = g
                        .get("relationships")
                        .and_then(|r| r.get("contents"))
                        .and_then(|c| c.get("data"))
                        .and_then(|v| v.as_array())
                    {
                        for item in contents {
                            if item.get("type").and_then(|v| v.as_str()) == Some("playlists") {
                                if let Some(pl) = parse_amp_playlist(item, true) {
                                    out.push(pl);
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    if let Ok(data) = amp_get_json(
        client,
        "/v1/catalog/cn/charts?types=playlists&limit=12&l=zh-Hans-CN",
        mut_tok.as_deref(),
    )
    .await
    {
        if let Some(arr) = data
            .get("results")
            .and_then(|r| r.get("playlists"))
            .and_then(|v| v.as_array())
            .and_then(|a| a.first())
            .and_then(|c| c.get("data"))
            .and_then(|v| v.as_array())
        {
            for item in arr {
                if let Some(pl) = parse_amp_playlist(item, false) {
                    out.push(pl);
                }
            }
        }
    }
    out.truncate(14);
    out
}

pub async fn recommend_albums(client: &reqwest::Client, cookie: Option<&str>) -> Vec<Value> {
    let mut_tok = cookie.and_then(extract_media_user_token);
    let Ok(data) = amp_get_json(
        client,
        "/v1/catalog/cn/charts?types=albums&limit=12&l=zh-Hans-CN",
        mut_tok.as_deref(),
    )
    .await
    else {
        return Vec::new();
    };
    data.get("results")
        .and_then(|r| r.get("albums"))
        .and_then(|v| v.as_array())
        .and_then(|a| a.first())
        .and_then(|c| c.get("data"))
        .and_then(|v| v.as_array())
        .map(|arr| arr.iter().filter_map(parse_amp_album).collect())
        .unwrap_or_default()
}

pub async fn get_playlist_detail(
    client: &reqwest::Client,
    playlist_id: &str,
    cookie: Option<&str>,
) -> Option<Value> {
    let pid = playlist_id.trim();
    if pid.is_empty() {
        return None;
    }
    let mut_tok = cookie.and_then(extract_media_user_token);
    let is_lib = pid.starts_with("p.");
    let path = if is_lib {
        format!("/v1/me/library/playlists/{}?include=tracks&l=zh-Hans-CN", urlencoding::encode(pid))
    } else {
        format!("/v1/catalog/cn/playlists/{}?include=tracks&l=zh-Hans-CN", urlencoding::encode(pid))
    };
    let data = amp_get_json(client, &path, mut_tok.as_deref()).await.ok()?;
    let pl = data.get("data")?.as_array()?.first()?;
    let attr = pl.get("attributes").unwrap_or(&Value::Null);
    let name = attr.get("name").and_then(|v| v.as_str()).unwrap_or("Apple Music 歌单");
    let cover = format_amp_artwork(attr);
    let desc = attr
        .get("description")
        .and_then(|d| d.get("standard").or_else(|| d.get("short")))
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let tracks: Vec<Value> = pl
        .get("relationships")
        .and_then(|r| r.get("tracks"))
        .and_then(|t| t.get("data"))
        .and_then(|v| v.as_array())
        .map(|arr| arr.iter().filter_map(parse_amp_song).collect())
        .unwrap_or_default();
    Some(json!({
        "id": pid,
        "sourceId": "itunes",
        "sourceName": "Apple Music",
        "name": name,
        "title": name,
        "coverUrl": cover,
        "description": desc,
        "trackCount": tracks.len(),
        "tracks": tracks,
        "songs": tracks,
    }))
}

pub async fn resolve_lyrics(
    client: &reqwest::Client,
    song: &Value,
    cookie: Option<&str>,
) -> Option<Value> {
    let mut_tok = cookie.and_then(extract_media_user_token)?;
    let id = song.get("id").and_then(|v| v.as_str())?;
    let path = format!("/v1/catalog/cn/songs/{id}/lyrics?l=zh-Hans-CN");
    let data = amp_get_json(client, &path, Some(&mut_tok)).await.ok()?;
    let ttml = data
        .get("data")
        .and_then(|v| v.as_array())
        .and_then(|a| a.first())
        .and_then(|d| d.get("attributes"))
        .and_then(|a| a.get("ttml"))
        .and_then(|v| v.as_str())
        .filter(|s| !s.trim().is_empty())?;
    Some(json!({
        "ttml": ttml,
        "lrc": ttml,
        "provider": "Apple Music",
    }))
}
