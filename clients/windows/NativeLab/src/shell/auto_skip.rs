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
    pub failed_track: Option<usize>,
    pub streak: u8,
}

impl AutoSkipState {
    pub fn cancel(&mut self) {
        self.pending = None;
        self.failed_track = None;
        self.streak = 0;
    }

    pub fn reset_streak(&mut self) {
        self.pending = None;
        self.failed_track = None;
        self.streak = 0;
    }

    pub fn remaining(&self) -> Option<Duration> {
        self.pending
            .as_ref()
            .map(|p| p.deadline.saturating_duration_since(Instant::now()))
    }
}

/// 结合曲目所属平台实际登录态对不可播原因精确归类：已登录绝不催促登录，未登录需鉴权时明确提示。
pub(crate) fn format_unplayable_reason(reason: &str, platform_logged_in: Option<bool>) -> String {
    let raw = reason.trim().trim_end_matches(['。', '.', '，', ',']);
    let low = raw.to_ascii_lowercase();
    if raw.is_empty() {
        return "该曲目暂无法播放".to_owned();
    }
    if raw.contains("会员") || low.contains("vip") {
        return "该曲目需平台 VIP 权限".to_owned();
    }
    if raw.contains("版权")
        || raw.contains("下架")
        || raw.contains("地区")
        || low.contains("copyright")
        || low.contains("geo")
        || low.contains("region")
        || low.contains("removed")
    {
        return "该曲目暂无版权或已下架".to_owned();
    }
    if raw.contains("超时")
        || raw.contains("网络")
        || raw.contains("连接")
        || low.contains("timeout")
        || low.contains("network")
    {
        return "音频加载超时或网络异常".to_owned();
    }
    let mentions_auth = raw.contains("登录")
        || raw.contains("授权")
        || raw.contains("当前账号")
        || raw.contains("账号")
        || raw.contains("曲目权限")
        || low.contains("unauthorized")
        || low.contains("login");
    if mentions_auth {
        return if platform_logged_in == Some(false) {
            "该曲目需登录对应平台播放".to_owned()
        } else {
            "该曲目暂无法播放".to_owned()
        };
    }
    raw.to_owned()
}

impl Model {
    fn current_platform_logged_in(&self) -> Option<bool> {
        let song = self.shell.streams.get(&self.index())?;
        self.online
            .plugins
            .iter()
            .find(|p| p.id.eq_ignore_ascii_case(&song.source))
            .map(|p| p.logged_in)
    }

    /// 当在线地址解析失败或底层音频输出最终失败时，安排 4 秒后自动切换下一首。
    pub fn schedule_auto_skip(&mut self, reason: String) {
        self.shell.auto_skip.failed_track = Some(self.index());
        let base = format_unplayable_reason(&reason, self.current_platform_logged_in());
        let ineligible = self.demo()
            || self.media.queue.len() <= 1
            || self.media.mode == PlayMode::RepeatOne
            || !self.media.has_next_track();
        if ineligible {
            self.shell.auto_skip.pending = None;
            if !base.is_empty() {
                self.shell.notice(base);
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
    fn unplayable_toast_distinguishes_login_vip_copyright_timeout_by_auth_state() {
        use crate::online::Plugin;
        let mut m = model_with_streams(3);
        // 1. 平台已登录：绝不催促登录，精确区分 VIP / 版权 / 超时 / 通用不可播。
        let mut logged = Plugin::default();
        logged.id = "netease".into();
        logged.enabled = true;
        logged.logged_in = true;
        m.online.plugins.push(logged);
        for raw in [
            "酷狗音乐 需要登录账号后才可播放该曲目",
            "QQ 音乐未为当前账号返回可播放的音频，请检查授权与曲目权限",
        ] {
            m.schedule_auto_skip(raw.into());
            assert_eq!(m.shell.toast, "该曲目暂无法播放，4 秒后自动切换下一首");
            assert!(!m.shell.toast.contains("登录"));
        }
        m.schedule_auto_skip("该曲目需要平台会员才能播放".into());
        assert_eq!(m.shell.toast, "该曲目需平台 VIP 权限，4 秒后自动切换下一首");
        m.schedule_auto_skip("该曲目因版权限制已下架".into());
        assert_eq!(m.shell.toast, "该曲目暂无版权或已下架，4 秒后自动切换下一首");
        m.schedule_auto_skip("连接插件服务失败或已超时".into());
        assert_eq!(m.shell.toast, "音频加载超时或网络异常，4 秒后自动切换下一首");

        // 2. 平台确实未登录且上游要求登录：明确提示需登录对应平台播放。
        m.online.plugins[0].logged_in = false;
        m.schedule_auto_skip("该曲目需登录对应平台播放".into());
        assert_eq!(m.shell.toast, "该曲目需登录对应平台播放，4 秒后自动切换下一首");

        // 3. 单曲队列不追加自动切换尾缀。
        let mut single = model_with_streams(1);
        let mut p = Plugin::default();
        p.id = "netease".into();
        p.logged_in = true;
        single.online.plugins.push(p);
        single.schedule_auto_skip("QQ 音乐未为当前账号返回可播放的音频，请检查授权与曲目权限".into());
        assert_eq!(single.shell.toast, "该曲目暂无法播放");
    }

    #[test]
    fn manual_step_after_unplayable_track_cancels_auto_skip_and_starts_playback() {
        // 1. 在线曲目解析失败后（auto_skip 已挂起且 playing == false），手动点下一首应取消倒计时并立即排入下一首解析。
        let mut m = model_with_streams(3);
        m.schedule_auto_skip("该曲目暂无法播放".into());
        assert!(m.shell.auto_skip.pending.is_some());
        assert!(!m.playing());
        m.click(Action::Step(1));
        assert_eq!(m.index(), 1);
        assert!(m.shell.auto_skip.pending.is_none());
        assert!(m.shell.auto_skip.failed_track.is_none());
        assert!(
            m.media.has_pending_stream(),
            "不可播曲目后手动切下一首应立即触发新曲起播解析"
        );

        // 2. 手动点上一首同样在不可播失败态后立即触发起播，即便达到连续失败上限未挂起倒计时。
        let mut capped = model_with_streams(3);
        capped.media.current = 1;
        capped.shell.auto_skip.streak = MAX_CONSECUTIVE_SKIPS;
        capped.schedule_auto_skip("版权受限".into());
        assert!(capped.shell.auto_skip.pending.is_none());
        assert_eq!(capped.shell.auto_skip.failed_track, Some(1));
        capped.click(Action::Step(-1));
        assert_eq!(capped.index(), 0);
        assert!(capped.media.has_pending_stream());

        // 3. 正常手动暂停后点下一首不应误自动起播，保持暂停态。
        let mut paused = model_with_streams(3);
        assert!(!paused.playing() && paused.shell.auto_skip.pending.is_none());
        paused.click(Action::Step(1));
        assert_eq!(paused.index(), 1);
        assert!(!paused.playing() && !paused.media.has_pending_stream());
    }
}
