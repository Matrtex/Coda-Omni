// 切音质时静音预解码新流，确认能在当前进度输出后才替换旧播放器。

use super::{stream::valid_ticket, Media, Output};
use coda_native::audio::{ENDED, FAILED, READY};
use std::path::Path;
use std::time::{Duration, Instant};

const FAILED_SWITCH: &str = "音质切换失败，已保留原音频";
const TIMEOUT: Duration = Duration::from_secs(18);

pub(super) struct QualitySwitch {
    player: Output,
    track: usize,
    quality: String,
    deadline: Instant,
    pub(super) target: Option<u64>,
}

impl Media {
    pub fn switch_quality(&mut self, url: &str, quality: String) {
        self.cancel_quality();
        if self.player.is_none()
            || !self.queue.contains(&self.current)
            || self.streams.get(&self.current).is_none_or(|s| s.suspended)
        {
            return;
        }
        let Some(player) = valid_ticket(url).then(|| Output::open(url)).flatten() else {
            self.status = FAILED_SWITCH.into();
            return;
        };
        // 两种输出都以零音量创建。解码期间仍由原播放器接收暂停、拖动和音量操作。
        self.quality_switch = Some(QualitySwitch {
            player,
            track: self.current,
            quality,
            deadline: Instant::now() + TIMEOUT,
            target: None,
        });
    }

    pub fn take_quality(&mut self) -> Option<String> {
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
        let sample = next.player.snapshot();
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
        if sample.duration_ms != 0 && now >= sample.duration_ms {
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
        if next.target.is_none() || sample.position_ms.abs_diff(now) > 140 {
            if now > 0 || sample.position_ms > 140 {
                next.player.seek(now);
            }
            next.target = Some(now);
            self.quality_switch = Some(next);
            return false;
        }
        // 暂停时严格定位，播放时允许一个设备回调内的相位差，避免再清空已预热的缓冲。
        if !self.playing {
            next.player.set_paused(true);
        }
        if !self.playing || sample.position_ms.abs_diff(now) > 20 {
            next.player.seek(now);
        }
        if next.player.snapshot().state != READY {
            self.status = FAILED_SWITCH.into();
            return true;
        }
        self.player.take();
        next.player.set_volume(self.volume());
        self.player = Some(next.player);
        if sample.duration_ms > 0 {
            self.duration = sample.duration_ms as f64 / 1000.;
        }
        // 保留同一首歌的收听计时和歌词，不再走选曲、记历史或自动播放流程。
        self.switched_quality = Some(next.quality);
        self.status = if self.playing {
            "正在播放"
        } else {
            "已暂停"
        }
        .into();
        true
    }
}
