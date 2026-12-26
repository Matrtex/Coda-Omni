// 不可播放曲目 4 秒自动跳过状态机：覆盖解析失败与解码失败，用户操作即时取消且连续失败 5 次熔断。

use crate::{
    media::PlayMode,
    model::{Model, ROW},
};
use std::time::{Duration, Instant};

pub const AUTO_SKIP_DELAY: Duration = Duration::from_secs(4);
pub const MAX_CONSECUTIVE_SKIPS: u8 = 5;

#[derive(Clone, Debug)]
pub struct AutoSkip {
    pub track_idx: usize,
    pub deadline: Instant,
    pub consecutive_skips: u8,
}

#[derive(Default, Debug)]
pub struct AutoSkipState {
    pub pending: Option<AutoSkip>,
    pub streak: u8,
}

impl AutoSkipState {
    pub fn cancel(&mut self) {
        self.pending = None;
        self.streak = 0;
    }

    pub fn reset_streak(&mut self) {
        self.pending = None;
        self.streak = 0;
    }

    pub fn remaining(&self) -> Option<Duration> {
        self.pending
            .as_ref()
            .map(|p| p.deadline.saturating_duration_since(Instant::now()))
    }
}

impl Model {
    /// 当在线地址解析失败或底层音频输出最终失败时，安排 4 秒后自动切换下一首。
    pub fn schedule_auto_skip(&mut self, reason: String) {
        let raw_base = reason.trim().trim_end_matches(['。', '.', '，', ',']);
        let base = if raw_base.contains("登录") {
            "该曲目暂无法播放"
        } else {
            raw_base
        };
        let ineligible = self.demo()
            || self.media.queue.len() <= 1
            || self.media.mode == PlayMode::RepeatOne
            || !self.media.has_next_track();
        if ineligible {
            self.shell.auto_skip.pending = None;
            if !base.is_empty() {
                self.shell.notice(base.to_owned());
            }
            return;
        }
        if self.shell.auto_skip.streak >= MAX_CONSECUTIVE_SKIPS {
            self.shell.auto_skip.pending = None;
            self.shell
                .notice("连续多首曲目暂不可播放，已暂停自动切换");
            return;
        }
        let next_streak = self.shell.auto_skip.streak.saturating_add(1);
        self.shell.auto_skip.pending = Some(AutoSkip {
            track_idx: self.index(),
            deadline: Instant::now() + AUTO_SKIP_DELAY,
            consecutive_skips: next_streak,
        });
        let msg = if base.is_empty() {
            "该曲目暂无法播放，4 秒后自动切换下一首".to_owned()
        } else {
            format!("{base}，4 秒后自动切换下一首")
        };
        self.shell.notice(msg);
    }

    /// 轮询自动跳过计时器：到期且曲目未被用户切走时自动跳至下一首并尝试起播。
    pub fn poll_auto_skip(&mut self) -> bool {
        let Some(pending) = self.shell.auto_skip.pending.clone() else {
            return false;
        };
        if pending.track_idx != self.index()
            || self.playing()
            || self.media.queue.len() <= 1
            || self.media.mode == PlayMode::RepeatOne
            || !self.media.has_next_track()
        {
            self.shell.auto_skip.pending = None;
            return false;
        }
        if Instant::now() < pending.deadline {
            return false;
        }
        self.shell.auto_skip.pending = None;
        self.shell.auto_skip.streak = pending.consecutive_skips;
        let old = self.index();
        self.cancel_resolution();
        self.media.step(1);
        if !self.media.queue.is_empty() {
            self.media.play(self.index());
        }
        if old != self.index() {
            self.online.local_notes.clear();
            self.shell.micro.interrupt(old, self.crossfade);
            self.previous = old;
            self.crossfade = 0.;
            self.lyrics.reset(self.active() as f32 * ROW);
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        media::Track,
        model::Action,
        online::Song,
        shell::Cmd,
    };
    use std::path::PathBuf;

    fn model_with_streams(count: usize) -> Model {
        let mut m = Model::new();
        for i in 0..count {
            let mut song = Song::default();
            song.source = "netease".into();
            song.id = format!("s{i}");
            song.title = format!("Track {i}");
            song.artist = "Artist".into();
            song.duration = 240.0;
            let id = m.media.prepare_stream(
                &format!("7:netease:s{i}"),
                Track {
                    path: PathBuf::new(),
                    title: song.title.clone(),
                    artist: song.artist.clone(),
                    album: String::new(),
                    duration: song.duration,
                },
            );
            m.shell.streams.insert(id, song);
            m.media.queue.push(id);
        }
        m.media.current = 0;
        m
    }

    #[test]
    fn auto_skip_triggers_on_playback_error_and_advances_after_deadline() {
        let mut m = model_with_streams(3);
        m.shell.resolve = Some((0, None));
        m.schedule_auto_skip("该曲目需要平台会员才能播放".into());
        assert!(m.shell.auto_skip.pending.is_some());
        assert!(m.shell.toast.contains("4 秒后自动切换下一首"));
        // 截止前不切歌。
        assert!(!m.poll_auto_skip());
        assert_eq!(m.index(), 0);
        // 到期后自动切到下一首，并递增连续跳过计数。
        m.shell.auto_skip.pending.as_mut().unwrap().deadline =
            Instant::now() - Duration::from_millis(10);
        assert!(m.poll_auto_skip());
        assert_eq!(m.index(), 1);
        assert_eq!(m.shell.auto_skip.streak, 1);
        assert!(m.shell.auto_skip.pending.is_none());
    }

    #[test]
    fn auto_skip_cancels_on_user_actions_and_respects_repeat_one_single_track_and_cap() {
        // 1. 单曲循环与单曲队列禁止自动跳过。
        let mut single = model_with_streams(1);
        single.schedule_auto_skip("暂不可播".into());
        assert!(single.shell.auto_skip.pending.is_none());

        let mut m = model_with_streams(3);
        m.media.mode = PlayMode::RepeatOne;
        m.schedule_auto_skip("暂不可播".into());
        assert!(m.shell.auto_skip.pending.is_none());

        // 2. 用户手动切歌/暂停/点播立即取消倒计时并清零连续跳过计数。
        m.media.mode = PlayMode::RepeatAll;
        m.shell.auto_skip.streak = 3;
        m.schedule_auto_skip("暂不可播".into());
        assert!(m.shell.auto_skip.pending.is_some());
        m.click(Action::Toggle);
        assert!(m.shell.auto_skip.pending.is_none());
        assert_eq!(m.shell.auto_skip.streak, 0);

        m.schedule_auto_skip("暂不可播".into());
        assert!(m.shell.auto_skip.pending.is_some());
        m.command(Cmd::Clear);
        assert!(m.shell.auto_skip.pending.is_none());

        // 3. 连续跳过达到 5 次上限后熔断停止，并提示用户。
        let mut cap = model_with_streams(8);
        cap.shell.auto_skip.streak = MAX_CONSECUTIVE_SKIPS;
        cap.schedule_auto_skip("版权受限".into());
        assert!(cap.shell.auto_skip.pending.is_none());
        assert!(cap.shell.toast.contains("连续多首曲目暂不可播放"));
    }

    #[test]
    fn resolve_failure_clears_shell_resolve_and_schedules_auto_skip() {
        let mut m = model_with_streams(2);
        // 模拟 Bridge 已就绪且目标音源停用/解析失败：必须立刻清除 shell.resolve 并触发自动跳过。
        m.online.ready = true;
        m.shell.resolve = Some((0, None));
        let song = m.shell.streams[&0].clone();
        m.online.play(song, "");
        assert!(m.update_online());
        assert!(m.shell.resolve.is_none(), "解析失败必须立即清除 shell.resolve");
        assert!(m.shell.auto_skip.pending.is_some());
    }

    #[test]
    fn unplayable_toast_never_prompts_user_to_login() {
        let mut m = model_with_streams(3);
        m.schedule_auto_skip("酷狗音乐 需要登录账号后才可播放该曲目".into());
        assert_eq!(m.shell.toast, "该曲目暂无法播放，4 秒后自动切换下一首");
        assert!(!m.shell.toast.contains("登录"));

        let mut single = model_with_streams(1);
        single.schedule_auto_skip("请先登录该音乐平台后播放".into());
        assert_eq!(single.shell.toast, "该曲目暂无法播放");
        assert!(!single.shell.toast.contains("登录"));
    }
}
