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
    pub animation_fps: crate::gpu::AnimationFps,
    pub play_mode: Option<crate::media::PlayMode>,
    pub search_history: Vec<String>,
    pub audio_cache_enabled: bool,
    pub audio_cache_max_mb: u32,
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
            hotkeys: false,
            compact: false,
            seconds: 0.,
            offset: 0,
            platform_qualities: Default::default(),
            source: String::new(),
            primary_source: String::new(),
            source_order: Vec::new(),
            favorites_sort: Default::default(),
            animation_fps: Default::default(),
            play_mode: None,
            search_history: Vec::new(),
            audio_cache_enabled: true,
            audio_cache_max_mb: crate::media::audio_cache::DEFAULT_CACHE_MAX_MB,
        }
    }
}

impl Model {
    pub(super) fn handle_settings_extra_cmd(&mut self, c: Cmd) -> bool {
        match c {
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
                self.shell.notice(if self.shell.prefs.audio_cache_enabled {
                    "已开启音频磁盘缓存"
                } else {
                    "已关闭音频磁盘缓存"
                });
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
                if self.shell.prefs.desktop_style != style {
                    self.shell.prefs.desktop_style = style;
                    self.save();
                    self.shell.notice(match style {
                        DesktopLyricsStyle::Classic => "桌面歌词已切换为经典居中模式",
                        DesktopLyricsStyle::LeftFisheye => "桌面歌词已切换为左侧鱼眼模式",
                    });
                }
                true
            }
            Cmd::AudioCacheClear => {
                if let Some(cache) = &self.shell.audio_cache {
                    cache.clear();
                }
                self.shell.notice("已清空音频缓存");
                true
            }
            _ => false,
        }
    }
}
