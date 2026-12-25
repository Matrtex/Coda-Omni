// 优先走 Rust 解码与原生音频回调，本地解码失败时切到 Windows 系统媒体引擎。

use super::{library::local, stream::valid_ticket};
use coda_native::audio::{Player, Snapshot, ENDED, FAILED, OPENING, READY};
use std::path::Path;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use windows::core::{Result, HSTRING};
use windows::Foundation::{TimeSpan, TypedEventHandler, Uri};
use windows::Media::Core::MediaSource;
use windows::Media::Playback::{MediaPlaybackSession, MediaPlayer};
use windows::Storage::StorageFile;

pub(super) enum Output {
    Native(Player, Option<String>),
    Windows(SystemPlayer),
}

impl Output {
    pub fn open(source: &str) -> Option<Self> {
        Player::open(source, 0.)
            .map(|player| Self::Native(player, valid_ticket(source).then(|| source.to_owned())))
    }

    pub fn fallback(self, path: &Path) -> Option<Self> {
        let Self::Native(_, ticket) = self else {
            return None;
        };
        Self::system(path, ticket.as_deref())
    }

    pub fn system(path: &Path, ticket: Option<&str>) -> Option<Self> {
        if !ticket.map_or_else(|| local(path), valid_ticket) {
            return None;
        }
        SystemPlayer::open(path, ticket).ok().map(Self::Windows)
    }

    pub fn snapshot(&mut self) -> Snapshot {
        match self {
            Self::Native(p, _) => p.snapshot(),
            Self::Windows(p) => p.sample().unwrap_or_else(|_| Snapshot {
                state: FAILED,
                ..Default::default()
            }),
        }
    }

    pub fn set_volume(&self, volume: f32) {
        match self {
            Self::Native(p, _) => p.set_volume(volume),
            Self::Windows(p) => {
                let _ = p.player.SetVolume(volume as f64);
            }
        }
    }

    pub fn set_paused(&mut self, paused: bool) {
        match self {
            Self::Native(p, _) => p.set_paused(paused),
            Self::Windows(p) => {
                p.paused = paused;
                if p.opened && p.play().is_err() {
                    p.state.store(FAILED, Ordering::Release);
                }
            }
        }
    }

    pub fn seek(&mut self, millis: u64) {
        match self {
            Self::Native(p, _) => p.seek(millis),
            Self::Windows(p) => p.seek = Some(millis),
        }
    }
}

pub(super) struct SystemPlayer {
    player: MediaPlayer,
    clock: MediaPlaybackSession,
    state: Arc<AtomicU32>,
    started: Instant,
    paused: bool,
    opened: bool,
    seek: Option<u64>,
}

impl SystemPlayer {
    fn open(path: &Path, ticket: Option<&str>) -> Result<Self> {
        let player = MediaPlayer::new()?;
        player.SetAutoPlay(false)?;
        // 等待用户音量或换流正式接管，预解码期间绝不能按系统默认音量输出。
        player.SetVolume(0.)?;
        let _ = player.CommandManager().and_then(|c| c.SetIsEnabled(false));
        let clock = player.PlaybackSession()?;
        let state = Arc::new(AtomicU32::new(OPENING));
        let opened = state.clone();
        player.MediaOpened(&TypedEventHandler::new(move |_, _| {
            let _ = opened.compare_exchange(OPENING, READY, Ordering::AcqRel, Ordering::Acquire);
            Ok(())
        }))?;
        let ended = state.clone();
        player.MediaEnded(&TypedEventHandler::new(move |_, _| {
            ended.store(ENDED, Ordering::Release);
            Ok(())
        }))?;
        let failed = state.clone();
        player.MediaFailed(&TypedEventHandler::new(move |_, _| {
            failed.store(FAILED, Ordering::Release);
            Ok(())
        }))?;
        if let Some(ticket) = ticket {
            let uri = Uri::CreateUri(&HSTRING::from(ticket))?;
            let source = MediaSource::CreateFromUri(&uri)?;
            player.SetSource(&source)?;
        } else {
            // 保留 Windows 文件路径语义，避免 #、% 和非 ASCII 文件名被 URI 解析器改写。
            let native = path
                .to_string_lossy()
                .trim_start_matches(r"\\?\")
                .replace('/', "\\");
            let request = StorageFile::GetFileFromPathAsync(&HSTRING::from(native))?;
            let target = player.clone();
            let completion = state.clone();
            request.when(move |file| {
                let open = file
                    .and_then(|f| MediaSource::CreateFromStorageFile(&f))
                    .and_then(|s| target.SetSource(&s));
                if open.is_err() {
                    completion.store(FAILED, Ordering::Release);
                }
            })?;
        }
        Ok(Self {
            player,
            clock,
            state,
            started: Instant::now(),
            paused: false,
            opened: false,
            seek: None,
        })
    }

    fn play(&self) -> Result<()> {
        if self.paused {
            self.player.Pause()
        } else {
            self.player.Play()
        }
    }

    fn sample(&mut self) -> Result<Snapshot> {
        let mut state = self.state.load(Ordering::Acquire);
        if state == OPENING && self.started.elapsed() > Duration::from_secs(15) {
            state = FAILED;
        }
        let mut position_ms = self.seek.unwrap_or(0);
        let mut duration_ms = 0;
        if state == READY {
            if let Some(ms) = self.seek.take() {
                self.clock.SetPosition(TimeSpan {
                    Duration: (ms as i64).saturating_mul(10_000),
                })?;
            } else {
                position_ms = self.clock.Position()?.Duration.max(0) as u64 / 10_000;
            }
            if !self.opened {
                self.opened = true;
                self.play()?;
            }
            duration_ms = self.clock.NaturalDuration()?.Duration.max(0) as u64 / 10_000;
        }
        Ok(Snapshot {
            state,
            position_ms,
            duration_ms,
        })
    }
}

impl Drop for SystemPlayer {
    fn drop(&mut self) {
        let _ = self.player.Pause();
        let _ = self.player.Close();
    }
}
