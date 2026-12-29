// 跨平台云端喜欢列表分页合并、账号会话隔离与服务端全局排序顺序测试。
use super::*;

#[test]
fn cloud_likes_enrich_restored_favorites_without_changing_ownership() {
    let mut m = crate::model::Model::new();
    let mut song = Song {
        source: "scope".into(),
        id: "42".into(),
        title: "曲目".into(),
        ..Default::default()
    };
    m.online.songs.push(song.clone());
    let id = m.prepare_remote(0, false).unwrap();
    m.media.favorites.push(id);
    song.artist = "歌手".into();
    song.artist_id = "a".into();
    song.album = "专辑".into();
    song.album_id = "b".into();
    song.cover = "https://example.invalid/cover".into();
    song.data = serde_json::json!({"ref":42});
    m.online.likes.pages.push_back(vec![song.clone()]);
    m.update_online();
    m.online
        .likes
        .pages
        .push_back(vec![m.online.songs[0].clone()]);
    m.update_online();
    assert_eq!(m.media.favorites, [id]);
    assert!(!m.media.cloud_likes.contains(&id));
    assert_eq!(m.shell.covers[&id], song.cover);
    let restored = &m.shell.streams[&id];
    assert_eq!(restored.artist_shelf().unwrap().id, "a");
    assert_eq!(restored.album_shelf().unwrap().id, "b");
    assert_eq!(restored.request()["data"]["ref"], 42);
}

#[test]
fn account_change_and_mismatched_sources_cannot_append_likes() {
    let mut o = Online::default();
    o.plugins.push(super::super::Plugin {
        id: "scope".into(),
        logged_in: true,
        enabled: true,
        has_library: true,
        owner: "new".into(),
        epoch: "2".into(),
        ..Default::default()
    });
    let song = Song {
        source: "scope".into(),
        id: "1".into(),
        ..Default::default()
    };
    o.accept_likes("scope", "old", "1", vec![song.clone()], Some(999));
    assert_eq!(o.likes_count(2), 2);
    assert!(o.take_likes().is_none());
    o.accept_likes(
        "scope",
        "new",
        "2",
        vec![
            song,
            Song {
                source: "unrelated".into(),
                id: "2".into(),
                ..Default::default()
            },
        ],
        Some(1288),
    );
    assert_eq!(o.likes_count_for(3, 2), 1290);
    assert_eq!(o.take_likes().unwrap().len(), 1);
    o.likes.pending = 2;
    o.source_finished(true);
    o.source_finished(false);
    assert!(o.likes.message.contains("1 个声源"));
}

#[test]
fn restored_three_source_favorites_do_not_double_on_first_page_or_repeated_sync() {
    use std::io::{BufRead, BufReader, Write};
    use std::net::TcpListener;

    let mut m = crate::model::Model::new();
    let mut rows = Vec::new();
    for (source, count) in [("alpha", 695), ("beta", 508), ("gamma", 83)] {
        m.online.plugins.push(super::super::Plugin {
            id: source.into(),
            enabled: true,
            logged_in: true,
            has_library: true,
            ..Default::default()
        });
        for id in 0..count {
            let song = Song {
                source: source.into(),
                id: id.to_string(),
                title: format!("曲目 {id}"),
                ..Default::default()
            };
            // 本机恢复的在线收藏中有两首不在本次云端快照内，各平台共用部分数字 ID。
            if source != "gamma" || id < 81 {
                rows.push(serde_json::json!({"sourceId": source, "id": id, "title": song.title}));
            }
            let index = m.prepare_catalog_song(song);
            m.media.favorites.push(index);
        }
    }
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let server = std::thread::spawn(move || {
        // 首屏、切换排序后的首屏、连续三轮主动全量刷新。
        let offsets = [0, 0]
            .into_iter()
            .chain((0..3).flat_map(|_| (0..1284).step_by(50)));
        for offset in offsets {
            let (mut stream, _) = listener.accept().unwrap();
            let mut lines = BufReader::new(&stream).lines();
            let request = lines.next().unwrap().unwrap();
            assert!(
                request.starts_with(&format!("GET /api/favorites/liked-songs?offset={offset}&"))
            );
            for line in lines {
                if line.unwrap().is_empty() {
                    break;
                }
            }
            let end = (offset + 50).min(rows.len());
            let body = serde_json::json!({
                "sorted": true, "total": rows.len(), "items": &rows[offset..end],
                "nextOffset": end, "hasMore": end < rows.len()
            })
            .to_string();
            write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            )
            .unwrap();
        }
    });
    m.online
        .attach_mock_client(port, Default::default(), "a".repeat(64));
    m.online.paged = true;
    m.media.cloud_likes_total = Some(1284);
    m.update_online();
    let original = m.media.favorites.clone();
    for round in 0..5 {
        match round {
            0 => m.online.load_first_likes(),
            1 => {
                m.media.clear_cloud_favorites();
                m.online
                    .reload_likes_for_sort(FavoriteSort::PlatformDefault);
            }
            _ => m.online.sync_likes(),
        }
        super::super::tests::drain(&mut m.online);
        loop {
            m.update_online();
            let loaded = m.media.favorites.len();
            assert_eq!(m.favorites_total(), loaded);
            assert_eq!(loaded, 1286);
            if !m.online.has_pending_likes_pages() {
                break;
            }
        }
        assert!(!m.online.likes_failed());
        assert_eq!(m.online.has_more_likes(), round < 2);
        assert_eq!(m.media.favorites, original);
        assert!(m.media.cloud_likes.is_empty());
        assert_eq!(m.media.cloud_likes_total, Some(1284));
    }
    server.join().unwrap();
}

#[test]
fn legacy_source_pages_count_unique_ids_and_local_files_after_drain() {
    let mut m = crate::model::Model::new();
    m.media.tracks.push(crate::media::Track {
        path: "local.flac".into(),
        title: "本机".into(),
        artist: String::new(),
        album: String::new(),
        duration: 1.,
    });
    m.media.favorites.push(0);
    let song = |source: &str, id: &str| Song {
        source: source.into(),
        id: id.into(),
        title: id.into(),
        ..Default::default()
    };
    for source in ["a", "b", "c"] {
        m.online.plugins.push(super::super::Plugin {
            id: source.into(),
            enabled: true,
            logged_in: true,
            has_library: true,
            ..Default::default()
        });
        let restored = m.prepare_catalog_song(song(source, "2"));
        m.media.favorites.push(restored);
    }
    for _ in 0..3 {
        m.online.likes = Likes {
            pending: 3,
            ..Default::default()
        };
        for source in ["a", "b", "c"] {
            m.online
                .accept_likes(source, "", "", vec![song(source, "1")], Some(2));
        }
        m.update_online();
        assert_eq!(m.favorites_total(), 7);
        for source in ["a", "b", "c"] {
            m.online.accept_likes(
                source,
                "",
                "",
                vec![song(source, "1"), song(source, "2")],
                Some(3),
            );
            m.online.source_finished(false);
        }
        m.update_online();
        assert_eq!(m.media.cloud_likes_total, Some(6));
        assert_eq!(m.favorites_total(), 7);
        assert_eq!(m.media.favorites.len(), 7);
        assert_eq!(m.online.likes.message, "已同步 6 首");
    }
}

#[test]
fn cross_platform_accept_likes_stamps_ranks_and_interleaves_without_burying() {
    let mut m = crate::model::Model::new();
    for id in ["alpha", "beta"] {
        m.online.plugins.push(super::super::Plugin {
            id: id.into(),
            name: id.into(),
            enabled: true,
            logged_in: true,
            has_library: true,
            owner: "u".into(),
            epoch: "1".into(),
            ..Default::default()
        });
    }
    let make = |source: &str, id: &str, liked_at: Option<u64>| Song {
        source: source.into(),
        id: id.into(),
        title: format!("{source}-{id}"),
        liked_at,
        ..Default::default()
    };
    m.online.accept_likes(
        "alpha",
        "u",
        "1",
        vec![
            make("alpha", "a0", None),
            make("alpha", "a1", None),
            make("alpha", "a2", None),
        ],
        Some(3),
    );
    m.online.accept_likes(
        "beta",
        "u",
        "1",
        vec![make("beta", "b0", None), make("beta", "b1", None)],
        Some(2),
    );
    while m.update_online() {}
    let ordered: Vec<&str> = m
        .media
        .sorted_favorites(FavoriteSort::AddedDesc, &m.shell.streams, &m.online.plugins)
        .into_iter()
        .map(|i| m.media.tracks[i].title.as_str())
        .collect();
    assert_eq!(
        ordered,
        ["alpha-a0", "beta-b0", "alpha-a1", "beta-b1", "alpha-a2"]
    );
}

#[test]
fn unified_server_sorted_pages_preserve_global_order_and_totals() {
    let mut m = crate::model::Model::new();
    for id in ["netease", "kugou"] {
        m.online.plugins.push(super::super::Plugin {
            id: id.into(),
            name: id.into(),
            enabled: true,
            logged_in: true,
            has_library: true,
            owner: "u".into(),
            epoch: "1".into(),
            ..Default::default()
        });
    }
    let sessions = vec![
        ("netease".into(), "u".into(), "1".into()),
        ("kugou".into(), "u".into(), "1".into()),
    ];
    m.online.likes.sort = FavoriteSort::TitleAsc;
    m.online.accept_unified_likes(
        &sessions,
        FavoriteSort::TitleAsc,
        vec![
            Song {
                source: "kugou".into(),
                id: "1".into(),
                title: "100种生活".into(),
                ..Default::default()
            },
            Song {
                source: "netease".into(),
                id: "2".into(),
                title: "Alpha".into(),
                ..Default::default()
            },
        ],
        0,
        4,
        0,
    );
    assert!(m.online.likes.server_sorted);
    assert_eq!(m.online.likes_count(2), 4);
    while m.update_online() {}
    assert_eq!(m.media.favorites.len(), 2);
}

#[test]
fn cold_start_sidebar_favorites_count_uses_persisted_and_probed_cloud_total() {
    let mut m = crate::model::Model::new();
    // 1. 模拟冷启动从 session.json 恢复 1 首本地红心与上次持久化的 1200 云端总数。
    m.media.tracks.push(crate::media::Track {
        path: "C:\\music\\local.flac".into(),
        title: "本地曲目".into(),
        artist: "本地歌手".into(),
        album: "本地专辑".into(),
        duration: 210.0,
    });
    m.media.favorites.push(0);
    m.media.cloud_likes_total = Some(1200);
    m.update_online();

    assert_eq!(
        m.online
            .likes_count_for(m.media.favorites.len(), m.media.local_favorites_count()),
        1201,
        "冷启动应立刻展示持久化云端总数+本地收藏（1201），而非误显为 1"
    );

    // 2. 登录两个平台后，轻量 probe 回调以真实云端总数覆盖持久化估计，并同步回 Media 以便落盘。
    for id in ["netease", "qqmusic"] {
        m.online.plugins.push(super::super::Plugin {
            id: id.into(),
            name: id.into(),
            enabled: true,
            logged_in: true,
            has_library: true,
            owner: "u1".into(),
            epoch: "e1".into(),
            ..Default::default()
        });
    }
    let sessions = vec![
        ("netease".into(), "u1".into(), "e1".into()),
        ("qqmusic".into(), "u1".into(), "e1".into()),
    ];
    // 过期会话的探测回调必须被忽略。
    m.online
        .accept_likes_summary(&[("netease".into(), "stale".into(), "e0".into())], 9999);
    assert_eq!(
        m.online
            .likes_count_for(m.media.favorites.len(), m.media.local_favorites_count()),
        1201
    );

    m.online.accept_likes_summary(&sessions, 1205);
    m.update_online();
    assert_eq!(m.media.cloud_likes_total, Some(1205));
    assert_eq!(
        m.online
            .likes_count_for(m.media.favorites.len(), m.media.local_favorites_count()),
        1206
    );

    // 3. 若用户退出全部支持资料库的平台，probe_likes_total 必须清空陈旧云端总数，仅保留真实本地收藏（0 时隐藏）。
    for p in &mut m.online.plugins {
        p.logged_in = false;
    }
    m.online.probe_likes_total();
    m.update_online();
    assert_eq!(m.media.cloud_likes_total, None);
    assert_eq!(
        m.online
            .likes_count_for(m.media.favorites.len(), m.media.local_favorites_count()),
        1
    );

    m.media.favorites.clear();
    assert_eq!(
        m.online
            .likes_count_for(m.media.favorites.len(), m.media.local_favorites_count()),
        0
    );
}
