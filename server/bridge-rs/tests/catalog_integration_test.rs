// Coda-Omni 综合搜索（单曲/歌手/专辑/歌单）、歌手与专辑详情、热评排序与全量内置功能端到端集成测试。

use coda_bridge::routes::{create_router, BridgeState};
use serde_json::{json, Value};
use std::io::{Cursor, Write};
use std::path::PathBuf;
use tokio::net::TcpListener;
use zip::write::SimpleFileOptions;
use zip::ZipWriter;

fn build_zip(files: &[(&str, &str)]) -> Vec<u8> {
    let mut cursor = Cursor::new(Vec::new());
    {
        let mut zip = ZipWriter::new(&mut cursor);
        let opts = SimpleFileOptions::default();
        for (name, content) in files {
            zip.start_file(*name, opts).expect("start_file");
            zip.write_all(content.as_bytes()).expect("write_all");
        }
        zip.finish().expect("finish");
    }
    cursor.into_inner()
}

async fn start_bridge(tag: &str, with_builtins: bool) -> (String, PathBuf) {
    let dir = std::env::temp_dir().join(format!(
        "coda-omni-catalog-test-{tag}-{}",
        uuid::Uuid::new_v4().simple()
    ));
    std::fs::create_dir_all(&dir).expect("mkdir");
    let state = if with_builtins {
        BridgeState::new(dir.clone()).expect("state")
    } else {
        BridgeState::new_without_builtins(dir.clone()).expect("state")
    };
    let app = create_router(state);
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("addr");
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    (format!("http://{addr}"), dir)
}

#[tokio::test]
async fn test_full_catalog_search_artist_album_playlist_and_comments_sort() {
    let (base, dir) = start_bridge("plugin-catalog", false).await;
    let client = reqwest::Client::new();

    let manifest = json!({
        "coda": 1,
        "id": "mock-catalog",
        "name": "模拟全目录音源",
        "version": "1.0.0",
        "main": "index.js",
        "sources": [{ "id": "mock-catalog", "name": "模拟全目录音源", "shortName": "模拟" }]
    })
    .to_string();

    let script = r#"
module.exports.activate = function (coda) {
  coda.sources.register({
    id: 'mock-catalog',
    capabilities: {
      'search@1': {
        async searchSongs(kw) {
          return { items: [{ id: 't1', title: kw + '·红豆', artists: [{ id: 'a9621', name: '王菲' }], album: { id: 'al100', name: '唱游' }, durationMs: 256000 }] };
        },
        async searchArtists(kw) {
          return { items: [{ id: 'a9621', name: kw, aliases: ['王靖雯', 'Faye Wong'], musicSize: 1804, albumSize: 112 }] };
        },
        async searchAlbums(kw) {
          return { items: [{ id: 'al100', title: '唱游', name: '唱游', artistId: 'a9621', artistName: kw, trackCount: 10 }] };
        },
        async searchPlaylists(kw) {
          return { items: [{ id: 'pl88', title: kw + '精选歌单', trackCount: 25 }] };
        }
      },
      'catalog@1': {
        async getArtistDetail(ent) {
          return {
            id: ent.id, name: '王菲', aliases: ['王靖雯', 'Faye Wong'], musicSize: 1804, albumSize: 112,
            hotSongs: [{ id: 't1', title: '红豆', artists: [{ id: 'a9621', name: '王菲' }], album: { id: 'al100', name: '唱游' }, durationMs: 256000 }],
            albums: [{ id: 'al100', title: '唱游', name: '唱游', artistName: '王菲', trackCount: 10 }]
          };
        },
        async getAlbumDetail(ent) {
          return {
            id: ent.id, title: '唱游', name: '唱游', artistId: 'a9621', artistName: '王菲', publishDate: '1998年10月2日',
            songs: [{ id: 't1', title: '红豆', artists: [{ id: 'a9621', name: '王菲' }], durationMs: 256000 }]
          };
        },
        async getPlaylistDetail(ent) {
          return {
            id: ent.id, name: '王菲精选歌单',
            tracks: [{ id: 't1', title: '红豆', artists: [{ name: '王菲' }], durationMs: 256000 }]
          };
        }
      },
      'coda.comments@1': {
        async getComments(_song, sort) {
          if (sort === 'latest') {
            return { items: [{ id: 'c-new', content: '最新评论测试', likedCount: 3, timeStr: '2026年12月21日', user: { nickname: '新听友' } }] };
          }
          return { items: [{ id: 'c-hot', content: '热门评论测试', likedCount: 9988, timeStr: '2016年2月19日', user: { nickname: '老听友' } }] };
        }
      }
    }
  });
};
"#;

    let zip_bytes = build_zip(&[("plugin.json", &manifest), ("index.js", script)]);
    let inst: Value = client
        .post(format!("{base}/api/plugins/install-zip"))
        .body(zip_bytes)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(inst["plugin"]["active"], Value::Bool(true));

    // 1. 搜索单曲 / 歌手 / 专辑 / 歌单四类全覆盖
    for (stype, expect_field, expect_val) in [
        ("songs", "title", "王菲·红豆"),
        ("artists", "name", "王菲"),
        ("albums", "title", "唱游"),
        ("playlists", "title", "王菲精选歌单"),
    ] {
        let res: Value = client
            .post(format!("{base}/api/aggregate/search"))
            .json(&json!({ "keyword": "王菲", "type": stype, "limit": 10 }))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(res["results"][0]["items"][0][expect_field], expect_val);
    }

    // 2. 查看歌手详情（热门单曲 + 专辑列表）
    let artist_detail: Value = client
        .post(format!("{base}/api/detail"))
        .json(&json!({ "sourceId": "mock-catalog", "kind": "artist", "id": "a9621", "name": "王菲" }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(artist_detail["detail"]["name"], "王菲");
    assert_eq!(artist_detail["detail"]["hotSongs"][0]["title"], "红豆");
    assert_eq!(artist_detail["detail"]["albums"][0]["name"], "唱游");

    // 3. 查看专辑详情（发行日期 + 完整曲目）
    let album_detail: Value = client
        .post(format!("{base}/api/detail"))
        .json(&json!({ "sourceId": "mock-catalog", "kind": "album", "id": "al100", "name": "唱游", "artist": "王菲" }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(album_detail["detail"]["name"], "唱游");
    assert_eq!(album_detail["detail"]["songs"][0]["title"], "红豆");

    // 4. 查看歌单详情
    let pl_detail: Value = client
        .post(format!("{base}/api/detail"))
        .json(&json!({ "sourceId": "mock-catalog", "kind": "playlist", "id": "pl88" }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(pl_detail["detail"]["tracks"][0]["title"], "红豆");

    // 5. 评论热门 / 最新排序切换
    let hot_comments: Value = client
        .post(format!("{base}/api/comments"))
        .json(&json!({ "song": { "id": "t1", "sourceId": "mock-catalog", "title": "红豆" }, "sort": "hot" }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(hot_comments["items"][0]["id"], "c-hot");

    let latest_comments: Value = client
        .post(format!("{base}/api/comments"))
        .json(&json!({ "song": { "id": "t1", "sourceId": "mock-catalog", "title": "红豆" }, "sort": "latest" }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(latest_comments["items"][0]["id"], "c-new");

    // 6. 非法详情类型应返回 400
    let bad_status = client
        .post(format!("{base}/api/detail"))
        .json(&json!({ "sourceId": "mock-catalog", "kind": "invalid", "id": "1" }))
        .send()
        .await
        .unwrap()
        .status();
    assert_eq!(bad_status.as_u16(), 400);

    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn test_cross_plugin_trial_upgrade_hot_search_and_health_contract() {
    let (base, dir) = start_bridge("plugin-meta", false).await;
    let client = reqwest::Client::new();

    let health: Value = client
        .get(format!("{base}/api/health"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(health["ok"], Value::Bool(true));
    assert_eq!(health["pluginOnlyMode"], Value::Bool(true));
    assert_eq!(health["builtinPlatformCount"], json!(0));

    // 安装试听源插件 A 与完整音源插件 B，验证 30s 试听自动跨插件升级为完整版与热搜聚合
    let m_a = json!({
        "coda": 1, "id": "trial-src", "name": "试听平台", "version": "1.0.0", "order": 10, "main": "index.js",
        "sources": [{ "id": "trial-src", "name": "试听平台", "shortName": "试听" }]
    }).to_string();
    let s_a = r#"
module.exports.activate = function (coda) {
  coda.sources.register({
    id: 'trial-src',
    capabilities: {
      'explore@1': { async getHotKeywords() { return ['星河', '晚风']; } },
      'playback.audio@1': {
        async getAudioSource() { return { url: 'https://cdn.example.com/trial30.m4a', quality: 'higher', isTrial: true }; }
      }
    }
  });
};
"#;
    let m_b = json!({
        "coda": 1, "id": "full-src", "name": "完整平台", "version": "1.0.0", "order": 20, "main": "index.js",
        "sources": [{ "id": "full-src", "name": "完整平台", "shortName": "完整" }]
    }).to_string();
    let s_b = r#"
module.exports.activate = function (coda) {
  coda.sources.register({
    id: 'full-src',
    capabilities: {
      'explore@1': { async getHotKeywords() { return ['晨光', '晚风']; } },
      'search@1': {
        async searchSongs(kw) { return { items: [{ id: 'f1', title: kw, artists: ['星河乐队'], durationMs: 220000 }] }; }
      },
      'playback.audio@1': {
        async getAudioSource() { return { url: 'https://cdn.example.com/full.flac', quality: 'lossless', isTrial: false, resolvedBy: '完整平台' }; }
      }
    }
  });
};
"#;
    for (m, s) in [(&m_a, s_a), (&m_b, s_b)] {
        let resp: Value = client.post(format!("{base}/api/plugins/install-zip")).body(build_zip(&[("plugin.json", m), ("index.js", s)])).send().await.unwrap().json().await.unwrap();
        assert_eq!(resp["plugin"]["active"], Value::Bool(true));
    }

    // 默认严格原源：仅返回试听时不自动跨平台切换，返回 status=trial_only 与原试听流
    let strict_play: Value = client
        .post(format!("{base}/api/playback/resolve"))
        .json(&json!({ "song": { "id": "t1", "sourceId": "trial-src", "title": "夜航船", "artists": "星河乐队" }, "quality": "lossless" }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(strict_play["status"], "trial_only");
    assert_eq!(strict_play["audio"]["url"], "https://cdn.example.com/trial30.m4a");

    // 显式开启 allowCrossSourceFallback 时才允许跨插件匹配原唱完整版
    let play: Value = client
        .post(format!("{base}/api/playback/resolve"))
        .json(&json!({ "song": { "id": "t1", "sourceId": "trial-src", "title": "夜航船", "artists": "星河乐队" }, "quality": "lossless", "allowCrossSourceFallback": true }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(play["audio"]["url"], "https://cdn.example.com/full.flac");
    assert_eq!(play["audio"]["resolvedBy"], "完整平台 · 完整版");

    let hot: Value = client
        .get(format!("{base}/api/search/hot?sourceId=aggregate"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let kws = hot["keywords"].as_array().unwrap();
    assert_eq!(kws.len(), 3);

    let upd_status = client
        .get(format!("{base}/api/update/check"))
        .send()
        .await
        .unwrap()
        .status();
    assert!(upd_status.is_success());

    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn test_cross_match_rejects_cover_and_wrong_artist() {
    let (base, dir) = start_bridge("cross-match-accuracy", false).await;
    let client = reqwest::Client::new();

    // 原来源无可用流；高优先级平台仅返回翻唱（原唱标注 + 不同歌手），次优先级平台返回真正原唱
    let m_src = json!({
        "coda": 1, "id": "vip-src", "name": "会员源", "version": "1.0.0", "order": 5, "main": "index.js",
        "sources": [{ "id": "vip-src", "name": "会员源", "shortName": "会员" }]
    }).to_string();
    let s_src = r#"
module.exports.activate = function (coda) {
  coda.sources.register({
    id: 'vip-src',
    capabilities: { 'playback.audio@1': { async getAudioSource() { return null; } } }
  });
};
"#;
    let m_cover = json!({
        "coda": 1, "id": "cover-src", "name": "翻唱平台", "version": "1.0.0", "order": 10, "main": "index.js",
        "sources": [{ "id": "cover-src", "name": "翻唱平台", "shortName": "翻唱" }]
    }).to_string();
    let s_cover = r#"
module.exports.activate = function (coda) {
  coda.sources.register({
    id: 'cover-src',
    capabilities: {
      'search@1': {
        async searchSongs() {
          return { items: [
            { id: 'c1', title: '晴天 (原唱 周杰伦)', artists: ['RyaVocal'], durationMs: 270000 },
            { id: 'c2', title: '晴天 (Live)', artists: ['周杰伦'], durationMs: 268000 }
          ] };
        }
      },
      'playback.audio@1': {
        async getAudioSource(song) { return { url: 'https://cdn.example.com/wrong-' + song.id + '.flac', quality: 'lossless', isTrial: false }; }
      }
    }
  });
};
"#;
    let m_real = json!({
        "coda": 1, "id": "real-src", "name": "原唱平台", "version": "1.0.0", "order": 20, "main": "index.js",
        "sources": [{ "id": "real-src", "name": "原唱平台", "shortName": "原唱" }]
    }).to_string();
    let s_real = r#"
module.exports.activate = function (coda) {
  coda.sources.register({
    id: 'real-src',
    capabilities: {
      'search@1': {
        async searchSongs() {
          return { items: [{ id: 'r1', title: '晴天', artists: ['周杰伦'], durationMs: 269000 }] };
        }
      },
      'playback.audio@1': {
        async getAudioSource() { return { url: 'https://cdn.example.com/real-qingtian.flac', quality: 'lossless', isTrial: false }; }
      }
    }
  });
};
"#;
    for (m, s) in [(&m_src, s_src), (&m_cover, s_cover), (&m_real, s_real)] {
        let resp: Value = client.post(format!("{base}/api/plugins/install-zip")).body(build_zip(&[("plugin.json", m), ("index.js", s)])).send().await.unwrap().json().await.unwrap();
        assert_eq!(resp["plugin"]["active"], Value::Bool(true));
    }

    // 默认严格原源：原来源不可播时必须返回 404 + status=unavailable，绝不偷偷切到其他平台或翻唱
    let strict_unavail = client
        .post(format!("{base}/api/playback/resolve"))
        .json(&json!({ "song": { "id": "v1", "sourceId": "vip-src", "title": "晴天", "artists": ["周杰伦"], "durationMs": 269000 }, "quality": "lossless" }))
        .send()
        .await
        .unwrap();
    assert_eq!(strict_unavail.status().as_u16(), 404);
    let strict_body: Value = strict_unavail.json().await.unwrap();
    assert_eq!(strict_body["status"], "unavailable");
    assert_eq!(strict_body["sourceId"], "vip-src");

    // 显式开启 allowCrossSourceFallback 时，拒绝翻唱并匹配正版原唱
    let play: Value = client
        .post(format!("{base}/api/playback/resolve"))
        .json(&json!({ "song": { "id": "v1", "sourceId": "vip-src", "title": "晴天", "artists": ["周杰伦"], "durationMs": 269000 }, "quality": "lossless", "allowCrossSourceFallback": true }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(play["audio"]["url"], "https://cdn.example.com/real-qingtian.flac");
    assert_eq!(play["audio"]["matchedSourceId"], "real-src");

    // 额外验证 NDJSON 流式聚合搜索与单源共享缓存（综合流式返回后，单源查询 0ms 复用缓存）
    let stream_text = client
        .post(format!("{base}/api/aggregate/search/stream"))
        .json(&json!({ "keyword": "晴天", "songLimit": 10, "artistLimit": 5, "albumLimit": 5 }))
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    let lines: Vec<Value> = stream_text
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert!(lines.len() >= 2, "NDJSON 流应并发返回各音源搜索切片");
    assert!(lines.iter().any(|l| l["sourceId"] == "real-src" && l["songs"][0]["title"] == "晴天"));

    let cached_single = client
        .post(format!("{base}/api/aggregate/search/stream"))
        .json(&json!({ "keyword": "晴天", "sourceIds": ["real-src"], "songLimit": 10, "artistLimit": 5, "albumLimit": 5 }))
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    let cached_line: Value = serde_json::from_str(cached_single.lines().next().unwrap()).unwrap();
    assert_eq!(cached_line["cached"], Value::Bool(true));

    let _ = std::fs::remove_dir_all(&dir);
}
