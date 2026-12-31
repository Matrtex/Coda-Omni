// 分段时间轴只依赖时长和帧数，供不同播放器复用定位、读尽和输出排空规则。
use std::num::{NonZeroU16, NonZeroU32};
use std::time::Duration;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Issue {
    InvalidManifest,
    Incomplete,
    FrameMismatch(i64),
    ReadFailed,
    Empty,
    EarlyEnd,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum End {
    Estimated,
    Measured,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SeekPoint {
    pub index: usize,
    pub skip_frames: u64,
}

pub const REMEASURE_TAG: &str = "#CODA-REMEASURE:1";

pub struct Timeline {
    parts: Vec<Duration>,
    ends: Vec<Duration>,
    remeasure: bool,
}

// 清单以纳秒为单位；先累加再取最近的整帧，避免逐片毫秒取整累积误差。
fn frames(duration: Duration, rate: NonZeroU32) -> u64 {
    ((duration.as_nanos() * rate.get() as u128 + 500_000_000) / 1_000_000_000) as u64
}

fn checked_part(seconds: f64) -> Result<Duration, Issue> {
    if !seconds.is_finite() || seconds <= 0.0 || seconds > 600.0 {
        return Err(Issue::InvalidManifest);
    }
    let part = Duration::try_from_secs_f64(seconds).map_err(|_| Issue::InvalidManifest)?;
    if part.is_zero() || part > Duration::from_secs(600) {
        return Err(Issue::InvalidManifest);
    }
    Ok(part)
}

impl Timeline {
    pub fn new(
        durations: impl IntoIterator<Item = Duration>,
        remeasure: bool,
    ) -> Result<Self, Issue> {
        let mut parts = Vec::new();
        let mut ends = Vec::new();
        let mut total = Duration::ZERO;
        for part in durations {
            if part.is_zero() || part > Duration::from_secs(600) || ends.len() >= 4096 {
                return Err(Issue::InvalidManifest);
            }
            total += part;
            parts.push(part);
            ends.push(total);
        }
        if ends.is_empty() {
            return Err(Issue::InvalidManifest);
        }
        Ok(Self {
            parts,
            ends,
            remeasure,
        })
    }

    pub fn from_seconds(
        durations: impl IntoIterator<Item = f64>,
        remeasure: bool,
    ) -> Result<Self, Issue> {
        let mut parts = Vec::new();
        for seconds in durations {
            parts.push(checked_part(seconds)?);
        }
        Self::new(parts, remeasure)
    }

    pub fn count(&self) -> usize {
        self.ends.len()
    }

    pub fn remeasures(&self) -> bool {
        self.remeasure
    }

    pub fn part(&self, index: usize) -> Option<Duration> {
        self.parts.get(index).copied()
    }

    pub fn part_seconds(&self, index: usize) -> Option<f64> {
        self.part(index).map(|d| d.as_secs_f64())
    }

    /// 按下标替换已核验的分片时长，仅重算该片及之后的累计边界。
    pub fn replace_part(&mut self, index: usize, seconds: f64) -> Result<bool, Issue> {
        let updated = checked_part(seconds)?;
        if index >= self.parts.len() {
            return Err(Issue::InvalidManifest);
        }
        if self.parts[index] == updated {
            return Ok(false);
        }
        self.parts[index] = updated;
        let mut total = self.start(index);
        for i in index..self.parts.len() {
            total += self.parts[i];
            self.ends[i] = total;
        }
        Ok(true)
    }

    pub fn to_hls_playlist(&self) -> String {
        let longest = self
            .parts
            .iter()
            .map(|d| d.as_secs_f64())
            .fold(0.0_f64, f64::max)
            .ceil() as u64;
        let mut text = format!(
            "#EXTM3U\n#EXT-X-VERSION:7\n#EXT-X-PLAYLIST-TYPE:VOD\n#EXT-X-TARGETDURATION:{longest}\n#EXT-X-MEDIA-SEQUENCE:0\n#EXT-X-MAP:URI=\"init.mp4\"\n"
        );
        if self.remeasure {
            text.push_str(REMEASURE_TAG);
            text.push('\n');
        }
        for (i, d) in self.parts.iter().enumerate() {
            text.push_str(&format!(
                "#EXTINF:{}.{:09},\nseg/{i}.m4s\n",
                d.as_secs(),
                d.subsec_nanos()
            ));
        }
        text.push_str("#EXT-X-ENDLIST\n");
        text
    }

    pub fn parse_hls_playlist(manifest: &str) -> Result<Self, Issue> {
        if manifest.lines().next() != Some("#EXTM3U")
            || !manifest.lines().any(|s| s == "#EXT-X-ENDLIST")
        {
            return Err(Issue::InvalidManifest);
        }
        let mut parts = Vec::new();
        for line in manifest.lines() {
            if let Some(raw) = line.strip_prefix("#EXTINF:") {
                let value = raw
                    .split(',')
                    .next()
                    .and_then(|s| s.parse::<f64>().ok())
                    .ok_or(Issue::InvalidManifest)?;
                parts.push(checked_part(value)?);
            }
        }
        Self::new(parts, manifest.lines().any(|s| s == REMEASURE_TAG))
    }

    /// 同一清单的新版边界优先。未拉取片仍可保留估时，不能据此认定已播完。
    pub fn refresh(&mut self, updated: Self) -> Result<(), Issue> {
        if !self.remeasure || !updated.remeasure || updated.count() != self.count() {
            return Err(Issue::InvalidManifest);
        }
        *self = updated;
        Ok(())
    }

    fn start(&self, i: usize) -> Duration {
        if i == 0 {
            Duration::ZERO
        } else {
            self.ends[i - 1]
        }
    }

    fn end(&self) -> Duration {
        self.ends[self.count() - 1]
    }

    pub fn duration(&self, rate: NonZeroU32) -> Duration {
        if self.remeasure {
            Duration::from_secs_f64(frames(self.end(), rate) as f64 / rate.get() as f64)
        } else {
            self.end()
        }
    }

    /// 半开区间，恰好落在边界时从下一片开始；超出末尾则丢完末片。
    pub fn locate(&self, target: Duration, rate: NonZeroU32) -> SeekPoint {
        let target_frame = frames(target.min(self.end()), rate);
        let index = self
            .ends
            .partition_point(|&end| frames(end, rate) <= target_frame)
            .min(self.count() - 1);
        SeekPoint {
            index,
            skip_frames: target_frame - frames(self.start(index), rate),
        }
    }

    /// 末片字节读尽后，调用方须先刷新可复测的清单。只比较本次实际消费的后缀，
    /// 包含定位丢弃的样本，避免把跳过的估算前缀算作缺帧。
    pub fn verify(
        &self,
        first: usize,
        complete: bool,
        rate: NonZeroU32,
        channels: NonZeroU16,
        samples: u64,
        packet_samples: usize,
    ) -> Result<End, Issue> {
        if first >= self.count() || !complete {
            return Err(Issue::Incomplete);
        }
        if !self.remeasure {
            return Ok(End::Estimated);
        }
        let expected = frames(self.end() - self.start(first), rate);
        let channels = channels.get() as u64;
        let actual = samples / channels;
        // 固定包长音频只允许末包填充，不能少帧或多出整包。
        let packet = packet_samples as u64 / channels;
        let padded = packet != 0 && expected.checked_next_multiple_of(packet) == Some(actual);
        if expected == 0 || (actual != expected && !padded) || samples % channels != 0 {
            return Err(Issue::FrameMismatch(
                (actual as i128 - expected as i128).clamp(i64::MIN as i128, i64::MAX as i128)
                    as i64,
            ));
        }
        Ok(End::Measured)
    }
}

impl End {
    /// 仅在输出缓冲已排空后调用。整曲及无复测时钟的音源继续保留原提前结束保护。
    pub fn after_drain(self, failed: bool, played_ms: u64, total_ms: u64) -> Result<(), Issue> {
        if failed {
            Err(Issue::ReadFailed)
        } else if played_ms == 0 {
            Err(Issue::Empty)
        } else if self == Self::Estimated && played_ms.saturating_add(1500) < total_ms {
            Err(Issue::EarlyEnd)
        } else {
            Ok(())
        }
    }
}
