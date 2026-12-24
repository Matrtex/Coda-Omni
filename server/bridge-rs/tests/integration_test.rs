// Coda-Omni Rust 桥接引擎端到端集成测试：纯内存 Mock 验证 .codaplugin、.qplug、洛雪脚本、流代理与跨端同步。

use axum::body::Body;
use axum::http::{Request, StatusCode};
use axum::routing::get;
use axum::Router;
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
        zip.finish().expect("finish zip");
    }
    cursor.into_inner()
}

fn temp_data_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "coda-omni-rust-test-{tag}-{}",
        uuid::Uuid::new_v4().simple()
    ));
    std::fs::create_dir_all(&dir).expect("mkdir temp");
    dir
}

async fn start_test_bridge(tag: &str) -> (String, PathBuf) {
    let dir = temp_data_dir(tag);
    let state = BridgeState::new_without_builtins(dir.clone()).expect("bridge state");
    let app = create_router(state);
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("addr");
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    (format!("http://{addr}"), dir)
}

#[tokio::test]
async fn test_codaplugin_full_lifecycle_and_capabilities() {
    let (base, dir) = start_test_bridge("coda").await;
    let client = reqwest::Client::new();

    // 1. 构造纯内存 Mock .codaplugin ZIP（测试 crypto/codec/storage/推荐/搜索/音质降级/歌词/评论/详情）
    let manifest = json!({
        "coda": 1,
        "id": "mock-coda",
        "name": { "zh-Hans": "模拟 Coda 音源", "en": "Mock Coda" },
        "version": "1.0.0",
        "main": "index.js",
        "permissions": ["storage"],
        "hosts": ["example.com"],
        "sources": [{ "id": "mock-coda", "name": "模拟 Coda 音源", "shortName": "模拟" }]
    })
    .to_string();

    let script = r#"
module.exports.activate = function (coda) {
  coda.storage.set('boot_hash', coda.crypto.md5('coda-omni', 'hex'));
  var saved = coda.storage.get('boot_hash', '');
  coda.sources.register({
    id: 'mock-coda',
    capabilities: {
      'search@1': {
        async searchSongs(keyword, limit, offset) {
          return {
            items: [{
              id: 'coda-1',
              title: keyword + ' (Coda)',
              artists: [{ name: 'Mock Artist' }],
              durationMs: 210000,
              data: { hash: saved }
            }],
            total: 1,
            hasMore: false
          };
        }
      },
      'recommendations@1': {
        async getRecommendations() {
          return {
            songs: [{ id: 'rec-1', title: '推荐曲目', artists: [{ name: 'Linnea' }], durationMs: 180000 }],
            playlists: [{ id: 'pl-1', title: '推荐歌单', trackCount: 1 }]
          };
        }
      },
      'playback.audio@1': {
        async getTrackQualities(song) {
          if (song.id === 'custom') return {
            items: [{ quality: 'StudioMix', title: '录音室' }, { id: 'locked', available: false, reason: '未授权' }],
            defaultQuality: 'StudioMix'
          };
          return [];
        },
        async getAudioSource(song, quality) {
          if (quality === 'hires') throw coda.sources.error('no-stream', '无 Hi-Res');
          return {
            url: 'https://cdn.example.com/' + song.id + '-' + quality + '.flac',
            quality: quality,
            headers: { Referer: 'https://music.example.com/' }
          };
        }
      },
      'lyrics@1': {
        async getLyrics() {
          return { lrc: '[00:00.00]Rust QuickJS 沙盒正常', translation: '[00:00.00]Sandbox OK' };
        }
      },
      'coda.comments@1': {
        async getComments() {
          return { comments: [{ id: 'cm-1', content: '极轻量流畅', likedCount: 42, user: { nickname: '测试听友' } }] };
        }
      },
      'catalog@1': {
        async getPlaylistDetail(pl) {
          return { id: pl.id, title: '推荐歌单详情', songs: [{ id: 'coda-1', title: '歌单曲目' }] };
        }
      }
    }
  });
};
"#;

    let zip_bytes = build_zip(&[("plugin.json", &manifest), ("index.js", script)]);
    let install: Value = client
        .post(format!("{base}/api/plugins/install-zip"))
        .body(zip_bytes)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(install["plugin"]["active"], Value::Bool(true));

    // 2. 聚合搜索 + 校验 md5 & storage
    let search: Value = client
        .post(format!("{base}/api/aggregate/search"))
        .json(&json!({ "keyword": "极光", "type": "songs" }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let item = &search["results"][0]["items"][0];
    assert_eq!(item["title"], "极光 (Coda)");
    assert_eq!(item["data"]["hash"].as_str().unwrap().len(), 32);

    // 单曲声明之外不应出现宿主预设的通用档位。
    for id in ["empty", "custom"] {
        let payload: Value = client
            .post(format!("{base}/api/playback/qualities"))
            .json(&json!({ "song": { "id": id, "sourceId": "mock-coda" } }))
            .send().await.unwrap().json().await.unwrap();
        if id == "empty" {
            assert_eq!(payload["qualities"], json!([]));
            assert_eq!(payload["supportsQualitySwitch"], false);
            assert!(payload["defaultQuality"].is_null());
        } else {
            assert_eq!(payload["supportsQualitySwitch"], true);
            assert_eq!(payload["defaultQuality"], "StudioMix");
            assert_eq!(payload["qualities"][0]["label"], "录音室");
            assert_eq!(payload["qualities"][1]["available"], false);
            assert_eq!(payload["qualities"][1]["reason"], "未授权");
        }
    }

    // 3. 验证 /api/recommend 兼容标准 recommendations@1
    let rec: Value = client
        .get(format!("{base}/api/recommend"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(rec["tracks"][0]["title"], "推荐曲目");

    // 4. 验证音质自动降级 (hires -> lossless) + 防盗链票据 proxiedUrl
    let play: Value = client
        .post(format!("{base}/api/playback/resolve"))
        .json(&json!({ "song": item, "quality": "hires" }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(play["audio"]["quality"], "lossless");
    assert!(play["audio"]["proxiedUrl"]
        .as_str()
        .unwrap()
        .starts_with("/api/proxy/audio?ticket="));

    // 5. 验证 /api/lyrics/resolve、/api/comments 与 /api/detail 兼容标准能力名
    let lyr: Value = client
        .post(format!("{base}/api/lyrics/resolve"))
        .json(&json!({ "song": item, "allowCommunityFallback": false }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert!(lyr["lyrics"]["lrc"].as_str().unwrap().contains("Rust QuickJS"));

    let comments: Value = client
        .post(format!("{base}/api/comments"))
        .json(&json!({ "song": item }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(comments["items"][0]["content"], "极轻量流畅");

    let detail: Value = client
        .post(format!("{base}/api/detail"))
        .json(&json!({ "sourceId": "mock-coda", "kind": "playlist", "id": "pl-1" }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(detail["detail"]["title"], "推荐歌单详情");

    // 6. 卸载清理
    let del = client
        .delete(format!("{base}/api/plugins/mock-coda"))
        .send()
        .await
        .unwrap();
    assert_eq!(del.status(), StatusCode::OK);
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn test_qplug_abi_v1_and_crypto_x25519_modpow() {
    let (base, dir) = start_test_bridge("qplug").await;
    let client = reqwest::Client::new();

    // 构造 QPlayer .qplug（含多文件 require、x25519/modPow 密码学调用、handlers 全链路）
    let manifest = json!({
        "schemaVersion": 1,
        "id": "mock-qplug",
        "name": "模拟 QPlayer 音源",
        "version": "1.2.0",
        "apiVersion": "1.0",
        "entry": "src/main.js",
        "capabilities": ["searchSongs", "home", "resolveStream", "lyrics", "songComments", "playlistDetails"],
        "permissions": ["network"],
        "networkDomains": ["api.example.com"]
    })
    .to_string();

    let helper_js = r#"
module.exports.formatTitle = function (q) { return q + ' · QPlug'; };
"#;

    let main_js = r#"
var helper = require('./helper');
module.exports = {
  handlers: {
    searchSongs: async function (args) {
      var pow = await qplayer.call('crypto.modPow', { baseHex: '02', exponentHex: '08', modulusHex: 'ff', width: 4 });
      var sk = await qplayer.call('crypto.random', { length: 32, outputEncoding: 'base64' });
      var pub = await qplayer.call('crypto.x25519', { scalar: sk, outputEncoding: 'hex' });
      return {
        items: [{
          id: 'qp-101',
          title: helper.formatTitle(args.query),
          artists: [{ id: 'a1', name: 'QPlayer Synth' }],
          durationMs: 195000,
          artworkUrl: 'https://cdn.example.com/qp.jpg',
          album: { id: 'al1', name: pow + ':' + pub.length }
        }],
        nextCursor: 'page2'
      };
    },
    home: async function () {
      return {
        songs: [{ id: 'qp-home-1', title: 'QPlug 首页推荐', artists: [{ id: 'a1', name: 'QPlayer Synth' }], durationMs: 180000 }],
        playlists: [{ id: 'qp-pl-1', name: 'QPlug 精选歌单', trackCount: 8 }]
      };
    },
    resolveStream: async function (args) {
      return {
        url: 'https://cdn.example.com/stream/' + args.id + '.mp3',
        headers: { Referer: 'https://api.example.com/' },
        mimeType: 'audio/mpeg'
      };
    },
    lyrics: async function () {
      return {
        assets: [
          { format: 'yrc', role: 'original', text: '[0,1000](0,1000,0)Hello QPlug' },
          { format: 'lrc', role: 'translation', text: '[00:00.00]你好 QPlug' }
        ]
      };
    },
    songComments: async function () {
      return { items: [{ id: 'qc-1', author: 'Q听友', content: '完美兼容 .qplug', likeCount: 99 }], nextCursor: '' };
    },
    playlistDetails: async function (args) {
      return { id: args.id, name: 'QPlug 歌单详情', songs: [{ id: 'qp-101', title: '曲目一', artists: [{ id: 'a1', name: 'Q' }] }] };
    }
  }
};
"#;

    let qplug_bytes = build_zip(&[
        ("plugin.json", &manifest),
        ("src/helper.js", helper_js),
        ("src/main.js", main_js),
    ]);

    let install: Value = client
        .post(format!("{base}/api/plugins/install-zip"))
        .body(qplug_bytes)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(install["plugin"]["active"], Value::Bool(true));
    assert_eq!(install["plugin"]["format"], "qplug");

    let search: Value = client
        .post(format!("{base}/api/aggregate/search"))
        .json(&json!({ "keyword": "星辰", "type": "songs" }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let song = &search["results"][0]["items"][0];
    assert_eq!(song["title"], "星辰 · QPlug");
    assert_eq!(song["album"]["name"], "0001:64");
    assert_eq!(song["coverUrl"], "https://cdn.example.com/qp.jpg");

    let play: Value = client
        .post(format!("{base}/api/playback/resolve"))
        .json(&json!({ "song": song, "quality": "lossless" }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(play["audio"]["url"], "https://cdn.example.com/stream/qp-101.mp3");
    assert!(play["audio"]["proxiedUrl"].as_str().unwrap().contains("ticket="));

    let lyr: Value = client
        .post(format!("{base}/api/lyrics/resolve"))
        .json(&json!({ "song": song, "allowCommunityFallback": false }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(lyr["lyrics"]["main"]["format"], "yrc");
    assert_eq!(lyr["lyrics"]["translation"], "[00:00.00]你好 QPlug");

    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn test_lx_script_ssrf_and_sync_snapshot() {
    let (base, dir) = start_test_bridge("lx-sync").await;
    let client = reqwest::Client::new();

    // 1. 洛雪脚本安装与跨源解析（wy 平台码 + md5 工具）
    let lx_code = r#"
/**
 * @name 模拟洛雪音源
 * @description 纯内存测试脚本
 * @version 2.0.0
 * @author Coda-Omni Test
 */
const { EVENT_NAMES, on, send, utils } = globalThis.lx;
on(EVENT_NAMES.request, async ({ source, action, info }) => {
  if (action !== 'musicUrl') throw new Error('unsupported');
  const sig = utils.crypto.md5(source + ':' + info.musicInfo.id + ':' + info.type);
  return 'https://lx-cdn.example.com/' + sig + '.flac';
});
send(EVENT_NAMES.inited, { sources: { wy: { name: 'wy', type: 'music', actions: ['musicUrl'], qualitys: ['128k', '320k', 'flac'] } } });
"#;

    let installed: Value = client
        .post(format!("{base}/api/lx-sources"))
        .json(&json!({ "code": lx_code, "filename": "mock-lx.js" }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(installed["source"]["name"], "模拟洛雪音源");
    assert_eq!(installed["source"]["supportedPlatforms"], json!(["wy"]));

    let resolved: Value = client
        .post(format!("{base}/api/playback/resolve"))
        .json(&json!({
            "song": { "id": "8899", "sourceId": "wy", "title": "测试曲目", "artists": "Linnea" },
            "quality": "lossless"
        }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert!(resolved["audio"]["url"]
        .as_str()
        .unwrap()
        .starts_with("https://lx-cdn.example.com/"));

    // 2. SSRF 环回拦截验证
    let ssrf = client
        .get(format!("{base}/api/proxy/audio?url=http%3A%2F%2F127.0.0.1%3A9999%2Fsecret"))
        .send()
        .await
        .unwrap();
    assert_eq!(ssrf.status(), StatusCode::BAD_REQUEST);

    // 3. 跨端同步快照读写验证
    let snap = json!({
        "version": 1,
        "updatedAt": 1730000000000_i64,
        "deviceId": "rust-test",
        "likedSongs": [{ "id": "1", "sourceId": "local", "title": "极光漫步", "artists": "Linnea" }],
        "playlists": [],
        "history": [],
        "preferences": { "volume": 0.85 },
        "pluginSources": []
    });
    let put_res = client
        .put(format!("{base}/api/sync"))
        .json(&json!({ "snapshot": snap }))
        .send()
        .await
        .unwrap();
    assert_eq!(put_res.status(), StatusCode::OK);

    let get_res: Value = client
        .get(format!("{base}/api/sync"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(get_res["snapshot"]["likedSongs"][0]["title"], "极光漫步");

    // 4. 确认健康检查返回 Rust 引擎标识
    let health: Value = client
        .get(format!("{base}/api/health"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(health["engine"], "rust-quickjs");

    let _ = std::fs::remove_dir_all(&dir);
}

#[allow(dead_code)]
fn _keep_axum_types_used() -> (Router, Request<Body>) {
    (
        Router::new().route("/", get(|| async { "ok" })),
        Request::builder().uri("/").body(Body::empty()).unwrap(),
    )
}
