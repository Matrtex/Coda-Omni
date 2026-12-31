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
        let pair = m.shell.prefs.lyric_pair();
        let label = if pair[0] == DesktopLyricsPreset::AlbumDynamic {
            "跟随封面".to_owned()
        } else {
            format!("深底 · {}  ×  浅底 · {}", pair[0].label(), pair[1].label())
        };
        self.p.text(
            "桌面歌词配色",
            rect(X + 20., top, 108., 28.),
            14.,
            Semi,
            ink(m),
            1.,
        )?;
        index::right(
            &self.p,
            &label,
            rect(X + 132., top, self.w - X - 184., 28.),
            11.5,
            Mono,
            index::muted(m),
        )?;
        let width = (self.w - X - 36.).max(320.);
        self.p.text(
            "左球亮字（深底）· 右球深字（浅底），点单球可混搭",
            rect(X + 20., top + 25., (width - 40.).max(260.), 21.),
            12.,
            Text,
            index::muted(m),
            1.,
        )?;
        let layout = cards(top + 54., width);
        for (preset, bounds) in DesktopLyricsPreset::ALL.into_iter().zip(layout) {
            if !visible_in_viewport(bounds.top, bounds.bottom, self.h) {
                continue;
            }
            let album = preset == DesktopLyricsPreset::AlbumDynamic;
            let fg = ink(m);
            let ring = index::red(m);
            let p = &self.p;
            // 六张双球主题卡仅响应左右单球点击，整卡/文字空白区无灰底悬停、无手型指针、点击无反应；末行「跟随封面」保持整行交互。
            let face = if album {
                let action = Action::Do(Cmd::DesktopColorPreset(preset));
                let (_, hover, press) = m.effect(Kind::Button, action, bounds);
                let face = scaled(bounds, 1. - press * 0.012, 0.);
                p.fill(face, 15., index::paper(m), 1.);
                p.fill(face, 15., fg, hover * 0.04 + press * 0.04);
                m.register(bounds, action);
                face
            } else {
                p.fill(bounds, 15., index::paper(m), 1.);
                bounds
            };
            let center = if album {
                face.left + 64.
            } else {
                (face.left + face.right) * 0.5
            };
            // 窄卡让日月和标题错行，避免左球下方图标压住名称。
            let narrow = bounds.right - bounds.left < 240.;
            let cy = face.top
                + if album {
                    ALBUM_HEIGHT * 0.5
                } else if narrow {
                    36.
                } else {
                    42.
                };
            let radius = if album { 18. } else { 25. };
            if album {
                let id = m.display_index();
                if let Some(grid) = p.albums.cover_grid(id) {
                    m.lyric_album.remember(id, grid);
                }
            }
            let tones = preset.tones(m);
            let colors = if album && m.lyric_album.current(m.display_index()).is_none() {
                [
                    [0x99c8ff, 0xe0caff, 0xffe5bc],
                    [0x61c9c7, 0x3a538c, 0x352047],
                ]
            } else {
                orb_colors(tones)
            };
            for (j, colors) in colors.into_iter().enumerate() {
                let cx = center + (2. * j as f32 - 1.) * (radius + if album { 9. } else { 11. });
                let hit = rect(cx - 28., cy - 28., 56., 56.);
                if !album {
                    let a = Action::Do(Cmd::DesktopOrb(preset, j == 1));
                    m.register(hit, a);
                    let (_, h, d) = m.effect(Kind::Circle, a, hit);
                    p.fill(
                        rect(cx - 30., cy - 30., 60., 60.),
                        30.,
                        ring,
                        h * 0.10 + d * 0.08,
                    );
                    if pair[j] == preset {
                        p.fill(rect(cx - 28.5, cy - 28.5, 57., 57.), 28.5, ring, 1.);
                        p.fill(rect(cx - 27., cy - 27., 54., 54.), 27., index::paper(m), 1.);
                    }
                }
                orb(p, cx, cy, radius, colors, j == 0)?;
                if !album && pair[j] == preset {
                    p.lyric_marker(cx, cy + 38., j == 1, fg)?;
                }
            }
            let x = face.left + if album { 126. } else { 15. };
            let y = if album {
                cy - 11.
            } else if narrow {
                face.bottom - 27.
            } else {
                face.bottom - 32.
            };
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
            if album && pair[0] == preset {
                let x = face.right - 24.;
                let y = y + 11.;
                crate::glyphs::draw_checkmark(
                    &p.dc,
                    rect(x - 6., y - 5.5, 12., 11.),
                    rgba(ring, 1.),
                )?;
            }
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
