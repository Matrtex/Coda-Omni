// 在隔离分层窗口核对托盘真实提交的位图、亮暗主题、长标题和交互态。
use super::*;
use windows::{
    core::w,
    Win32::{Graphics::Gdi::*, UI::WindowsAndMessaging::*},
};

struct TestWindow(HWND);

impl TestWindow {
    fn new(size: SIZE) -> Result<Self> {
        unsafe {
            Ok(Self(CreateWindowExW(
                WS_EX_LAYERED | WS_EX_TOOLWINDOW,
                w!("STATIC"),
                w!("TrayTest"),
                WS_POPUP,
                0,
                0,
                size.cx,
                size.cy,
                None,
                None,
                None,
                None,
            )?))
        }
    }
}

impl Drop for TestWindow {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyWindow(self.0);
        }
    }
}

fn frame(renderer: &Renderer, dpi: u32, light: bool, name: &str) -> Vec<u8> {
    let (w, h) = (renderer.size.cx, renderer.size.cy);
    let mut bmp = BITMAP::default();
    let bytes = unsafe {
        GdiFlush().ok().unwrap();
        let len = size_of::<BITMAP>() as i32;
        let image = GetCurrentObject(renderer.canvas.buffer.dc, OBJ_BITMAP);
        assert_eq!(
            GetObjectW(image, len, Some(std::ptr::addr_of_mut!(bmp).cast())),
            len
        );
        assert!(!bmp.bmBits.is_null() && bmp.bmWidthBytes == w * 4 && bmp.bmHeight == h);
        std::slice::from_raw_parts(bmp.bmBits.cast::<u8>(), (w * h * 4) as usize).to_vec()
    };
    if let Some(dir) = std::env::var_os("CODA_QA_FRAMES") {
        let theme = if light { "light" } else { "dark" };
        let file = format!("tray-{theme}-{name}-{dpi}-{w}x{h}.bgra");
        std::fs::write(std::path::PathBuf::from(dir).join(file), &bytes).unwrap();
    }
    bytes
}

#[test]
#[ignore = "在隐藏的分层窗口上渲染托盘卡片和交互态"]
fn hidden_tray_renders_continuous_card_and_controls() -> Result<()> {
    for dpi in [96, 120, 144, 192] {
        let mut renderer = Renderer::new(dpi, Layout::build())?;
        let window = TestWindow::new(renderer.size)?;
        let hwnd = window.0;
        for light in [false, true] {
            let mut state = MenuState::from_model(&crate::model::Model::new(), false);
            state.light = light;
            state.title = "海岸夜曲".into();
            state.subtitle = "远岸 · 无损".into();
            state.can_fav = true;
            state.lyrics_on = true;
            state.mode = crate::media::PlayMode::Shuffle;
            state.volume = 0.3;
            state.anim_opacity = 0.45;
            renderer.present(hwnd, POINT::default(), &state)?;
            state.anim_opacity = 1.;
            renderer.present(hwnd, POINT::default(), &state)?;
            let idle = frame(&renderer, dpi, light, "idle");
            let card = renderer.layout.card;
            let px = |dip: f32| (dip * dpi as f32 / 96.).round() as usize;
            let width = renderer.size.cx as usize;
            assert_eq!(idle[3], 0);
            for y in px(card.top + 8.)..px(card.bottom - 8.) {
                let row = y * width;
                let start = (row + px(card.left + 8.)) * 4;
                let end = (row + px(card.right - 8.)) * 4;
                assert!(
                    idle[start..end].chunks_exact(4).all(|p| p[3] == 255),
                    "DPI={dpi}, light={light}, y={y}"
                );
            }
            state.focus_visible = true;
            state.focus = Some(Control::PlayPause);
            renderer.present(hwnd, POINT::default(), &state)?;
            let focus = frame(&renderer, dpi, light, "focus");
            assert!(focus != idle);
            state.focus = None;
            state.focus_visible = false;
            state.hover = Some(Control::Exit);
            renderer.present(hwnd, POINT::default(), &state)?;
            let exit = frame(&renderer, dpi, light, "exit");
            let first = px(renderer.layout.exit.top) * width * 4;
            assert!(idle[..first] == exit[..first] && idle[first..] != exit[first..]);
            state.title = "海岸夜曲 · 海风与潮水的合奏（现场录音特别版）".repeat(4);
            state.subtitle = "远岸与海滨管弦乐团 · 联合演出 · 无损".repeat(4);
            state.hover = None;
            renderer.present(hwnd, POINT::default(), &state)?;
            let long = frame(&renderer, dpi, light, "title");
            let favorite = px(renderer.layout.favorite.left);
            for (a, b) in idle
                .chunks_exact(width * 4)
                .zip(long.chunks_exact(width * 4))
            {
                assert!(a[favorite * 4..] == b[favorite * 4..]);
            }
            assert!(idle != long);
            state.liked = true;
            state.playing = true;
            state.hover = Some(Control::VolumeSlider);
            state.focus_visible = true;
            state.focus = Some(Control::VolumeSlider);
            state.dragging_volume = true;
            renderer.present(hwnd, POINT::default(), &state)?;
            frame(&renderer, dpi, light, "long");
            assert!(!unsafe { IsWindowVisible(hwnd) }.as_bool());
        }
    }
    Ok(())
}

#[test]
#[ignore = "需要隐藏窗口和 Direct2D 画布"]
fn pointer_actions_and_idle_without_cover() -> Result<()> {
    use crate::{
        covers::Covers,
        desktop::Desktop,
        model::Model,
        platform::tray::{
            input::{handle_down, handle_up, refresh_cover, InputResult},
            Outcome,
        },
    };
    let layout = Layout::build();
    let mut renderer = Renderer::new(120, layout)?;
    let mut m = Model::fixture();
    let mut desktop = Desktop::default();
    let mut state = MenuState::from_model(&m, false);
    let mut covers = Covers::default();
    let mut requested = None;
    let window = TestWindow::new(renderer.size)?;
    let hwnd = window.0;
    renderer.present(hwnd, POINT::default(), &state)?;
    // 无封面时走弹窗同步定时器的两项刷新条件，确保不会重复提交相同帧。
    for _ in 0..60 {
        let _ = m.tick(0.06);
        assert!(!refresh_cover(
            &mut covers,
            &mut requested,
            &mut renderer,
            &mut m,
            state.track_id
        ));
        assert!(MenuState::from_model(&m, false).visual_eq(&state));
    }
    let mut click = |ctrl, m: &mut Model, state: &mut MenuState, ratio: f32| unsafe {
        let r = layout.rect_of(ctrl);
        let x = r.left + r.width() * ratio;
        let y = r.top + r.height() * 0.5;
        handle_down(hwnd, &layout, state, m, x, y);
        handle_up(hwnd, &layout, state, m, &mut desktop, x, y)
    };
    let playing = m.playing();
    click(Control::PlayPause, &mut m, &mut state, 0.5);
    assert_ne!(m.playing(), playing);
    let index = m.index();
    click(Control::Next, &mut m, &mut state, 0.5);
    assert_ne!(m.index(), index);
    click(Control::Prev, &mut m, &mut state, 0.5);
    assert_eq!(m.index(), index);
    for (x, v) in [(0.01, 0.), (0.5, 0.5), (0.99, 1.)] {
        click(Control::VolumeSlider, &mut m, &mut state, x);
        assert!(!state.dragging_volume && (m.media.volume() - v).abs() < 0.001);
    }
    click(Control::Mute, &mut m, &mut state, 0.5);
    assert_eq!(m.media.volume(), 0.);
    click(Control::Mute, &mut m, &mut state, 0.5);
    assert_eq!(m.media.volume(), 1.);
    for (ctrl, expected) in [
        (Control::Header, Outcome::Restore),
        (Control::Restore, Outcome::Restore),
        (Control::Theme, Outcome::Theme),
        (Control::Settings, Outcome::Settings),
        (Control::Exit, Outcome::Exit),
    ] {
        assert!(
            matches!(click(ctrl, &mut m, &mut state, 0.5), InputResult::Close(out) if out == expected)
        );
    }
    Ok(())
}
