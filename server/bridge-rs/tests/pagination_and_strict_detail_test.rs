// 验证喜欢歌曲分页接口、旧插件切片回退、auth_epoch 缓存隔离及严格单源详情与分页路由。

use coda_bridge::routes::{create_router, BridgeState};
use serde_json::{json, Value};
use std::collections::HashMap;
use tokio::net::TcpListener;

#[tokio::test]
async fn paged_liked_songs_and_strict_detail_routing() {
    let dir = std::env::temp_dir().join(format!("coda-page-{}", uuid::Uuid::new_v4()));
    let state = BridgeState::new(dir.clone()).unwrap();
    let plugin = dir.join("fixture");
    std::fs::create_dir_all(&plugin).unwrap();

    let sources = ["paged", "legacy", "broken", "alt", "overlap"];
    let manifest = json!({
        "coda": 1,
        "id": "page-fixture",
        "name": "分页与严格路由测试",
        "version": "1.0.0",
        "main": "index.js",
        "sources": sources.map(|id| json!({"id": id, "name": id})),
    });
    let script = r#"
module.exports.activate = function (coda) {
  let pagedCallCount = 0;
  let legacyLikes = [
    { id: 'l1', title: 'L1' }, { id: 'l2', title: 'L2' }, { id: 'l3', title: 'L3' },
    { id: 'l4', title: 'L4' }, { id: 'l5', title: 'L5' },
  ];
  let accountTag = 'A';
  function makeSongs(prefix, count) {
    return Array.from({ length: count }, (_, i) => ({ id: prefix + '-' + i, title: prefix + ' Song ' + i }));
  }
  function makeAlbums(prefix, count) {
    return Array.from({ length: count }, (_, i) => ({ id: prefix + '-a-' + i, name: prefix + ' Album ' + i }));
  }
  coda.sources.register({
    id: 'paged',
    capabilities: {
      'library@1': {
        getLikedSongsPage(offset, limit, refresh) {
          pagedCallCount++;
          const all = makeSongs(accountTag, 6);
          const slice = all.slice(offset, offset + limit);
          return {
            items: slice.map((item) => ({ ...item, title: 'call-' + pagedCallCount + (refresh ? '-r' : '') })),
            total: all.length,
            offset,
            limit,
            nextOffset: offset + slice.length,
            hasMore: offset + slice.length < all.length,
          };
        },
        getUserPlaylists() { return []; },
      },
      'catalog@1': {
        getArtistDetail(entity) {
          if (entity.id === 'missing') return null;
          return { id: entity.id, name: entity.name, musicSize: 8, albumSize: 5, hotSongs: makeSongs('hs', 3), albums: makeAlbums('al', 2) };
        },
        getArtistSongs(entity, offset, limit) {
          const all = makeSongs('ar', 8);
          const items = all.slice(offset, offset + limit);
          return { items, total: all.length, offset, limit, nextOffset: offset + items.length, hasMore: offset + items.length < all.length };
        },
        getArtistAlbums(entity, offset, limit) {
          const all = makeAlbums('ar', 5);
          const items = all.slice(offset, offset + limit);
          return { items, total: all.length, offset, limit, nextOffset: offset + items.length, hasMore: offset + items.length < all.length };
        },
        getPlaylistTracksPage(entity, offset, limit) {
          const all = makeSongs('pl', 6);
          const items = all.slice(offset, offset + limit);
          return { id: entity.id, name: '长歌单', trackCount: all.length, total: all.length, items, nextOffset: offset + items.length, hasMore: offset + items.length < all.length };
        },
        getAlbumTracksPage(entity, offset, limit) {
          const all = makeSongs('ab', 4);
          const items = all.slice(offset, offset + limit);
          return { id: entity.id, items, total: all.length, nextOffset: offset + items.length, hasMore: offset + items.length < all.length };
        },
      },
    },
  });
  coda.sources.register({
    id: 'overlap',
    capabilities: {
      'library@1': {
        getLikedSongsPage(offset) {
          const ids = offset === 0 ? ['l1', 42] : ['42', 'last'];
          return {
            items: ids.map(id => ({ id, title: String(id) })),
            total: 4, nextOffset: offset + 2, hasMore: offset === 0,
          };
        },
      },
    },
  });
  coda.sources.register({
    id: 'legacy',
    capabilities: {
      'library@1': {
        getLikedSongs() { return legacyLikes; },
      },
      'catalog@1': {
        getArtistDetail(entity) {
          return { id: entity.id, name: entity.name, hotSongs: makeSongs('leg-s', 5), albums: makeAlbums('leg-a', 4) };
        },
      },
    },
  });
  coda.sources.register({
    id: 'broken',
    capabilities: {
      'library@1': {
        getLikedSongs() { throw new Error('boom'); },
        getUserLibrary() { throw new Error('boom'); },
      },
      'catalog@1': {
        getArtistDetail() { return null; },
      },
    },
  });
  coda.sources.register({
    id: 'alt',
    capabilities: {
      'catalog@1': {
        getArtistDetail(entity) {
          return { id: 'alt-1', sourceId: 'alt', name: entity.name || '替代歌手', hotSongs: makeSongs('alt', 1), albums: [] };
        },
      },
    },
  });
};
"#;
    std::fs::write(plugin.join("plugin.json"), manifest.to_string()).unwrap();
    std::fs::write(plugin.join("index.js"), script).unwrap();
    let record = state
        .plugin_manager
        .install_from_directory(&plugin, true)
        .await
        .unwrap();
    assert!(record.active, "{:?}", record.last_error);

    let state_ref = state.clone();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let server = tokio::spawn(async move { axum::serve(listener, create_router(state)).await.unwrap() });
    let http = reqwest::Client::builder().no_proxy().build().unwrap();

    // 1. 现代插件分页拉取喜欢的歌曲
    let p1: Value = http
        .get(format!("{base}/api/sources/paged/liked-songs?offset=0&limit=2"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(p1["total"], 6);
    assert_eq!(p1["nextOffset"], 2);
    assert_eq!(p1["hasMore"], true);
    assert_eq!(p1["items"].as_array().unwrap().len(), 2);
    assert_eq!(p1["items"][0]["sourceId"], "paged");

    let p2: Value = http
        .get(format!("{base}/api/sources/paged/liked-songs?offset=4&limit=5"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(p2["hasMore"], false);
    assert_eq!(p2["items"].as_array().unwrap().len(), 2);

    // 2. 旧插件自动切片回退
    let leg1: Value = http
        .get(format!("{base}/api/sources/legacy/liked-songs?offset=0&limit=2"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(leg1["total"], 5);
    assert_eq!(leg1["hasMore"], true);
    assert_eq!(leg1["items"][0]["id"], "l1");
    let leg2: Value = http
        .get(format!("{base}/api/sources/legacy/liked-songs?offset=2&limit=5"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(leg2["hasMore"], false);
    assert_eq!(leg2["items"].as_array().unwrap().len(), 3);

    // 3. auth_epoch 变更与 refresh=true 穿透均会刷新缓存
    let p_cached: Value = http
        .get(format!("{base}/api/sources/paged/liked-songs?offset=0&limit=2"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(p_cached["items"][0]["title"], p1["items"][0]["title"], "同会话应命中缓存");

    let p_refresh: Value = http
        .get(format!("{base}/api/sources/paged/liked-songs?offset=0&limit=2&refresh=true"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(p_refresh["items"][0]["title"], "call-3-r", "refresh=true 应透传至插件并绕过缓存");

    tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    state_ref.auth_store.save("paged", HashMap::new(), None, None);
    let p_after_login: Value = http
        .get(format!("{base}/api/sources/paged/liked-songs?offset=0&limit=2"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(p_after_login["total"], 6);
    assert_eq!(p_after_login["items"][0]["title"], "call-4", "auth_epoch 变更应使旧缓存失效");

    // 4. 上游失败返回 502
    let broken_resp = http
        .get(format!("{base}/api/sources/broken/liked-songs?offset=0&limit=10"))
        .send()
        .await
        .unwrap();
    assert_eq!(broken_resp.status().as_u16(), 502);

    // 5. POST /api/detail 严格单源：指定 broken 失败时绝不跨平台返回 alt；显式 allowCrossSourceFallback=true 才回退
    let strict_detail: Value = http
        .post(format!("{base}/api/detail"))
        .json(&json!({ "sourceId": "broken", "kind": "artist", "id": "123", "name": "周笔畅" }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert!(strict_detail["detail"].is_null(), "指定来源失败时不应跨平台返回: {strict_detail}");

    let cross_detail: Value = http
        .post(format!("{base}/api/detail"))
        .json(&json!({
            "sourceId": "broken",
            "kind": "artist",
            "id": "123",
            "name": "周笔畅",
            "allowCrossSourceFallback": true
        }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(cross_detail["detail"]["sourceId"], "alt");

    // 6. POST /api/detail/page 覆盖 playlist / artist_songs / artist_albums / album 与旧插件切片回退
    for (kind, expected_total, lim) in [
        ("playlist", 6, 2),
        ("artist_songs", 8, 3),
        ("artist_albums", 5, 2),
        ("album", 4, 2),
    ] {
        let resp: Value = http
            .post(format!("{base}/api/detail/page"))
            .json(&json!({ "sourceId": "paged", "kind": kind, "id": "x1", "name": "测试", "offset": 0, "limit": lim }))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(resp["total"], expected_total, "kind={kind}");
        assert_eq!(resp["hasMore"], true, "kind={kind}");
        assert_eq!(resp["items"].as_array().unwrap().len(), lim, "kind={kind}");
        assert_eq!(resp["items"][0]["sourceId"], "paged", "kind={kind}");
    }

    let leg_artist: Value = http
        .post(format!("{base}/api/detail/page"))
        .json(&json!({ "sourceId": "legacy", "kind": "artist_songs", "id": "1", "name": "老插件歌手", "offset": 2, "limit": 2 }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(leg_artist["total"], 5);
    assert_eq!(leg_artist["hasMore"], true);
    assert_eq!(leg_artist["items"].as_array().unwrap().len(), 2);

    // 7. 跨平台聚合排序分页 /api/favorites/liked-songs 与单源 ?sort=titleAsc / addedAsc 稳定切片。
    let sorted_single: Value = http
        .get(format!("{base}/api/sources/legacy/liked-songs?offset=0&limit=3&sort=addedAsc"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(sorted_single["sorted"], true);
    assert_eq!(sorted_single["sort"], "addedAsc");
    assert_eq!(sorted_single["total"], 5);
    assert_eq!(sorted_single["items"][0]["id"], "l5");
    assert_eq!(sorted_single["items"][1]["id"], "l4");

    let fav_p1: Value = http
        .get(format!(
            "{base}/api/favorites/liked-songs?offset=0&limit=4&sort=titleAsc&sources=paged,legacy"
        ))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(fav_p1["sorted"], true);
    assert_eq!(fav_p1["total"], 11);
    assert_eq!(fav_p1["hasMore"], true);
    assert_eq!(fav_p1["nextOffset"], 4);
    let fav_p2: Value = http
        .get(format!(
            "{base}/api/favorites/liked-songs?offset=4&limit=10&sort=titleAsc&sources=paged,legacy"
        ))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(fav_p2["hasMore"], false);
    let mut titles: Vec<String> = fav_p1["items"]
        .as_array()
        .unwrap()
        .iter()
        .chain(fav_p2["items"].as_array().unwrap().iter())
        .map(|v| v["title"].as_str().unwrap().to_lowercase())
        .collect();
    assert_eq!(titles.len(), 11);
    let mut expected = titles.clone();
    expected.sort();
    assert_eq!(titles, expected, "跨平台分页拼接结果必须严格保持全局歌名升序");
    titles.clear();

    // 单源插件页交界处的数字与字符串 ID 指向同一首歌，跨源同号仍须保留。
    for _ in 0..3 {
        let mut keys = std::collections::HashSet::new();
        let mut offset = 0;
        loop {
            let page: Value = http
                .get(format!(
                    "{base}/api/favorites/liked-songs?sources=paged,legacy,overlap,legacy&sort=platform&offset={offset}&limit=4&refresh={}",
                    offset == 0
                ))
                .send()
                .await
                .unwrap()
                .json()
                .await
                .unwrap();
            assert_eq!(page["total"], 14);
            for item in page["items"].as_array().unwrap() {
                let id = &item["id"];
                let key = id.as_str().map(str::to_owned).unwrap_or_else(|| id.to_string());
                assert!(keys.insert((item["sourceId"].as_str().unwrap().to_owned(), key)));
            }
            if page["hasMore"] == false {
                break;
            }
            let next = page["nextOffset"].as_u64().unwrap();
            assert!(next > offset && next < 14);
            offset = next;
        }
        assert_eq!(keys.len(), 14);
        for source in ["legacy", "overlap"] {
            assert!(keys.contains(&(source.to_owned(), "l1".to_owned())));
        }
    }

    server.abort();
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn same_source_album_search_fallback_recovers_cross_storefront_id() {
    let dir = std::env::temp_dir().join(format!("coda-alb-fb-{}", uuid::Uuid::new_v4()));
    let state = BridgeState::new(dir.clone()).unwrap();
    let plugin = dir.join("fixture");
    std::fs::create_dir_all(&plugin).unwrap();

    let manifest = json!({
        "coda": 1,
        "id": "album-fallback-fixture",
        "name": "同源专辑回退测试",
        "version": "1.0.0",
        "main": "index.js",
        "sources": [
            { "id": "regional", "name": "区域源" },
            { "id": "other", "name": "其他源" }
        ],
    });
    let script = r#"
module.exports.activate = function (coda) {
  coda.sources.register({
    id: 'regional',
    capabilities: {
      'search@1': {
        searchAlbums(keyword) {
          if (String(keyword).indexOf('八度空间') >= 0) {
            return {
              items: [
                { id: '1721459350', name: '八度空間', artistName: '周杰倫', trackCount: 2 },
                { id: '9999', name: 'Unrelated Album', artistName: 'Other' }
              ]
            };
          }
          return { items: [] };
        },
      },
      'catalog@1': {
        getAlbumDetail(entity) {
          if (entity.id === '536161722') return null;
          if (entity.id === '1721459350') {
            return {
              id: '1721459350',
              name: '八度空間',
              songs: [
                { id: 't1', title: '半獸人', artists: ['周杰倫'] },
                { id: 't2', title: '半島鐵盒', artists: ['周杰倫'] }
              ]
            };
          }
          return null;
        },
      },
    },
  });
  coda.sources.register({
    id: 'other',
    capabilities: {
      'catalog@1': {
        getAlbumDetail() {
          return { id: 'other-1', name: '错源专辑', songs: [{ id: 'o1', title: '不应该出现' }] };
        },
      },
    },
  });
};
"#;
    std::fs::write(plugin.join("plugin.json"), manifest.to_string()).unwrap();
    std::fs::write(plugin.join("index.js"), script).unwrap();
    let record = state
        .plugin_manager
        .install_from_directory(&plugin, true)
        .await
        .unwrap();
    assert!(record.active, "{:?}", record.last_error);

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let server =
        tokio::spawn(async move { axum::serve(listener, create_router(state)).await.unwrap() });
    let http = reqwest::Client::builder().no_proxy().build().unwrap();

    // 跨区专辑 ID 在 getAlbumDetail 返回 null 时，自动通过同一音源的 searchAlbums 找到可用版本并加载曲目，绝不跨源替代。
    let resp: Value = http
        .post(format!("{base}/api/detail/page"))
        .json(&json!({
            "sourceId": "regional",
            "kind": "album",
            "id": "536161722",
            "name": "八度空间",
            "artist": "周杰伦",
            "offset": 0,
            "limit": 50
        }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(resp["sourceId"], "regional");
    assert_eq!(resp["total"], 2);
    assert_eq!(resp["items"].as_array().unwrap().len(), 2);
    assert_eq!(resp["items"][0]["sourceId"], "regional");
    assert_eq!(resp["items"][0]["title"], "半獸人");

    server.abort();
    let _ = std::fs::remove_dir_all(&dir);
}
