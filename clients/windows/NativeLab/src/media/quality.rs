// 切音质时静音预解码新流，确认能在当前进度输出后才替换旧播放器。

use super::{output, stream::valid_ticket, Media, Output};
use coda_native::audio::{Failure, Reason, Stage, ENDED, FAILED, OPENING, READY};
use std::path::Path;
use std::time::{Duration, Instant};

const FAILED_SWITCH: &str = "音质切换失败，已保留原音频";
const TIMEOUT: Duration = Duration::from_secs(45);

fn switch_failure(stage: Stage, reason: Reason) -> Failure {
    Failure {
        stage,
        segment: None,
        reason,
        frame_delta: None,
    }
}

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
    first_failure: Option<Failure>,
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
mod tests {
    use super::*;
    use crate::media::output::SystemPlayer;
    use crate::media::Track;
    use std::path::PathBuf;
    use std::sync::atomic::Ordering;

    fn media_with_active_player() -> Media {
        let mut m = Media::default();
        let i = m.prepare_stream(
            "4:demo:1",
            Track {
                path: PathBuf::new(),
                title: "测试曲".into(),
                artist: "歌手".into(),
                album: String::new(),
                duration: 240.0,
            },
        );
        m.select(i);
        let (out, shared) = SystemPlayer::mock();
        shared.state.store(READY, Ordering::Release);
        m.player = Some(out);
        m.playing = true;
        m.started = true;
        m.position = 12.0;
        m.duration = 30.0;
        m
    }

    #[test]
    fn candidate_waits_for_segment_clock_before_rejecting_short_duration() {
        assert!(!past_end(true, None, 0, 2044, 2047));
        assert!(!past_end(true, Some(2047), 2044, 2044, 2047));
        assert!(!past_end(true, Some(2047), 2047, 2048, 2047));
        assert!(past_end(true, Some(2047), 2048, 2048, 2048));
        assert!(past_end(false, None, 0, 2044, 2047));
    }

    #[test]
    fn switch_failure_reports_distinct_first_stage_and_clears_stale_duration() {
        // 1. 非法票据在切档入口即上报 Init/Rejected。
        let mut m = media_with_active_player();
        m.switch_quality("https://example.invalid/not-loopback", "alac".into());
        assert_eq!(
            m.last_switch_failure.as_deref(),
            Some("stage=Init segment=None reason=Rejected frame_delta=None position_ms=12000")
        );

        // 2. 分配超时上报 Output/Timeout，绝不误报为 System。
        m.last_switch_failure = None;
        m.quality_switch = Some(QualitySwitch {
            player: Output::TimedOut,
            track: m.current,
            quality: "alac".into(),
            actual_quality: String::new(),
            is_preview: false,
            url: "http://127.0.0.1:1/api/proxy/stream/0123456789abcdef0123456789abcdef/index.m3u8".into(),
            lx: false,
            deadline: Instant::now() + TIMEOUT,
            target: None,
            reseek_attempts: 0,
            first_failure: None,
        });
        assert!(m.poll_quality());
        assert_eq!(
            m.last_switch_failure.as_deref(),
            Some("stage=Output segment=None reason=Timeout frame_delta=None position_ms=12000")
        );

        // 3. OPENING 超时 vs 定位期超时区分 Init/Timeout 与 Decode/Timeout。
        for (state, target, expected) in [
            (
                OPENING,
                None,
                "stage=Init segment=None reason=Timeout frame_delta=None position_ms=0",
            ),
            (
                READY,
                Some(12_000),
                "stage=Decode segment=None reason=Timeout frame_delta=None position_ms=12000",
            ),
        ] {
            let (out, shared) = SystemPlayer::mock();
            shared.state.store(state, Ordering::Release);
            shared.position_ms.store(target.unwrap_or(0), Ordering::Release);
            m.last_switch_failure = None;
            m.quality_switch = Some(QualitySwitch {
                player: out,
                track: m.current,
                quality: "alac".into(),
                actual_quality: String::new(),
                is_preview: false,
                url: "http://127.0.0.1:1/api/proxy/audio?ticket=0123456789abcdef0123456789abcdef".into(),
                lx: false,
                deadline: Instant::now() - Duration::from_millis(1),
                target,
                reseek_attempts: 0,
                first_failure: None,
            });
            assert!(m.poll_quality());
            assert_eq!(m.last_switch_failure.as_deref(), Some(expected));
        }

        // 4. 保留首个失败阶段：若原生流先在 Fetch/Timeout 失败并进入系统回退，回退再失败不得覆盖首个阶段。
        let (out, shared) = SystemPlayer::mock();
        shared.state.store(FAILED, Ordering::Release);
        shared.position_ms.store(12_000, Ordering::Release);
        m.last_switch_failure = None;
        m.quality_switch = Some(QualitySwitch {
            player: out,
            track: m.current,
            quality: "alac".into(),
            actual_quality: String::new(),
            is_preview: false,
            url: "http://127.0.0.1:1/api/proxy/audio?ticket=0123456789abcdef0123456789abcdef".into(),
            lx: false,
            deadline: Instant::now() + TIMEOUT,
            target: None,
            reseek_attempts: 0,
            first_failure: Some(Failure {
                stage: Stage::Fetch,
                segment: Some(2),
                reason: Reason::Timeout,
                frame_delta: None,
            }),
        });
        assert!(m.poll_quality());
        assert_eq!(
            m.last_switch_failure.as_deref(),
            Some("stage=Fetch segment=Some(2) reason=Timeout frame_delta=None position_ms=12000")
        );

        // 5. 分段候选时钟漂移超阈值上报 Decode/Seek。
        let (out, shared) = SystemPlayer::mock();
        shared.state.store(READY, Ordering::Release);
        shared.position_ms.store(12_900, Ordering::Release);
        shared.duration_ms.store(240_000, Ordering::Release);
        m.last_switch_failure = None;
        m.quality_switch = Some(QualitySwitch {
            player: out,
            track: m.current,
            quality: "alac".into(),
            actual_quality: String::new(),
            is_preview: false,
            url: "http://127.0.0.1:1/api/proxy/stream/0123456789abcdef0123456789abcdef/index.m3u8".into(),
            lx: false,
            deadline: Instant::now() + TIMEOUT,
            target: Some(12_000),
            reseek_attempts: 1,
            first_failure: None,
        });
        assert!(m.poll_quality());
        assert_eq!(
            m.last_switch_failure.as_deref(),
            Some("stage=Decode segment=None reason=Seek frame_delta=None position_ms=12900")
        );

        // 6. 交接成功但新流尚未提供有效时长时清零旧时长（30s 试听时长不得残留）。
        let (out, shared) = SystemPlayer::mock();
        shared.state.store(READY, Ordering::Release);
        shared.position_ms.store(12_050, Ordering::Release);
        shared.duration_ms.store(0, Ordering::Release);
        m.duration = 30.0;
        m.quality_switch = Some(QualitySwitch {
            player: out,
            track: m.current,
            quality: "alac".into(),
            actual_quality: String::new(),
            is_preview: false,
            url: "http://127.0.0.1:1/api/proxy/audio?ticket=0123456789abcdef0123456789abcdef".into(),
            lx: false,
            deadline: Instant::now() + TIMEOUT,
            target: Some(12_000),
            reseek_attempts: 0,
            first_failure: None,
        });
        assert!(m.poll_quality());
        assert_eq!(m.duration, 0.0);
        assert_eq!(m.take_quality().as_deref(), Some("alac"));
    }

    #[test]
    fn pre_playback_segmented_and_cached_fallback_clear_stale_duration() {
        let mut m = Media::default();
        let i = m.prepare_stream(
            "4:demo:seg",
            Track {
                path: PathBuf::new(),
                title: "分段测试".into(),
                artist: "歌手".into(),
                album: String::new(),
                duration: 30.0,
            },
        );
        m.select(i);
        // 缓存回退必须清除损坏缓存留下的旧时长。
        m.duration = 12.5;
        m.cached_playback = Some((i, "cache-key".into()));
        assert!(m.trigger_cached_fallback_if_active());
        assert_eq!(m.duration, 0.0);

        // 分段流预起播清零旧时长，不因旧试听时长误截断已恢复的播放位置。
        let seg_url = "http://127.0.0.1:1/api/proxy/stream/0123456789abcdef0123456789abcdef/index.m3u8";
        m.position = 45.0;
        m.duration = 30.0;
        m.streams.get_mut(&i).unwrap().url = seg_url.into();
        m.start_playback();
        assert_eq!(m.duration, 0.0);
        assert_eq!(m.position, 45.0);
        // 立即释放测试句柄，避免后台线程重试无效回环端口。
        m.player = None;
    }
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
        let valid = valid_ticket(url);
        let Some(player) = valid.then(|| Output::open(url)).flatten() else {
            coda_native::segments::release(url);
            let reason = if valid { Reason::Open } else { Reason::Rejected };
            let pos = (self.position * 1000.).round() as u64;
            self.record_switch_failure(output::failure_line(
                switch_failure(Stage::Init, reason),
                pos,
            ));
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
            first_failure: None,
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

    fn record_switch_failure(&mut self, line: String) {
        crate::diag_log::log_error("audio", &line);
        #[cfg(test)]
        {
            self.last_switch_failure = Some(line);
        }
    }

    fn report_quality_abort(
        &mut self,
        player: &Output,
        first_failure: Option<Failure>,
        position_ms: u64,
        fallback_stage: Option<(Stage, Reason)>,
    ) {
        let line = if let Some(first) = first_failure.or_else(|| player.failure()) {
            output::failure_line(first, position_ms)
        } else if let Some((stage, reason)) = fallback_stage {
            output::failure_line(switch_failure(stage, reason), position_ms)
        } else {
            player.format_failure(position_ms)
        };
        self.record_switch_failure(line);
        self.status = FAILED_SWITCH.into();
    }

    pub(super) fn poll_quality(&mut self) -> bool {
        let Some(mut next) = self.quality_switch.take() else {
            return false;
        };
        if self.player.is_none() || self.current != next.track {
            return false;
        }
        let now = (self.position * 1000.).round() as u64;
        let Some(sample) = next.player.snapshot() else {
            self.report_quality_abort(
                &next.player,
                next.first_failure,
                now,
                Some((Stage::Output, Reason::Timeout)),
            );
            return true;
        };
        if Instant::now() >= next.deadline {
            let stage = if sample.state == OPENING {
                Stage::Init
            } else if next.target.is_some() {
                Stage::Decode
            } else {
                Stage::Output
            };
            self.report_quality_abort(
                &next.player,
                next.first_failure,
                sample.position_ms,
                Some((stage, Reason::Timeout)),
            );
            return true;
        }
        if sample.state == ENDED {
            self.report_quality_abort(
                &next.player,
                next.first_failure,
                sample.position_ms,
                Some((Stage::Duration, Reason::EarlyEnd)),
            );
            return true;
        }
        if sample.state == FAILED {
            let first = next.first_failure.or_else(|| next.player.failure());
            let native_line = next.player.format_failure(sample.position_ms);
            // 不接受 Range 的票据尝试系统解码。此处仅有已验证的回环 URL，绝不回退到本地路径。
            let Some(fallback) = next.player.fallback(Path::new("")) else {
                let line = first
                    .map(|f| output::failure_line(f, sample.position_ms))
                    .unwrap_or(native_line);
                self.record_switch_failure(line);
                self.status = FAILED_SWITCH.into();
                return true;
            };
            self.record_switch_failure(native_line);
            next.first_failure = first;
            next.player = fallback;
            next.target = None;
            self.quality_switch = Some(next);
            return false;
        }
        if sample.state != READY {
            self.quality_switch = Some(next);
            return false;
        }
        if past_end(
            next.player.segmented(), next.target, sample.position_ms, sample.duration_ms, now,
        ) {
            self.report_quality_abort(
                &next.player,
                next.first_failure,
                sample.position_ms,
                Some((Stage::Duration, Reason::EarlyEnd)),
            );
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
                self.report_quality_abort(
                    &next.player,
                    next.first_failure,
                    sample.position_ms,
                    Some((Stage::Decode, Reason::Seek)),
                );
                return true;
            }
            next.player.set_paused(!self.playing);
        } else if !self.playing {
            next.player.set_paused(true);
            next.player.seek(now);
        } else if sample.position_ms.abs_diff(now) > 350 {
            next.player.seek(now);
        }
        let final_sample = match next.player.snapshot() {
            Some(s) if s.state == READY => s,
            Some(s) if s.state == FAILED => {
                self.report_quality_abort(&next.player, next.first_failure, s.position_ms, None);
                return true;
            }
            Some(s) => {
                let stage_reason = if s.state == ENDED {
                    (Stage::Duration, Reason::EarlyEnd)
                } else {
                    (Stage::Init, Reason::Open)
                };
                self.report_quality_abort(
                    &next.player,
                    next.first_failure,
                    s.position_ms,
                    Some(stage_reason),
                );
                return true;
            }
            None => {
                self.report_quality_abort(
                    &next.player,
                    next.first_failure,
                    now,
                    Some((Stage::Output, Reason::Timeout)),
                );
                return true;
            }
        };
        next.player.set_volume(self.volume());
        let previous = self.player.replace(next.player);
        if let Some(stream) = self.streams.get_mut(&self.current) {
            stream.url = next.url.clone().into();
        }
        drop(previous);
        let handoff_duration_ms = if final_sample.duration_ms > 0 {
            final_sample.duration_ms
        } else {
            sample.duration_ms
        };
        // 新流尚未回报有效时长时清零旧时长，避免残留上一档位或试听片段的时长。
        self.duration = if handoff_duration_ms > 0 {
            handoff_duration_ms as f64 / 1000.
        } else {
            0.0
        };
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
