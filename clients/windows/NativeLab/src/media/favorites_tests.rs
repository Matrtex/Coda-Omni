// 喜欢列表时间戳解析、跨平台排序与偏好/会话持久化的单元测试。

use super::{parse_liked_at, FavoriteMeta, FavoriteSort, Media, Track};
use crate::model::{Model, Page};
use crate::online::{Plugin, Song};
use crate::shell::{Cmd, Prefs};
use serde_json::json;
use std::collections::HashMap;
use std::path::PathBuf;

fn add_stream(
    media: &mut Media,
    streams: &mut HashMap<usize, Song>,
    source: &str,
    id: &str,
    title: &str,
    artist: &str,
) -> usize {
    let key = format!("{}:{source}:{id}", source.len());
    let i = media.prepare_stream(
        &key,
        Track {
            path: PathBuf::new(),
            title: title.into(),
            artist: artist.into(),
            album: "专辑".into(),
            duration: 180.,
        },
    );
    let mut song = Song::default();
    song.source = source.into();
    song.id = id.into();
    song.title = title.into();
    song.artist = artist.into();
    song.album = "专辑".into();
    song.duration = 180.;
    streams.insert(i, song);
    i
}

fn plugin(id: &str) -> Plugin {
    let mut p = Plugin::default();
    p.id = id.into();
    p.name = id.into();
    p.enabled = true;
    p.logged_in = true;
    p
}

#[test]
fn parses_liked_timestamps_from_multiple_formats_and_rejects_invalid_values() {
    assert_eq!(
        parse_liked_at(&json!({"likedAt": 1_715_000_123_456_u64})),
        Some(1_715_000_123_456)
    );
    assert_eq!(
        parse_liked_at(&json!({"addtime": 1_715_000_123_u64})),
        Some(1_715_000_123_000)
    );
    assert_eq!(
        parse_liked_at(&json!({"data": {"added_at": "1715000456"}})),
        Some(1_715_000_456_000)
    );
    assert_eq!(
        parse_liked_at(&json!({"dateAdded": "2024-05-01T00:00:00Z"})),
        Some(1_714_521_600_000)
    );
    assert_eq!(
        parse_liked_at(&json!({"dateAdded": "2024-05-01T08:00:00+08:00"})),
        Some(1_714_521_600_000)
    );
    assert_eq!(
        parse_liked_at(&json!({"at": 0, "addtime": 12, "publishTime": 1_715_000_123_456_u64})),
        None
    );
    // 非 ASCII 四字节时区后缀、非法日历日期与超长小数秒必须安全返回 None 而非 panic。
    for bad in [
        "2024-05-01T08:00:00+😀",
        "2024-05-01T08:00:00+一a",
        "2024-05-01T08:00:00-😀",
        "2023-02-29T00:00:00Z",
        "2024-04-31T00:00:00Z",
        "2024-05-01T08:00:00.Z",
        "2024-05-01T08:00:00.1234567890Z",
    ] {
        assert_eq!(parse_liked_at(&json!({"dateAdded": bad})), None, "bad={bad}");
    }
    assert_eq!(
        parse_liked_at(&json!({"dateAdded": "2024-05-01T08:00:00+0800"})),
        Some(1_714_521_600_000)
    );
    assert_eq!(
        parse_liked_at(&json!({"dateAdded": "2024-02-29T00:00:00.5Z"})),
        Some(1_709_164_800_500)
    );
    // 1973-2001 的 12 位毫秒时间戳必须原样保留，不得被乘以 1000。
    assert_eq!(
        parse_liked_at(&json!({"likedAt": 946_684_800_000_u64})),
        Some(946_684_800_000)
    );
    assert_eq!(
        parse_liked_at(&json!({"likedAt": 100_000_000_000_u64})),
        Some(100_000_000_000)
    );
    assert_eq!(
        parse_liked_at(&json!({"addtime": 946_684_800_u64})),
        Some(946_684_800_000)
    );
    assert_eq!(parse_liked_at(&json!({"likedAt": 50_000_000_000_u64})), None);
}

#[test]
fn unknown_favorite_sort_variant_falls_back_without_wiping_prefs() {
    let direct: FavoriteSort = serde_json::from_str(r#""futureSortMode""#).unwrap();
    assert_eq!(direct, FavoriteSort::AddedDesc);
    let prefs: Prefs = serde_json::from_str(
        r#"{"dark":false,"source":"alpha","favorites_sort":"futureSortMode","eco_glass":true}"#,
    )
    .unwrap();
    assert!(!prefs.dark);
    assert_eq!(prefs.source, "alpha");
    assert!(prefs.eco_glass);
    assert_eq!(prefs.favorites_sort, FavoriteSort::AddedDesc);
    let null_sort: Prefs =
        serde_json::from_str(r#"{"dark":false,"favorites_sort":null}"#).unwrap();
    assert!(!null_sort.dark);
    assert_eq!(null_sort.favorites_sort, FavoriteSort::AddedDesc);
}

#[test]
fn sorts_exact_timestamps_across_platforms_in_desc_and_asc_order() {
    let mut media = Media::default();
    let mut streams = HashMap::new();
    let plugins = vec![plugin("alpha"), plugin("beta")];

    let a1 = add_stream(&mut media, &mut streams, "alpha", "1", "Alpha Old", "Zoe");
    let a2 = add_stream(&mut media, &mut streams, "alpha", "2", "Alpha New", "Amy");
    let b1 = add_stream(&mut media, &mut streams, "beta", "1", "Beta Mid", "Bob");

    media.favorites = vec![a1, a2, b1];
    media.cloud_likes.extend([a1, a2, b1]);
    media.record_favorite_meta(a1, Some(1_700_000_000_000), Some(1), true);
    media.record_favorite_meta(a2, Some(1_720_000_000_000), Some(0), true);
    media.record_favorite_meta(b1, Some(1_710_000_000_000), Some(0), true);

    assert_eq!(
        media.sorted_favorites(FavoriteSort::AddedDesc, &streams, &plugins),
        vec![a2, b1, a1]
    );
    assert_eq!(
        media.sorted_favorites(FavoriteSort::AddedAsc, &streams, &plugins),
        vec![a1, b1, a2]
    );
    assert_eq!(media.favorites_timestamp_stats(), (3, 3));
}

#[test]
fn untimestamped_cloud_likes_interleave_by_platform_rank_without_burying_second_source() {
    let mut media = Media::default();
    let mut streams = HashMap::new();
    let plugins = vec![plugin("alpha"), plugin("beta")];

    // 模拟 alpha 先完整入队 4 首，beta 后入队 2 首，且平台均未返回精确时间戳。
    let a0 = add_stream(&mut media, &mut streams, "alpha", "0", "A0", "S1");
    let a1 = add_stream(&mut media, &mut streams, "alpha", "1", "A1", "S2");
    let a2 = add_stream(&mut media, &mut streams, "alpha", "2", "A2", "S3");
    let a3 = add_stream(&mut media, &mut streams, "alpha", "3", "A3", "S4");
    let b0 = add_stream(&mut media, &mut streams, "beta", "0", "B0", "S5");
    let b1 = add_stream(&mut media, &mut streams, "beta", "1", "B1", "S6");

    for (idx, rank) in [(a0, 0), (a1, 1), (a2, 2), (a3, 3)] {
        media.favorites.push(idx);
        media.cloud_likes.insert(idx);
        media.record_favorite_meta(idx, None, Some(rank), true);
    }
    for (idx, rank) in [(b0, 0), (b1, 1)] {
        media.favorites.push(idx);
        media.cloud_likes.insert(idx);
        media.record_favorite_meta(idx, None, Some(rank), true);
    }

    // 最新添加（新→旧）：alpha #0 与 beta #0 并列最前，不再把 beta 埋在 alpha 全部曲目之后。
    assert_eq!(
        media.sorted_favorites(FavoriteSort::AddedDesc, &streams, &plugins),
        vec![a0, b0, a1, b1, a2, a3]
    );
    // 最早添加（旧→新）：每个平台最老的曲目交错排在最前。
    assert_eq!(
        media.sorted_favorites(FavoriteSort::AddedAsc, &streams, &plugins),
        vec![a3, b1, a2, b0, a1, a0]
    );
    // 按平台：保持各平台分组及平台内部顺序。
    assert_eq!(
        media.sorted_favorites(FavoriteSort::PlatformDefault, &streams, &plugins),
        vec![a0, a1, a2, a3, b0, b1]
    );
    assert_eq!(media.favorites_timestamp_stats(), (0, 6));
}

#[test]
fn mixed_timestamps_place_exact_times_first_and_title_artist_modes_sort_deterministically() {
    let mut media = Media::default();
    let mut streams = HashMap::new();
    let plugins = vec![plugin("alpha"), plugin("beta")];

    let local = media.tracks.len();
    media.tracks.push(Track {
        path: PathBuf::from(r"C:\music\local.flac"),
        title: "delta".into(),
        artist: "Charlie".into(),
        album: "Local".into(),
        duration: 200.,
    });
    let a = add_stream(&mut media, &mut streams, "alpha", "1", "Bravo", "alice");
    let b = add_stream(&mut media, &mut streams, "beta", "1", "alpha", "Bob");

    media.favorites = vec![a, b, local];
    media.cloud_likes.extend([a, b]);
    media.favorite_meta.insert(
        local,
        FavoriteMeta {
            liked_at: Some(1_730_000_000_000),
            source_rank: None,
        },
    );
    media.record_favorite_meta(a, None, Some(0), true);
    media.record_favorite_meta(b, None, Some(0), true);

    assert_eq!(
        media.sorted_favorites(FavoriteSort::AddedDesc, &streams, &plugins),
        vec![local, a, b]
    );
    assert_eq!(
        media.sorted_favorites(FavoriteSort::TitleAsc, &streams, &plugins),
        vec![b, a, local]
    );
    assert_eq!(
        media.sorted_favorites(FavoriteSort::ArtistAsc, &streams, &plugins),
        vec![a, b, local]
    );
    assert_eq!(
        media.sorted_favorites(FavoriteSort::PlatformDefault, &streams, &plugins),
        vec![local, a, b]
    );
}

#[test]
fn prefs_and_toggle_favorite_persist_sort_mode_and_local_timestamps() {
    let old_prefs: Prefs = serde_json::from_str("{}").unwrap();
    assert_eq!(old_prefs.favorites_sort, FavoriteSort::AddedDesc);

    let saved = serde_json::to_string(&Prefs {
        favorites_sort: FavoriteSort::ArtistAsc,
        ..Default::default()
    })
    .unwrap();
    let restored: Prefs = serde_json::from_str(&saved).unwrap();
    assert_eq!(restored.favorites_sort, FavoriteSort::ArtistAsc);

    let mut m = Model::new();
    m.media.tracks.push(Track {
        path: PathBuf::from(r"C:\music\one.mp3"),
        title: "One".into(),
        artist: "Artist".into(),
        album: "Album".into(),
        duration: 120.,
    });
    m.media.toggle_favorite(0);
    assert!(m
        .media
        .favorite_meta
        .get(&0)
        .and_then(|meta| meta.liked_at)
        .is_some_and(|ts| ts > 1_000_000_000_000));
    m.page = Page::Favorites;
    m.scroll = 120.;
    m.target = 120.;
    m.command(Cmd::FavoritesSort(FavoriteSort::TitleAsc));
    assert_eq!(m.shell.prefs.favorites_sort, FavoriteSort::TitleAsc);
    assert_eq!(m.scroll, 0.);
    m.media.toggle_favorite(0);
    assert!(!m.media.favorite_meta.contains_key(&0));
}

#[test]
fn session_round_trip_preserves_local_favorite_timestamps() {
    use super::profile::Session;
    let dir = std::env::temp_dir().join(format!(
        "coda-fav-session-{}-{}",
        std::process::id(),
        super::favorites::now_ms()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let mut session = Session::default();
    session.favorites.push("track-a".into());
    session.favorites.push("track-b".into());
    session
        .favorite_times
        .insert("track-a".into(), 1_720_000_000_000);
    session
        .favorite_times
        .insert("track-b".into(), 1_710_000_000_000);
    session.write(&dir).unwrap();
    let loaded = Session::read(&dir).unwrap();
    assert_eq!(
        loaded.favorite_times.get("track-a"),
        Some(&1_720_000_000_000)
    );
    assert_eq!(
        loaded.favorite_times.get("track-b"),
        Some(&1_710_000_000_000)
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn sync_favorites_queue_aligns_order_while_preserving_current_and_play_next() {
    let mut media = Media::default();
    let mut streams = HashMap::new();
    let a = add_stream(&mut media, &mut streams, "netease", "1", "Alpha", "A");
    let b = add_stream(&mut media, &mut streams, "kugou", "2", "Bravo", "B");
    let c = add_stream(&mut media, &mut streams, "netease", "3", "Charlie", "C");
    let d = add_stream(&mut media, &mut streams, "kugou", "4", "Delta", "D");

    media.play_list(&[c, a], c);
    media.play_next(d);
    assert_eq!(media.current, c);
    // 队列对齐到全局排序 [a, b, c, d]，但仍保留当前曲目 c 与其后的手动插播 d。
    media.sync_favorites_queue(&[a, b, c, d]);
    assert_eq!(media.current, c);
    let pos_c = media.queue.iter().position(|&id| id == c).unwrap();
    assert_eq!(media.queue[pos_c + 1], d);
    assert_eq!(media.queue, vec![a, b, c, d]);
}

#[test]
fn clear_cloud_favorites_preserves_local_owned_items() {
    let mut media = Media::default();
    let mut streams = HashMap::new();
    let local = media.tracks.len();
    media.tracks.push(Track {
        path: PathBuf::from(r"C:\music\local.flac"),
        title: "Local".into(),
        artist: "Me".into(),
        album: "Album".into(),
        duration: 180.,
    });
    let cloud = add_stream(&mut media, &mut streams, "netease", "9", "Cloud", "Singer");
    media.toggle_favorite(local);
    media.favorites.push(cloud);
    media.cloud_likes.insert(cloud);
    media.record_favorite_meta(cloud, None, Some(0), true);

    media.clear_cloud_favorites();
    assert_eq!(media.favorites, vec![local]);
    assert!(media.cloud_likes.is_empty());
    assert!(media.favorite_meta.contains_key(&local));
    assert!(!media.favorite_meta.contains_key(&cloud));
}
