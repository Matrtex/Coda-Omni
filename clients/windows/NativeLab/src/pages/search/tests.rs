// 搜索工作区与折叠展开逻辑单元测试，校验资料库隔离、缓存复用与状态摘要。
use super::{
    is_empty_search_query, matching_library_tracks, search_banner_state, search_status_summary,
    visible_song_count, SearchBanner,
};
use crate::{
    media::Track,
    model::Model,
    pages::search_sections::{visible_album_count, visible_artist_count},
};
use std::path::PathBuf;

#[test]
fn collapsed_and_expanded_counts_match_wpf_grid_budgets() {
    assert_eq!(visible_song_count(30, 3, false), 12);
    assert_eq!(visible_song_count(30, 3, true), 30);
    assert_eq!(visible_song_count(7, 4, false), 7);
    assert_eq!(visible_artist_count(20, 7, false), 7);
    assert_eq!(visible_artist_count(20, 7, true), 20);
    assert_eq!(visible_album_count(24, 5, false), 10);
    assert_eq!(visible_album_count(24, 5, true), 24);
}

#[test]
fn switching_scope_never_labels_cached_streams_as_local() {
    let mut m = Model::new();
    for i in 0..3 {
        let track = Track {
            path: if i == 0 {
                PathBuf::from("C:/fixture.wav")
            } else {
                PathBuf::new()
            },
            title: format!("曲目{i}"),
            artist: String::new(),
            album: String::new(),
            duration: 0.,
        };
        if i > 0 {
            m.shell.streams.insert(
                i,
                crate::online::Song::restored("alpha".into(), i.to_string(), &track),
            );
        }
        m.media.tracks.push(track);
    }
    m.media.favorites.push(1);
    assert!(m.update_search_hits("曲目"));
    assert_eq!(m.shell.selection, [0]);
    m.online.selected = "beta".into();
    assert!(m.update_search_hits("曲目"));
    assert!(m.shell.selection.is_empty());
    m.mosaic.library_only = true;
    assert!(m.update_search_hits("曲目"));
    assert_eq!(m.shell.selection, [1, 0]);
    m.mosaic.library_only = false;
    assert!(m.update_search_hits("曲目"));
    assert!(m.shell.selection.is_empty());
}

#[test]
fn large_search_reuses_hits_until_data_or_query_changes() {
    let mut m = Model::new();
    for i in 0..10_000 {
        m.media.tracks.push(Track {
            path: PathBuf::from("C:/fixture.wav"),
            title: format!("曲目{i}"),
            artist: String::new(),
            album: String::new(),
            duration: 0.,
        });
    }
    assert!(m.update_search_hits("曲目"));
    assert_eq!(m.shell.selection.len(), 10_000);
    for _ in 0..144 {
        assert!(!m.update_search_hits("曲目"));
    }
    m.media.revision += 1;
    assert!(m.update_search_hits("曲目"));
    assert!(m.update_search_hits("曲目9999"));
    assert_eq!(m.shell.selection, [9999]);
}

#[test]
fn empty_search_never_dumps_local_library() {
    let mut m = Model::new();
    m.media.tracks.push(Track {
        path: PathBuf::from("C:/music/a.flac"),
        title: "晴天".into(),
        artist: "歌手甲".into(),
        album: "叶惠美".into(),
        duration: 240.,
    });
    assert!(is_empty_search_query(""));
    assert!(is_empty_search_query("   \t"));
    assert!(matching_library_tracks(&m, "").is_empty());
    assert!(matching_library_tracks(&m, "   ").is_empty());
    assert_eq!(matching_library_tracks(&m, "晴天"), vec![0]);
    assert_eq!(matching_library_tracks(&m, "叶惠美"), vec![0]);
    assert!(matching_library_tracks(&m, "不存在").is_empty());
}

#[test]
fn streaming_and_library_banner_states_and_summaries_align() {
    assert_eq!(
        search_banner_state(true, false, false),
        SearchBanner::FullLoading
    );
    assert_eq!(
        search_banner_state(true, false, true),
        SearchBanner::StreamingAppend
    );
    assert_eq!(
        search_banner_state(false, false, false),
        SearchBanner::EmptyResults
    );
    assert_eq!(search_banner_state(false, false, true), SearchBanner::None);
    assert_eq!(
        search_banner_state(true, true, false),
        SearchBanner::EmptyResults
    );

    let mut m = Model::new();
    m.shell.busy = true;
    assert_eq!(
        search_status_summary(&m, "夜曲", 5, 1, 2, 0, 0),
        "跨平台聚合 · 已加载 5 首单曲，持续补全中…"
    );
    m.shell.busy = false;
    assert_eq!(
        search_status_summary(&m, "夜曲", 5, 1, 2, 0, 0),
        "跨平台聚合 · 5 首单曲 · 1 位歌手 · 2 张专辑"
    );
    m.mosaic.library_only = true;
    assert_eq!(
        search_status_summary(&m, "夜曲", 5, 1, 2, 3, 1),
        "你的资料库 · 3 首曲目 · 1 个歌单"
    );
}
