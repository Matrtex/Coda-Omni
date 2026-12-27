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
fn steady_playback_sleeps_off_stage_and_for_settled_plain_lrc_on_stage() {
    let mut m = Model::fixture();
    m.click(Action::Toggle);
    assert!(m.playing());
    // 非舞台稳态播放不进入高帧率空转，改由低频定时器按需刷新进度。
    assert!(!m.animated(), "非舞台稳态播放不应强制进入高帧率动画循环");
    assert!(m.tick(0.085), "演示播放推进时钟时应标记脏帧");

    // 打开播放舞台后，入场过渡阶段保持高帧率流畅渲染。
    m.click(Action::Stage);
    assert!(m.animated());
    assert!(m.high_refresh_animated());
    for _ in 0..45 {
        m.tick(0.016);
    }
    assert!(m.stage.open && !m.stage.moving());
    // 普通行级 LRC（无逐字时间戳）稳态停留在当前句时，绝不持续触发高刷呈帧。
    assert!(!m.lyrics.moving());
    assert!(!m.animated(), "普通行级 LRC 句间静置时不应持续呈帧");
    assert!(!m.high_refresh_animated(), "普通行级 LRC 句间静置时不应触发高刷");

    // 换句瞬间歌词弹簧进入跟随过渡，立即恢复高刷平滑滚动，落位后再次停帧。
    m.clock = 24.05;
    m.tick(0.016);
    assert!(m.lyrics.moving(), "切换至下一句时应触发歌词滚动动画");
    assert!(m.animated());
    assert!(m.high_refresh_animated());
    for _ in 0..90 {
        m.tick(0.016);
    }
    assert!(!m.lyrics.moving());
    assert!(!m.animated());
    assert!(!m.high_refresh_animated());

    // 无歌词曲目在舞台稳态播放时同样保持休眠。
    m.lines.clear();
    assert!(!m.animated());
}

#[test]
fn stage_verbatim_lyrics_animate_while_playing_and_sleep_when_paused_or_plain() {
    let mut m = Model::new();
    let idx = m.media.prepare_stream(
        "5:scope:verbatim1",
        Track {
            path: std::path::PathBuf::new(),
            title: "逐字测试".into(),
            artist: "歌手".into(),
            album: "专辑".into(),
            duration: 180.0,
        },
    );
    m.media.queue.push(idx);
    m.media.current = idx;
    m.media.duration = 180.0;
    m.media.position = 1.2;
    m.media.playing = true;
    m.click(Action::Stage);
    for _ in 0..45 {
        m.tick(0.016);
    }
    assert!(m.stage.open && !m.stage.moving());

    // 1. 纯行级 LRC：静置在当前句时 animated 与 high_refresh_animated 均为 false。
    m.media.apply_lyrics("[00:01.00]第一句普通行级歌词\n[00:08.00]第二句普通行级歌词");
    let deadline = Instant::now() + std::time::Duration::from_secs(2);
    while m.media.lyrics.is_empty() && Instant::now() < deadline {
        m.tick(0.016);
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    assert!(!m.media.lyrics.is_empty());
    assert!(!m.media.has_word_timing(0));
    m.lyrics.reset(m.active() as f32 * ROW);
    assert!(!m.animated(), "纯行级 LRC 静置时 animated() 必须为 false");
    assert!(
        !m.high_refresh_animated(),
        "纯行级 LRC 静置时 high_refresh_animated() 必须为 false"
    );

    // 2. 逐字 YRC 歌词：播放中保持高刷扫光，暂停后立即停帧。
    m.media.apply_lyrics(
        "[1000,3000](1000,600,0)逐(1600,600,0)字(2200,600,0)扫(2800,600,0)光\n[8000,2000](8000,1000,0)下(9000,1000,0)句",
    );
    let deadline = Instant::now() + std::time::Duration::from_secs(2);
    while !m.media.has_word_timing(0) && Instant::now() < deadline {
        m.tick(0.016);
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    assert!(m.media.has_word_timing(0));
    m.lyrics.reset(m.active() as f32 * ROW);
    assert!(m.animated(), "逐字歌词播放中必须保持 animated() 为 true");
    assert!(
        m.high_refresh_animated(),
        "逐字歌词播放中必须保持 high_refresh_animated() 为 true"
    );

    m.media.playing = false;
    assert!(!m.animated(), "暂停后逐字歌词应立即停止持续呈帧");
    assert!(!m.high_refresh_animated());

    // 普通主句与逐字伴唱重叠，只有真实发声片需要连续渲染。
    m.media.apply_lyrics(r#"<tt><p begin="1s" end="9s">正文<span ttm:role="x-bg"><span begin="2s" end="3s">甲</span><span begin="4s" end="5s">乙</span></span></p></tt>"#);
    let deadline = Instant::now() + std::time::Duration::from_secs(2);
    while !m.media.is_backing(1) && Instant::now() < deadline {
        m.media.poll();
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    assert!(m.media.is_backing(1));
    m.media.playing = true;
    m.lyrics.reset(0.);
    for (t, expected) in [
        (1.95, false),
        (2.5, true),
        (3.95, false),
        (4.5, true),
        (5.1, false),
    ] {
        m.media.position = t;
        assert_eq!(m.active(), 0);
        assert_eq!(m.animated(), expected);
        assert_eq!(m.high_refresh_animated(), expected);
        if t == 3.95 {
            assert!((m.next_lyric_wake().unwrap().as_secs_f64() - 0.05).abs() < 0.001);
        }
    }
    m.media.position = 2.5;
    m.media.playing = false;
    assert!(!m.animated() && !m.high_refresh_animated());
    assert!(m.next_lyric_wake().is_none());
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
