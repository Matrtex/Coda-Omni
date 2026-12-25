// 验证变换暂停、局部放大、累计移动取消与切换声源后的卡片身份。
use super::*;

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
    m.click(Action::LibraryScope(true));
    m.prepare_wall();
    assert!(m.mosaic.pool.is_empty());
    assert!(m.mosaic.assigned.is_empty());
}
