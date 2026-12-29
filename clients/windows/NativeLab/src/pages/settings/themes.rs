// 桌面歌词主题选择器：双球预览深浅背景用色，封面动态主题独占末行。
use super::*;
use crate::{
    desktop::theme::Tones,
    interactions::{scaled, Kind},
    poster::color_math::lerp_rgb,
    shell::DesktopLyricsPreset,
};
use windows::Win32::Graphics::Direct2D::{Common::D2D1_GRADIENT_STOP, *};
use windows_numerics::Vector2;

const GAP: f32 = 10.;
const HEIGHT: f32 = 110.;
const ALBUM_HEIGHT: f32 = 66.;

fn cards(y: f32, width: f32) -> [Rect; DesktopLyricsPreset::ALL.len()] {
    let columns = if width >= 510. { 3 } else { 2 };
    let step = (width + GAP) / columns as f32;
    std::array::from_fn(|i| {
        let top = y + (i / columns) as f32 * (HEIGHT + GAP);
        if DesktopLyricsPreset::ALL[i] == DesktopLyricsPreset::AlbumDynamic {
            rect(X, top, width, ALBUM_HEIGHT)
        } else {
            rect(X + (i % columns) as f32 * step, top, step - GAP, HEIGHT)
        }
    })
}

impl Scene {
    pub(super) fn settings_lyric_themes(&self, m: &mut Model, top: f32) -> Result<f32> {
        self.draw_section_title(m, top, "桌面歌词配色")?;
        let width = (self.w - X - 36.).max(320.);
        let layout = cards(top + SECTION_HEAD_H, width);
        for (preset, bounds) in DesktopLyricsPreset::ALL.into_iter().zip(layout) {
            if !visible_in_viewport(bounds.top, bounds.bottom, self.h) {
                continue;
            }
            let action = Action::Do(Cmd::DesktopColorPreset(preset));
            let (_, hover, press) = m.effect(Kind::Button, action, bounds);
            let face = scaled(bounds, 1. - press * 0.012, 0.);
            let selected = m.shell.prefs.desktop_color_preset == preset;
            let fg = ink(m);
            let ring = if m.light { 0x325ee4 } else { 0x779aff };
            let p = &self.p;
            let base = if m.light { 0.032 } else { 0.05 };
            p.fill(face, 15., fg, base + hover * 0.045 + press * 0.025);
            if selected {
                p.fill(face, 15., ring, 0.065);
                p.edge(face, 15., ring, 1.);
                p.edge(
                    rect(
                        face.left + 0.8,
                        face.top + 0.8,
                        face.right - face.left - 1.6,
                        face.bottom - face.top - 1.6,
                    ),
                    14.2,
                    ring,
                    1.,
                );
            } else {
                p.edge(face, 15., fg, 0.09 + hover * 0.12);
            }

            let album = preset == DesktopLyricsPreset::AlbumDynamic;
            let center = if album {
                face.left + 64.
            } else {
                (face.left + face.right) * 0.5
            };
            let cy = face.top + if album { ALBUM_HEIGHT * 0.5 } else { 42. };
            let radius = if album { 18. } else { 25. };
            if album {
                let id = m.display_index();
                if let Some(grid) = p.albums.cover_grid(id) {
                    m.lyric_album.remember(id, grid);
                }
            }
            let tones = preset.tones(m);
            let pair = if album && m.lyric_album.current(m.display_index()).is_none() {
                [
                    [0x99c8ff, 0xe0caff, 0xffe5bc],
                    [0x61c9c7, 0x3a538c, 0x352047],
                ]
            } else {
                orb_colors(tones)
            };
            for (j, colors) in pair.into_iter().enumerate() {
                let cx = center + (2. * j as f32 - 1.) * (radius + if album { 9. } else { 11. });
                orb(p, cx, cy, radius, colors, j == 0)?;
            }
            let x = face.left + if album { 126. } else { 15. };
            let y = if album { cy - 11. } else { face.bottom - 32. };
            p.text(preset.label(), rect(x, y, 86., 22.), 14., Bold, fg, 0.94)?;
            if album && width >= 500. {
                p.text(
                    "根据当前歌曲封面自动取色",
                    rect(x + 84., y, width - 260., 22.),
                    12.5,
                    Text,
                    fg,
                    0.58,
                )?;
            }
            if selected {
                let x = face.right - 24.;
                let y = y + 11.;
                p.fill(rect(x - 8., y - 8., 16., 16.), 8., ring, 1.);
                crate::glyphs::draw_checkmark(
                    &p.dc,
                    rect(x - 4.5, y - 4., 9., 8.),
                    rgba(0xffffff, 1.),
                )?;
            }
            m.register(bounds, action);
        }
        Ok(layout.last().unwrap().bottom + SECTION_GAP)
    }
}

fn orb_colors(tones: Tones) -> [[u32; 3]; 2] {
    if tones == Tones::SILVER {
        return [
            [0xffffff, 0xf0f0f5, 0xb9b9cf],
            [0x505363, 0x262733, 0x111117],
        ];
    }
    [
        [
            tones.accent,
            tones.high,
            lerp_rgb(tones.high, 0xfff6ea, 0.68),
        ],
        [
            lerp_rgb(tones.accent, tones.low, 0.18),
            tones.low,
            lerp_rgb(tones.low, 0x13111c, 0.56),
        ],
    ]
}

fn orb(p: &Paint, x: f32, y: f32, r: f32, colors: [u32; 3], high: bool) -> Result<()> {
    let center = Vector2 { X: x, Y: y };
    let disc = D2D1_ELLIPSE {
        point: center,
        radiusX: r,
        radiusY: r,
    };
    p.fill(
        rect(x - r - 1., y - r, r * 2. + 2., r * 2. + 2.),
        r + 1.,
        0,
        0.12,
    );
    let mut brushes = p.lyric_orbs.borrow_mut();
    unsafe {
        let rt: &ID2D1RenderTarget = &p.dc;
        if !brushes.contains_key(&colors) {
            // 固定六组双色球，封面换色只保留有限的历史画刷。
            if brushes.len() >= 20 {
                brushes.clear();
            }
            let stops = std::array::from_fn::<_, 3, _>(|i| D2D1_GRADIENT_STOP {
                position: [0., 0.56, 1.][i],
                color: rgba(colors[i], 1.),
            });
            let gradient =
                rt.CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)?;
            let brush = rt.CreateRadialGradientBrush(
                &D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES {
                    center,
                    radiusX: r * 1.52,
                    radiusY: r * 1.52,
                    ..Default::default()
                },
                None,
                &gradient,
            )?;
            brushes.insert(colors, brush);
        }
        let brush = &brushes[&colors];
        let sign = if high { 1. } else { -1. };
        brush.SetCenter(Vector2 {
            X: x + sign * r * 0.38,
            Y: y - sign * r * 0.48,
        });
        brush.SetRadiusX(r * 1.52);
        brush.SetRadiusY(r * 1.52);
        rt.FillEllipse(&disc, brush);
    }
    Ok(())
}

#[test]
fn lyric_cards_fit_narrow_and_wide_windows_without_overlap() {
    for w in [320., 509., 510., 760., 1000.] {
        let layout = cards(35., w);
        for (i, card) in layout.iter().enumerate() {
            assert!(card.left >= X && card.right <= X + w + 0.01);
            assert!(card.right - card.left >= 150.);
            for other in layout.iter().skip(i + 1) {
                assert!(card.right < other.left || card.bottom < other.top);
            }
        }
        assert_eq!(layout.last().unwrap().right, X + w);
    }
}
