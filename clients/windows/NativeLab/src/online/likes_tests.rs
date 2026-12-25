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
    assert_eq!(o.likes_count(3), 1290);
    assert_eq!(o.take_likes().unwrap().len(), 1);
    o.likes.pending = 2;
    o.source_finished(true);
    o.source_finished(false);
    assert!(o.likes.message.contains("1 个声源"));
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
        .sorted_favorites(
            FavoriteSort::AddedDesc,
            &m.shell.streams,
            &m.online.plugins,
        )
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
