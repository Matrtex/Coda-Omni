// 音频输出后端抽象与 CPAL/WASAPI 实现，隔离设备错误分类与回调优先级提升。

use crate::audio::{render, Controls};
use crate::rt::{self, RtPriorityGuard};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{Device, ErrorKind, FromSample, SampleFormat, SizedSample, Stream, StreamConfig};
use rtrb::Consumer;
use std::sync::atomic::{AtomicBool, Ordering::Acquire, Ordering::Release};
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct OutputFormat {
    pub(crate) sample_rate: u32,
    pub(crate) channels: usize,
}

impl OutputFormat {
    pub(crate) fn is_valid(self) -> bool {
        (8000..=768000).contains(&self.sample_rate) && (1..=32).contains(&self.channels)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BackendError {
    Recoverable,
    Fatal,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ErrorAction {
    Ignore,
    Recoverable,
    Fatal,
}

pub(crate) fn classify_cpal_error(kind: ErrorKind) -> ErrorAction {
    match kind {
        ErrorKind::Xrun | ErrorKind::RealtimeDenied | ErrorKind::DeviceChanged => {
            ErrorAction::Ignore
        }
        ErrorKind::DeviceNotAvailable
        | ErrorKind::StreamInvalidated
        | ErrorKind::HostUnavailable
        | ErrorKind::DeviceBusy
        | ErrorKind::BackendError
        | ErrorKind::ResourceExhausted
        | ErrorKind::UnsupportedConfig => ErrorAction::Recoverable,
        ErrorKind::PermissionDenied
        | ErrorKind::InvalidInput
        | ErrorKind::UnsupportedOperation
        | ErrorKind::Other
        | _ => ErrorAction::Fatal,
    }
}

#[derive(Default)]
pub(crate) struct StreamSignal {
    pub(crate) lost: AtomicBool,
    pub(crate) fatal: AtomicBool,
}

impl StreamSignal {
    pub(crate) fn has_event(&self) -> bool {
        self.lost.load(Acquire) || self.fatal.load(Acquire)
    }

    pub(crate) fn record(&self, kind: ErrorKind) {
        match classify_cpal_error(kind) {
            ErrorAction::Ignore => {}
            ErrorAction::Recoverable => self.lost.store(true, Release),
            ErrorAction::Fatal => self.fatal.store(true, Release),
        }
    }
}

pub(crate) trait OutputStream {
    fn play(&self) -> Result<(), BackendError>;
    fn pause(&self) -> Result<(), BackendError>;
}

pub(crate) trait OutputBackend {
    type Stream: OutputStream;
    fn probe_format(&mut self) -> Result<OutputFormat, BackendError>;
    fn open(
        &mut self,
        format: OutputFormat,
        rx: Consumer<f32>,
        state: &Arc<Controls>,
        signal: &Arc<StreamSignal>,
    ) -> Result<Self::Stream, BackendError>;
}

pub(crate) struct CpalOutputStream(Stream);

impl OutputStream for CpalOutputStream {
    fn play(&self) -> Result<(), BackendError> {
        self.0
            .play()
            .map_err(|err| match classify_cpal_error(err.kind()) {
                ErrorAction::Fatal => BackendError::Fatal,
                ErrorAction::Ignore | ErrorAction::Recoverable => BackendError::Recoverable,
            })
    }

    fn pause(&self) -> Result<(), BackendError> {
        self.0
            .pause()
            .map_err(|err| match classify_cpal_error(err.kind()) {
                ErrorAction::Fatal => BackendError::Fatal,
                ErrorAction::Ignore | ErrorAction::Recoverable => BackendError::Recoverable,
            })
    }
}

pub(crate) struct CpalBackend {
    pending_device: Option<(Device, StreamConfig, SampleFormat)>,
}

impl CpalBackend {
    pub(crate) fn new() -> Self {
        Self {
            pending_device: None,
        }
    }

    fn acquire_default(&mut self) -> Result<(Device, StreamConfig, SampleFormat), BackendError> {
        let device = cpal::default_host()
            .default_output_device()
            .ok_or(BackendError::Recoverable)?;
        let supported = device
            .default_output_config()
            .map_err(|err| match classify_cpal_error(err.kind()) {
                ErrorAction::Fatal => BackendError::Fatal,
                ErrorAction::Ignore | ErrorAction::Recoverable => BackendError::Recoverable,
            })?;
        Ok((device, supported.config(), supported.sample_format()))
    }
}

impl OutputBackend for CpalBackend {
    type Stream = CpalOutputStream;

    fn probe_format(&mut self) -> Result<OutputFormat, BackendError> {
        let (device, config, sample_format) = self.acquire_default()?;
        let format = OutputFormat {
            sample_rate: config.sample_rate,
            channels: config.channels as usize,
        };
        if !format.is_valid() {
            return Err(BackendError::Fatal);
        }
        self.pending_device = Some((device, config, sample_format));
        Ok(format)
    }

    fn open(
        &mut self,
        expected: OutputFormat,
        rx: Consumer<f32>,
        state: &Arc<Controls>,
        signal: &Arc<StreamSignal>,
    ) -> Result<Self::Stream, BackendError> {
        rt::prefetch_rt_api();
        let (device, config, sample_format) = match self.pending_device.take() {
            Some(item)
                if item.1.sample_rate == expected.sample_rate
                    && item.1.channels as usize == expected.channels =>
            {
                item
            }
            _ => self.acquire_default()?,
        };
        if config.sample_rate != expected.sample_rate
            || config.channels as usize != expected.channels
        {
            return Err(BackendError::Recoverable);
        }
        let stream = match sample_format {
            SampleFormat::F32 => output::<f32>(&device, config, rx, state, signal),
            SampleFormat::I16 => output::<i16>(&device, config, rx, state, signal),
            SampleFormat::I32 => output::<i32>(&device, config, rx, state, signal),
            SampleFormat::I24 => output::<cpal::I24>(&device, config, rx, state, signal),
            _ => Err(BackendError::Fatal),
        }?;
        Ok(CpalOutputStream(stream))
    }
}

fn output<T: SizedSample + FromSample<f32>>(
    device: &Device,
    config: StreamConfig,
    mut rx: Consumer<f32>,
    shared: &Arc<Controls>,
    signal: &Arc<StreamSignal>,
) -> Result<Stream, BackendError> {
    let channels = config.channels as usize;
    let state = shared.clone();
    let errors = signal.clone();
    let mut rt_guard = RtPriorityGuard::new();
    let mut local_reset_gen = 0u64;
    device
        .build_output_stream(
            config,
            move |data: &mut [T], _info| {
                rt_guard.promote_once();
                #[cfg(debug_assertions)]
                let before = state.rendered_frames();
                render(data, channels, &mut rx, &state, &mut local_reset_gen);
                #[cfg(debug_assertions)]
                if before < state.rendered_frames() && local_reset_gen == 0 {
                    if let Some(t) = &state.trace {
                        let time = _info.timestamp();
                        t.submitted(time.playback.duration_since(time.callback));
                    }
                }
            },
            move |err| errors.record(err.kind()),
            None,
        )
        .map_err(|err| match classify_cpal_error(err.kind()) {
            ErrorAction::Fatal => BackendError::Fatal,
            ErrorAction::Ignore | ErrorAction::Recoverable => BackendError::Recoverable,
        })
}
