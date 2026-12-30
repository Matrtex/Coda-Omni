// 切音质时静音预解码新流，确认能在当前进度输出后才替换旧播放器。

use super::{stream::valid_ticket, Media, Output};
use coda_native::audio::{ENDED, FAILED, READY};
use std::path::Path;
use std::time::{Duration, Instant};

const FAILED_SWITCH: &str = "音质切换失败，已保留原音频";
const TIMEOUT: Duration = Duration::from_secs(45);

pub(super) struct QualitySwitch {
    player: Output,
    track: usize,
    quality: String,
    actual_quality: String,
    is_preview: bool,
    url: String,
    lx: bool,
    deadline: Instant,
    pub(super) target: Option<u64>,
    reseek_attempts: u8,
}

/// 判断切音质预解码时钟是否偏离过大需要重新定位（仅允许一次重定位，避免在线 Range 拉取耗时造成无限循环）。
pub(super) fn should_reseek_candidate(
    target: Option<u64>,
    sample_ms: u64,
    now_ms: u64,
    reseek_attempts: u8,
) -> bool {
    if target.is_none() {
        return true;
    }
    reseek_attempts == 0 && sample_ms.abs_diff(now_ms) > 800
}

// 分段候选收到定位请求后仍可能只展示旧清单上限，须等时钟越过目标再判短。
fn past_end(segmented: bool, target: Option<u64>, position: u64, duration: u64, now: u64) -> bool {
    duration != 0 && now >= duration && (!segmented || target.is_some_and(|ms| position > ms))
}

#[cfg(test)]
#[test]
fn candidate_waits_for_segment_clock_before_rejecting_short_duration() {
    assert!(!past_end(true, None, 0, 2044, 2047));
    assert!(!past_end(true, Some(2047), 2044, 2044, 2047));
    assert!(!past_end(true, Some(2047), 2047, 2048, 2047));
    assert!(past_end(true, Some(2047), 2048, 2048, 2048));
    assert!(past_end(false, None, 0, 2044, 2047));
}

impl Media {
    pub fn switch_quality(&mut self, url: &str, quality: String) {
        self.switch_quality_with_actual(url, quality, String::new(), false, false);
    }

    pub fn switch_quality_with_actual(
        &mut self,
        url: &str,
        quality: String,
        actual_quality: String,
        is_preview: bool,
        lx: bool,
    ) {
        if self.player.as_ref().is_some_and(|out| out.owns_stream(url)) { return; }
        self.cancel_quality();
        if self.player.is_none()
            || !self.queue.contains(&self.current)
            || self.streams.get(&self.current).is_none_or(|s| s.suspended)
        {
            coda_native::segments::release(url);
            return;
        }
        let Some(player) = valid_ticket(url).then(|| Output::open(url)).flatten() else {
            coda_native::segments::release(url);
            self.status = FAILED_SWITCH.into();
            return;
        };
        // 两种输出都以零音量创建。解码期间仍由原播放器接收暂停、拖动和音量操作。
        self.quality_switch = Some(QualitySwitch {
            player,
            track: self.current,
            quality,
            actual_quality,
            is_preview,
            url: url.to_owned(),
            lx,
            deadline: Instant::now() + TIMEOUT,
            target: None,
            reseek_attempts: 0,
        });
    }

    pub fn switching_quality(&self, track: usize) -> bool {
        self.quality_switch.as_ref().is_some_and(|q| q.track == track)
    }

    pub fn has_pending_quality_switch(&self) -> bool {
        self.quality_switch.is_some()
    }

    pub fn take_quality(&mut self) -> Option<String> {
        self.switched_quality.take().map(|(quality, _, _, _, _)| quality)
    }

    pub fn take_quality_with_actual(&mut self) -> Option<(String, String, bool, String, bool)> {
        self.switched_quality.take()
    }

    pub fn cancel_quality(&mut self) {
        self.quality_switch = None;
        self.switched_quality = None;
    }

    pub(super) fn poll_quality(&mut self) -> bool {
        let Some(mut next) = self.quality_switch.take() else {
            return false;
        };
        if self.player.is_none() || self.current != next.track {
            return false;
        }
        let Some(sample) = next.player.snapshot() else {
            self.status = FAILED_SWITCH.into();
            return true;
        };
        if Instant::now() >= next.deadline || sample.state == ENDED {
            self.status = FAILED_SWITCH.into();
            return true;
        }
        if sample.state == FAILED {
            // 不接受 Range 的票据尝试系统解码。此处仅有已验证的回环 URL，绝不回退到本地路径。
            let Some(fallback) = next.player.fallback(Path::new("")) else {
                self.status = FAILED_SWITCH.into();
                return true;
            };
            next.player = fallback;
            next.target = None;
            self.quality_switch = Some(next);
            return false;
        }
        if sample.state != READY {
            self.quality_switch = Some(next);
            return false;
        }
        let now = (self.position * 1000.).round() as u64;
        if past_end(
            next.player.segmented(), next.target, sample.position_ms, sample.duration_ms, now,
        ) {
            self.status = FAILED_SWITCH.into();
            return true;
        }

        // READY 在首帧解码之前发出，等待定位后的真实音频时钟前进。
        // seek 未完成时读到的只是请求位置，不能据此判断成功。
        if next
            .target
            .is_some_and(|target| sample.position_ms <= target)
        {
            self.quality_switch = Some(next);
            return false;
        }
        if should_reseek_candidate(next.target, sample.position_ms, now, next.reseek_attempts) {
            if next.target.is_some() {
                next.reseek_attempts = next.reseek_attempts.saturating_add(1);
            }
            if now > 0 || sample.position_ms > 140 {
                next.player.seek(now);
            }
            next.target = Some(now);
            self.quality_switch = Some(next);
            return false;
        }
        // 分段候选必须有真实定位后的采样，不能用最后一次尚未完成的 seek 作为交接凭据。
        if coda_native::segments::base(&next.url).is_some() {
            if sample.position_ms.abs_diff(now) > 350 {
                self.status = FAILED_SWITCH.into();
                return true;
            }
            next.player.set_paused(!self.playing);
        } else if !self.playing {
            next.player.set_paused(true);
            next.player.seek(now);
        } else if sample.position_ms.abs_diff(now) > 350 {
            next.player.seek(now);
        }
        if next.player.snapshot().is_none_or(|s| s.state != READY) {
            self.status = FAILED_SWITCH.into();
            return true;
        }
        next.player.set_volume(self.volume());
        let previous = self.player.replace(next.player);
        if let Some(stream) = self.streams.get_mut(&self.current) {
            stream.url = next.url.clone().into();
        }
        drop(previous);
        if sample.duration_ms > 0 {
            self.duration = sample.duration_ms as f64 / 1000.;
        }
        // 保留同一首歌的收听计时和歌词，不再走选曲、记历史或自动播放流程。
        self.switched_quality = Some((
            next.quality,
            next.actual_quality,
            next.is_preview,
            next.url,
            next.lx,
        ));
        self.status = if self.playing {
            "正在播放"
        } else {
            "已暂停"
        }
        .into();
        true
    }
}
