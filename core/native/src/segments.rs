// 将受控点播清单按序送入同一个非随机访问解码器，定位时从目标片重建并丢弃片内帧。
use crate::audio::{Controls, Reason, Stage};
use crate::input::build_agent;
#[cfg(test)]
#[path = "segment_tests.rs"]
mod tests;
#[cfg(debug_assertions)]
#[path = "segment_timing.rs"]
pub mod timing;
use rodio::{source::SeekError, Decoder, Source};
use std::{
    io::{self, Cursor, Read, Seek, SeekFrom},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    time::Duration,
};
use ureq::Agent;

pub fn base(url: &str) -> Option<&str> {
    let base = url.strip_suffix("/index.m3u8")?;
    let (port, id) = base
        .strip_prefix("http://127.0.0.1:")?
        .split_once("/api/proxy/stream/")?;
    (port.bytes().all(|c| c.is_ascii_digit())
        && port.parse::<u16>().is_ok_and(|p| p > 0)
        && id.len() == 32
        && id
            .bytes()
            .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c)))
    .then_some(base)
}

pub fn release(url: &str) {
    if base(url).is_none() {
        return;
    }
    let url = url.to_owned();
    let _ = std::thread::Builder::new()
        .name("coda-stream-close".into())
        .spawn(move || {
            let _ = build_agent().delete(url).call();
        });
}

struct Plan {
    state: Arc<Controls>,
    agent: Agent,
    root: String,
    init: Arc<[u8]>,
    count: usize,
}

struct Parts {
    plan: Arc<Plan>,
    next: usize,
    remaining: u64,
    complete: Arc<AtomicBool>,
    body: Mutex<Box<dyn Read + Send>>,
}

fn request_reason(err: ureq::Error) -> Reason {
    match err {
        ureq::Error::Timeout(_) => Reason::Timeout,
        ureq::Error::Io(e) if e.kind() == io::ErrorKind::TimedOut => Reason::Timeout,
        ureq::Error::StatusCode(_) => Reason::Rejected,
        _ => Reason::Request,
    }
}

impl Read for Parts {
    fn read(&mut self, dst: &mut [u8]) -> io::Result<usize> {
        if dst.is_empty() {
            return Ok(0);
        }
        let state = &self.plan.state;
        if state.stopped.load(Ordering::Acquire) || state.failure.get().is_some() {
            return Err(io::ErrorKind::ConnectionAborted.into());
        }
        if self.remaining == 0 {
            if self.next == self.plan.count {
                return Ok(0);
            }
            if let Err((stage, reason)) = self.fetch() {
                self.plan.state.record(stage, reason, None);
                return Err(io::ErrorKind::InvalidData.into());
            }
        }
        let state = &self.plan.state;
        let read = self
            .body
            .get_mut()
            .map_err(|_| io::ErrorKind::BrokenPipe)?
            .read(dst);
        let n = match read {
            Ok(n) if n != 0 && n as u64 <= self.remaining => n,
            other => {
                let reason = match other {
                    Err(e) if e.kind() == io::ErrorKind::TimedOut => Reason::Timeout,
                    _ => Reason::ShortRead,
                };
                state.record(Stage::Fetch, reason, None);
                return Err(io::ErrorKind::UnexpectedEof.into());
            }
        };
        self.remaining -= n as u64;
        if self.remaining == 0 && self.next == self.plan.count {
            self.complete.store(true, Ordering::Release);
        }
        #[cfg(debug_assertions)]
        if self.next == 1 {
            if let Some(t) = &state.trace {
                t.stamp(&t.part);
            }
        }
        Ok(n)
    }
}

impl Parts {
    fn fetch(&mut self) -> Result<(), (Stage, Reason)> {
        self.plan.state.part.store(self.next + 1, Ordering::Release);
        let response = self
            .plan
            .agent
            .get(format!("{}/seg/{}.m4s", self.plan.root, self.next))
            .config()
            .http_status_as_error(false)
            .build()
            .call()
            .map_err(|e| (Stage::Fetch, request_reason(e)))?;
        if response.status() != 200 {
            let code = response
                .headers()
                .get("x-coda-segment-error")
                .and_then(|v| v.to_str().ok());
            return Err(match (response.status().as_u16(), code) {
                (502, Some("clock")) => (Stage::Duration, Reason::ClockRejected),
                (502, Some("timeout")) | (408 | 504, _) => (Stage::Fetch, Reason::Timeout),
                _ => (Stage::Fetch, Reason::Rejected),
            });
        }
        self.remaining = response
            .headers()
            .get("content-length")
            .and_then(|v| v.to_str().ok()?.parse::<u64>().ok())
            .filter(|n| (1..=64 * 1024 * 1024).contains(n))
            .ok_or((Stage::Fetch, Reason::InvalidLength))?;
        self.body = Mutex::new(Box::new(response.into_body().into_reader()));
        self.next += 1;
        Ok(())
    }
}

impl Seek for Parts {
    fn seek(&mut self, _: SeekFrom) -> io::Result<u64> {
        Err(io::ErrorKind::Unsupported.into())
    }
}

// 每次定位独立核对从起始片到末片的全部字节和源帧，不复用上一轮的读尽标记。
struct Run {
    decoder: Decoder<Parts>,
    first: usize,
    complete: Arc<AtomicBool>,
    samples: u64,
    checked: bool,
}

impl Plan {
    fn decode(self: &Arc<Self>, index: usize) -> Result<Run, ()> {
        let complete = Arc::default();
        self.state.part.store(0, Ordering::Release);
        let parts = Parts {
            plan: self.clone(),
            next: index,
            remaining: self.init.len() as u64,
            complete: Arc::clone(&complete),
            body: Mutex::new(Box::new(Cursor::new(self.init.clone()))),
        };
        let decoder = Decoder::builder()
            .with_data(parts)
            .with_hint("m4a")
            .with_mime_type("audio/mp4")
            .with_seekable(false)
            .build()
            .map_err(|_| self.state.record(Stage::Decode, Reason::Open, None))?;
        Ok(Run {
            decoder,
            first: index,
            complete,
            samples: 0,
            checked: false,
        })
    }
}

pub(crate) struct Segmented {
    plan: Arc<Plan>,
    run: Run,
    ends: Vec<Duration>,
    refresh: bool,
}

// 每次定位只重读同一张回环清单，不追随清单里的资源地址。
fn boundaries(agent: &Agent, url: &str) -> Result<(Vec<Duration>, bool), Reason> {
    let manifest = agent
        .get(url)
        .call()
        .map_err(request_reason)?
        .into_body()
        .with_config()
        .limit(512 * 1024)
        .read_to_string()
        .map_err(request_reason)?;
    let mut ends = Vec::new();
    let mut total = 0.0;
    for line in manifest.lines() {
        if let Some(raw) = line.strip_prefix("#EXTINF:") {
            let t = raw
                .split(',')
                .next()
                .and_then(|s| s.parse::<f64>().ok())
                .filter(|v| *v > 0. && *v <= 600.)
                .ok_or(Reason::InvalidManifest)?;
            if ends.len() >= 4096 {
                return Err(Reason::InvalidManifest);
            }
            total += t;
            ends.push(Duration::from_secs_f64(total));
        }
    }
    if ends.is_empty()
        || !manifest.starts_with("#EXTM3U")
        || !manifest.lines().any(|s| s == "#EXT-X-ENDLIST")
    {
        return Err(Reason::InvalidManifest);
    }
    Ok((ends, manifest.lines().any(|s| s == "#CODA-REMEASURE:1")))
}

fn frames(duration: Duration, rate: u32) -> u64 {
    (duration.as_secs_f64() * rate as f64).round() as u64
}

impl Segmented {
    pub(crate) fn open(url: &str, state: Arc<Controls>) -> Result<Self, ()> {
        let root = base(url).ok_or(())?.to_owned();
        let agent = build_agent();
        let (ends, refresh) =
            boundaries(&agent, url).map_err(|reason| state.record(Stage::Init, reason, None))?;
        let init = agent
            .get(format!("{root}/init.mp4"))
            .call()
            .and_then(|r| {
                r.into_body()
                    .with_config()
                    .limit(64 * 1024 * 1024)
                    .read_to_vec()
            })
            .map_err(|e| state.record(Stage::Init, request_reason(e), None))?;
        if init.is_empty() {
            state.record(Stage::Init, Reason::InvalidLength, None);
            return Err(());
        }
        let plan = Arc::new(Plan {
            state,
            agent,
            root,
            init: init.into(),
            count: ends.len(),
        });
        let run = plan.decode(0)?;
        Ok(Self {
            plan,
            run,
            ends,
            refresh,
        })
    }

    fn update(&mut self) -> Result<(), ()> {
        if !self.refresh {
            return Ok(());
        }
        let url = format!("{}/index.m3u8", self.plan.root);
        let state = &self.plan.state;
        let (ends, supported) = boundaries(&self.plan.agent, &url)
            .map_err(|reason| state.record(Stage::Duration, reason, None))?;
        if !supported || ends.len() != self.plan.count {
            state.record(Stage::Duration, Reason::InvalidManifest, None);
            return Err(());
        }
        self.ends = ends;
        state.set_duration_ms(self.total_duration().unwrap().as_millis() as u64);
        Ok(())
    }

    fn start(&self, i: usize) -> Duration {
        if i == 0 {
            Duration::ZERO
        } else {
            self.ends[i - 1]
        }
    }

    fn verify_end(&mut self) {
        let state = self.plan.state.clone();
        if state.stopped.load(Ordering::Acquire) || state.failure.get().is_some() {
            return;
        }
        if !self.run.complete.load(Ordering::Acquire) {
            state.record(Stage::Decode, Reason::Incomplete, None);
            return;
        }
        if !self.refresh || self.update().is_err() {
            return;
        }
        // 跳过的前缀可能仍有估时。只验证本次实际读取的后缀，含定位时丢弃的帧。
        let span = *self.ends.last().unwrap() - self.start(self.run.first);
        let expected = frames(span, self.sample_rate().get());
        let channels = self.channels().get() as u64;
        let actual = self.run.samples / channels;
        // 固定包长的音频可能在最后一包补零。只接受恰好填满该包的正偏差，绝不补偿缺帧。
        let packet = self.run.decoder.current_span_len().unwrap_or_default() as u64 / channels;
        let padded = packet != 0 && expected.next_multiple_of(packet) == actual;
        if expected == 0 || (actual != expected && !padded) || self.run.samples % channels != 0 {
            state.record(
                Stage::Decode,
                Reason::FrameMismatch,
                Some(actual as i64 - expected as i64),
            );
            return;
        }
        state.measured_end.store(true, Ordering::Release);
    }

    fn locate(&self, target: Duration) -> usize {
        self.ends
            .partition_point(|&end| end <= target)
            .min(self.ends.len() - 1)
    }

    fn seek(&mut self, target: Duration) -> Result<(), ()> {
        self.plan.state.measured_end.store(false, Ordering::Release);
        self.update()?;
        // 冷定位打开目标片后，它的实测时长才可见。若跨界则重新选片，禁止按旧时长截掉目标。
        for _ in 0..self.plan.count {
            let i = self.locate(target);
            let mut run = self.plan.decode(i)?;
            self.update()?;
            if self.locate(target) != i {
                continue;
            }
            let offset = target.min(self.ends[i]) - self.start(i);
            let skip = frames(offset, run.decoder.sample_rate().get())
                .checked_mul(run.decoder.channels().get() as u64)
                .and_then(|n| usize::try_from(n).ok())
                .ok_or(())?;
            if skip > 0 && run.decoder.nth(skip - 1).is_none() {
                return Err(());
            }
            run.samples = skip as u64;
            self.run = run;
            return Ok(());
        }
        Err(())
    }
}

impl Iterator for Segmented {
    type Item = f32;
    fn next(&mut self) -> Option<f32> {
        if self.run.checked {
            return None;
        }
        let sample = self.run.decoder.next();
        if sample.is_some() {
            self.run.samples += 1;
            #[cfg(debug_assertions)]
            if let Some(t) = &self.plan.state.trace {
                t.stamp(&t.decoded);
            }
        } else {
            self.run.checked = true;
            self.verify_end();
        }
        sample
    }
}

impl Source for Segmented {
    fn current_span_len(&self) -> Option<usize> {
        self.run.decoder.current_span_len()
    }
    fn channels(&self) -> rodio::ChannelCount {
        self.run.decoder.channels()
    }
    fn sample_rate(&self) -> rodio::SampleRate {
        self.run.decoder.sample_rate()
    }
    fn total_duration(&self) -> Option<Duration> {
        let end = *self.ends.last()?;
        let rate = self.sample_rate().get();
        Some(if self.refresh {
            Duration::from_secs_f64(frames(end, rate) as f64 / rate as f64)
        } else {
            end
        })
    }
    fn try_seek(&mut self, target: Duration) -> Result<(), SeekError> {
        self.seek(target).map_err(|_| {
            self.plan.state.record(Stage::Decode, Reason::Seek, None);
            SeekError::Other(Arc::new(io::Error::other("分片定位失败")))
        })
    }
}
