// 封面纹理降采样比例保持、舞台光幕关闭收敛与弹层可见封面防淘汰单元测试。

use super::*;

#[test]
fn reduce_preserves_aspect_ratio_for_non_square_artwork() {
    let landscape = Pixels {
        width: 512,
        height: 256,
        bgra: vec![0x80; 512 * 256 * 4],
    };
    let reduced = reduce(&landscape, 2).unwrap();
    assert_eq!((reduced.width, reduced.height), (256, 128));
    assert_eq!(reduced.bgra.len(), (256 * 128 * 4) as usize);

    let portrait = Pixels {
        width: 200,
        height: 400,
        bgra: vec![0x40; 200 * 400 * 4],
    };
    let reduced_p = reduce(&portrait, 2).unwrap();
    assert_eq!((reduced_p.width, reduced_p.height), (128, 256));

    let small = Pixels {
        width: 128,
        height: 96,
        bgra: vec![0x20; 128 * 96 * 4],
    };
    assert!(reduce(&small, 2).is_none());
}

#[test]
fn closing_stage_with_pending_began_or_idle_bokeh_restores_steady150_and_static_cache() {
    use crate::window_loop::{desired_timer, MainTimer};

    let make_playing_model = || {
        let mut m = Model::new();
        m.media.tracks.push(crate::media::Track {
            path: std::path::PathBuf::from("C:/demo/a.flac"),
            title: "A".into(),
            artist: "Artist".into(),
            album: "Album".into(),
            duration: 180.,
        });
        m.media.queue = vec![0];
        m.media.current = 0;
        m.media.playing = true;
        m.stage.set_open(true);
        m.tick(0.5);
        assert!(m.stage.open && !m.demo());
        m
    };

    let mut m = make_playing_model();
    let mut albums = Albums::default();
    let _tx = albums.stage.test_set_pending_with_result(0, true);
    assert!(albums.has_pending_for_view(&m));

    m.stage.set_open(false);
    m.tick(0.5);
    assert!(!m.stage.open && !m.stage.moving());
    assert!(!albums.has_pending_for_view(&m));
    assert_eq!(
        desired_timer(
            false,
            true,
            m.animated(),
            m.playing(),
            albums.has_pending_for_view(&m),
            false
        ),
        MainTimer::Steady150
    );
    assert!(crate::view::static_cache_eligible(&m) && !albums.has_pending_for_view(&m));
    albums.stage.drain_closed();
    assert!(!albums.stage.has_pending());
    m.stage.set_open(true);
    assert!(!albums.has_pending_for_view(&m));

    let mut m = make_playing_model();
    let mut albums = Albums::default();
    albums.stage.test_set_began();
    assert!(albums.has_pending_for_view(&m));

    m.stage.set_open(false);
    m.tick(0.5);
    assert!(!albums.has_pending_for_view(&m));
    assert_eq!(
        desired_timer(
            false,
            true,
            m.animated(),
            m.playing(),
            albums.has_pending_for_view(&m),
            false
        ),
        MainTimer::Steady150
    );
    assert!(crate::view::static_cache_eligible(&m) && !albums.has_pending_for_view(&m));
    albums.stage.drain_closed();
    assert!(!albums.stage.has_pending());

    let mut m = make_playing_model();
    let mut albums = Albums::default();
    assert!(!albums.has_pending_for_view(&m));
    m.stage.set_open(false);
    m.tick(0.5);
    albums.stage.drain_closed();
    assert!(!albums.has_pending_for_view(&m));
    assert_eq!(
        desired_timer(
            false,
            true,
            m.animated(),
            m.playing(),
            albums.has_pending_for_view(&m),
            false
        ),
        MainTimer::Steady150
    );
    assert!(crate::view::static_cache_eligible(&m));
}

#[test]
fn pinning_visible_covers_prevents_eviction_when_modal_clears_hotspots() {
    let mut albums = Albums::default();
    let wanted = albums.wanted.get_mut();
    for id in 0..20usize {
        wanted.insert(id);
    }
    albums.begin(0);
    assert!(albums.wanted.get_mut().is_empty());
    albums.pin_ids(&[0, 1, 2]);
    assert!(albums.wanted.get_mut().contains(&0));
    assert!(albums.wanted.get_mut().contains(&1));
    assert!(albums.wanted.get_mut().contains(&2));
}
