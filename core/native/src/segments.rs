// 将受控点播清单按序送入同一个非随机访问解码器，定位时从目标片重建并丢弃片内帧。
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
    #[cfg(debug_assertions)]
    trace: Option<Arc<timing::Trace>>,
    agent: Agent,
    root: String,
    init: Arc<[u8]>,
    count: usize,
    failed: Arc<AtomicBool>,
    stopped: Arc<AtomicBool>,
}

struct Parts {
    plan: Arc<Plan>,
    next: usize,
    body: Mutex<Box<dyn Read + Send>>,
}

impl Read for Parts {
    fn read(&mut self, dst: &mut [u8]) -> io::Result<usize> {
        if dst.is_empty() {
            return Ok(0);
        }
        let result = self.read_part(dst);
        if result.is_err() && !self.plan.stopped.load(Ordering::Acquire) {
            self.plan.failed.store(true, Ordering::Release);
        }
        result
    }
}

impl Parts {
    fn read_part(&mut self, dst: &mut [u8]) -> io::Result<usize> {
        loop {
            if self.plan.stopped.load(Ordering::Acquire) {
                return Err(io::ErrorKind::ConnectionAborted.into());
            }
            let body = self.body.get_mut().map_err(|_| io::ErrorKind::BrokenPipe)?;
            let n = body.read(dst)?;
            #[cfg(debug_assertions)]
            if n > 0 && self.next == 1 {
                if let Some(t) = &self.plan.trace { t.stamp(&t.part); }
            }
            if n > 0 || self.next >= self.plan.count {
                return Ok(n);
            }
            let response = self
                .plan
                .agent
                .get(format!("{}/seg/{}.m4s", self.plan.root, self.next))
                .call()
                .map_err(io::Error::other)?;
            if response.status() != 200
                || !response
                    .headers()
                    .get("content-length")
                    .and_then(|v| v.to_str().ok()?.parse::<u64>().ok())
                    .is_some_and(|n| (1..=64 * 1024 * 1024).contains(&n))
            {
                return Err(io::ErrorKind::InvalidData.into());
            }
            *body = Box::new(response.into_body().into_reader());
            self.next += 1;
        }
    }
}

impl Seek for Parts {
    fn seek(&mut self, _: SeekFrom) -> io::Result<u64> {
        Err(io::ErrorKind::Unsupported.into())
    }
}

impl Plan {
    fn decode(self: &Arc<Self>, index: usize) -> Result<Decoder<Parts>, ()> {
        let parts = Parts {
            plan: self.clone(),
            next: index,
            body: Mutex::new(Box::new(Cursor::new(self.init.clone()))),
        };
        Decoder::builder()
            .with_data(parts)
            .with_hint("m4a")
            .with_mime_type("audio/mp4")
            .with_seekable(false)
            .build()
            .map_err(|_| ())
    }
}

pub(crate) struct Segmented {
    plan: Arc<Plan>,
    decoder: Decoder<Parts>,
    ends: Vec<Duration>,
    refresh: bool,
}

// 每次定位只重读同一张回环清单，不追随清单里的资源地址。
fn boundaries(agent: &Agent, url: &str) -> Result<(Vec<Duration>, bool), ()> {
    let manifest = agent
        .get(url)
        .call()
        .map_err(|_| ())?
        .into_body()
        .with_config()
        .limit(512 * 1024)
        .read_to_string()
        .map_err(|_| ())?;
    let mut ends = Vec::new();
    let mut total = 0.0;
    for line in manifest.lines() {
        if let Some(raw) = line.strip_prefix("#EXTINF:") {
            let t = raw
                .split(',')
                .next()
                .and_then(|s| s.parse::<f64>().ok())
                .filter(|v| *v > 0. && *v <= 600.)
                .ok_or(())?;
            if ends.len() >= 4096 {
                return Err(());
            }
            total += t;
            ends.push(Duration::from_secs_f64(total));
        }
    }
    if ends.is_empty()
        || !manifest.starts_with("#EXTM3U")
        || !manifest.contains("#EXT-X-ENDLIST")
    {
        return Err(());
    }
    Ok((ends, manifest.lines().any(|s| s == "#CODA-REMEASURE:1")))
}

impl Segmented {
    pub(crate) fn open(
        url: &str,
        failed: Arc<AtomicBool>,
        stopped: Arc<AtomicBool>,
        #[cfg(debug_assertions)] trace: Option<Arc<timing::Trace>>,
    ) -> Result<Self, ()> {
        let root = base(url).ok_or(())?.to_owned();
        let agent = build_agent();
        let (ends, refresh) = boundaries(&agent, url)?;
        let init = agent
            .get(format!("{root}/init.mp4"))
            .call()
            .map_err(|_| ())?
            .into_body()
            .with_config()
            .limit(64 * 1024 * 1024)
            .read_to_vec()
            .map_err(|_| ())?;
        let plan = Arc::new(Plan {
            #[cfg(debug_assertions)]
            trace,
            agent,
            root,
            init: init.into(),
            count: ends.len(),
            failed,
            stopped,
        });
        let decoder = plan.decode(0)?;
        Ok(Self { plan, decoder, ends, refresh })
    }
}

impl Iterator for Segmented {
    type Item = f32;
    fn next(&mut self) -> Option<f32> {
        let sample = self.decoder.next();
        #[cfg(debug_assertions)]
        if sample.is_some() {
            if let Some(t) = &self.plan.trace { t.stamp(&t.decoded); }
        }
        sample
    }
}

impl Source for Segmented {
    fn current_span_len(&self) -> Option<usize> {
        self.decoder.current_span_len()
    }
    fn channels(&self) -> rodio::ChannelCount {
        self.decoder.channels()
    }
    fn sample_rate(&self) -> rodio::SampleRate {
        self.decoder.sample_rate()
    }
    fn total_duration(&self) -> Option<Duration> {
        self.ends.last().copied()
    }
    fn try_seek(&mut self, target: Duration) -> Result<(), SeekError> {
        let error = || SeekError::Other(Arc::new(io::Error::other("分片定位失败")));
        if self.refresh {
            let url = format!("{}/index.m3u8", self.plan.root);
            let (updated, supported) = boundaries(&self.plan.agent, &url).map_err(|_| error())?;
            if !supported || updated.len() != self.plan.count { return Err(error()); }
            self.ends = updated;
        }
        let ends = &self.ends;
        let i = ends
            .partition_point(|&end| end <= target)
            .min(ends.len() - 1);
        let start = if i == 0 { Duration::ZERO } else { ends[i - 1] };
        let mut decoder = self.plan.decode(i).map_err(|_| error())?;
        let frames = ((target.min(ends[i]) - start).as_secs_f64()
            * decoder.sample_rate().get() as f64)
            .round() as usize;
        let count = frames.saturating_mul(decoder.channels().get() as usize);
        if count > 0 && decoder.nth(count - 1).is_none() && target < ends[i] {
            return Err(error());
        }
        self.decoder = decoder;
        Ok(())
    }
}
