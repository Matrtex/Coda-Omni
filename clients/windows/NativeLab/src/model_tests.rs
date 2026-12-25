// 检查界面事件组合与精度边界，避免只覆盖单个插值器。
use super::*;
#[test]
fn gain_is_clamped_and_separate_from_seek() {
    let mut m = Model::fixture();
    m.register(rect(25., 0., 100., 20.), Action::Volume);
    let time = m.time();
    m.down(30., 5.);
    m.pointer(101., 7.);
    assert_eq!(m.media.volume(), 0.76);
    m.pointer(250., 4.);
    assert_eq!(m.media.volume(), 1.);
    m.pointer(0., 4.);
    m.up(0., 4., false);
    assert_eq!(m.media.volume(), 0.);
    assert_eq!(m.time(), time);
}

#[test]
fn seek_is_previewed_and_cancelled_before_switch() {
    let mut m = Model::fixture();
    m.register(rect(0., 0., 100., 20.), Action::Seek);
    let before = m.clock;
    m.down(25., 10.);
    m.pointer(33., 10.);
    assert_ne!(m.time(), before);
    assert_eq!(m.clock, before);
    m.click(Action::Step(1));
    m.pointer(75., 10.);
    m.up(75., 10., false);
    assert!(!m.captured());
    assert_eq!(m.time(), 0.);
    m.down(25., 10.);
    m.up(70., 10., true);
    assert_eq!(m.time(), 0.);
    m.down(40., 10.);
    m.up(75., 10., false);
    assert_eq!(m.time(), m.duration() * 0.75);
}

#[test]
fn wall_freezes_on_wave_and_brakes_before_open() {
    let mut m = Model::fixture();
    m.click(Action::Wall);
    m.register(rect(300., 0., 200., 200.), Action::Select(1));
    m.wheel(2., 840.);
    m.down(320., 20.);
    m.up(320., 20., false);
    assert!(!m.stage.open);
    m.down(320., 20.);
    for x in [322., 320., 322., 320.] {
        m.pointer(x, 20.);
    }
    m.up(320., 20., false);
    assert!(!m.stage.open);
    m.down(320., 20.);
    m.pointer(388., 50.);
    m.click(Action::Theme);
    let origin = m.wall;
    m.down(320., 20.);
    m.pointer(402., 10.);
    m.up(402., 10., false);
    m.wheel(1., 840.);
    m.tick(0.1);
    assert!(!m.captured());
    assert_eq!(m.wall, origin);
    assert_eq!(m.velocity, (0., 0.));
    m.tick(0.9);
    m.down(320., 20.);
    m.up(320., 20., false);
    assert!(m.stage.open);
}
use crate::{media::Track, paint::rect};

#[test]
fn paused_lrc_click_preserves_milliseconds() {
    let mut m = Model::fixture();
    m.media.tracks.push(Track {
        path: "sample.wav".into(),
        title: String::new(),
        artist: String::new(),
        album: String::new(),
        duration: 3600.,
    });
    m.media.queue.push(0);
    m.media.duration = 3600.;
    m.media.lyrics = vec![
        (0.0, "起点".into()),
        (1.010, "长度".into()),
        (1202.003, "时间".into()),
    ];
    for i in [1, 2, 0] {
        m.click(Action::Lyric(i));
        assert_eq!(m.active(), i);
        assert_eq!(m.media.position, m.lines()[i].0);
        assert!(!m.playing());
    }
}

#[test]
fn stationary_large_lists_stop_rendering() {
    for hz in [60., 120., 144., 240.] {
        let mut m = Model::fixture();
        m.scroll = 6400000.;
        m.target = m.scroll + 94.;
        for _ in 0..300 {
            m.tick(1. / hz);
        }
        assert_eq!(m.scroll, m.target);
        assert!(!m.animated());
        let mut lyrics = Lyrics::default();
        lyrics.reset(540000.);
        lyrics.set_playing(false);
        lyrics.wheel(1., 93.6);
        for _ in 0..900 {
            lyrics.tick(1. / hz, 0., 560000.);
        }
        assert!(!lyrics.moving());
    }
}

#[test]
fn grab_and_interruption_recover() {
    for (distance, close) in [(0., true), (35., false), (95., false), (96., true)] {
        let mut m = Model::fixture();
        m.click(Action::Stage);
        m.tick(0.4);
        m.register(rect(450., 0., 100., 40.), Action::Grab);
        m.down(500., 15.);
        m.pointer(500., 15. + distance);
        m.up(500., 15. + distance, false);
        m.tick(0.4);
        assert_eq!(m.stage.open, !close);
        assert!(!m.stage.moving());
    }
}

#[test]
fn drag_does_not_click_and_sidebar_does_not_pan() {
    let mut m = Model::fixture();
    m.click(Action::Wall);
    m.register(rect(0., 0., 120., 40.), Action::Select(0));
    m.register(rect(300., 0., 120., 150.), Action::Select(1));
    m.down(2., 2.);
    m.pointer(56., 30.);
    m.up(56., 30., false);
    assert_eq!(m.wall, (0., 0.));
    m.down(310., 20.);
    m.pointer(380., 100.);
    m.up(380., 100., false);
    assert_ne!(m.wall, (0., 0.));
    assert!(!m.stage.open);
}

#[test]
fn steady_playback_sleeps_off_stage_and_animates_stage_lyrics() {
    let mut m = Model::fixture();
    m.click(Action::Toggle);
    assert!(m.playing());
    // 非舞台稳态播放不进入高帧率空转，改由低频定时器按需刷新进度。
    assert!(!m.animated(), "非舞台稳态播放不应强制进入高帧率动画循环");
    assert!(m.tick(0.085), "演示播放推进时钟时应标记脏帧");

    // 打开播放舞台后，过渡阶段与有词播放阶段需要保持高帧率流畅渲染。
    m.click(Action::Stage);
    assert!(m.animated());
    m.tick(0.6);
    assert!(m.stage.open && !m.stage.moving());
    assert!(m.animated(), "舞台打开且存在同步歌词播放时应保持流畅高帧率");

    // 无歌词曲目在舞台稳态播放时同样可回落低频定时器。
    m.lines.clear();
    assert!(!m.animated());
}

#[test]
fn tiered_cadence_separates_background_micro_animations_from_interactive_high_refresh() {
    let mut m = Model::fixture();
    // 1. 滚动条淡出微动效：保持 animated() 唤醒，但不触发 239 Hz 高刷。
    m.shell.scrolling.bars[0].opacity.step(true, 0.14, 0.14, 0.54);
    m.shell.scrolling.bars[0].opacity.step(false, 0.016, 0.14, 0.54);
    assert!(m.animated());
    assert!(!m.high_refresh_animated());

    // 2. 主动列表滚动立即升级为高刷。
    m.target = 240.;
    assert!(m.animated());
    assert!(m.high_refresh_animated());
    m.scroll = 240.;
    m.shell.scrolling.bars[0].opacity = Default::default();
    assert!(!m.animated());

    // 3. 加载进度指示条与 Toast 提示属于纯背景微动效（60 Hz）。
    m.shell.busy = true;
    assert!(m.animated());
    assert!(!m.high_refresh_animated());
    m.shell.busy = false;
    m.shell.notice("已同步");
    assert!(m.animated());
    assert!(!m.high_refresh_animated());
    m.shell.ttl = 0.;

    // 4. 唱片墙静置缓慢漂移降至 60 Hz，而惯性甩动保持原生高刷。
    m.navigate(Page::Wall);
    m.prepare_wall();
    assert!(m.mosaic.populated());
    assert!(m.animated());
    assert!(!m.high_refresh_animated());
    m.velocity = (420., -180.);
    assert!(m.high_refresh_animated());
}
