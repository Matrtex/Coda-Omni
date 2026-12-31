// 验证多账号隔离、分组与列表几何边界。
use super::*;
use crate::online::Plugin;

fn plugin(id: &str, name: &str, enabled: bool, logged_in: bool) -> Plugin {
    let mut p = Plugin::default();
    p.id = id.into();
    p.name = name.into();
    p.enabled = enabled;
    p.logged_in = logged_in;
    p
}

fn shelf(source: &str, id: &str, name: &str, group: &str, account: bool, kind: &str) -> Shelf {
    let mut s = Shelf::default();
    s.source = source.into();
    s.id = id.into();
    s.name = name.into();
    s.group = group.into();
    s.account = account;
    s.kind = kind.into();
    s
}

#[test]
fn group_key_scopes_source_and_falls_back_empty_group() {
    let a = shelf("Alpha", "1", "A", "", true, "playlist");
    let b = shelf("alpha", "2", "B", "   ", true, "playlist");
    let c = shelf("beta", "3", "C", "", true, "playlist");
    assert_eq!(group_label(&a), "歌单");
    assert_eq!(group_key(&a), group_key(&b));
    assert_ne!(group_key(&a), group_key(&c));
}

#[test]
fn cloud_groups_isolate_accounts_sources_and_preserve_raw_indices() {
    let mut m = Model::new();
    m.online.plugins = vec![
        plugin("alpha", "声源甲", true, true),
        plugin("beta", "声源乙", true, true),
        plugin("off", "已停用", false, true),
        plugin("guest", "未登录", true, false),
    ];
    m.online.shelves = vec![
        shelf("alpha", "", "我喜欢的音乐", "", true, "liked"),
        shelf("alpha", "rec1", "推荐歌单", "", false, "playlist"),
        shelf("alpha", "sub1", "收藏一", "收藏的歌单", true, "playlist"),
        shelf("alpha", "cre1", "创建一", "创建的歌单", true, "playlist"),
        shelf("alpha", "cre2", "创建二", "创建的歌单", true, "playlist"),
        shelf("beta", "q1", "默认分组", "", true, "playlist"),
        shelf("off", "o1", "停用歌单", "创建的歌单", true, "playlist"),
        shelf("guest", "g1", "未登录歌单", "创建的歌单", true, "playlist"),
    ];
    m.shell
        .collapsed_groups
        .insert(group_key(&m.online.shelves[3]));

    let groups = cloud_groups(&m);
    assert_eq!(groups.len(), 3);
    assert_eq!(
        (
            groups[0].title.as_str(),
            groups[0].first_index,
            groups[0].collapsed
        ),
        ("声源甲 · 创建的歌单", 3, true)
    );
    assert_eq!(groups[0].items, vec![3, 4]);
    assert_eq!(
        (
            groups[1].title.as_str(),
            groups[1].first_index,
            groups[1].collapsed
        ),
        ("声源甲 · 收藏的歌单", 2, false)
    );
    assert_eq!(
        (groups[2].title.as_str(), groups[2].first_index),
        ("声源乙 · 歌单", 5)
    );

    m.online.selected = "beta".into();
    let single = cloud_groups(&m);
    assert_eq!(single.len(), 1);
    assert_eq!(
        (single[0].title.as_str(), single[0].items.as_slice()),
        ("歌单", &[5][..])
    );
}

#[test]
fn vertical_spacing_and_collapse_update_scroll_limit_immediately() {
    let mut m = Model::new();
    let no_platform = build_plan(&m, 840.);
    assert_eq!(no_platform.top, 58.);
    assert_eq!(no_platform.hint_height, SYNC_HINT_H);
    let compact = build_plan(&m, 520.);
    assert!(compact.hint_height < no_platform.hint_height);
    assert!(compact.side_limit <= SYNC_HINT_BOTTOM_GAP + CONTENT_BOTTOM_PAD);
    assert!(no_platform.show_sync_hint && no_platform.side_limit == 0.);

    m.online.plugins.push(plugin("alpha", "声源甲", true, true));
    for i in 0..12 {
        m.online.shelves.push(shelf(
            "alpha",
            &format!("p{i}"),
            &format!("歌单 {i}"),
            "创建的歌单",
            true,
            "playlist",
        ));
    }
    let expanded = build_plan(&m, 840.);
    assert_eq!(expanded.top, 130.);
    assert!(!expanded.show_sync_hint && expanded.side_limit > 0.);

    m.shell
        .collapsed_groups
        .insert(group_key(&m.online.shelves[0]));
    assert_eq!(build_plan(&m, 840.).side_limit, 0.);
}

#[test]
fn clamp_hotspots_and_scrollbar_thumb_behave_accurately() {
    let mut m = Model::new();
    m.register(rect(16., 82., 208., 36.), Action::Home);
    let start = m.hotspots.len();
    m.register(rect(14., 90., 212., 34.), Action::Do(Cmd::Shelf(0, false)));
    m.register(rect(14., 118., 212., 34.), Action::Do(Cmd::Shelf(1, false)));
    m.register(rect(14., 755., 212., 35.), Action::Do(Cmd::Shelf(2, false)));
    m.register(rect(14., 780., 212., 35.), Action::Do(Cmd::Shelf(3, false)));

    clamp_hotspots(&mut m, start, 130., 774.);
    assert_eq!(m.hotspots.len(), 3);
    assert_eq!((m.hotspots[1].0.top, m.hotspots[1].0.bottom), (130., 152.));
    assert_eq!((m.hotspots[2].0.top, m.hotspots[2].0.bottom), (755., 774.));

    assert!(scrollbar_thumb(130., 774., 0., 0., (200., 300.)).is_none());
    let top_t = scrollbar_thumb(130., 774., 0., 400., (100., 300.)).unwrap();
    let bot_t = scrollbar_thumb(130., 774., 400., 400., (234., 300.)).unwrap();
    assert!((top_t.rect.top - 136.).abs() < 0.01 && (bot_t.rect.bottom - 768.).abs() < 0.01);
    assert!(
        bot_t.hovered && bot_t.rect.right - bot_t.rect.left > top_t.rect.right - top_t.rect.left
    );
}

#[test]
fn account_summary_reports_multi_platform_count_and_avatar_fallback() {
    let mut m = Model::new();
    assert_eq!(
        account_summary(&m),
        AccountSummary {
            title: "登录账号".into(),
            avatar: String::new()
        }
    );

    let mut p1 = plugin("gamma", "声源丙", true, true);
    p1.nickname = "小苹果".into();
    let mut p2 = plugin("alpha", "声源甲", true, true);
    p2.avatar = "https://example.com/a.jpg".into();
    let mut p3 = plugin("beta", "声源乙", true, true);
    p3.avatar = "https://example.com/b.jpg".into();
    let mut off = plugin("off", "停用", false, true);
    off.avatar = "https://example.com/off.jpg".into();

    m.online.plugins = vec![p1.clone()];
    assert_eq!(account_summary(&m).title, "小苹果");

    m.online.plugins = vec![p1, p2, p3, off];
    assert_eq!(
        account_summary(&m),
        AccountSummary {
            title: "已登录 3 个平台".into(),
            avatar: "https://example.com/a.jpg".into()
        }
    );

    m.online.selected = "beta".into();
    assert_eq!(
        account_summary(&m),
        AccountSummary {
            title: "已登录 3 个平台".into(),
            avatar: "https://example.com/b.jpg".into()
        }
    );
}
