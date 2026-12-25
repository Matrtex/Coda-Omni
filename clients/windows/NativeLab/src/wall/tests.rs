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
