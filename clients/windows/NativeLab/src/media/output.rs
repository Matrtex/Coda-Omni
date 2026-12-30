// 优先走 Rust 解码与原生音频回调，本地解码失败时在独立后台线程运行 Windows 系统媒体引擎。

use super::{library::local, stream::valid_ticket};
use coda_native::audio::{Player, Snapshot, ENDED, FAILED, OPENING, READY};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::{Duration, Instant};
use windows::core::{Result, HSTRING};
use windows::Foundation::{TimeSpan, TypedEventHandler, Uri};
use windows::Media::Core::MediaSource;
use windows::Media::Playback::MediaPlayer;
use windows::Storage::StorageFile;
use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED};

const NO_SEEK: u64 = u64::MAX;

pub(super) enum Output {
    Native(Player, Option<String>, Option<Instant>),
    Windows(SystemPlayer),
    #[cfg(test)]
    TimedOut,
}

impl Output {
    pub fn open(source: &str) -> Option<Self> {
        let mut player = Player::prepare(source, 0.)?;
        let deadline = (!player.try_start()).then(|| Instant::now() + Duration::from_secs(2));
        let ticket = valid_ticket(source).then(|| source.to_owned());
        Some(Self::Native(player, ticket, deadline))
    }

    pub fn segmented(&self) -> bool {
        matches!(self, Self::Native(_, Some(ticket), _) if coda_native::segments::base(ticket).is_some())
    }

    pub fn failure(&self) -> Option<coda_native::audio::Failure> {
        match self {
            Self::Native(player, ..) => player.failure(),
            Self::Windows(..) => None,
            #[cfg(test)]
            Self::TimedOut => Some(coda_native::audio::Failure {
                stage: coda_native::audio::Stage::Output,
                segment: None,
                reason: coda_native::audio::Reason::Timeout,
                frame_delta: None,
            }),
        }
    }

    pub(super) fn format_failure(&self, position_ms: u64) -> String {
        if let Some(failure) = self.failure() {
            return failure_line(failure, position_ms);
        }
        match self {
            Self::Native(..) => failure_line(
                coda_native::audio::Failure {
                    stage: coda_native::audio::Stage::Output,
                    segment: None,
                    reason: coda_native::audio::Reason::Timeout,
                    frame_delta: None,
                },
                position_ms,
            ),
            Self::Windows(..) => format!("stage=Output reason=System position_ms={position_ms}"),
            #[cfg(test)]
            Self::TimedOut => unreachable!(),
        }
    }

    pub fn report_failure(&self, position_ms: u64) {
        crate::diag_log::log_error("audio", &self.format_failure(position_ms));
    }

    pub fn owns_stream(&self, url: &str) -> bool {
        coda_native::segments::base(url).is_some() && matches!(self, Self::Native(_, Some(ticket), _) if ticket == url)
    }

    pub fn fallback(self, path: &Path) -> Option<Self> {
        let Self::Native(_, ticket, _) = self else {
            return None;
        };
        if ticket.as_deref().and_then(coda_native::segments::base).is_some() {
            // 原生句柄析构会撤销分段票据，不把失效地址交给第二个播放器。
            return None;
        }
        Self::system(path, ticket.as_deref())
    }

    pub fn system(path: &Path, ticket: Option<&str>) -> Option<Self> {
        if !ticket.map_or_else(|| local(path), valid_ticket) {
            return None;
        }
        SystemPlayer::open(path, ticket).map(Self::Windows)
    }

    /// None 仅表示一直无法分配解码线程。切歌直接销毁待启动句柄，旧请求不会排队补播。
    pub fn snapshot(&mut self) -> Option<Snapshot> {
        match self {
            Self::Native(p, _, deadline) => {
                if let Some(until) = *deadline {
                    if p.try_start() {
                        *deadline = None;
                    } else if Instant::now() >= until {
                        return None;
                    }
                }
                Some(p.snapshot())
            }
            Self::Windows(p) => Some(p.snapshot()),
            #[cfg(test)]
            Self::TimedOut => None,
        }
    }

    pub fn set_volume(&self, volume: f32) {
        if !volume.is_finite() {
            return;
        }
        let clamped = volume.clamp(0., 1.);
        match self {
            Self::Native(p, ..) => p.set_volume(clamped),
            Self::Windows(p) => p.set_volume(clamped),
            #[cfg(test)]
            Self::TimedOut => {}
        }
    }

    pub fn set_paused(&mut self, paused: bool) {
        match self {
            Self::Native(p, ..) => p.set_paused(paused),
            Self::Windows(p) => p.set_paused(paused),
            #[cfg(test)]
            Self::TimedOut => {}
        }
    }

    pub fn seek(&mut self, millis: u64) {
        match self {
            Self::Native(p, ..) => p.seek(millis),
            Self::Windows(p) => p.seek(millis),
            #[cfg(test)]
            Self::TimedOut => {}
        }
    }
}

pub(super) fn failure_line(failure: coda_native::audio::Failure, position_ms: u64) -> String {
    format!(
        "stage={:?} segment={:?} reason={:?} frame_delta={:?} position_ms={position_ms}",
        failure.stage, failure.segment, failure.reason, failure.frame_delta
    )
}

#[cfg(test)]
pub(super) struct SystemShared {
    pub(super) state: AtomicU32,
    pub(super) position_ms: AtomicU64,
    pub(super) duration_ms: AtomicU64,
    volume_bits: AtomicU32,
    paused: AtomicBool,
    stopped: AtomicBool,
    seek_ms: AtomicU64,
    wake_lock: Mutex<u64>,
    wake: Condvar,
}

#[cfg(not(test))]
struct SystemShared {
    state: AtomicU32,
    position_ms: AtomicU64,
    duration_ms: AtomicU64,
    volume_bits: AtomicU32,
    paused: AtomicBool,
    stopped: AtomicBool,
    seek_ms: AtomicU64,
    wake_lock: Mutex<u64>,
    wake: Condvar,
}

impl SystemShared {
    fn new() -> Self {
        Self {
            state: AtomicU32::new(OPENING),
            position_ms: AtomicU64::new(0),
            duration_ms: AtomicU64::new(0),
            volume_bits: AtomicU32::new(0.0f32.to_bits()),
            paused: AtomicBool::new(false),
            stopped: AtomicBool::new(false),
            seek_ms: AtomicU64::new(NO_SEEK),
            wake_lock: Mutex::new(0),
            wake: Condvar::new(),
        }
    }

    fn notify(&self) {
        let mut seq = self.wake_lock.lock().unwrap_or_else(|e| e.into_inner());
        *seq = seq.wrapping_add(1);
        self.wake.notify_all();
    }

    fn wait(&self, seen: &mut u64, timeout: Duration) {
        let guard = self.wake_lock.lock().unwrap_or_else(|e| e.into_inner());
        if *guard != *seen {
            *seen = *guard;
            return;
        }
        let (next, _) = self
            .wake
            .wait_timeout(guard, timeout)
            .unwrap_or_else(|e| e.into_inner());
        *seen = *next;
    }
}

/// 后台隔离的 WinRT MediaPlayer 句柄：UI 线程仅读写原子状态，析构零阻塞。
pub(super) struct SystemPlayer {
    shared: Arc<SystemShared>,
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
    #[cfg(test)]
    pub(super) fn mock() -> (Output, Arc<SystemShared>) {
        let shared = Arc::new(SystemShared::new());
        (Output::Windows(Self { shared: shared.clone() }), shared)
    }

    fn open(path: &Path, ticket: Option<&str>) -> Option<Self> {
        let shared = Arc::new(SystemShared::new());
        let bg = shared.clone();
        let path_owned = path.to_path_buf();
        let ticket_owned = ticket.map(str::to_owned);
        thread::Builder::new()
            .name("coda-sys-audio".into())
            .spawn(move || {
                let com_ok = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).is_ok() };
                if run_system_worker(&bg, &path_owned, ticket_owned.as_deref()).is_err() {
                    mark_terminal(&bg.state, FAILED);
                }
                if com_ok {
                    unsafe { CoUninitialize() };
                }
            })
            .ok()?;
        Some(Self { shared })
    }

    fn snapshot(&self) -> Snapshot {
        let state = self.shared.state.load(Ordering::Acquire);
        let pending_seek = self.shared.seek_ms.load(Ordering::Acquire);
        let position_ms = if pending_seek != NO_SEEK {
            pending_seek
        } else {
            self.shared.position_ms.load(Ordering::Acquire)
        };
        let duration_ms = self.shared.duration_ms.load(Ordering::Acquire);
        Snapshot {
            state,
            position_ms,
            duration_ms,
        }
    }

    fn set_volume(&self, volume: f32) {
        self.shared
            .volume_bits
            .store(volume.to_bits(), Ordering::Release);
        self.shared.notify();
    }

    fn set_paused(&self, paused: bool) {
        self.shared.paused.store(paused, Ordering::Release);
        self.shared.notify();
    }

    fn seek(&self, millis: u64) {
        self.shared.seek_ms.store(millis, Ordering::Release);
        self.shared.notify();
    }
}

impl Drop for SystemPlayer {
    fn drop(&mut self) {
        // 严禁在 UI STA 线程同步调用 MediaPlayer::Close()，仅翻转原子退出标记并唤醒后台销毁。
        self.shared.stopped.store(true, Ordering::Release);
        self.shared.notify();
    }
}

fn run_system_worker(shared: &Arc<SystemShared>, path: &Path, ticket: Option<&str>) -> Result<()> {
    let player = MediaPlayer::new()?;
    struct PlayerCloser(MediaPlayer);
    impl Drop for PlayerCloser {
        fn drop(&mut self) {
            let _ = self.0.Pause();
            let _ = self.0.Close();
        }
    }
    let _closer = PlayerCloser(player.clone());

    player.SetAutoPlay(false)?;
    // 等待用户音量或换流正式接管，预解码期间绝不能按系统默认音量输出。
    player.SetVolume(0.)?;
    let _ = player.CommandManager().and_then(|c| c.SetIsEnabled(false));
    let clock = player.PlaybackSession()?;

    let opened_shared = shared.clone();
    player.MediaOpened(&TypedEventHandler::new(move |_, _| {
        if !opened_shared.stopped.load(Ordering::Acquire) {
            let _ = opened_shared.state.compare_exchange(
                OPENING,
                READY,
                Ordering::AcqRel,
                Ordering::Acquire,
            );
            opened_shared.notify();
        }
        Ok(())
    }))?;
    let ended_shared = shared.clone();
    player.MediaEnded(&TypedEventHandler::new(move |_, _| {
        if !ended_shared.stopped.load(Ordering::Acquire) {
            mark_terminal(&ended_shared.state, ENDED);
            ended_shared.notify();
        }
        Ok(())
    }))?;
    let failed_shared = shared.clone();
    player.MediaFailed(&TypedEventHandler::new(move |_, _| {
        if !failed_shared.stopped.load(Ordering::Acquire) {
            mark_terminal(&failed_shared.state, FAILED);
            failed_shared.notify();
        }
        Ok(())
    }))?;

    if shared.stopped.load(Ordering::Acquire) {
        return Ok(());
    }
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
        let pending_shared = shared.clone();
        request.when(move |file| {
            if pending_shared.stopped.load(Ordering::Acquire)
                || pending_shared.state.load(Ordering::Acquire) != OPENING
            {
                return;
            }
            let open = file
                .and_then(|f| MediaSource::CreateFromStorageFile(&f))
                .and_then(|s| target.SetSource(&s));
            if open.is_err() {
                mark_terminal(&pending_shared.state, FAILED);
                pending_shared.notify();
            }
        })?;
    }

    let started = Instant::now();
    let mut applied_volume_bits = 0.0f32.to_bits();
    let mut applied_paused: Option<bool> = None;
    let mut seen_seq = 0u64;

    while !shared.stopped.load(Ordering::Acquire) {
        let mut state = shared.state.load(Ordering::Acquire);
        // 海外试听流（如 Apple Music）经代理首包耗时可达 8-14 秒，放宽打开超时至 22 秒。
        if state == OPENING && started.elapsed() > Duration::from_secs(22) {
            mark_terminal(&shared.state, FAILED);
            break;
        }
        let vol_bits = shared.volume_bits.load(Ordering::Acquire);
        if vol_bits != applied_volume_bits {
            let vol = f32::from_bits(vol_bits).clamp(0., 1.);
            let _ = player.SetVolume(vol as f64);
            applied_volume_bits = vol_bits;
        }
        if state == READY {
            let pending_seek = shared.seek_ms.swap(NO_SEEK, Ordering::AcqRel);
            if pending_seek != NO_SEEK {
                let capped = pending_seek.min(i64::MAX as u64 / 10_000) as i64;
                if clock
                    .SetPosition(TimeSpan {
                        Duration: capped.saturating_mul(10_000),
                    })
                    .is_err()
                {
                    mark_terminal(&shared.state, FAILED);
                    break;
                }
                shared.position_ms.store(capped as u64, Ordering::Release);
            } else if let Ok(pos) = clock.Position() {
                let ms = pos.Duration.max(0) as u64 / 10_000;
                shared.position_ms.store(ms, Ordering::Release);
            }
            if let Ok(dur) = clock.NaturalDuration() {
                let ms = dur.Duration.max(0) as u64 / 10_000;
                if ms > 0 {
                    shared.duration_ms.store(ms, Ordering::Release);
                }
            }
            let want_paused = shared.paused.load(Ordering::Acquire);
            if applied_paused != Some(want_paused) {
                let res = if want_paused {
                    player.Pause()
                } else {
                    player.Play()
                };
                if res.is_err() {
                    mark_terminal(&shared.state, FAILED);
                    break;
                }
                applied_paused = Some(want_paused);
            }
        }
        state = shared.state.load(Ordering::Acquire);
        if matches!(state, ENDED | FAILED) {
            break;
        }
        let poll_interval = if state == READY && !shared.paused.load(Ordering::Acquire) {
            Duration::from_millis(25)
        } else {
            Duration::from_millis(80)
        };
        shared.wait(&mut seen_seq, poll_interval);
    }
    Ok(())
}

#[cfg(test)]
#[path = "segment_output_tests.rs"]
mod segment_output_tests;

#[cfg(test)]
#[path = "output_tests.rs"]
mod tests;
