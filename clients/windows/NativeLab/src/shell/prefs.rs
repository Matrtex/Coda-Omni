// 用户偏好配置结构与默认值定义，以及音频缓存和离线诊断命令处理。
use super::Cmd;
use crate::model::Model;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// 桌面悬浮歌词呈现样式，默认经典居中，可选左侧鱼眼圆柱透视堆叠。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DesktopLyricsStyle {
    #[default]
    Classic,
    LeftFisheye,
}

impl DesktopLyricsStyle {
    pub fn label(self) -> &'static str {
        match self {
            Self::Classic => "经典居中",
            Self::LeftFisheye => "左侧鱼眼",
        }
    }

    pub fn toggle(self) -> Self {
        match self {
            Self::Classic => Self::LeftFisheye,
            Self::LeftFisheye => Self::Classic,
        }
    }
}

/// 兼容旧版配色标识，缺失字段默认采用无彩色灰白。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DesktopLyricsPreset {
    #[default]
    #[serde(alias = "pure_moon")]
    Silver,
    #[serde(alias = "warm_gold")]
    Ember,
    Sakura,
    Grove,
    #[serde(alias = "clear_cyan")]
    Ocean,
    Iris,
    AlbumDynamic,
}

impl DesktopLyricsPreset {
    pub const ALL: [Self; 7] = [
        Self::Silver,
        Self::Ember,
        Self::Sakura,
        Self::Grove,
        Self::Ocean,
        Self::Iris,
        Self::AlbumDynamic,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Silver => "极简灰白",
            Self::Ember => "晨曦暖金",
            Self::Sakura => "珊瑚樱粉",
            Self::Grove => "森林翡翠",
            Self::Ocean => "海洋冰蓝",
            Self::Iris => "丁香紫霞",
            Self::AlbumDynamic => "跟随封面",
        }
    }
}

/// 桌面悬浮歌词字号缩放范围与三档快捷预设（小 / 中 / 大）。
pub const DESKTOP_FONT_SCALE_MIN: f32 = 0.75;
pub const DESKTOP_FONT_SCALE_MAX: f32 = 1.60;
pub const DESKTOP_FONT_SCALE_PRESETS: [(&str, u16); 3] = [("小", 85), ("中", 100), ("大", 125)];

pub fn normalize_desktop_font_scale(scale: f32) -> f32 {
    if scale.is_finite() {
        scale.clamp(DESKTOP_FONT_SCALE_MIN, DESKTOP_FONT_SCALE_MAX)
    } else {
        1.0
    }
}

pub fn normalize_fisheye_size(size: Option<(u16, u16)>) -> Option<(u16, u16)> {
    size.map(|(w, h)| (w.clamp(260, 960), h.clamp(190, 2400)))
}

#[derive(Serialize, Deserialize)]
#[serde(default)]
pub struct Prefs {
    pub offset: i32,
    pub dark: bool,
    pub tray: bool,
    pub exit: bool,
    pub pinned: bool,
    pub desktop: bool,
    pub desktop_style: DesktopLyricsStyle,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub desktop_pair: Option<[DesktopLyricsPreset; 2]>,
    pub desktop_color_preset: DesktopLyricsPreset,
    pub desktop_font_scale: f32,
    pub desktop_fisheye_size: Option<(u16, u16)>,
    pub hotkeys: bool,
    pub seconds: f64,
    pub platform_qualities: HashMap<String, String>,
    pub source: String,
    pub primary_source: String,
    pub source_order: Vec<String>,
    pub compact: bool,
    pub show_lyrics: bool,
    pub favorites_sort: crate::media::FavoriteSort,
    pub eco_glass: bool,
    #[serde(deserialize_with = "read_ui_scale")]
    pub ui_scale: u16,
    pub animation_fps: crate::gpu::AnimationFps,
    pub play_mode: Option<crate::media::PlayMode>,
    pub search_history: Vec<String>,
    pub audio_cache_enabled: bool,
    pub audio_cache_max_mb: u32,
}

fn read_ui_scale<'de, D: serde::Deserializer<'de>>(d: D) -> Result<u16, D::Error> {
    let value = serde_json::Value::deserialize(d)?;
    Ok(value
        .as_u64()
        .and_then(|n| u16::try_from(n).ok())
        .map_or(0, crate::ui_scale::normalize))
}

impl Default for Prefs {
    fn default() -> Self {
        Self {
            dark: true,
            show_lyrics: true,
            eco_glass: false,
            tray: false,
            exit: false,
            pinned: false,
            desktop: false,
            desktop_style: DesktopLyricsStyle::Classic,
            desktop_pair: None,
            desktop_color_preset: DesktopLyricsPreset::default(),
            desktop_font_scale: 1.0,
            desktop_fisheye_size: None,
            hotkeys: false,
            compact: false,
            seconds: 0.,
            offset: 0,
            platform_qualities: Default::default(),
            source: String::new(),
            primary_source: String::new(),
            source_order: Vec::new(),
            favorites_sort: Default::default(),
            ui_scale: 0,
            animation_fps: Default::default(),
            play_mode: None,
            search_history: Vec::new(),
            audio_cache_enabled: true,
            audio_cache_max_mb: crate::media::audio_cache::DEFAULT_CACHE_MAX_MB,
        }
    }
}

impl Model {
    pub fn show_desktop_lyrics_menu(&mut self, anchor: Option<(f32, f32)>) {
        self.shell.track_menu_anchor = anchor;
        self.shell.track_menu_rect = None;
        self.show_panel(super::Panel::DesktopLyricsMenu);
    }

    pub(super) fn handle_settings_extra_cmd(&mut self, c: Cmd) -> bool {
        match c {
            Cmd::UiScale(pct) => {
                if self.shell.panel == Some(super::Panel::ScaleMenu) {
                    self.hide_panel();
                }
                let pct = crate::ui_scale::normalize(pct);
                if self.shell.prefs.ui_scale != pct {
                    self.shell.prefs.ui_scale = pct;
                    self.save();
                }
                true
            }
            Cmd::ExportLogs => {
                self.shell.notice("正在后台导出脱敏诊断日志…");
                self.online.export_diagnostics();
                true
            }
            Cmd::OpenLogsDir => {
                crate::diag_log::open_logs_dir_async();
                true
            }
            Cmd::AudioCacheToggle => {
                self.shell.prefs.audio_cache_enabled = !self.shell.prefs.audio_cache_enabled;
                if let Some(cache) = &self.shell.audio_cache {
                    cache.configure(
                        self.shell.prefs.audio_cache_enabled,
                        self.shell.prefs.audio_cache_max_mb,
                    );
                }
                self.save();
                if self.page != crate::model::Page::Settings {
                    self.shell.notice(if self.shell.prefs.audio_cache_enabled {
                        "已开启音频磁盘缓存"
                    } else {
                        "已关闭音频磁盘缓存"
                    });
                }
                true
            }
            Cmd::AudioCacheCap(mb) => {
                let norm = crate::media::audio_cache::normalize_cap_mb(mb);
                if self.shell.prefs.audio_cache_max_mb != norm {
                    self.shell.prefs.audio_cache_max_mb = norm;
                    if let Some(cache) = &self.shell.audio_cache {
                        cache.configure(self.shell.prefs.audio_cache_enabled, norm);
                    }
                    self.save();
                }
                true
            }
            Cmd::DesktopStyle(style) => {
                if self.shell.panel == Some(super::Panel::DesktopLyricsMenu) {
                    self.dismiss_track_menu_now();
                }
                if self.shell.prefs.desktop_style != style {
                    self.shell.prefs.desktop_style = style;
                    self.save();
                    if self.page != crate::model::Page::Settings {
                        self.shell.notice(match style {
                            DesktopLyricsStyle::Classic => "桌面歌词已切换为经典居中模式",
                            DesktopLyricsStyle::LeftFisheye => "桌面歌词已切换为左侧鱼眼模式",
                        });
                    }
                }
                true
            }
            Cmd::DesktopColorPreset(preset) | Cmd::DesktopOrb(preset, _) => {
                if self.shell.panel == Some(super::Panel::DesktopLyricsMenu) {
                    self.dismiss_track_menu_now();
                }
                let p = &mut self.shell.prefs;
                let before = p.lyric_pair();
                if preset == DesktopLyricsPreset::AlbumDynamic {
                    p.desktop_pair = Some(p.fixed_pair());
                    p.desktop_color_preset = preset;
                } else {
                    let pair = if let Cmd::DesktopOrb(_, right) = c {
                        let mut pair = p.fixed_pair();
                        pair[right as usize] = preset;
                        pair
                    } else {
                        [preset; 2]
                    };
                    p.desktop_color_preset = pair[0];
                    p.desktop_pair = (pair[0] != pair[1]).then_some(pair);
                }
                if before != p.lyric_pair() {
                    self.save();
                    if self.page != crate::model::Page::Settings {
                        self.shell
                            .notice(format!("桌面歌词配色已切换为「{}」", preset.label()));
                    }
                }
                true
            }
            Cmd::DesktopFontScale(pct) => {
                if self.shell.panel == Some(super::Panel::DesktopLyricsMenu) {
                    self.dismiss_track_menu_now();
                }
                let next = normalize_desktop_font_scale(pct as f32 / 100.0);
                if (self.shell.prefs.desktop_font_scale - next).abs() > 0.001 {
                    self.shell.prefs.desktop_font_scale = next;
                    self.save();
                    self.shell.notice(format!(
                        "桌面歌词字号已调为 {}%",
                        (next * 100.0).round() as u32
                    ));
                }
                true
            }
            Cmd::AudioCacheClear => {
                self.hide_panel();
                if let Some(cache) = &self.shell.audio_cache {
                    cache.clear();
                }
                self.shell.notice("已清空音频缓存");
                true
            }
            Cmd::ImportPlaylists
            | Cmd::ExportAllPlaylists
            | Cmd::ExportPlaylist(_)
            | Cmd::PickDraftCover
            | Cmd::PickPlaylistCover(_) => {
                self.shell.pending = Some(c);
                true
            }
            Cmd::ClearDraftCover => {
                self.shell.draft_playlist_cover = None;
                self.shell.bump_ui_rev();
                self.shell.notice("已移除新建歌单封面，恢复默认");
                true
            }
            Cmd::ClearPlaylistCover(i) => {
                match self.media.set_playlist_cover(i, None) {
                    Ok(()) => {
                        self.shell.cached = None;
                        self.shell.bump_ui_rev();
                        self.shell.notice("已移除自选封面，恢复默认封面");
                    }
                    Err(err) => self.shell.notice(err),
                }
                true
            }
            Cmd::MovePlaylistTrack(pl, from, delta) => {
                if let Some(to) = from.checked_add_signed(delta as isize) {
                    if self.media.move_playlist_track(pl, from, to) {
                        self.shell.cached = None;
                        self.shell.bump_ui_rev();
                    }
                }
                self.hide_panel();
                true
            }
            _ => false,
        }
    }
}

// 老版只有整卡字段。跟随封面期间保留上一次手选的两侧，方便退出后继续混搭。
impl Prefs {
    pub fn fixed_pair(&self) -> [DesktopLyricsPreset; 2] {
        use DesktopLyricsPreset::*;
        self.desktop_pair
            .filter(|v| !v.contains(&AlbumDynamic))
            .unwrap_or_else(|| {
                [if self.desktop_color_preset == AlbumDynamic {
                    Silver
                } else {
                    self.desktop_color_preset
                }; 2]
            })
    }
    pub fn lyric_pair(&self) -> [DesktopLyricsPreset; 2] {
        if self.desktop_color_preset == DesktopLyricsPreset::AlbumDynamic {
            [DesktopLyricsPreset::AlbumDynamic; 2]
        } else {
            self.fixed_pair()
        }
    }
}
