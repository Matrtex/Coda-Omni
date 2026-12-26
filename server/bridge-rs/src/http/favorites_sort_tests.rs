// 跨平台「我喜欢的音乐」排序与稳定分页边界单元测试（覆盖缺失时间戳、空字段、全角/CJK 与稳定平局打破）。

use super::*;
use serde_json::json;

fn song(source: &str, id: &str, title: &str, artist: &str, liked_at: Option<u64>) -> Value {
    let mut obj = json!({
        "sourceId": source,
        "id": id,
        "title": title,
        "artists": [{ "name": artist }],
    });
    if let Some(ts) = liked_at {
        obj["likedAt"] = json!(ts);
    }
    obj
}

fn ids(list: &[Value]) -> Vec<String> {
    list.iter()
        .map(|v| format!("{}:{}", v["sourceId"].as_str().unwrap(), v["id"].as_str().unwrap()))
        .collect()
}

#[test]
fn parses_all_sort_modes_and_aliases() {
    assert_eq!(LikedSort::parse(None), None);
    assert_eq!(LikedSort::parse(Some("")), None);
    assert_eq!(LikedSort::parse(Some("addedDesc")), Some(LikedSort::AddedDesc));
    assert_eq!(LikedSort::parse(Some("addedAsc")), Some(LikedSort::AddedAsc));
    assert_eq!(LikedSort::parse(Some("titleAsc")), Some(LikedSort::TitleAsc));
    assert_eq!(LikedSort::parse(Some("artistAsc")), Some(LikedSort::ArtistAsc));
    assert_eq!(LikedSort::parse(Some("platform")), Some(LikedSort::Platform));
    assert_eq!(LikedSort::parse(Some("platformDefault")), Some(LikedSort::Platform));
    assert_eq!(LikedSort::parse(Some("unknown")), Some(LikedSort::AddedDesc));
}

#[test]
fn sorts_all_five_modes_across_platforms_and_paginates_monotonically() {
    let order = vec!["netease".to_string(), "kugou".to_string(), "qq".to_string()];
    let sample = vec![
        song("netease", "n0", "Delta", "Zoe", None),
        song("netease", "n1", "alpha", "Bob", None),
        song("netease", "n2", "Echo", "Amy", None),
        song("kugou", "k0", "Charlie", "David", None),
        song("kugou", "k1", "Bravo", "Alice", None),
        song("qq", "q0", "100种生活", "Charlie", Some(1_720_000_000_000)),
    ];

    let desc = sort_liked_songs(sample.clone(), LikedSort::AddedDesc, &order);
    assert_eq!(
        ids(&desc),
        ["qq:q0", "netease:n0", "kugou:k0", "netease:n1", "kugou:k1", "netease:n2"]
    );

    let asc = sort_liked_songs(sample.clone(), LikedSort::AddedAsc, &order);
    assert_eq!(
        ids(&asc),
        ["qq:q0", "netease:n2", "kugou:k1", "netease:n1", "kugou:k0", "netease:n0"]
    );

    let by_title = sort_liked_songs(sample.clone(), LikedSort::TitleAsc, &order);
    assert_eq!(
        ids(&by_title),
        ["qq:q0", "netease:n1", "kugou:k1", "kugou:k0", "netease:n0", "netease:n2"]
    );

    let by_artist = sort_liked_songs(sample.clone(), LikedSort::ArtistAsc, &order);
    assert_eq!(
        ids(&by_artist),
        ["kugou:k1", "netease:n2", "netease:n1", "qq:q0", "kugou:k0", "netease:n0"]
    );

    let by_platform = sort_liked_songs(sample, LikedSort::Platform, &order);
    assert_eq!(
        ids(&by_platform),
        ["netease:n0", "netease:n1", "netease:n2", "kugou:k0", "kugou:k1", "qq:q0"]
    );

    let mut combined = Vec::new();
    let mut offset = 0;
    loop {
        let (page, total, start, next_offset, has_more) = slice_sorted_page(&by_title, offset, 2);
        assert_eq!(total, by_title.len());
        assert_eq!(start, offset);
        combined.extend(page);
        if !has_more {
            assert_eq!(next_offset, total);
            break;
        }
        offset = next_offset;
    }
    assert_eq!(ids(&combined), ids(&by_title));
}

#[test]
fn handles_empty_fields_fullwidth_unicode_cjk_and_tie_breakers() {
    let order = vec!["netease".to_string(), "apple".to_string()];
    let sample = vec![
        song("apple", "a1", "\u{3000} ", "未知歌手", None),
        song("netease", "n1", "Ａlpha", "Édith", Some(1_700_000_000_000)),
        song("apple", "a2", "alpha", "Bob", Some(1_700_000_000_000)),
        song("netease", "n2", "晴天", "周杰伦", None),
        song("apple", "a3", "夜曲", "", None),
        song("netease", "n3", "夜曲", "周杰伦", None),
    ];

    // addedDesc：同时间戳按平台顺序(netease -> apple)稳定平局打破，无时间戳置后。
    let desc = sort_liked_songs(sample.clone(), LikedSort::AddedDesc, &order);
    assert_eq!(ids(&desc)[0..2], ["netease:n1", "apple:a2"]);

    // titleAsc：全角 Ａlpha 与 alpha 归一相等并按歌手(bob < édith)打破平局，空标题置最后，CJK 稳定排序。
    let by_title = sort_liked_songs(sample.clone(), LikedSort::TitleAsc, &order);
    assert_eq!(
        ids(&by_title),
        ["apple:a2", "netease:n1", "netease:n3", "apple:a3", "netease:n2", "apple:a1"]
    );

    // artistAsc：未知歌手/空歌手统一排最后（且按歌名打破平局），不串入专辑或「未」字中间。
    let by_artist = sort_liked_songs(sample, LikedSort::ArtistAsc, &order);
    assert_eq!(
        ids(&by_artist),
        ["apple:a2", "netease:n1", "netease:n3", "netease:n2", "apple:a3", "apple:a1"]
    );

    // 越界偏移返回空页且不 panic。
    let (empty, total, start, end, has_more) = slice_sorted_page(&by_artist, 999, 50);
    assert!(empty.is_empty());
    assert_eq!((total, start, end, has_more), (6, 6, 6, false));
}
