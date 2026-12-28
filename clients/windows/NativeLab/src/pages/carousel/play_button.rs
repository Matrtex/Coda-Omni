// 渲染对齐原版 CardPlayButton 的卡片悬浮液态玻璃播放钮与正在播放三柱律动声波。
use super::{shelves::Item, *};
use crate::{
    glass,
    interactions::{scaled, Kind},
};
use windows::Win32::Graphics::Direct2D::{Common::*, *};
use windows_numerics::Vector2;

fn argb_color(argb: u32, opacity: f32) -> D2D1_COLOR_F {
    let a = ((argb >> 24) as f32 / 255.) * opacity;
    rgba(argb & 0x00ff_ffff, a)
}

fn vertical_brush<const N: usize>(
    p: &Paint,
    r: Rect,
    stops: [(f32, u32); N],
    opacity: f32,
) -> Result<ID2D1LinearGradientBrush> {
    let items = stops.map(|(position, argb)| D2D1_GRADIENT_STOP {
        position,
        color: argb_color(argb, opacity),
    });
    unsafe {
        let rt: &ID2D1RenderTarget = &p.dc;
        let coll =
            rt.CreateGradientStopCollection(&items, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)?;
        p.dc.CreateLinearGradientBrush(
            &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                startPoint: Vector2 {
                    X: r.left,
                    Y: r.top,
                },
                endPoint: Vector2 {
                    X: r.left,
                    Y: r.bottom,
                },
            },
            None,
            &coll,
        )
    }
}

/// 判断卡片对应曲目或歌单是否正处于播放态，播放态常驻显示三柱律动声波。
pub(super) fn is_item_playing(m: &Model, item: Item) -> bool {
    if !m.playing() {
        return false;
    }
    let current = m.display_index();
    if current == usize::MAX {
        return false;
    }
    match item {
        Item::Local(i) => current == i,
        Item::Remote(i) => m.online.recommend.get(i).is_some_and(|song| {
            m.shell.current.as_ref().is_some_and(|(id, cur)| {
                *id == current && cur.source == song.source && cur.id == song.id
            })
        }),
        Item::LocalList(i) => m.media.queue_matches_playlist(i, current),
        Item::Shelf(i, result) => {
            let shelves = if result {
                &m.online.results
            } else {
                &m.online.shelves
            };
            shelves.get(i).is_some_and(|s| m.online.card_is_playing(s))
        }
        Item::Discovery(i) => m
            .online
            .discovery
            .get(i)
            .is_some_and(|s| m.online.card_is_playing(s)),
    }
}

/// 为卡片播放钮解析点击动作：正在播放时切换暂停/继续，曲目卡直接起播，歌单卡进入或起播。
pub(super) fn play_action(m: &Model, item: Item, fallback: Action, playing: bool) -> Action {
    if playing {
        return Action::Toggle;
    }
    match item {
        Item::Local(i) if m.demo() => Action::Select(i),
        Item::Local(i) => Action::Do(Cmd::Play(i)),
        Item::Remote(i) => Action::Do(Cmd::Remote(i, true)),
        Item::LocalList(i) => Action::Do(Cmd::PlayLocalList(i)),
        Item::Shelf(i, result) => {
            let list = if result {
                &m.online.results
            } else {
                &m.online.shelves
            };
            if list
                .get(i)
                .is_some_and(|s| matches!(s.kind.as_str(), "album" | "playlist" | "liked"))
            {
                Action::Do(Cmd::PlayShelf(i, result))
            } else {
                fallback
            }
        }
        Item::Discovery(i) => Action::Do(Cmd::PlayDiscovery(i)),
    }
}

pub(super) fn loading(m: &Model, action: Action) -> bool {
    let shelf = match action {
        Action::Do(Cmd::PlayShelf(i, true)) => m.online.results.get(i),
        Action::Do(Cmd::PlayShelf(i, false)) => m.online.shelves.get(i),
        Action::Do(Cmd::PlayDiscovery(i)) => m.online.discovery.get(i),
        _ => None,
    };
    shelf.is_some_and(|s| m.online.card_loading(s))
}
impl Scene {
    /// 在 Direct2D 通道内绘制与统一玻璃配方同源的 34×34 悬浮播控圆钮，兼容横排模糊录制。
    pub(super) fn card_play_button(
        &self,
        m: &mut Model,
        base: Rect,
        action: Action,
        opacity: f32,
        playing: bool,
    ) -> Result<()> {
        let opacity = opacity.clamp(0., 1.);
        if opacity <= 0.01 {
            return Ok(());
        }
        let (_, hover, press) = m.effect(Kind::Button, action, base);
        let btn_scale = 1. + 0.16 * hover - 0.10 * press;
        let tri_scale = 1. + 0.10 * hover - 0.06 * press;
        let face = scaled(base, btn_scale, 0.);
        let half = 0.5 * (face.right - face.left).min(face.bottom - face.top);
        let standalone = glass::standalone(m.light);
        let (fg_col, fg_alpha) = glass::ink(m.light, false);

        if opacity < 0.995 {
            self.p.layer(
                Rect {
                    left: face.left - 4.,
                    top: face.top - 4.,
                    right: face.right + 4.,
                    bottom: face.bottom + 6.,
                },
                0.,
                opacity,
            )?;
        }

        let draw_result = (|| -> Result<()> {
            let shadow = Rect {
                left: face.left - 0.5,
                top: face.top + 1.8,
                right: face.right + 0.5,
                bottom: face.bottom + 2.8,
            };
            self.p.fill(
                shadow,
                half + 0.5,
                0x000000,
                if m.light { 0.12 } else { 0.30 },
            );

            let circle = D2D1_ROUNDED_RECT {
                rect: face,
                radiusX: half,
                radiusY: half,
            };
            let face_brush = vertical_brush(&self.p, face, standalone.face, 1.)?;
            let sheen_brush = vertical_brush(&self.p, face, standalone.sheen, 1.)?;
            let rim_brush = vertical_brush(&self.p, face, standalone.rim, 1.)?;
            unsafe {
                self.p.dc.FillRoundedRectangle(&circle, &face_brush);
                self.p.dc.FillRoundedRectangle(&circle, &sheen_brush);
            }

            let response = (0.35 * hover * (1. - press) + 0.85 * press).clamp(0., 1.);
            if response > 0.005 {
                let press_a = ((standalone.press >> 24) as f32 / 255.) * response;
                self.p
                    .fill(face, half, standalone.press & 0x00ff_ffff, press_a);
            }

            let inset = 0.425;
            let rim_rect = D2D1_ROUNDED_RECT {
                rect: Rect {
                    left: face.left + inset,
                    top: face.top + inset,
                    right: face.right - inset,
                    bottom: face.bottom - inset,
                },
                radiusX: (half - inset).max(0.),
                radiusY: (half - inset).max(0.),
            };
            unsafe {
                self.p
                    .dc
                    .DrawRoundedRectangle(&rim_rect, &rim_brush, 0.85, None);
            }

            if loading(m, action) {
                self.p.spinner(
                    (face.left + face.right) / 2.,
                    (face.top + face.bottom) / 2.,
                    15.,
                    1.6,
                    m.loading,
                    m.light,
                    1.,
                )?;
            } else if playing {
                self.p.draw_or_record_wave(
                    face,
                    m.playing(),
                    m.time(),
                    rgba(fg_col, fg_alpha),
                )?;
            } else {
                // play.fill 轮廓在 24×24 视口内已自带视觉右偏，叠加轻量比例偏移使三角墨色重心精准居中。
                let shift = 0.45 * tri_scale;
                let glyph_box = Rect {
                    left: face.left + shift,
                    right: face.right + shift,
                    ..face
                };
                self.p.text(
                    "\u{e768}",
                    glyph_box,
                    13.5 * tri_scale,
                    Icon,
                    fg_col,
                    fg_alpha,
                )?;
            }
            Ok(())
        })();

        if opacity < 0.995 {
            self.p.pop();
        }
        draw_result?;
        m.register(
            base,
            if loading(m, action) {
                Action::Do(Cmd::Block)
            } else {
                action
            },
        );
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        media::{Playlist, Track},
        online::Song,
    };
    use std::path::PathBuf;

    #[test]
    fn play_button_resolves_playing_state_and_actions() {
        let mut m = Model::new();
        m.media.tracks.push(Track {
            path: PathBuf::from("C:/a.flac"),
            title: "曲目一".into(),
            artist: "歌手".into(),
            album: "专辑".into(),
            duration: 180.,
        });
        m.media.playlists.push(Playlist {
            name: "我的本地".into(),
            tracks: vec![0],
            ..Default::default()
        });
        m.media.queue = vec![0];
        m.media.current = 0;
        m.media.playing = true;

        assert!(is_item_playing(&m, Item::Local(0)));
        assert!(is_item_playing(&m, Item::LocalList(0)));
        assert_eq!(
            play_action(
                &m,
                Item::Local(0),
                Action::Do(Cmd::Go(Page::Album(0))),
                true
            ),
            Action::Toggle
        );

        m.media.playing = false;
        assert!(!is_item_playing(&m, Item::Local(0)));
        assert_eq!(
            play_action(
                &m,
                Item::Local(0),
                Action::Do(Cmd::Go(Page::Album(0))),
                false
            ),
            Action::Do(Cmd::Play(0))
        );
        assert_eq!(
            play_action(
                &m,
                Item::LocalList(0),
                Action::Do(Cmd::Go(Page::Playlist(0))),
                false
            ),
            Action::Do(Cmd::PlayLocalList(0))
        );

        let mut song = Song::default();
        song.source = "alpha".into();
        song.id = "s1".into();
        m.online.recommend.push(song.clone());
        m.shell.current = Some((0, song));
        m.media.playing = true;
        assert!(is_item_playing(&m, Item::Remote(0)));
        assert_eq!(
            play_action(&m, Item::Remote(0), Action::Do(Cmd::Remote(0, true)), false),
            Action::Do(Cmd::Remote(0, true))
        );
    }

    #[test]
    fn large_local_playlist_membership_cache_is_exact_and_fast() {
        let mut m = Model::new();
        let count = 10_000usize;
        m.media.tracks = (0..count + 1)
            .map(|i| Track {
                path: PathBuf::from(format!("C:/t{i}.flac")),
                title: format!("T{i}"),
                artist: "A".into(),
                album: "B".into(),
                duration: 180.,
            })
            .collect();
        m.media.playlists.push(Playlist {
            name: "万首匹配".into(),
            tracks: (0..count).collect(),
            ..Default::default()
        });
        m.media.playlists.push(Playlist {
            name: "缺少末首".into(),
            tracks: (0..count - 1).collect(),
            ..Default::default()
        });
        m.media.queue = (0..count).collect();
        m.media.current = count - 1;
        m.media.playing = true;

        assert!(is_item_playing(&m, Item::LocalList(0)));
        assert!(!is_item_playing(&m, Item::LocalList(1)));
        // 连续多次查询命中缓存且切歌到同队列内其他曲目保持正确。
        m.media.current = 42;
        for _ in 0..32 {
            assert!(is_item_playing(&m, Item::LocalList(0)));
            assert!(!is_item_playing(&m, Item::LocalList(1)));
        }
        // 队列新增歌单外曲目后缓存自动失效并返回 false。
        m.media.enqueue(count);
        assert!(!is_item_playing(&m, Item::LocalList(0)));
        // 将该曲加入歌单后缓存刷新并重新匹配。
        m.media.add_to_playlist(0, count);
        assert!(is_item_playing(&m, Item::LocalList(0)));
    }
}
