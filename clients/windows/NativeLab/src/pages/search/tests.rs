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

#[test]
fn subtitle_and_song_row_artist_album_hotspots_tighten_to_text_width() {
    use crate::{
        model::Action,
        pages::badges::{subtitle_link_rects, tight_text_rect},
        paint::{rect, Font, Paint},
        shell::Cmd,
    };
    use windows::{
        core::Interface,
        Win32::{
            Foundation::HMODULE,
            Graphics::{
                Direct2D::{Common::*, *},
                Direct3D::D3D_DRIVER_TYPE_WARP,
                Direct3D11::*,
                Dxgi::{Common::DXGI_FORMAT_B8G8R8A8_UNORM, IDXGIDevice},
            },
        },
    };

    let paint = unsafe {
        let mut d3d = None;
        D3D11CreateDevice(
            None,
            D3D_DRIVER_TYPE_WARP,
            HMODULE::default(),
            D3D11_CREATE_DEVICE_BGRA_SUPPORT,
            None,
            D3D11_SDK_VERSION,
            Some(&mut d3d),
            None,
            None,
        )
        .unwrap();
        let dxgi: IDXGIDevice = d3d.unwrap().cast().unwrap();
        let d2d: ID2D1Factory1 =
            D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None).unwrap();
        let dc = d2d
            .CreateDevice(&dxgi)
            .unwrap()
            .CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)
            .unwrap();
        let target = dc
            .CreateBitmap(
                D2D_SIZE_U {
                    width: 640,
                    height: 120,
                },
                None,
                0,
                &D2D1_BITMAP_PROPERTIES1 {
                    pixelFormat: D2D1_PIXEL_FORMAT {
                        format: DXGI_FORMAT_B8G8R8A8_UNORM,
                        alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                    },
                    dpiX: 96.,
                    dpiY: 96.,
                    bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET,
                    ..Default::default()
                },
            )
            .unwrap();
        dc.SetTarget(&target);
        Paint::new(&dc).unwrap()
    };

    // 1. 复现「陈奕迅 · ?」在 320px 宽单曲行：歌手与专辑热点严格收紧到各自文字宽度，右侧大片空白落回播放。
    let row = rect(40., 100., 380., 54.);
    let sub = rect(96., 128., 320., 17.);
    let seg = subtitle_link_rects(&paint, sub, 11., "陈奕迅", "?", Some(0.56));
    let artist_hit = seg.artist.expect("应生成歌手热点");
    let album_hit = seg.album.expect("应生成专辑热点");
    let sep = seg.sep.expect("应生成分隔符区间");
    assert!(artist_hit.right - artist_hit.left < 60.);
    assert!(album_hit.right - album_hit.left < 18.);
    assert!(album_hit.right < sub.left + 90.);
    assert!((sep.left - artist_hit.right).abs() < 0.01);

    let mut m = Model::new();
    m.register(row, Action::Do(Cmd::Remote(0, false)));
    m.register(artist_hit, Action::Do(Cmd::SongDetail(0, false, true)));
    m.register(album_hit, Action::Do(Cmd::SongDetail(0, false, false)));

    let cy = (sub.top + sub.bottom) * 0.5;
    assert_eq!(
        m.hit((artist_hit.left + artist_hit.right) * 0.5, cy),
        Some(Action::Do(Cmd::SongDetail(0, false, true)))
    );
    assert_eq!(
        m.hit((album_hit.left + album_hit.right) * 0.5, cy),
        Some(Action::Do(Cmd::SongDetail(0, false, false)))
    );
    assert_eq!(
        m.hit((sep.left + sep.right) * 0.5, cy),
        Some(Action::Do(Cmd::Remote(0, false))),
        "点击「·」分隔符应落回播放而非误触专辑"
    );
    for blank_x in [album_hit.right + 6., sub.left + 160., sub.right - 8.] {
        assert_eq!(
            m.hit(blank_x, cy),
            Some(Action::Do(Cmd::Remote(0, false))),
            "右侧空白区域 x={blank_x} 点击应触发播放而非歌手/专辑跳转"
        );
    }

    // 2. 无专辑名时，歌手热点也不得延伸至整行空白。
    let solo = subtitle_link_rects(&paint, sub, 11., "陈奕迅", "", Some(0.56));
    let solo_artist = solo.artist.unwrap();
    assert!(solo.album.is_none() && solo_artist.right < sub.left + 60.);

    // 3. 超长文本截断时严格不超过可用列宽。
    let long = subtitle_link_rects(
        &paint,
        rect(0., 0., 160., 17.),
        11.,
        "这是一个非常非常非常非常长的合作歌手联合署名名单",
        "这是一张非常非常非常非常长的纪念版豪华专辑名称",
        Some(0.56),
    );
    assert!(long.artist.unwrap().right <= 160. * 0.56 + 1.);
    if let Some(al) = long.album {
        assert!(al.right <= 160. + 0.01);
    }

    // 4. 独立列（如歌单/专辑/歌手详情行）单段热点紧贴文字宽度且空串不注册。
    let col = rect(200., 10., 240., 22.);
    let tight = tight_text_rect(&paint, "?", col, 12., Font::Text).unwrap();
    assert!(tight.right - tight.left < 18.);
    assert!(tight_text_rect(&paint, "   ", col, 12., Font::Text).is_none());
}

#[test]
fn library_only_search_matches_cloud_favorites_history_and_cloud_playlists() {
    use super::matching_cloud_library_playlists;
    let mut m = Model::new();
    m.mosaic.library_only = true;
    let fav = Track {
        path: PathBuf::new(),
        title: "晴天".into(),
        artist: "歌手甲".into(),
        album: "叶惠美".into(),
        duration: 240.,
    };
    let hist = Track {
        path: PathBuf::new(),
        title: "晴空物语".into(),
        artist: "歌手乙".into(),
        album: "回忆".into(),
        duration: 210.,
    };
    m.shell
        .streams
        .insert(0, crate::online::Song::restored("netease".into(), "1".into(), &fav));
    m.shell
        .streams
        .insert(1, crate::online::Song::restored("qq".into(), "2".into(), &hist));
    m.media.tracks.push(fav);
    m.media.tracks.push(hist);
    m.media.favorites.push(0);
    m.media.history.push(1);
    let mut s1 = crate::online::Shelf::default();
    s1.source = "netease".into();
    s1.kind = "playlist".into();
    s1.id = "pl-1".into();
    s1.name = "晴天收藏歌单".into();
    s1.artist = "本人".into();
    s1.account = true;
    s1.track_count = Some(12);
    m.online.shelves.push(s1);
    let mut s2 = crate::online::Shelf::default();
    s2.source = "netease".into();
    s2.kind = "playlist".into();
    s2.id = "pl-2".into();
    s2.name = "发现页推荐晴天".into();
    s2.artist = "编辑".into();
    s2.account = false;
    s2.track_count = Some(20);
    m.online.shelves.push(s2);
    assert_eq!(matching_library_tracks(&m, "晴"), vec![0, 1]);
    assert_eq!(matching_cloud_library_playlists(&m, "晴天"), vec![0]);
}
