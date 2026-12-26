// 在本机聚合近三十天的有效听歌记录，按 Windows 本地时区计算最活跃时段并渲染统计与足迹。
mod rows;

use crate::{
    interactions::Kind,
    media::ListeningRecord,
    model::{Action, Model},
    paint::{rect, rgba, Font, Rect},
    shell::Cmd,
    view::{ink, Scene},
};
use std::{
    cell::Cell,
    collections::HashSet,
    hash::{DefaultHasher, Hash, Hasher},
    time::{SystemTime, UNIX_EPOCH},
};
use windows::{
    core::{Interface, Result},
    Win32::{
        Foundation::{FILETIME, SYSTEMTIME},
        Graphics::Direct2D::{Common::*, *},
        System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTimeEx},
    },
};
use windows_numerics::Vector2;

const WINDOW_MS: u64 = 30 * 86_400_000;
const X: f32 = 276.;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Summary {
    minutes: u64,
    plays: usize,
    unique: usize,
    peak: usize,
}

fn local_hour(ms: u64) -> Option<usize> {
    let ticks = ms.checked_add(11_644_473_600_000)?.checked_mul(10_000)?;
    let file = FILETIME {
        dwLowDateTime: ticks as u32,
        dwHighDateTime: (ticks >> 32) as u32,
    };
    let mut utc = SYSTEMTIME::default();
    let mut local = SYSTEMTIME::default();
    unsafe {
        FileTimeToSystemTime(&file, &mut utc).ok()?;
        SystemTimeToTzSpecificLocalTimeEx(None, &utc, &mut local).ok()?;
    }
    Some(local.wHour as usize)
}

fn aggregate(
    records: &[ListeningRecord],
    now: u64,
    hour: impl Fn(u64) -> Option<usize>,
) -> Summary {
    let mut hours = [0_usize; 24];
    let mut songs = HashSet::new();
    let mut plays = 0;
    let mut total = 0_u64;
    let cutoff = now.saturating_sub(WINDOW_MS);
    for r in records {
        if r.played_at < cutoff || r.listened_ms == 0 {
            continue;
        }
        if let Some(h) = hour(r.played_at).and_then(|i| hours.get_mut(i)) {
            *h += 1;
        }
        plays += 1;
        total = total.saturating_add(r.listened_ms);
        songs.insert(r.track);
    }
    // 与 WPF 的 Math.Round 一致，半分钟时取最近偶数。相同播放次数优先较早的小时。
    let peak = (0..24).fold(0, |best, i| if hours[i] > hours[best] { i } else { best });
    Summary {
        minutes: (total as f64 / 60_000.).round_ties_even() as u64,
        plays,
        unique: songs.len(),
        peak,
    }
}

fn current(records: &[ListeningRecord]) -> Summary {
    thread_local! {
        static CACHE: Cell<Option<(u64, Summary)>> = const { Cell::new(None) };
    }
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |s| s.as_millis() as u64);
    let mut hash = DefaultHasher::new();
    (now / 60_000).hash(&mut hash);
    // 避免每个动画帧对同一份历史逐条调用时区转换。跨过窗口边界时立即重新统计。
    for r in records
        .iter()
        .filter(|r| r.played_at >= now.saturating_sub(WINDOW_MS) && r.listened_ms > 0)
    {
        (r.track, r.played_at, r.listened_ms).hash(&mut hash);
    }
    let key = hash.finish();
    if let Some((_, s)) = CACHE.get().filter(|(k, _)| *k == key) {
        return s;
    }
    let s = aggregate(records, now, local_hour);
    CACHE.set(Some((key, s)));
    s
}

/// 对应 WPF AccentBrush / AccentSoftBrush 强调色配置。
fn accent_palette(light: bool) -> (u32, u32, f32) {
    if light {
        (0x141518, 0x141518, 20. / 255.)
    } else {
        (0xf2f3f6, 0xffffff, 28. / 255.)
    }
}

impl Scene {
    fn report_card(&self, light: bool, r: Rect, hover: f32) -> Result<()> {
        let shape = self.p.squircle(r, 18.)?;
        let color = if light {
            rgba(0xf2f3f6, 1.)
        } else {
            rgba(0x16161a, 216. / 255.)
        };
        unsafe {
            let dc: ID2D1RenderTarget = self.p.dc.cast()?;
            dc.FillGeometry(&shape, &dc.CreateSolidColorBrush(&color, None)?, None);
            if !light {
                let boost = 1. + 0.45 * hover;
                let stops = [(0., 18. * boost), (0.5, 6. * boost), (1., 11. * boost)].map(
                    |(position, a)| D2D1_GRADIENT_STOP {
                        position,
                        color: rgba(0xffffff, (a / 255.).min(1.)),
                    },
                );
                let ramp = dc.CreateGradientStopCollection(
                    &stops,
                    D2D1_GAMMA_2_2,
                    D2D1_EXTEND_MODE_CLAMP,
                )?;
                let brush = dc.CreateLinearGradientBrush(
                    &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                        startPoint: Vector2 {
                            X: r.left,
                            Y: r.top,
                        },
                        endPoint: Vector2 {
                            X: r.right,
                            Y: r.bottom,
                        },
                    },
                    None,
                    &ramp,
                )?;
                dc.DrawGeometry(&shape, &brush, 0.75, None);
            } else if hover > 0.01 {
                self.p.fill(r, 18., 0xffffff, 0.35 * hover);
            }
        }
        Ok(())
    }

    pub fn report(&self, m: &mut Model, top: f32) -> Result<f32> {
        // 最近记录按实际播放顺序保留重复项，独立曲目数只在统计卡中去重。
        m.shell.selection.clear();
        m.shell
            .selection
            .extend(m.media.records.iter().take(30).map(|r| r.track));
        let bottom = top + 104.;
        if bottom < 0. || top >= self.h {
            return Ok(bottom + 22.);
        }
        let report = current(&m.media.records);
        let step = (self.w - X - 36.) / 4.;
        let (secondary_col, primary_alpha) = if m.light {
            (0x1a1b1f, 242. / 255.)
        } else {
            (0xffffff, 247. / 255.)
        };
        let (accent_fg, accent_soft_col, accent_soft_a) = accent_palette(m.light);

        for (i, (name, value)) in [
            ("累计收听分钟", report.minutes.to_string()),
            ("总播放次数", report.plays.to_string()),
            ("去重曲目数", report.unique.to_string()),
            ("最活跃时段", format!("{:02}:00", report.peak)),
        ]
        .into_iter()
        .enumerate()
        {
            let x = X + i as f32 * step;
            let width = if i < 3 { step - 12. } else { step };
            let base = rect(x, top, width, 104.);
            let (_, hover, _) = m.effect(Kind::Button, Action::Do(Cmd::Block), base);
            m.register(base, Action::Do(Cmd::Block));
            let dy = -1.8 * hover;
            let card = rect(x, top + dy, width, 104.);
            self.report_card(m.light, card, hover)?;

            let is_accent = i == 3;
            let (fg, alpha) = if is_accent {
                (accent_fg, 1.)
            } else {
                (ink(m), primary_alpha)
            };
            if is_accent {
                self.p.fill(
                    rect(
                        card.left + 20.,
                        card.bottom - 3.,
                        (width - 40.).max(12.),
                        2.2,
                    ),
                    1.1,
                    accent_soft_col,
                    accent_soft_a * (1.2 + 0.5 * hover),
                );
                if report.plays > 0 {
                    let pill = rect(card.right - 56., card.top + 16., 40., 18.);
                    self.p.fill(pill, 9., accent_soft_col, accent_soft_a);
                    self.p
                        .text("高峰", pill, 10., Font::CenterBold, accent_fg, 0.88)?;
                }
            }
            self.p.text(
                &value,
                rect(card.left + 20., card.top + 17., width - 30., 43.),
                30.,
                Font::Bold,
                fg,
                alpha,
            )?;
            self.p.text(
                name,
                rect(card.left + 20., card.top + 65., width - 30., 19.),
                12.,
                Font::Text,
                secondary_col,
                158. / 255.,
            )?;
        }
        Ok(bottom + 22.)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn listened(track: usize, played_at: u64, listened_ms: u64) -> ListeningRecord {
        ListeningRecord {
            track,
            played_at,
            listened_ms,
            completed: false,
        }
    }

    #[test]
    fn filters_window_and_silence_preserving_repeats_and_first_peak() {
        let rows = [
            listened(1, 8, 60_000),
            listened(1, 21, 30_000),
            listened(1, 7, 900_000),
            listened(2, 45, 30_000),
            listened(3, 8, 60_000),
            listened(4, 8, 0),
        ];
        let s = aggregate(&rows, WINDOW_MS + 8, |t| Some((t % 24) as usize));
        assert_eq!(
            s,
            Summary {
                minutes: 3,
                plays: 4,
                unique: 3,
                peak: 8
            }
        );
    }

    #[test]
    fn matches_even_rounding_and_no_data_defaults() {
        assert_eq!(aggregate(&[], 0, local_hour), Summary::default());
        for (seconds, minutes) in [(30, 0), (90, 2), (150, 2), (151, 3)] {
            assert_eq!(
                aggregate(&[listened(0, 1, seconds * 1000)], 1, local_hour).minutes,
                minutes
            );
        }
        assert!(local_hour(1_700_000_000_000).is_some_and(|h| h < 24));
        assert_eq!(local_hour(u64::MAX), None);
    }
}
