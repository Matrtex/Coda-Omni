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
async fn test_builtin_update_check_and_health_contract() {
    let (base, dir) = start_bridge("builtin-meta", true).await;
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
    assert_eq!(health["neteaseEapiQr"], Value::Bool(true));

    // 验证网易云 EAPI type=3、QQ 音乐、B 站官方扫码二维码生成与等待态轮询正常（避免 8821 / 失效错误）
    for source_id in ["netease", "qqmusic", "bilibili"] {
        let create_resp = client
            .post(format!("{base}/api/sources/{source_id}/auth/qr/create"))
            .json(&json!({}))
            .send()
            .await
            .unwrap();
        assert!(
            create_resp.status().is_success(),
            "{source_id} QR create failed: {}",
            create_resp.status()
        );
        let created: Value = create_resp.json().await.unwrap();
        let key = created["key"].as_str().unwrap_or("");
        assert!(!key.is_empty(), "{source_id} should return non-empty QR key");
        assert!(
            created["imageBase64"].as_str().map(|s| s.len() > 100).unwrap_or(false),
            "{source_id} should render QR PNG base64"
        );

        let poll_resp: Value = client
            .post(format!("{base}/api/sources/{source_id}/auth/qr/poll"))
            .json(&json!({ "key": key }))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(
            poll_resp["status"].as_str(),
            Some("waiting"),
            "{source_id} QR poll should be waiting, got: {poll_resp}"
        );
    }

    let upd_status = client
        .get(format!("{base}/api/update/check"))
        .send()
        .await
        .unwrap()
        .status();
    assert!(upd_status.is_success());

    let _ = std::fs::remove_dir_all(&dir);
}
