// 验证专辑墙变换、明暗主题色板同步、热搜焦点显隐规则与流式追加去重。
use super::*;
use crate::{model::Page, shell::Edit};

#[test]
fn offset_keeps_named_record_and_resets_on_shuffle() {
    let mut m = Model::fixture();
    m.click(Action::Wall);
    m.prepare_wall();
    assert_eq!(m.mosaic.pool.len(), 6);
    m.tick(0.02);
    assert_ne!(m.wall, (0., 0.));
    m.click(Action::Wall);
    assert_eq!(m.wall, (0., 0.));
    assert_eq!(m.mosaic.seed, 1);
    m.click(Action::LibraryScope(true));
    m.prepare_wall();
    assert!(m.mosaic.library_only);
    assert_eq!(m.mosaic.count, 6);
}

#[test]
fn discovering_records_preserves_visible_cells_and_deduplicates_urls() {
    use crate::online::Shelf;
    let mut m = Model::new();
    m.click(Action::Wall);
    let album = |i: usize| {
        let mut a = Shelf::default();
        a.kind = "album".into();
        a.name = format!("第{i}张");
        a.source = "test".into();
        a.artist = "艺术家".into();
        a.id = i.to_string();
        a.cover = format!("https://example.test/{i}.png");
        a
    };
    m.online.shelves = (0..70).map(album).collect();
    m.prepare_wall();
    assert_eq!(m.mosaic.count, 64);
    let first = m.mosaic.pool[0].title.clone();
    m.mosaic.assigned.insert((0, 0), 0);
    m.online.discovery.push(album(72));
    let mut duplicate = album(71);
    duplicate.cover = "https://example.test/72.png?size=800".into();
    m.online.discovery.push(duplicate);
    m.prepare_wall();
    assert_eq!(m.mosaic.pool.len(), 71);
    assert_eq!(m.mosaic.assigned[&(0, 0)], 0);
    assert_eq!(m.mosaic.pool[0].title, first);
    m.mosaic.assigned.insert((1, 1), 1);
    let next = m.mosaic.pool[1].title.clone();
    m.online.shelves.retain(|item| item.name != first);
    m.prepare_wall();
    assert!(!m.mosaic.assigned.contains_key(&(0, 0)));
    assert_eq!(m.mosaic.pool[m.mosaic.assigned[&(1, 1)]].title, next);
    m.click(Action::LibraryScope(true));
    m.prepare_wall();
    assert!(m.mosaic.pool.is_empty());
    assert!(m.mosaic.assigned.is_empty());
}

#[test]
fn search_hub_palette_switches_synchronously_between_light_and_dark() {
    let light = SearchHubPalette::for_theme(true);
    let dark = SearchHubPalette::for_theme(false);
    assert_eq!(light.fade_rgb, 0xfafafb);
    assert_eq!(dark.fade_rgb, 0x0b0b0d);
    assert_eq!(light.input_bg.0, 0xffffff);
    assert_eq!(dark.input_bg.0, 0x121318);
    assert!(light.input_edge.is_none());
    assert!(dark.input_edge.is_some());
    assert_eq!(light.focus_ring.0, 0x0a84ff);
    assert_eq!(dark.focus_ring.0, 0x2f7cf6);
    assert!((light.focus_thickness - 1.65).abs() < 0.001);
    assert_eq!(light.scope_bg.0, 0xeef0f5);
    assert_eq!(dark.scope_bg.0, 0x121318);
    assert_eq!(light.scope_selected, (0xffffff, 1.));
    assert_ne!(light.tile_matte, dark.tile_matte);
    assert_ne!(light.tile_seam.0, dark.tile_seam.0);
}

#[test]
fn hot_words_visibility_matches_pr40_focus_rules() {
    assert!(!should_show_hot_words(false, true, false, false, 5));
    assert!(should_show_hot_words(true, true, false, false, 5));
    assert!(!should_show_hot_words(true, false, false, false, 5));
    assert!(!should_show_hot_words(true, true, true, false, 5));
    assert!(!should_show_hot_words(true, true, false, true, 5));
    assert!(!should_show_hot_words(true, true, false, false, 0));

    assert_eq!(hot_edge_fade(0., 0.), EdgeFade::None);
    assert_eq!(hot_edge_fade(0., 120.), EdgeFade::Right);
    assert_eq!(hot_edge_fade(40., 120.), EdgeFade::Both);
    assert_eq!(hot_edge_fade(119., 120.), EdgeFade::Left);
}

#[test]
fn responsive_search_bar_and_clear_hub_behavior() {
    let wide_pill = search_pill_rect(1360.);
    let wide_scope = scope_rect(1360., wide_pill);
    assert_eq!(wide_scope.top, 43.);
    assert!(wide_scope.left >= wide_pill.right + 8.);

    let narrow_pill = search_pill_rect(820.);
    let narrow_scope = scope_rect(820., narrow_pill);
    assert!(narrow_pill.left == 276.);
    assert!(narrow_scope.top == 43. || narrow_scope.top == 88.);

    let input = search_input_rect(1360.);
    let clear = clear_button_rect(wide_pill);
    assert!(input.left > wide_pill.left);
    assert!(input.right <= clear.left);

    let mut m = Model::new();
    m.online.hot_words = vec!["爵士".into(), "摇滚".into()];
    assert!(m.apply_hot_word(0));
    assert_eq!(m.page, Page::Search);
    assert_eq!(m.shell.query, "爵士");

    m.clear_search_hub();
    assert_eq!(m.page, Page::Wall);
    assert!(m.shell.query.is_empty());
    assert!(m.shell.selection.is_empty());
    assert!(m.online.songs.is_empty());
    assert!(m.mosaic.is_input_empty(&m.shell.query));
    m.mosaic.set_draft_empty(Some(false));
    assert!(!m.mosaic.is_input_empty(""));
    m.mosaic.set_draft_empty(None);
    assert!(m.mosaic.is_input_empty("  "));
    assert!(!m.apply_hot_word(9));
    m.submit(Edit::Search, "晴天");
    assert_eq!(m.shell.query, "晴天");
}

#[test]
fn wall_deduplicates_cross_source_albums_and_avoids_same_screen_repeats() {
    use crate::online::Shelf;
    let mut m = Model::new();
    m.click(Action::Wall);
    let make = |source: &str, id: &str, name: &str, artist: &str, cover: &str| {
        let mut s = Shelf::default();
        s.kind = "album".into();
        s.source = source.into();
        s.id = id.into();
        s.name = name.into();
        s.artist = artist.into();
        s.cover = cover.into();
        s
    };
    // 不同平台返回同名同歌手专辑以及代理包装封面，均应合并去重为单张唱片。
    m.online.shelves.push(make(
        "netease",
        "1",
        "七里香",
        "周杰伦",
        "https://cdn-a.example.test/qilixiang.jpg",
    ));
    m.online.shelves.push(make(
        "qqmusic",
        "99",
        "七里香 ",
        "周杰伦",
        "https://cdn-b.example.test/other-hash.jpg",
    ));
    m.online.shelves.push(make(
        "kugou",
        "2",
        "唯一代理测试",
        "歌手甲",
        "/api/proxy/image?url=https%3A%2F%2Fcdn-a.example.test%2Fqilixiang.jpg&size=300",
    ));
    for i in 0..63 {
        m.online.shelves.push(make(
            "netease",
            &format!("u-{i}"),
            &format!("专辑{i}"),
            &format!("歌手{i}"),
            &format!("https://cdn.example.test/{i}.jpg"),
        ));
    }
    m.prepare_wall();
    assert_eq!(m.mosaic.pool.len(), 64);
    assert_eq!(m.mosaic.count, 64);

    // 验证 1300×840 工作区视口（1060×840）内可见格点严格零重复。
    let (vis_cols, vis_rows) = (9usize, 7usize);
    let lattice = Lattice::new_for_viewport(m.mosaic.seed, m.mosaic.count, vis_cols, vis_rows);
    let mut visible_ids = HashSet::new();
    for r in 0..vis_rows as i32 {
        for c in 0..vis_cols as i32 {
            let id = lattice.at((r, c));
            assert!(
                visible_ids.insert(id),
                "同屏格点 ({r},{c}) 出现重复专辑 id={id}"
            );
        }
    }
}

impl Mosaic {
    pub(crate) fn visible_local_keys(&self, m: &Model) -> std::collections::HashSet<usize> {
        m.hotspots
            .iter()
            .filter_map(|(_, a)| {
                if let Action::WallAlbum(i) = a {
                    self.pool[*i].local
                } else {
                    None
                }
            })
            .collect()
    }
}

#[test]
fn wall_hover_occluded_blocks_top_drag_bar_search_controls_dropdown_refresh_and_mini_bar() {
    let mut m = Model::new();
    m.page = Page::Wall;
    m.mosaic.count = 16;
    m.online.hot_words = vec!["周杰伦".into(), "林俊杰".into()];
    let (w, h) = (1300., 840.);
    let pill = search_pill_rect(w);
    let scope = scope_rect(w, pill);
    let refresh = hub::shuffle_rect(w, h);
    let bar = crate::widgets::bar_rect(w, h);

    // 1. 顶部窗口拖动条（0..TOP_DRAG_H）内任意坐标均应遮挡底层专辑卡片悬停。
    assert!(wall_hover_occluded(&m, w, h, (500., 18.)));
    assert!(wall_hover_occluded(&m, w, h, (900., TOP_DRAG_H - 1.)));
    // 2. 侧栏、搜索框、声源切换胶囊、「换一批」、底部迷你播放栏均不得透传悬停。
    assert!(wall_hover_occluded(&m, w, h, (120., 300.)));
    assert!(wall_hover_occluded(&m, w, h, (pill.left + 40., pill.top + 16.)));
    assert!(wall_hover_occluded(&m, w, h, (scope.left + 20., scope.top + 16.)));
    assert!(wall_hover_occluded(&m, w, h, (refresh.left + 12., refresh.top + 12.)));
    assert!(wall_hover_occluded(&m, w, h, (bar.left + 100., bar.top + 20.)));
    // 3. 热词条与联想下拉展开时均应阻挡底层卡片悬停。
    let hot_rect = rect(pill.left, pill.bottom + 8., 280., 28.);
    m.mosaic.hot_strip = Some(hot_rect);
    assert!(wall_hover_occluded(&m, w, h, (hot_rect.left + 20., hot_rect.top + 10.)));
    m.mosaic.hot_strip = None;
    m.shell.edit = Some(Edit::Search);
    m.shell.prefs.search_history.push("晴天".into());
    let drop_r = m.layout_search_suggestions(pill).unwrap();
    assert!(wall_hover_occluded(&m, w, h, (drop_r.left + 20., drop_r.top + 14.)));
    m.mosaic.suggest.dismiss();
    // 4. 纯空白专辑墙区域允许正常悬停。
    assert!(!wall_hover_occluded(&m, w, h, (420., 400.)));
}

#[test]
fn search_dropdown_replaces_fading_chips_and_owns_the_first_row() {
    use crate::shell::Cmd;

    for (width, dt) in [(1280., 0.14), (960., 0.07), (700., 0.035)] {
        let mut m = Model::new();
        m.page = Page::Wall;
        m.shell.edit = Some(Edit::Search);
        m.shell.prefs.search_history = vec!["晴天".into()];
        m.online.hot_words = vec!["动漫".into(), "刘宇".into()];
        let pill = search_pill_rect(width);
        let old_strip = rect(276., pill.bottom + 12., width - 312., 28.);
        let (x, y) = (pill.left + 52., old_strip.top + 13.);
        m.mosaic.hot_strip = Some(old_strip);
        m.mosaic.hot_rects.push((0, old_strip));
        m.register(old_strip, Action::Do(Cmd::HotWord(0)));
        assert!(m.mosaic.begin_hot(x, y));
        m.tick_search(dt);
        assert!(m.mosaic.reveal.words > 0.);

        let panel = m.layout_search_suggestions(pill).unwrap();
        assert_eq!((panel.left, panel.right), (pill.left, pill.right));
        assert_eq!(panel.top, pill.bottom + 8.);
        assert_eq!(panel.bottom - panel.top, 12. + 3. * 36.);
        assert_eq!(m.hit(x, y), Some(Action::Do(Cmd::Block)));
        assert_eq!(m.mosaic.suggest.hit_text(x, y).as_deref(), Some("晴天"));
        assert_eq!(
            m.mosaic.suggest.hit_text(x, y + 36.).as_deref(),
            Some("动漫")
        );
        assert!(m.mosaic.suggest.hit_text(x, panel.top + 2.).is_none());
        assert!(!m.mosaic.holding_hot());
        assert!(m.mosaic.hot_strip.is_none() && m.mosaic.hot_rects.is_empty());
        assert!(!m.mosaic.begin_hot(x, y));
        assert_eq!(m.mosaic.reveal.words, 0.);
        m.cursor = (x, y);
        assert!(!crate::window_loop::handle_wheel(
            &mut m, 1., 840., true, false
        ));
        m.tick_search(0.14);
        assert!(!m.revealing_search());
        assert_eq!(m.mosaic.reveal.words, 0.);

        m.mosaic.suggest.dismiss();
        assert!(m.layout_search_suggestions(pill).is_none());
        assert!(!m.mosaic.suggest.contains(x, y));
        m.tick_search(0.14);
        assert_eq!(m.mosaic.reveal.words, 1.);
        assert!(!m.revealing_search());
    }
}

#[test]
#[ignore = "需要 Windows 图形设备与隐藏窗口，验证搜索浮层实际合成帧"]
fn search_dropdown_in_real_scene() -> windows::core::Result<()> {
    use crate::shell::Cmd;
    use windows::{
        core::w,
        Win32::{System::Com::*, UI::WindowsAndMessaging::*},
    };
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        let hwnd = CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            w!("STATIC"),
            w!("Search"),
            WS_OVERLAPPEDWINDOW,
            0,
            0,
            1280,
            820,
            None,
            None,
            None,
            None,
        )?;
        for (w, h, dpi) in [(1280, 820, 96), (1440, 980, 144)] {
            let mut scene = Scene::new(hwnd, w, h, dpi)?;
            let mut m = Model::fixture();
            m.page = Page::Wall;
            m.light = dpi == 96;
            m.shell.edit = Some(Edit::Search);
            m.shell.prefs.search_history = ["晴天", "可爱女人", "周", "夜曲"]
                .map(String::from)
                .to_vec();
            m.online.hot_words = ["动漫", "薛之谦", "新歌", "刘宇"]
                .map(String::from)
                .to_vec();
            let pill = search_pill_rect(scene.w);
            let (x, y) = (pill.left + 60., pill.bottom + 25.);
            for phase in ["opening", "settled"] {
                m.tick_search(0.07);
                let path = std::env::var_os("CODA_QA_FRAMES").map(|dir| {
                    std::path::PathBuf::from(dir).join(format!("search-{phase}-{dpi}.bmp"))
                });
                scene.frame(&mut m, path.as_deref())?;
                assert_eq!(m.mosaic.suggest.hit_text(x, y).as_deref(), Some("晴天"));
                assert_eq!(m.hit(x, y), Some(Action::Do(Cmd::Block)));
                assert!(!m
                    .hotspots
                    .iter()
                    .any(|(_, a)| matches!(a, Action::Do(Cmd::HotWord(_)))));
                assert_eq!(m.mosaic.reveal.words, 0.);
            }
            assert!(!m.revealing_search());
            m.mosaic.suggest.dismiss();
            m.tick_search(0.14);
            scene.frame(&mut m, None)?;
            assert!(m.mosaic.hot_strip_contains(x, y));
            assert!(!m.mosaic.suggest.contains(x, y));
        }
        DestroyWindow(hwnd)?;
        CoUninitialize();
    }
    Ok(())
}

#[test]
fn library_only_wall_populates_from_cloud_favorites_and_cloud_playlists() {
    use crate::{media::Track, online::{Shelf, Song}};
    let mut m = Model::new();
    m.click(Action::Wall);
    let fav = Track {
        path: Default::default(),
        title: "夜曲".into(),
        artist: "周杰伦".into(),
        album: "十一月的萧邦".into(),
        duration: 226.,
    };
    let mut song = Song::restored("netease".into(), "fav1".into(), &fav);
    song.cover = "https://cdn.example.test/fav-cover.jpg".into();
    m.shell.streams.insert(0, song);
    m.media.tracks.push(fav);
    m.media.favorites.push(0);
    let mut pl = Shelf::default();
    pl.source = "netease".into();
    pl.kind = "playlist".into();
    pl.id = "cloud-pl-1".into();
    pl.name = "云端私藏".into();
    pl.artist = "我".into();
    pl.cover = "https://cdn.example.test/cloud-pl.jpg".into();
    pl.account = true;
    m.online.shelves.push(pl);
    m.click(Action::LibraryScope(true));
    m.prepare_wall();
    assert!(m.mosaic.library_only);
    assert_eq!(m.mosaic.pool.len(), 2);
    assert!(m.mosaic.pool.iter().any(|r| r.title == "十一月的萧邦"));
    assert!(m.mosaic.pool.iter().any(|r| r.title == "云端私藏"));
}
