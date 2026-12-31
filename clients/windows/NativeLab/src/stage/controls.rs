// 正在播放舞台左栏与共享辅助：放大封面、标题歌手、红心/定时、光学微影文字与裸图标控件。
use super::{layout::StageLayout, theme::Theme};
use crate::{
    interactions::{scaled, Kind},
    media::PlayMode,
    model::{Action, Model, Page},
    paint::{Font::*, *},
    shell::{Cmd, Panel},
    widgets::circle_button,
};
use windows::core::Result;

pub(crate) fn play_mode_glyph(mode: PlayMode) -> &'static str {
    match mode {
        PlayMode::RepeatAll => "\u{e8ee}",
        PlayMode::Shuffle => "\u{e8b1}",
        PlayMode::RepeatOne => "\u{e8ed}",
        PlayMode::Sequence => "\u{e8ab}",
    }
}

// 桥接层会用 ID 补空标签，此时仍需查找音源名称或使用协议默认名。
fn explicit_quality_label<'a>(id: &str, label: &'a str) -> Option<&'a str> {
    let label = label.trim();
    let placeholder = label.is_ascii() && label.eq_ignore_ascii_case(id.trim());
    (!label.is_empty() && !placeholder).then_some(label)
}

fn is_trial_catalog_label(label: &str) -> bool {
    let low = label.to_ascii_lowercase();
    label.contains("试听") || low.contains("trial") || low.contains("preview")
}

/// 过滤空白、ASCII 占位 ID 及含试听字样的目录标签，避免非试听曲目被目录误覆盖。
fn valid_catalog_label<'a>(id: &str, label: &'a str) -> Option<&'a str> {
    let name = explicit_quality_label(id, label)?;
    if is_trial_catalog_label(name) {
        return None;
    }
    Some(name)
}

/// 返回协议内置可识别音质键的规范中文名，未知键返回 None 以便先回退有效目录标签。
fn known_quality_label(key: &str) -> Option<&'static str> {
    match key.trim().to_ascii_lowercase().as_str() {
        "standard" | "128k" | "low" => Some("标准"),
        "higher" | "192k" | "medium" => Some("较高"),
        "aac-256" | "aac256" | "aac_256" => Some("高质量"),
        "exhigh" | "high" | "320k" | "hq" => Some("极高"),
        "alac" | "lossless" | "sq" | "flac" => Some("无损"),
        "trial" | "preview" => Some("试听"),
        "hires" | "hr" | "hi-res" | "hi_res" | "flac24bit" => Some("Hi-Res"),
        "jyeffect" | "effect" | "surround" => Some("音效"),
        "sky" | "atmos" | "dolby" | "spatial" | "immersive" => Some("全景声"),
        "jymaster" | "master" => Some("母带"),
        _ => None,
    }
}

/// 将常见协议/插件原始音质键统一映射为规范中文展示名，杜绝 `jyeffect` 等内部键名直接露出。
pub(crate) fn localized_quality_label<'a>(id: &str, label: &'a str) -> &'a str {
    explicit_quality_label(id, label)
        .or_else(|| known_quality_label(id))
        .unwrap_or("未知音质")
}

/// 底栏、托盘及菜单共用同一个选中键和标签。实际编码只有在明确降档或自有目录行时才单独显示。
pub(crate) fn playing_quality(m: &Model) -> (&str, &str) {
    use crate::online::declared_quality;
    let online = &m.online;
    let rows = &online.quality_options;
    let id = online.current_quality_id.trim();
    let actual = online.current_actual_quality_id.trim();
    let logical = declared_quality(rows, id);
    let receipt = valid_catalog_label(id, &online.current_quality_label);
    let source = m.shell.streams.get(&m.display_index())
        .and_then(|song| online.plugins.iter().find(|p| p.id == song.source));
    let label_for = |key: &str| {
        declared_quality(rows, key)
            .and_then(|q| valid_catalog_label(key, &q.label))
            .or_else(|| declared_quality(&source?.levels, key).and_then(|q| valid_catalog_label(key, &q.label)))
    };
    let name = label_for(id).or(receipt);
    let known_actual = known_quality_label(actual);
    let separate = !online.current_preview && !actual.is_empty()
        && (id.is_empty() || declared_quality(rows, actual).is_some()
            || (known_actual.is_some() && known_actual != known_quality_label(id) && known_actual != name));
    let key = if separate { actual } else { id };
    let matched = if separate { declared_quality(rows, actual) } else { logical };
    let selected = matched.map(|q| q.id.as_str()).unwrap_or_else(|| {
        if rows.is_empty() {
            let mut ids = online.qualities.iter().filter(|q| q.eq_ignore_ascii_case(key));
            if let Some(first) = ids.next() {
                if ids.next().is_none() { return first; }
            }
        }
        key
    });
    let label = if online.current_preview {
        online.preview_message()
    } else {
        let declared = if separate && !actual.eq_ignore_ascii_case(id) { label_for(actual) } else { name };
        declared.or_else(|| known_quality_label(key)).unwrap_or("未知音质")
    };
    (selected, label)
}

pub(crate) fn quality_badge_text(m: &Model, remote: bool) -> Option<String> {
    if !remote {
        return Some("本地播放".into());
    }
    if m.shell.auto_skip.failed_track == Some(m.display_index()) {
        return None;
    }
    let (id, label) = playing_quality(m);
    if !id.is_empty() || m.online.current_preview {
        return Some(label.to_owned());
    }
    let preferred = m.preferred_quality().trim();
    (m.shell.current.is_none() && !preferred.is_empty())
        .then(|| localized_quality_label(preferred, "").to_owned())
}

pub(super) fn has_quality_menu(m: &Model, remote: bool) -> bool {
    remote && m.online.supports_quality_switch && !m.online.qualities.is_empty()
}

pub(crate) fn comment_badge_text(count: usize) -> Option<String> {
    if count == 0 {
        None
    } else if count >= 100_000 {
        Some("9.9万+".into())
    } else if count >= 10_000 {
        let tenths = count / 1_000;
        Some(format!("{}.{}万", tenths / 10, tenths % 10))
    } else if count > 999 {
        Some("999+".into())
    } else {
        Some(count.to_string())
    }
}

/// 返回当前曲目来源展示名及状态指示点颜色（无任何商业平台硬编码）。
pub(super) fn source_display(m: &Model, id: usize, current: bool, remote: bool) -> (&str, u32) {
    if let Some(plugin) = m
        .shell
        .streams
        .get(&id)
        .and_then(|s| m.online.plugins.iter().find(|p| p.id == s.source))
    {
        let dot = if plugin.logged_in { 0x38bc7a } else { 0x5e9eff };
        return (plugin.name.as_str(), dot);
    }
    if !current {
        ("Coda-Omni", 0x8e95a6)
    } else if remote {
        ("在线音乐", 0x5e9eff)
    } else {
        ("本地音乐", 0x8e95a6)
    }
}

/// 无底条光学自适应护字：深色舞台附极轻暗影、浅色舞台附极轻透白晕边。
#[allow(clippy::too_many_arguments)]
pub(super) fn stage_text(
    p: &Paint,
    text: &str,
    r: Rect,
    size: f32,
    font: Font,
    col: u32,
    alpha: f32,
    light: bool,
) -> Result<()> {
    if text.is_empty() || alpha <= 0.001 {
        return Ok(());
    }
    let (halo_col, halo_alpha, dy) = if light {
        (0xffffff, (0.34 * alpha).min(0.42), 0.8)
    } else {
        (0x000000, (0.30 * alpha).min(0.36), 1.0)
    };
    let shifted = Rect {
        top: r.top + dy,
        bottom: r.bottom + dy,
        ..r
    };
    p.text(text, shifted, size, font, halo_col, halo_alpha)?;
    p.text(text, r, size, font, col, alpha)
}

/// 零背景裸图标键：静息态无框无底，仅带极轻光学微影；悬停/按压时呈柔和圆形反馈。
#[allow(clippy::too_many_arguments)]
pub(super) fn stage_bare_button(
    p: &Paint,
    m: &mut Model,
    action: Action,
    r: Rect,
    glyph: &str,
    color: u32,
    alpha: f32,
    size: f32,
    hover_tint: u32,
    active_tint: u32,
    active_alpha: f32,
    light: bool,
) -> Result<()> {
    m.register(r, action);
    let (_, hover, press) = m.effect(Kind::Circle, action, r);
    let scale = 1. + 0.09 * hover - 0.09 * press;
    let face = scaled(r, scale, 0.);
    let radius = (face.bottom - face.top) * 0.5;
    if active_alpha > 0.001 {
        p.fill(face, radius, active_tint, active_alpha);
    }
    if hover > 0.001 || press > 0.001 {
        let base_hover = if light { 0.06 } else { 0.09 };
        let feedback = (base_hover * hover + 0.06 * press) * alpha.max(0.65);
        p.fill(face, radius, hover_tint, feedback);
    }
    stage_text(
        p,
        glyph,
        face,
        size * scale,
        Icon,
        color,
        (alpha + 0.14 * hover).min(1.),
        light,
    )
}

pub(super) fn render_left_column(
    p: &Paint,
    m: &mut Model,
    layout: &StageLayout,
    theme: Theme,
    id: usize,
    current: bool,
) -> Result<()> {
    let light = theme.light;
    let ink = theme.ink;
    let hover_tint = if light { 0x141620 } else { 0xffffff };
    let cover = layout.cover;
    let side = layout.side;

    // 封面多层柔和投影，对齐深浅双主题画幅。
    for i in 0..12 {
        let d = i as f32 * 3.0;
        p.fill(
            rect(
                cover.left - d,
                cover.top + 18. - d,
                side + 2. * d,
                side + 2. * d,
            ),
            16. + d,
            0,
            0.016 * (-0.5 * (d / 16.).powi(2)).exp(),
        );
    }
    let has_cover = m.demo() || p.albums.bitmap(id, false).is_some();
    super::theme::sleeve(p, cover, if current { m.info(id).0 } else { "" })?;
    if !has_cover {
        p.text("\u{e8d6}", cover, 62., Icon, 0xffffff, 54. / 255.)?;
    }
    if current && m.crossfade < 1. {
        super::history(p, m, cover, 16., false)?;
    }
    if has_cover {
        p.image(id, cover, 16., false, m.crossfade)?;
    }

    // 纯净左栏信息行：曲名、歌手 · 专辑、红心与睡眠定时。
    let top = layout.top;
    let x = layout.x;
    let right = layout.right;
    let span = layout.span;
    let (title, fallback_artist) = m.info(id);
    let title = title.to_owned();
    let (has_track, artist_t, album_t) = match m.media.tracks.get(id) {
        Some(t) => (true, t.artist.trim().to_owned(), t.album.trim().to_owned()),
        None => (false, fallback_artist.trim().to_owned(), String::new()),
    };
    let text_w = (span - 76.).max(1.);
    let subtitle = rect(x, top + 29., text_w, 22.);
    stage_text(
        p,
        &title,
        rect(x, top, text_w, 28.),
        20.,
        Bold,
        ink,
        theme.primary,
        light,
    )?;
    let cap = if !artist_t.is_empty()
        && !album_t.is_empty()
        && p.measure_width(&artist_t, 13.5, Text)
            + p.measure_width(" · ", 13.5, Text)
            + p.measure_width(&album_t, 13.5, Text)
            > text_w
    {
        Some(0.58)
    } else {
        None
    };
    let seg = crate::pages::badges::subtitle_link_rects(p, subtitle, 13.5, &artist_t, &album_t, cap);
    let (can_artist, can_album) = {
        let stream_opt = m.shell.streams.get(&id);
        (
            has_track && !artist_t.is_empty() && stream_opt.is_none_or(|s| s.artist_shelf().is_some()),
            has_track && !album_t.is_empty() && stream_opt.is_none_or(|s| s.album_shelf().is_some()),
        )
    };

    if let Some(draw) = seg.artist_draw {
        if let Some(hit) = seg.artist.filter(|_| can_artist) {
            let artist_action = Action::Do(Cmd::Go(Page::Artist(id)));
            let (_, h, pr) = m.effect(Kind::Button, artist_action, hit);
            let a = (theme.secondary + 0.24 * h - 0.14 * pr).clamp(0., 1.);
            stage_text(
                p,
                &artist_t,
                draw,
                13.5,
                Text,
                if h > 0.25 { ink } else { theme.sub },
                a,
                light,
            )?;
            m.register(hit, artist_action);
        } else {
            stage_text(p, &artist_t, draw, 13.5, Text, theme.sub, theme.secondary, light)?;
        }
    }
    if let Some(sep_r) = seg.sep {
        stage_text(p, " · ", sep_r, 13.5, Text, theme.sub, theme.secondary, light)?;
    }
    if let Some(draw) = seg.album_draw {
        if let Some(hit) = seg.album.filter(|_| can_album) {
            let album_action = Action::Do(Cmd::Go(Page::Album(id)));
            let (_, h, pr) = m.effect(Kind::Button, album_action, hit);
            let a = (theme.secondary + 0.24 * h - 0.14 * pr).clamp(0., 1.);
            stage_text(
                p,
                &album_t,
                draw,
                13.5,
                Text,
                if h > 0.25 { ink } else { theme.sub },
                a,
                light,
            )?;
            m.register(hit, album_action);
        } else {
            stage_text(p, &album_t, draw, 13.5, Text, theme.sub, theme.secondary, light)?;
        }
    }
    if current {
        let liked = m.favorite_checked(id);
        let (heart_col, heart_a) = if liked {
            (0xfa2d48, 1.)
        } else if light {
            (0x181b26, 136. / 255.)
        } else {
            (0xffffff, 144. / 255.)
        };
        circle_button(
            p,
            m,
            Action::Do(Cmd::Favorite(id)),
            rect(right - 70., top + 8., 34., 34.),
            if liked { "\u{eb52}" } else { "\u{eb51}" },
            heart_col,
            heart_a,
            17.5,
            hover_tint,
            light,
        )?;
    }
    let sleep_rect = rect(right - 34., top + 8., 34., 34.);
    let sleep_on = m.media.sleep_left() > 0;
    let active_bg = if light { 24. / 255. } else { 40. / 255. };
    stage_bare_button(
        p,
        m,
        Action::Do(Cmd::Pop(Panel::Sleep)),
        sleep_rect,
        "\u{e9d2}",
        if sleep_on { ink } else { theme.sub },
        if sleep_on {
            theme.primary
        } else {
            theme.secondary
        },
        16.,
        hover_tint,
        ink,
        if sleep_on { active_bg } else { 0. },
        light,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::media::Track;
    use windows::{
        core::Interface,
        Win32::{
            Foundation::HMODULE,
            Graphics::{
                Direct2D::{Common::*, *},
                Direct3D::*,
                Direct3D11::*,
                Dxgi::{Common::DXGI_FORMAT_B8G8R8A8_UNORM, IDXGIDevice},
            },
        },
    };

    #[test]
    fn stage_subtitle_splits_artist_and_album_into_exact_independent_hotspots() -> Result<()> {
        unsafe {
            let mut device = None;
            D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_WARP,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                None,
            )?;
            let dxgi: IDXGIDevice = device.unwrap().cast()?;
            let dc = D2D1CreateDevice(&dxgi, None)?
                .CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?;
            let target = dc.CreateBitmap(
                D2D_SIZE_U { width: 1300, height: 840 },
                None,
                0,
                &D2D1_BITMAP_PROPERTIES1 {
                    pixelFormat: D2D1_PIXEL_FORMAT {
                        format: DXGI_FORMAT_B8G8R8A8_UNORM,
                        alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                    },
                    dpiX: 96.0,
                    dpiY: 96.0,
                    bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET,
                    ..Default::default()
                },
            )?;
            dc.SetTarget(&target);
            let paint = Paint::new(&dc)?;
            let mut m = Model::new();
            m.media.tracks.push(Track {
                path: "song.flac".into(),
                title: "对嘴".into(),
                artist: "周笔畅".into(),
                album: "Unlock".into(),
                duration: 210.0,
            });
            m.media.queue = vec![0];
            m.media.current = 0;
            let layout = StageLayout::compute(1300., 840.);
            let theme = Theme::new(0.2);

            dc.BeginDraw();
            dc.Clear(None);
            render_left_column(&paint, &mut m, &layout, theme, 0, true)?;
            dc.EndDraw(None, None)?;

            let artist_r = m
                .hotspots
                .iter()
                .find(|(_, a)| *a == Action::Do(Cmd::Go(Page::Artist(0))))
                .expect("歌手段必须注册独立热点")
                .0;
            let album_r = m
                .hotspots
                .iter()
                .find(|(_, a)| *a == Action::Do(Cmd::Go(Page::Album(0))))
                .expect("专辑段必须注册独立热点")
                .0;

            assert!(artist_r.right < album_r.left, "歌手与专辑之间应留出不可点击的 ' · ' 分隔符");
            let sep_mid_x = (artist_r.right + album_r.left) * 0.5;
            let mid_y = (artist_r.top + artist_r.bottom) * 0.5;
            assert_eq!(m.hit(sep_mid_x, mid_y), None, "分隔符 ' · ' 不可点击");

            let trailing_x = album_r.right + 12.0;
            assert!(trailing_x < layout.x + layout.span - 76.0);
            assert_eq!(m.hit(trailing_x, mid_y), None, "专辑右侧空白区域不可点击");

            assert_eq!(
                m.hit(artist_r.left + 4.0, mid_y),
                Some(Action::Do(Cmd::Go(Page::Artist(0))))
            );
            assert_eq!(
                m.hit(album_r.left + 4.0, mid_y),
                Some(Action::Do(Cmd::Go(Page::Album(0))))
            );
            Ok(())
        }
    }
}
