// 用户偏好配置结构与默认值定义，以及音频缓存和离线诊断命令处理。
use super::Cmd;
use crate::model::Model;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Serialize, Deserialize)]
#[serde(default)]
pub struct Prefs {
    pub offset: i32,
    pub dark: bool,
    pub tray: bool,
    pub exit: bool,
    pub pinned: bool,
    pub desktop: bool,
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
            Cmd::AudioCacheClear => {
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
