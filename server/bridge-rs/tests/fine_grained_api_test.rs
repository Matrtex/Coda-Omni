// 跨平台细粒度 HTTP 契约集成测试：覆盖缩略图代理尺寸缓存与回退、详情 meta 归一、单曲评论计数与不可播结构化 JSON。

use axum::http::{header, HeaderValue, StatusCode, Uri};
use axum::response::IntoResponse;
use axum::routing::get;
use axum::Router;
use coda_bridge::routes::{create_router, BridgeState};
use serde_json::{json, Value};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use tokio::net::TcpListener;

#[tokio::test]
async fn fine_grained_track_comments_detail_meta_and_unavailable_contract() {
    let dir = std::env::temp_dir().join(format!("coda-fg-{}", uuid::Uuid::new_v4()));
    let state = BridgeState::new(dir.clone()).unwrap();
    let plugin = dir.join("fixture");
    std::fs::create_dir_all(&plugin).unwrap();

    let manifest = json!({
        "coda": 1,
        "id": "fg-fixture",
        "name": "跨平台细粒度契约夹具",
        "version": "1.0.0",
        "main": "index.js",
        "sources": [
            { "id": "rich", "name": "富评论源" },
            { "id": "nocomment", "name": "无评论源" },
            { "id": "restricted", "name": "受限音源" }
        ],
    });
    let script = r#"
module.exports.activate = function (coda) {
  let commentCalls = 0, conflicts = 0, sends = 0;
  coda.sources.register({
    id: 'rich',
    capabilities: {
      'auth@1': {
        getProfile({cookie}) {
          if (cookie === 'expired') return {status: 401};
          return null;
        }
      },
      'coda.comments@1': {
        postComment({trackId, content, replyToCommentId}) {
          if (['切号', '异常', '回执'].includes(content)) conflicts++;
          if (content === '回执') sends++;
          if (content === '切号') return {ok:false, code:'account_changed'};
          if (content === '异常') throw new Error('account_changed');
          if (content === '回执') return {ok:false, reason:'account_changed'};
          if (content === '撤权') return {ok:false, code:'login_required'};
          if (content === '拒绝') return {ok:false};
          return {id: trackId + ':' + replyToCommentId, content, user: {nickname: '听友'}, time: 1};
        },
        getComments(song, sort, offset, limit) {
          if (song.id === 'post-count') return {items: [{content: conflicts + ':' + sends}], total: 1};
          commentCalls++;
          if (song.id === 'empty-track') {
            return { items: [], total: 0, hasMore: false };
          }
          if (song.id === 'boom-track') {
            throw new Error('upstream 500');
          }
          return {
            items: [
              {
                content: '热评 #' + commentCalls,
                user: { nickname: '听友', avatarUrl: '//img.example.test/{size}/u.jpg' },
                likedCount: 99,
              },
            ].slice(0, limit),
            total: 321,
            hasMore: true,
          };
        },
      },
      'catalog@1': {
        getAlbumTracksPage(entity, offset, limit) {
          return {
            album: {
              title: 'Normalized Album',
              artwork: { url: '//is1-ssl.mzstatic.com/image/thumb/a/{w}x{h}bb.jpg' },
              summary: '专辑简介',
              size: 2,
            },
            items: [
              { id: 't1', title: 'Track 1', coverUrl: '//img.example.test/{size}/c1.jpg' },
              { id: 't2', title: 'Track 2', coverUrl: '//img.example.test/{size}/c2.jpg' },
            ].slice(offset, offset + limit),
            total: 2,
            hasMore: false,
          };
        },
      },
    },
  });

  coda.sources.register({
    id: 'nocomment',
    capabilities: {
      'library@1': {
        getLikedSongs() {
          return [
            { id: 'a', title: 'Ａlpha', artists: [{ name: '未知歌手' }] },
            { id: 'b', title: 'Beta', artists: [{ name: '周杰伦' }], likedAt: 1715000000000 },
          ];
        },
      },
    },
  });

  coda.sources.register({
    id: 'restricted',
    capabilities: {
      'playback.audio@1': {
        getAudioSource(song) {
          if (song.id === 'vip-1') return { unavailable: true, reason: 'vip_required', message: '需要会员' };
          if (song.id === 'geo-1') throw new Error('geo_blocked in territory');
          if (song.id === 'drm-1') throw new Error('FairPlay DRM encrypted');
          if (song.id === 'copy-1') throw new Error('因版权方要求已下架');
          return null;
        },
      },
    },
  });
};
"#;
    std::fs::write(plugin.join("plugin.json"), manifest.to_string()).unwrap();
    std::fs::write(plugin.join("index.js"), script).unwrap();
    let rec = state
        .plugin_manager
        .install_from_directory(&plugin, true)
        .await
        .unwrap();
    assert!(rec.active, "{:?}", rec.last_error);

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let auth = state.auth_store.clone();
    let server = tokio::spawn(async move { axum::serve(listener, create_router(state)).await.unwrap() });
    let http = reqwest::Client::builder().no_proxy().build().unwrap();

    // 1. GET /api/tracks/{source}/{id}/comments?limit=1 与 ?countOnly=1 契约
    let c1: Value = http
        .get(format!("{base}/api/tracks/rich/t-1/comments?limit=1"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(c1["supported"], true);
    assert_eq!(c1["canPostComment"], true);
    let submit = |source: &str, content: &str| http.post(format!("{base}/api/tracks/{source}/t-1/comments"))
        .json(&json!({"content":content,"replyToCommentId":"r1","trackId":"wrong"})).send();
    assert_eq!(submit("rich", " ").await.unwrap().status(), 400);
    assert_eq!(submit("nocomment", "测试").await.unwrap().status(), 501);
    assert_eq!(submit("rich", "测试").await.unwrap().status(), 401);
    assert!(auth.save("rich", [("cookie".into(), "fixture".into())].into(), None, None));
    assert_eq!(submit("rich", "拒绝").await.unwrap().status(), 502);
    for (content, counts) in [("切号", "1:0"), ("回执", "2:1"), ("异常", "3:1")] {
        let response = submit("rich", content).await.unwrap();
        assert_eq!(response.status(), 409);
        let body: Value = response.json().await.unwrap();
        assert_eq!(body["code"], "account_changed");
        assert!(body["error"].as_str().unwrap().contains("待确认"));
        let page: Value = http.get(format!("{base}/api/tracks/rich/post-count/comments"))
            .send().await.unwrap().json().await.unwrap();
        assert_eq!(page["items"][0]["content"], counts);
    }
    let posted: Value = submit("rich", " 中文 ").await.unwrap().json().await.unwrap();
    assert_eq!(posted["comment"]["id"], "t-1:r1");
    assert_eq!(posted["comment"]["content"], "中文");
    assert_eq!(submit("rich", "撤权").await.unwrap().status(), 401);
    assert!(auth.get("rich").is_none());
    assert!(auth.save("rich", [("cookie".into(), "expired".into())].into(), None, None));
    let state: Value = http.get(format!("{base}/api/sources/rich/auth/state"))
        .send().await.unwrap().json().await.unwrap();
    assert_eq!(state["loggedIn"], false);
    assert!(auth.get("rich").is_none());
    assert_eq!(c1["total"], 321);
    assert_eq!(c1["items"].as_array().unwrap().len(), 1);
    assert_eq!(c1["items"][0]["user"]["avatarUrl"], "https://img.example.test/400/u.jpg");

    let count_only: Value = http
        .get(format!("{base}/api/tracks/rich/t-1/comments?countOnly=1"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(count_only["supported"], true);
    assert_eq!(count_only["countOnly"], true);
    assert_eq!(count_only["total"], 321);
    assert!(count_only["items"].as_array().unwrap().is_empty());

    // 0 评论、上游异常、无评论能力与未知源均返回 200 一致结构
    let empty_c: Value = http
        .get(format!("{base}/api/tracks/rich/empty-track/comments?limit=1"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(empty_c["supported"], true);
    assert_eq!(empty_c["total"], 0);
    assert!(empty_c["items"].as_array().unwrap().is_empty());

    let boom_c: Value = http
        .get(format!("{base}/api/tracks/rich/boom-track/comments?limit=1"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(boom_c["supported"], true);
    assert_eq!(boom_c["total"], 0);

    for src in ["nocomment", "missing-source"] {
        let resp = http
            .get(format!("{base}/api/tracks/{src}/x1/comments?limit=1&countOnly=1"))
            .send()
            .await
            .unwrap();
        assert_eq!(resp.status().as_u16(), 200);
        let body: Value = resp.json().await.unwrap();
        assert_eq!(body["supported"], false);
        assert_eq!(body["total"], 0);
        assert!(body["items"].as_array().unwrap().is_empty());
    }

    // 2. POST /api/detail/page 规范化 meta (coverUrl / description / bio / total)
    let detail: Value = http
        .post(format!("{base}/api/detail/page"))
        .json(&json!({ "sourceId": "rich", "kind": "album", "id": "al-1", "offset": 0, "limit": 10 }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(
        detail["meta"]["coverUrl"],
        "https://is1-ssl.mzstatic.com/image/thumb/a/1000x1000bb.jpg"
    );
    assert_eq!(detail["meta"]["description"], "专辑简介");
    assert_eq!(detail["meta"]["bio"], "专辑简介");
    assert_eq!(detail["meta"]["total"], 2);
    assert_eq!(detail["meta"]["trackCount"], 2);

    // 3. POST /api/playback/resolve 不可播结构化 JSON 契约（含跨源回退无果保留原原因）
    for (id, expected_reason, cross) in [
        ("vip-1", "vip_required", false),
        ("geo-1", "region_locked", false),
        ("drm-1", "drm_protected", true),
        ("copy-1", "copyright_restricted", false),
        ("dead-1", "unavailable", false),
    ] {
        let resp = http
            .post(format!("{base}/api/playback/resolve"))
            .json(&json!({
                "song": { "sourceId": "restricted", "id": id, "title": "测试曲" },
                "allowCrossSourceFallback": cross
            }))
            .send()
            .await
            .unwrap();
        assert_eq!(resp.status().as_u16(), 404, "id={id}");
        let body: Value = resp.json().await.unwrap();
        assert_eq!(body["status"], "unavailable", "id={id}");
        assert_eq!(body["reason"], expected_reason, "id={id} body={body}");
        assert!(body["message"].as_str().is_some_and(|s| !s.is_empty()));
    }

    // 4. GET /api/favorites/liked-songs 重复 sources 去重与空歌手排末位
    let fav: Value = http
        .get(format!("{base}/api/favorites/liked-songs?sort=artistAsc&sources=nocomment,nocomment"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(fav["total"], 2);
    assert_eq!(fav["items"][0]["id"], "b");
    assert_eq!(fav["items"][1]["id"], "a");

    server.abort();
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn proxy_image_size_rewrites_caches_independently_and_falls_back_on_404() {
    let upstream_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let upstream_addr = upstream_listener.local_addr().unwrap();
    let hits = Arc::new(AtomicUsize::new(0));
    let counter = hits.clone();
    let upstream = Router::new().route(
        "/{*path}",
        get(move |uri: Uri| {
            let n = counter.fetch_add(1, Ordering::Relaxed) + 1;
            async move {
                let pq = uri.path_and_query().map(|v| v.as_str()).unwrap_or("");
                if pq.contains("404me") && pq.contains("param=160y160") {
                    return (StatusCode::NOT_FOUND, "missing thumb").into_response();
                }
                let mut res = format!("{n}:{pq}").into_response();
                res.headers_mut()
                    .insert(header::CONTENT_TYPE, HeaderValue::from_static("image/png"));
                res.headers_mut()
                    .insert(header::CACHE_CONTROL, HeaderValue::from_static("public, max-age=300"));
                res
            }
        }),
    );
    let up_srv = tokio::spawn(async move { axum::serve(upstream_listener, upstream).await.unwrap() });

    let dir = std::env::temp_dir().join(format!("coda-imgsz-{}", uuid::Uuid::new_v4()));
    let state = BridgeState::new(dir.clone()).unwrap();
    let client = reqwest::Client::builder()
        .no_proxy()
        .resolve("p1.music.126.net", upstream_addr)
        .build()
        .unwrap();
    let port = upstream_addr.port();

    // 直接使用 stream_proxy_inner 的路由路径需要通过 HTTP client 覆写解析；利用 router 验证 /api/proxy/image?size=...
    let mut state_arc = state;
    // 改写 direct_client 不易注入 resolve，直接测 rewrite + ImageCache 区分 key 与 404 回退通过 proxy::stream_proxy_sized。
    let _ = &mut state_arc;
    let tickets = &state_arc.proxy_tickets;
    let url = format!("http://p1.music.126.net:{port}/cover/song.jpg");
    let r160_a = coda_bridge::http::proxy::stream_proxy_sized(
        &client,
        tickets,
        &axum::http::HeaderMap::new(),
        Some(&url),
        None,
        None,
        Some(160),
        true,
    )
    .await;
    let b160_a = axum::body::to_bytes(r160_a.into_body(), 1024 * 1024).await.unwrap();
    assert_eq!(b160_a, "1:/cover/song.jpg?param=160y160");

    // 同尺寸命中缓存不增加上游次数
    let r160_b = coda_bridge::http::proxy::stream_proxy_sized(
        &client,
        tickets,
        &axum::http::HeaderMap::new(),
        Some(&url),
        None,
        None,
        Some(160),
        true,
    )
    .await;
    let b160_b = axum::body::to_bytes(r160_b.into_body(), 1024 * 1024).await.unwrap();
    assert_eq!(b160_b, b160_a);
    assert_eq!(hits.load(Ordering::Relaxed), 1);

    // 不同尺寸独立缓存并分别重写上游参数
    let r480 = coda_bridge::http::proxy::stream_proxy_sized(
        &client,
        tickets,
        &axum::http::HeaderMap::new(),
        Some(&url),
        None,
        None,
        Some(480),
        true,
    )
    .await;
    let b480 = axum::body::to_bytes(r480.into_body(), 1024 * 1024).await.unwrap();
    assert_eq!(b480, "2:/cover/song.jpg?param=480y480");
    assert_eq!(hits.load(Ordering::Relaxed), 2);

    // 若重写后的缩略图上游 404，透明回退原始 URL
    let url_404 = format!("http://p1.music.126.net:{port}/cover/404me.jpg");
    let r_fb = coda_bridge::http::proxy::stream_proxy_sized(
        &client,
        tickets,
        &axum::http::HeaderMap::new(),
        Some(&url_404),
        None,
        None,
        Some(160),
        true,
    )
    .await;
    assert_eq!(r_fb.status(), StatusCode::OK);
    let b_fb = axum::body::to_bytes(r_fb.into_body(), 1024 * 1024).await.unwrap();
    assert_eq!(b_fb, "4:/cover/404me.jpg");

    up_srv.abort();
    let _ = std::fs::remove_dir_all(&dir);
}
