// 优先走 Rust 解码与原生音频回调，本地解码失败时切到 Windows 系统媒体引擎。

use super::{library::local, stream::valid_ticket};
use coda_native::audio::{Player, Snapshot, ENDED, FAILED, OPENING, READY};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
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
        if !volume.is_finite() {
            return;
        }
        let clamped = volume.clamp(0., 1.);
        match self {
            Self::Native(p, _) => p.set_volume(clamped),
            Self::Windows(p) => {
                let _ = p.player.SetVolume(clamped as f64);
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
    cancelled: Arc<AtomicBool>,
    started: Instant,
    paused: bool,
    opened: bool,
    seek: Option<u64>,
}

fn mark_terminal(state: &AtomicU32, next: u32) {
    // 终止状态一旦写入不再互相覆盖，避免设备抖动把 ENDED 改成 FAILED。
    if state
        .compare_exchange(OPENING, next, Ordering::AcqRel, Ordering::Acquire)
        .is_err()
    {
        let _ = state.compare_exchange(READY, next, Ordering::AcqRel, Ordering::Acquire);
    }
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
        let cancelled = Arc::new(AtomicBool::new(false));
        let opened = state.clone();
        let opened_cancel = cancelled.clone();
        player.MediaOpened(&TypedEventHandler::new(move |_, _| {
            if !opened_cancel.load(Ordering::Acquire) {
                let _ =
                    opened.compare_exchange(OPENING, READY, Ordering::AcqRel, Ordering::Acquire);
            }
            Ok(())
        }))?;
        let ended = state.clone();
        let ended_cancel = cancelled.clone();
        player.MediaEnded(&TypedEventHandler::new(move |_, _| {
            if !ended_cancel.load(Ordering::Acquire) {
                mark_terminal(&ended, ENDED);
            }
            Ok(())
        }))?;
        let failed = state.clone();
        let failed_cancel = cancelled.clone();
        player.MediaFailed(&TypedEventHandler::new(move |_, _| {
            if !failed_cancel.load(Ordering::Acquire) {
                mark_terminal(&failed, FAILED);
            }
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
            let pending_cancel = cancelled.clone();
            request.when(move |file| {
                if pending_cancel.load(Ordering::Acquire)
                    || completion.load(Ordering::Acquire) != OPENING
                {
                    return;
                }
                let open = file
                    .and_then(|f| MediaSource::CreateFromStorageFile(&f))
                    .and_then(|s| target.SetSource(&s));
                if open.is_err() {
                    mark_terminal(&completion, FAILED);
                }
            })?;
        }
        Ok(Self {
            player,
            clock,
            state,
            cancelled,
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
            self.cancelled.store(true, Ordering::Release);
            mark_terminal(&self.state, FAILED);
            state = self.state.load(Ordering::Acquire);
        }
        let mut position_ms = self.seek.unwrap_or(0);
        let mut duration_ms = 0;
        if state == READY {
            if let Some(ms) = self.seek.take() {
                let capped = ms.min(i64::MAX as u64 / 10_000) as i64;
                self.clock.SetPosition(TimeSpan {
                    Duration: capped.saturating_mul(10_000),
                })?;
                position_ms = capped as u64;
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
        self.cancelled.store(true, Ordering::Release);
        let _ = self.player.Pause();
        let _ = self.player.Close();
    }
}
