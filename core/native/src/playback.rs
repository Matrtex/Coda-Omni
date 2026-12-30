// 播放状态机与设备失效恢复循环，统一处理热插拔、默认设备变更、休眠唤醒与暂停拖动意图。

use crate::audio::{Controls, DecodedPcm, SharedDecoder, NO_SEEK, OPENING, READY};
use crate::backend::{BackendError, OutputBackend, OutputFormat, OutputStream, StreamSignal};
use rodio::{source::UniformSourceIterator, Source};
use rtrb::{Producer, RingBuffer};
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::atomic::{
    AtomicBool,
    Ordering::{AcqRel, Acquire},
};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

#[derive(Clone, Copy)]
pub(crate) struct RecoveryConfig {
    pub(crate) flush_timeout: Duration,
    pub(crate) stall_timeout: Duration,
    pub(crate) healthy_reset_after: Duration,
    pub(crate) initial_settle: Duration,
    pub(crate) max_backoff: Duration,
    pub(crate) max_recovery_window: Duration,
    pub(crate) max_recovery_attempts: u32,
    pub(crate) end_grace: Duration,
}

impl Default for RecoveryConfig {
    fn default() -> Self {
        Self {
            flush_timeout: Duration::from_secs(1),
            stall_timeout: Duration::from_millis(2500),
            healthy_reset_after: Duration::from_secs(2),
            initial_settle: Duration::from_millis(80),
            max_backoff: Duration::from_secs(2),
            max_recovery_window: Duration::from_secs(15),
            max_recovery_attempts: 12,
            end_grace: Duration::from_millis(40),
        }
    }
}

struct RecoveryState {
    attempts: u32,
    started_at: Option<Instant>,
    healthy_since: Option<Instant>,
}

impl RecoveryState {
    fn new() -> Self {
        Self {
            attempts: 0,
            started_at: None,
            healthy_since: None,
        }
    }

    fn reset(&mut self) {
        self.attempts = 0;
        self.started_at = None;
        self.healthy_since = None;
    }

    fn exhausted(&self, cfg: &RecoveryConfig) -> bool {
        self.attempts >= cfg.max_recovery_attempts
            || self
                .started_at
                .is_some_and(|t| t.elapsed() >= cfg.max_recovery_window)
    }

    fn next_delay(&self, cfg: &RecoveryConfig) -> Duration {
        if self.attempts == 0 {
            return cfg.initial_settle;
        }
        let shift = (self.attempts - 1).min(4);
        Duration::from_millis(250u64.saturating_mul(1u64 << shift)).min(cfg.max_backoff)
    }

    fn record_attempt(&mut self) {
        self.attempts = self.attempts.saturating_add(1);
        self.started_at.get_or_insert_with(Instant::now);
        self.healthy_since = None;
    }
}

struct ActiveOutput<S> {
    stream: S,
    tx: Producer<f32>,
    signal: Arc<StreamSignal>,
    capacity: usize,
    block_len: usize,
    suspended: bool,
    needs_ack_gen: Option<u64>,
    last_callbacks: u64,
    last_callback_at: Instant,
}

fn frames_for_ms(ms: u64, rate: u32) -> u64 {
    ms.saturating_mul(rate as u64) / 1000
}

fn make_uniform<S: Source>(
    decoder: Rc<RefCell<DecodedPcm<S>>>,
    format: OutputFormat,
) -> Result<UniformSourceIterator<SharedDecoder<DecodedPcm<S>>>, BackendError> {
    let channels = u16::try_from(format.channels)
        .ok()
        .and_then(|c| c.try_into().ok())
        .ok_or(BackendError::Fatal)?;
    let rate = format
        .sample_rate
        .try_into()
        .map_err(|_| BackendError::Fatal)?;
    Ok(UniformSourceIterator::new(
        SharedDecoder(decoder),
        channels,
        rate,
    ))
}

fn sleep_until_event(duration: Duration, state: &Controls, signal: Option<&StreamSignal>) {
    let deadline = Instant::now() + duration;
    while state.running() && state.is_paused() && state.pending_seek() == NO_SEEK {
        if signal.is_some_and(StreamSignal::has_event) {
            break;
        }
        let now = Instant::now();
        if now >= deadline {
            break;
        }
        thread::sleep((deadline - now).min(Duration::from_millis(20)));
    }
}

fn sleep_for_recovery(duration: Duration, state: &Controls) {
    let deadline = Instant::now() + duration;
    while state.running() && !state.is_paused() && state.pending_seek() == NO_SEEK {
        let now = Instant::now();
        if now >= deadline {
            break;
        }
        thread::sleep((deadline - now).min(Duration::from_millis(20)));
    }
}

fn detach_output<S>(
    active: Option<ActiveOutput<S>>,
    state: &Controls,
    current_rate: u32,
    exhausted: bool,
) -> bool {
    let had_unplayed = active.as_ref().is_some_and(|o| o.tx.slots() < o.capacity);
    // 先释放旧流，保证旧回调不再累加 frames 后再锁定恢复进度点。
    drop(active);
    let saved_ms = state.frames_ms();
    state.set_clock(
        current_rate,
        frames_for_ms(saved_ms, current_rate),
        saved_ms,
        true,
    );
    state.clear_reset();
    !exhausted || had_unplayed
}

enum WaitFlush {
    Ready,
    Paused,
    Lost,
    Fatal,
    Stopped,
}

fn wait_reset_ack(
    target_gen: u64,
    state: &Controls,
    signal: &StreamSignal,
    timeout: Duration,
) -> WaitFlush {
    let deadline = Instant::now() + timeout;
    while state.acked_reset() < target_gen {
        if !state.running() {
            return WaitFlush::Stopped;
        }
        if signal.fatal.load(Acquire) {
            return WaitFlush::Fatal;
        }
        if signal.lost.load(Acquire) {
            return WaitFlush::Lost;
        }
        if state.is_paused() {
            return WaitFlush::Paused;
        }
        if Instant::now() >= deadline {
            return WaitFlush::Lost;
        }
        thread::sleep(Duration::from_millis(2));
    }
    WaitFlush::Ready
}

struct Session<S: Source, B: OutputBackend> {
    state: Arc<Controls>,
    failed: Arc<AtomicBool>,
    cfg: RecoveryConfig,
    decoder: Rc<RefCell<DecodedPcm<S>>>,
    samples: UniformSourceIterator<SharedDecoder<DecodedPcm<S>>>,
    current_format: OutputFormat,
    total: u64,
    output: Option<ActiveOutput<B::Stream>>,
    block: Vec<f32>,
    exhausted: bool,
    pending_rewind: bool,
    recovery: RecoveryState,
}

impl<S: Source, B: OutputBackend> Session<S, B> {
    fn detach(&mut self) {
        self.pending_rewind |= detach_output(
            self.output.take(),
            &self.state,
            self.current_format.sample_rate,
            self.exhausted,
        );
    }

    fn handle_seek(&mut self) -> Result<(), ()> {
        let target = self.state.pending_seek();
        if self.state.is_paused() || self.output.is_none() {
            if let Some(out) = self.output.as_mut() {
                out.needs_ack_gen = Some(self.state.begin_reset());
            }
            if self.samples.try_seek(Duration::from_millis(target)).is_ok() {
                let keep_anchor = self.output.is_none();
                self.state.set_clock(
                    self.current_format.sample_rate,
                    frames_for_ms(target, self.current_format.sample_rate),
                    target,
                    keep_anchor,
                );
                self.exhausted = false;
                if self.output.is_none() {
                    self.pending_rewind = false;
                }
            } else if self.state.stream_url.is_some() {
                return Err(());
            }
            self.state.finish_seek(target);
            return Ok(());
        }
        let target_gen = self.state.begin_reset();
        let flush = {
            let out = self.output.as_ref().unwrap();
            wait_reset_ack(target_gen, &self.state, &out.signal, self.cfg.flush_timeout)
        };
        match flush {
            WaitFlush::Stopped => return Ok(()),
            WaitFlush::Fatal => return Err(()),
            WaitFlush::Paused => {
                if let Some(out) = self.output.as_mut() {
                    out.needs_ack_gen = Some(target_gen);
                }
                return Ok(());
            }
            WaitFlush::Lost => {
                self.detach();
                return Ok(());
            }
            WaitFlush::Ready => {
                if let Some(out) = self.output.as_mut() {
                    out.needs_ack_gen = None;
                }
            }
        }
        let target = self.state.pending_seek();
        if self.samples.try_seek(Duration::from_millis(target)).is_ok() {
            self.state.set_clock(
                self.current_format.sample_rate,
                frames_for_ms(target, self.current_format.sample_rate),
                target,
                false,
            );
            self.exhausted = false;
        } else if self.state.stream_url.is_some() {
            return Err(());
        }
        self.state.finish_seek(target);
        Ok(())
    }

    fn handle_pause(&mut self) -> Result<(), ()> {
        if let Some(out) = self.output.as_mut() {
            if !out.suspended {
                match out.stream.pause() {
                    Ok(()) => out.suspended = true,
                    Err(BackendError::Recoverable) => self.detach(),
                    Err(BackendError::Fatal) => return Err(()),
                }
            }
        }
        let signal = self.output.as_ref().map(|o| o.signal.as_ref());
        if self.state.running() && self.state.is_paused() && self.state.pending_seek() == NO_SEEK {
            sleep_until_event(Duration::from_millis(20), &self.state, signal);
        }
        Ok(())
    }

    fn try_reopen(&mut self, backend: &mut B) -> Result<(), ()> {
        if self.recovery.exhausted(&self.cfg) {
            return Err(());
        }
        sleep_for_recovery(self.recovery.next_delay(&self.cfg), &self.state);
        if !self.state.running() || self.state.is_paused() || self.state.pending_seek() != NO_SEEK {
            return Ok(());
        }
        self.recovery.record_attempt();
        let new_format = match backend.probe_format() {
            Ok(fmt) if fmt.is_valid() => fmt,
            Ok(_) | Err(BackendError::Fatal) => return Err(()),
            Err(BackendError::Recoverable) => return Ok(()),
        };
        let capacity = (new_format.sample_rate as usize * 3) * new_format.channels;
        let (tx, rx) = RingBuffer::<f32>::new(capacity);
        let signal = Arc::new(StreamSignal::default());
        self.state.clear_reset();
        let stream = match backend.open(new_format, rx, &self.state, &signal) {
            Ok(s) => s,
            Err(BackendError::Fatal) => return Err(()),
            Err(BackendError::Recoverable) => return Ok(()),
        };
        if !self.state.running() || self.state.is_paused() {
            // 打开过程中用户切换为暂停或停止：立即释放设备且不触发自动播放。
            drop(stream);
            return Ok(());
        }
        let saved_ms = self.state.resume_anchor_or_frames();
        let mut need_rebuild = new_format != self.current_format;
        if self.pending_rewind {
            if self
                .decoder
                .borrow_mut()
                .try_seek(Duration::from_millis(saved_ms))
                .is_ok()
            {
                need_rebuild = true;
                self.exhausted = false;
            }
            self.pending_rewind = false;
        }
        if need_rebuild {
            self.samples = make_uniform(self.decoder.clone(), new_format).map_err(|_| ())?;
            self.current_format = new_format;
        }
        if let Err(err) = stream.play() {
            drop(stream);
            return if matches!(err, BackendError::Fatal) {
                Err(())
            } else {
                Ok(())
            };
        }
        self.state.set_clock(
            self.current_format.sample_rate,
            frames_for_ms(saved_ms, self.current_format.sample_rate),
            saved_ms,
            false,
        );
        let block_len = self.current_format.channels * 1024;
        if self.block.capacity() < block_len {
            self.block.reserve(block_len - self.block.capacity());
        }
        self.output = Some(ActiveOutput {
            stream,
            tx,
            signal,
            capacity,
            block_len,
            suspended: false,
            needs_ack_gen: None,
            last_callbacks: self.state.callback_count(),
            last_callback_at: Instant::now(),
        });
        Ok(())
    }

    fn resume_if_suspended(&mut self) -> Result<bool, ()> {
        if !self.output.as_ref().is_some_and(|o| o.suspended) {
            return Ok(false);
        }
        match self.output.as_ref().unwrap().stream.play() {
            Ok(()) => {
                let out = self.output.as_mut().unwrap();
                out.suspended = false;
                out.last_callbacks = self.state.callback_count();
                out.last_callback_at = Instant::now();
                self.recovery.healthy_since = None;
                Ok(false)
            }
            Err(BackendError::Recoverable) => {
                self.detach();
                Ok(true)
            }
            Err(BackendError::Fatal) => Err(()),
        }
    }

    fn pump_or_finish(&mut self) -> Result<bool, ()> {
        let (stalled, waiting_ack, at_end) = {
            let out = self.output.as_mut().unwrap();
            let cb = self.state.callback_count();
            let stalled = if cb != out.last_callbacks {
                out.last_callbacks = cb;
                out.last_callback_at = Instant::now();
                if self.recovery.started_at.is_some() {
                    if let Some(since) = self.recovery.healthy_since {
                        if since.elapsed() >= self.cfg.healthy_reset_after {
                            self.recovery.reset();
                        }
                    } else {
                        self.recovery.healthy_since = Some(Instant::now());
                    }
                }
                false
            } else {
                out.last_callback_at.elapsed() >= self.cfg.stall_timeout
            };
            let waiting_ack = match out.needs_ack_gen {
                Some(gen) if self.state.acked_reset() >= gen => {
                    out.needs_ack_gen = None;
                    false
                }
                Some(_) => true,
                None => false,
            };
            (
                stalled,
                waiting_ack,
                self.exhausted && out.tx.slots() == out.capacity,
            )
        };
        if stalled {
            self.detach();
            return Ok(false);
        }
        if waiting_ack {
            thread::sleep(Duration::from_millis(2));
            return Ok(false);
        }
        if at_end {
            let pos = self.state.position_ms();
            if self.failed.load(Acquire)
                || pos == 0
                || (self.total != 0 && pos.saturating_add(1500) < self.total)
            {
                return Err(());
            }
            sleep_for_recovery(self.cfg.end_grace, &self.state);
            if !self.state.running() {
                return Ok(true);
            }
            if self.state.pending_seek() == NO_SEEK {
                self.state.finish_ended();
                return Ok(true);
            }
            return Ok(false);
        }
        let out = self.output.as_mut().unwrap();
        if self.exhausted || out.tx.slots() < out.block_len {
            thread::sleep(Duration::from_millis(10));
            return Ok(false);
        }
        self.block.clear();
        self.block.extend(self.samples.by_ref().take(out.block_len));
        self.exhausted = self.block.len() < out.block_len;
        let aligned =
            self.block.len() / self.current_format.channels * self.current_format.channels;
        self.block.truncate(aligned);
        if out.tx.push_entire_slice(&self.block).is_err() {
            self.detach();
        }
        Ok(false)
    }
}

pub(crate) fn play_with_backend<B, D, F>(
    backend: &mut B,
    state: &Arc<Controls>,
    failed: Arc<AtomicBool>,
    cfg: RecoveryConfig,
    open_decoder: F,
) -> Result<(), ()>
where
    B: OutputBackend,
    D: Source,
    F: FnOnce() -> Result<D, ()>,
{
    let initial_format = backend.probe_format().map_err(|_| ())?;
    if !initial_format.is_valid() || !state.running() {
        return if state.running() { Err(()) } else { Ok(()) };
    }
    let decoder = Rc::new(RefCell::new(DecodedPcm(open_decoder()?)));
    if !state.running() {
        return Ok(());
    }
    let mut samples = make_uniform(decoder.clone(), initial_format).map_err(|_| ())?;
    let total = samples.total_duration().unwrap_or_default().as_millis() as u64;
    state.set_duration_ms(total);
    state.set_clock(initial_format.sample_rate, 0, NO_SEEK, false);

    let init_capacity = (initial_format.sample_rate as usize * 3) * initial_format.channels;
    let (mut init_tx, init_rx) = RingBuffer::<f32>::new(init_capacity);
    let block_len = initial_format.channels * 1024;
    let mut block = Vec::with_capacity(block_len);
    let prefill_target = ((initial_format.sample_rate as usize / if state.stream_url.is_some() { 50 } else { 5 }) * initial_format.channels).min(init_capacity);
    let mut exhausted = false;
    while !exhausted && state.running() && (init_capacity - init_tx.slots()) < prefill_target {
        let take = block_len.min(init_tx.slots());
        if take < initial_format.channels { break; }
        block.clear();
        block.extend(samples.by_ref().take(take));
        exhausted = block.len() < take;
        block.truncate(block.len() / initial_format.channels * initial_format.channels);
        if block.is_empty() || init_tx.push_entire_slice(&block).is_err() { break; }
    }
    let init_signal = Arc::new(StreamSignal::default());
    let init_stream = backend
        .open(initial_format, init_rx, state, &init_signal)
        .map_err(|_| ())?;
    if !state.running() {
        return Ok(());
    }
    let start_paused = state.is_paused();
    if !start_paused {
        init_stream.play().map_err(|_| ())?;
    }
    state
        .state
        .compare_exchange(OPENING, READY, AcqRel, Acquire)
        .map_err(|_| ())?;

    let mut session = Session::<D, B> {
        state: state.clone(),
        failed,
        cfg,
        decoder,
        samples,
        current_format: initial_format,
        total,
        output: Some(ActiveOutput {
            stream: init_stream,
            tx: init_tx,
            signal: init_signal,
            capacity: init_capacity,
            block_len,
            suspended: start_paused,
            needs_ack_gen: None,
            last_callbacks: state.callback_count(),
            last_callback_at: Instant::now(),
        }),
        block,
        exhausted,
        pending_rewind: false,
        recovery: RecoveryState::new(),
    };

    while session.state.running() {
        if let Some(out) = session.output.as_ref() {
            if out.signal.fatal.load(Acquire) {
                return Err(());
            }
            let finished_buffer = session.exhausted && out.tx.slots() == out.capacity;
            if out.signal.lost.load(Acquire) && !finished_buffer {
                session.detach();
                continue;
            }
        }
        if session.state.pending_seek() != NO_SEEK {
            session.handle_seek()?;
            continue;
        }
        if session.state.is_paused() {
            session.handle_pause()?;
            continue;
        }
        if session.output.is_none() {
            session.try_reopen(backend)?;
            continue;
        }
        if session.resume_if_suspended()? {
            continue;
        }
        if session.pump_or_finish()? {
            return Ok(());
        }
    }
    Ok(())
}
