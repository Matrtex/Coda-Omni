// 跨平台搜索相关性分层、平台优先级排序与防过早截断单元测试。
use super::*;
use serde_json::json;

fn plugin(id: &str, name: &str, order: i32) -> Plugin {
    Plugin {
        id: id.into(),
        package: id.into(),
        name: name.into(),
        order,
        enabled: true,
        installed: true,
        ..Default::default()
    }
}

fn song(source: &str, id: &str, title: &str, artist: &str, album: &str) -> Song {
    Song {
        source: source.into(),
        id: id.into(),
        title: title.into(),
        artist: artist.into(),
        album: album.into(),
        ..Default::default()
    }
}

fn artist(source: &str, id: &str, name: &str) -> Shelf {
    Shelf {
        source: source.into(),
        id: id.into(),
        name: name.into(),
        kind: "artist".into(),
        ..Default::default()
    }
}

fn album(source: &str, id: &str, name: &str, artist_name: &str) -> Shelf {
    Shelf {
        source: source.into(),
        id: id.into(),
        name: name.into(),
        artist: artist_name.into(),
        kind: "album".into(),
        ..Default::default()
    }
}

fn standard_platforms() -> Vec<Plugin> {
    let mut list = vec![
        plugin("bilibili", "哔哩哔哩音乐", 70),
        plugin("kugou", "酷狗音乐", 30),
        plugin("qqmusic", "QQ 音乐", 20),
        plugin("netease", "网易云音乐", 10),
        plugin("itunes", "Apple Music", 5),
        plugin("kuwo", "酷我音乐", 40),
        plugin("migu", "咪咕音乐", 35),
        plugin("qishui", "汽水音乐", 50),
    ];
    sort_plugins(&mut list);
    list
}

#[test]
fn platform_order_puts_apple_music_first_and_matches_catalog_weights() {
    let platforms = standard_platforms();
    let ids: Vec<&str> = platforms.iter().map(|p| p.id.as_str()).collect();
    assert_eq!(
        ids,
        [
            "itunes", "netease", "qqmusic", "kugou", "migu", "kuwo", "qishui", "bilibili"
        ]
    );

    // 验证 /api/plugins 解析按 manifest.order / registeredSources.order 排序而非字母序。
    let parsed = super::super::catalog::installed(
        &json!({"plugins": [
            {"id":"bilibili","mode":"enabled","format":"coda","manifest":{"name":"哔哩哔哩音乐","order":70,"version":"1.0"},"registeredSources":[{"id":"bilibili","name":"哔哩哔哩音乐","order":70}]},
            {"id":"kugou","mode":"enabled","format":"coda","manifest":{"name":"酷狗音乐","order":30,"version":"1.0"},"registeredSources":[{"id":"kugou","name":"酷狗音乐","order":30}]},
            {"id":"qqmusic","mode":"enabled","format":"coda","manifest":{"name":"QQ 音乐","order":20,"version":"1.0"},"registeredSources":[{"id":"qqmusic","name":"QQ 音乐","order":20}]},
            {"id":"netease","mode":"enabled","format":"coda","manifest":{"name":"网易云音乐","order":10,"version":"1.0"},"registeredSources":[{"id":"netease","name":"网易云音乐","order":10}]},
            {"id":"itunes","mode":"enabled","format":"coda","manifest":{"name":"Apple Music","order":5,"version":"1.0"},"registeredSources":[{"id":"itunes","name":"Apple Music","order":5}]}
        ]}),
        &json!({"sources": []}),
    )
    .unwrap();
    assert_eq!(
        parsed.iter().map(|p| p.id.as_str()).collect::<Vec<_>>(),
        ["itunes", "netease", "qqmusic", "kugou", "bilibili"]
    );

    // 验证 /api/auth/summary 返回最新权重时自动重排并刷新顺序。
    let mut o = Online::default();
    o.replace_plugins(vec![
        plugin("kugou", "酷狗音乐", 100),
        plugin("itunes", "Apple Music", 100),
    ]);
    o.replace_accounts(&json!({"platforms":[
        {"source":{"id":"kugou","pluginId":"kugou","order":30},"auth":{"loggedIn":false}},
        {"source":{"id":"itunes","pluginId":"itunes","order":5},"auth":{"loggedIn":false}}
    ]}));
    assert_eq!(
        o.plugins.iter().map(|p| p.id.as_str()).collect::<Vec<_>>(),
        ["itunes", "kugou"]
    );
}

#[test]
fn exact_match_artists_across_all_platforms_precede_partial_noise_in_priority_order() {
    let mut o = Online {
        plugins: standard_platforms(),
        keyword: "周杰伦".into(),
        ..Default::default()
    };

    // 酷狗最快到达并携带大量子串噪声；Apple Music 最晚到达。
    o.append_results(
        true,
        vec![],
        vec![
            artist("kugou", "kg-1", "周杰伦"),
            artist("kugou", "kg-2", "十分想见周杰伦"),
            artist("kugou", "kg-3", "情敌周杰伦"),
            artist("kugou", "kg-4", "黄高周杰伦"),
            artist("kugou", "kg-5", "(周杰伦) 文案馆-教…"),
            artist("kugou", "kg-6", "北正街周杰伦"),
        ],
    );
    o.append_results(
        false,
        vec![],
        vec![
            artist("qqmusic", "qq-1", "周杰伦"),
            artist("qqmusic", "qq-2", "周杰伦粉丝团"),
        ],
    );
    o.append_results(
        false,
        vec![],
        vec![
            artist("netease", "ne-1", "周杰伦"),
            artist("netease", "ne-2", "周杰伦 (Jay Chou)"),
        ],
    );
    o.append_results(false, vec![], vec![artist("itunes", "am-1", "周杰伦")]);

    let ordered: Vec<(&str, &str)> = o
        .results
        .iter()
        .filter(|s| s.kind == "artist")
        .map(|s| (s.source.as_str(), s.name.as_str()))
        .collect();
    assert_eq!(
        &ordered[..6],
        &[
            ("itunes", "周杰伦"),
            ("netease", "周杰伦"),
            ("qqmusic", "周杰伦"),
            ("kugou", "周杰伦"),
            ("netease", "周杰伦 (Jay Chou)"),
            ("qqmusic", "周杰伦粉丝团"),
        ]
    );
    assert!(ordered[6..].iter().all(|(_, name)| *name != "周杰伦"));
}

#[test]
fn late_apple_music_exact_matches_are_never_dropped_by_earlier_caps() {
    let mut o = Online {
        plugins: standard_platforms(),
        keyword: "周杰伦".into(),
        ..Default::default()
    };

    let noise_artists: Vec<Shelf> = (0..35)
        .map(|i| artist("kugou", &format!("kg-ar-{i}"), &format!("翻唱周杰伦{i}")))
        .collect();
    let noise_albums: Vec<Shelf> = (0..35)
        .map(|i| {
            album(
                "kugou",
                &format!("kg-al-{i}"),
                &format!("周杰伦翻唱精选{i}"),
                "某翻唱",
            )
        })
        .collect();
    let mut kugou_shelves = noise_artists;
    kugou_shelves.extend(noise_albums);
    o.append_results(true, vec![], kugou_shelves);

    o.append_results(
        false,
        vec![],
        vec![
            artist("itunes", "am-ar", "周杰伦"),
            album("itunes", "am-al", "叶惠美", "周杰伦"),
        ],
    );

    let top_artist = o.results.iter().find(|s| s.kind == "artist").unwrap();
    let top_album = o.results.iter().find(|s| s.kind == "album").unwrap();
    assert_eq!(
        (top_artist.source.as_str(), top_artist.name.as_str()),
        ("itunes", "周杰伦")
    );
    assert_eq!(
        (top_album.source.as_str(), top_album.name.as_str()),
        ("itunes", "叶惠美")
    );
    assert_eq!(
        o.results.iter().filter(|s| s.kind == "artist").count(),
        ARTIST_CAP
    );
    assert_eq!(
        o.results.iter().filter(|s| s.kind == "album").count(),
        ALBUM_CAP
    );
}

#[test]
fn tracks_and_albums_interleave_by_relevance_and_platform_priority() {
    let mut o = Online {
        plugins: standard_platforms(),
        keyword: "周杰伦".into(),
        ..Default::default()
    };

    // 酷狗先到 8 首单曲 + 2 张专辑，随后 QQ、网易云、Apple Music 依次到达。
    o.append_results(
        true,
        (1..=8)
            .map(|i| {
                song(
                    "kugou",
                    &format!("kg-{i}"),
                    &format!("酷狗热歌{i}"),
                    "周杰伦",
                    "合集",
                )
            })
            .chain([song("kugou", "kg-cover", "晴天", "十分想见周杰伦", "翻唱")])
            .collect(),
        vec![
            album("kugou", "kg-a1", "十一月的萧邦", "周杰伦"),
            album("kugou", "kg-a2", "依然范特西", "周杰伦"),
        ],
    );
    o.append_results(
        false,
        vec![
            song("qqmusic", "qq-1", "晴天", "周杰伦", "叶惠美"),
            song("qqmusic", "qq-2", "夜曲", "周杰伦", "十一月的萧邦"),
        ],
        vec![album("qqmusic", "qq-a1", "叶惠美", "周杰伦")],
    );
    o.append_results(
        false,
        vec![
            song("netease", "ne-1", "七里香", "周杰伦", "七里香"),
            song("netease", "ne-2", "稻香", "周杰伦", "魔杰座"),
        ],
        vec![album("netease", "ne-a1", "七里香", "周杰伦")],
    );
    o.append_results(
        false,
        vec![
            song("itunes", "am-1", "告白气球", "周杰伦", "周杰伦的床边故事"),
            song("itunes", "am-2", "青花瓷", "周杰伦", "我很忙"),
        ],
        vec![album("itunes", "am-a1", "范特西", "周杰伦")],
    );

    let top8_sources: Vec<&str> = o.songs.iter().take(8).map(|s| s.source.as_str()).collect();
    assert_eq!(
        top8_sources,
        [
            "itunes", "netease", "qqmusic", "kugou", "itunes", "netease", "qqmusic", "kugou"
        ]
    );
    assert_eq!(o.songs.last().unwrap().id, "kg-cover");

    let album_sources: Vec<&str> = o
        .results
        .iter()
        .filter(|s| s.kind == "album")
        .map(|s| s.source.as_str())
        .collect();
    assert_eq!(
        album_sources,
        ["itunes", "netease", "qqmusic", "kugou", "kugou"]
    );
}

#[test]
fn multi_word_query_dedup_and_reset_behave_deterministically() {
    let mut o = Online {
        plugins: standard_platforms(),
        keyword: "周杰伦 晴天".into(),
        ..Default::default()
    };
    o.append_results(
        true,
        vec![
            song("kugou", "1", "七里香", "周杰伦", "七里香"),
            song("kugou", "1", "七里香", "周杰伦", "七里香"),
            song("kugou", "2", "晴天", "周杰伦", "叶惠美"),
        ],
        vec![],
    );
    o.append_results(
        false,
        vec![song("itunes", "3", "晴天", "周杰伦", "叶惠美")],
        vec![],
    );
    assert_eq!(
        o.songs.iter().map(|s| s.id.as_str()).collect::<Vec<_>>(),
        ["3", "2", "1"]
    );
    o.append_results(true, vec![song("itunes", "4", "夜曲", "周杰伦", "")], vec![]);
    assert_eq!(o.songs.len(), 1);
    assert_eq!(o.songs[0].id, "4");
}

#[test]
fn user_primary_and_source_order_override_manifest_order_with_fallback() {
    let mut o = Online {
        plugins: standard_platforms(),
        keyword: "周杰伦".into(),
        ..Default::default()
    };
    o.set_source_priority("qqmusic".into(), vec!["qqmusic".into(), "kugou".into()]);
    o.append_results(
        true,
        vec![
            song("kugou", "kg-1", "晴天", "周杰伦", "叶惠美"),
            song("itunes", "am-1", "七里香", "周杰伦", "七里香"),
            song("netease", "ne-1", "稻香", "周杰伦", "魔杰座"),
            song("qqmusic", "qq-1", "夜曲", "周杰伦", "十一月的萧邦"),
        ],
        vec![],
    );
    let ordered: Vec<&str> = o.songs.iter().map(|s| s.source.as_str()).collect();
    // 用户指定主音源 qqmusic 与次序 kugou 优先，其余回落到 manifest.order（Apple Music 先于网易云）。
    assert_eq!(ordered, ["qqmusic", "kugou", "itunes", "netease"]);
}
