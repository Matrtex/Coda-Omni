// 多平台实时热门搜索词发现模块：按平台并发抓取公开热搜榜并基于纳秒熵随机洗牌返回，供客户端横向滑动选取。

use serde_json::Value;
use std::collections::HashSet;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/128.0.0.0 Safari/537.36";

static SHUFFLE_COUNTER: AtomicU64 = AtomicU64::new(1);

/// 按指定平台拉取公开实时热搜词；传入 "aggregate" 或空串时聚合多平台并随机打乱。
pub async fn fetch_hot_keywords(
    client: &reqwest::Client,
    source_id: &str,
    enabled_ids: &[String],
) -> Vec<String> {
    let normalized = source_id.trim().to_ascii_lowercase();
    let targets: Vec<String> = if normalized.is_empty() || normalized == "aggregate" {
        enabled_ids.to_vec()
    } else {
        vec![normalized]
    };

    let mut handles = Vec::with_capacity(targets.len());
    for id in targets {
        let http = client.clone();
        handles.push(tokio::spawn(async move { fetch_single_platform(&http, &id).await }));
    }

    let mut seen = HashSet::new();
    let mut merged = Vec::new();
    for handle in handles {
        if let Ok(list) = handle.await {
            for raw in list {
                let cleaned = clean_keyword(&raw);
                if cleaned.is_empty() {
                    continue;
                }
                let key = cleaned.to_lowercase();
                if seen.insert(key) {
                    merged.push(cleaned);
                }
            }
        }
    }

    shuffle_keywords(&mut merged);
    merged.truncate(24);
    merged
}

async fn fetch_single_platform(client: &reqwest::Client, id: &str) -> Vec<String> {
    match id {
        "netease" => fetch_netease_hot(client).await,
        "qqmusic" => fetch_qq_hot(client).await,
        "kugou" => fetch_kugou_hot(client).await,
        "kuwo" => super::kuwo::fetch_hot_keywords(client).await,
        "qishui" => super::qishui::fetch_hot_keywords(client).await,
        "itunes" => fetch_itunes_hot(client).await,
        "bilibili" => fetch_bilibili_hot(client).await,
        _ => Vec::new(),
    }
}

async fn fetch_netease_hot(client: &reqwest::Client) -> Vec<String> {
    let mut out = Vec::new();
    if let Ok(resp) = client
        .get("https://music.163.com/api/search/hot?type=1111")
        .header("User-Agent", UA)
        .header("Referer", "https://music.163.com/")
        .timeout(Duration::from_secs(6))
        .send()
        .await
    {
        if let Ok(txt) = resp.text().await {
            if let Ok(data) = serde_json::from_str::<Value>(&txt) {
                if let Some(arr) = data
                    .get("result")
                    .and_then(|r| r.get("hots"))
                    .and_then(|v| v.as_array())
                {
                    for item in arr {
                        if let Some(word) = item.get("first").and_then(|v| v.as_str()) {
                            out.push(word.to_string());
                        }
                    }
                }
            }
        }
    }
    out
}

async fn fetch_qq_hot(client: &reqwest::Client) -> Vec<String> {
    let payload = serde_json::json!({
        "comm": { "ct": 24, "cv": 0 },
        "req": {
            "module": "music.musicsearch.HotkeyService",
            "method": "GetHotkeyForQQMusicMobile",
            "param": { "remoteplace": "txt.mqq.all", "searchid": "1" }
        }
    });
    if let Ok(resp) = client
        .post("https://u.y.qq.com/cgi-bin/musicu.fcg")
        .header("User-Agent", UA)
        .header("Referer", "https://y.qq.com/")
        .json(&payload)
        .timeout(Duration::from_secs(6))
        .send()
        .await
    {
        if let Ok(data) = resp.json::<Value>().await {
            if let Some(arr) = data
                .get("req")
                .and_then(|r| r.get("data"))
                .and_then(|d| d.get("vec_hotkey"))
                .and_then(|v| v.as_array())
            {
                let items: Vec<String> = arr
                    .iter()
                    .filter_map(|item| {
                        item.get("query")
                            .or_else(|| item.get("title"))
                            .and_then(|v| v.as_str())
                            .map(|s| s.to_string())
                    })
                    .take(24)
                    .collect();
                if !items.is_empty() {
                    return items;
                }
            }
        }
    }

    let Ok(resp) = client
        .get("https://c.y.qq.com/splcloud/fcgi-bin/gethotkey.fcg?format=json")
        .header("User-Agent", UA)
        .header("Referer", "https://y.qq.com/")
        .timeout(Duration::from_secs(6))
        .send()
        .await
    else {
        return Vec::new();
    };
    let Ok(txt) = resp.text().await else {
        return Vec::new();
    };
    let Ok(data) = serde_json::from_str::<Value>(&txt) else {
        return Vec::new();
    };
    let Some(arr) = data
        .get("data")
        .and_then(|d| d.get("hotkey"))
        .and_then(|v| v.as_array())
    else {
        return Vec::new();
    };
    arr.iter()
        .filter_map(|item| item.get("k").and_then(|v| v.as_str()).map(|s| s.to_string()))
        .take(24)
        .collect()
}

async fn fetch_bilibili_hot(client: &reqwest::Client) -> Vec<String> {
    // 使用 B 站音乐分区热门榜（rid=3），确保热搜词全部聚焦音乐与歌手而非全站科技/游戏新闻
    let Ok(resp) = client
        .get("https://api.bilibili.com/x/web-interface/ranking/v2?rid=3&type=all")
        .header("User-Agent", UA)
        .header("Referer", "https://www.bilibili.com/v/music/")
        .timeout(Duration::from_secs(6))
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
        .and_then(|d| d.get("list"))
        .and_then(|v| v.as_array())
    else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for item in arr.iter().take(24) {
        if let Some(author) = item
            .get("owner")
            .and_then(|o| o.get("name"))
            .and_then(|v| v.as_str())
        {
            out.push(author.to_string());
        }
        if let Some(title) = item.get("title").and_then(|v| v.as_str()) {
            // 优先提取《歌名》里的纯净曲目名
            if let (Some(s), Some(e)) = (title.find('《'), title.find('》')) {
                if e > s + 3 {
                    out.push(title[s + 3..e].to_string());
                }
            }
        }
    }
    out
}

async fn fetch_kugou_hot(client: &reqwest::Client) -> Vec<String> {
    let Ok(resp) = client
        .get("http://mobilecdn.kugou.com/api/v3/search/hot?format=json&plat=0&count=24")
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
    let Some(arr) = data
        .get("data")
        .and_then(|d| d.get("info"))
        .and_then(|v| v.as_array())
    else {
        return Vec::new();
    };
    arr.iter()
        .filter_map(|item| item.get("keyword").and_then(|v| v.as_str()).map(|s| s.to_string()))
        .take(24)
        .collect()
}

async fn fetch_itunes_hot(client: &reqwest::Client) -> Vec<String> {
    let Ok(resp) = client
        .get("https://rss.applemarketingtools.com/api/v2/cn/music/most-played/25/songs.json")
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
    let Some(arr) = data
        .get("feed")
        .and_then(|f| f.get("results"))
        .and_then(|v| v.as_array())
    else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for item in arr {
        if let Some(artist) = item.get("artistName").and_then(|v| v.as_str()) {
            out.push(artist.to_string());
        }
        if let Some(title) = item.get("name").and_then(|v| v.as_str()) {
            out.push(title.to_string());
        }
    }
    out
}

fn clean_keyword(raw: &str) -> String {
    let trimmed = raw
        .trim()
        .trim_matches(|c: char| c == '#' || c == '【' || c == '】' || c == '"');
    if trimmed.is_empty() || trimmed.chars().count() > 16 {
        return String::new();
    }
    trimmed.to_string()
}

/// 基于当前系统纳秒时间戳与原子计数的 xorshift64* Fisher-Yates 洗牌，零外部依赖确保每次切平台随机排序。
fn shuffle_keywords(items: &mut [String]) {
    let len = items.len();
    if len <= 1 {
        return;
    }
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0x9E37_79B9_7F4A_7C15);
    let seq = SHUFFLE_COUNTER.fetch_add(1, Ordering::Relaxed);
    let mut state = nanos ^ seq.wrapping_mul(0xBF58_476D_1CE4_E5B9) ^ 0x94D0_49BB_1331_11EB;
    if state == 0 {
        state = 0xCAFE_BABE_DEAD_BEEF;
    }
    for i in (1..len).rev() {
        state ^= state >> 12;
        state ^= state << 25;
        state ^= state >> 27;
        let rnd = state.wrapping_mul(0x2545_F491_4F6C_DD1D);
        let j = (rnd as usize) % (i + 1);
        items.swap(i, j);
    }
}
