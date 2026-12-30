// 设置页扩展分组：音频缓存（开关、容量上限、实时占用与一键清空）与离线诊断日志导出。
use super::settings::{
    stacked_card_height, stacked_divider_y, stacked_row_y, visible_in_viewport, CARD_RADIUS, PAD_X,
    ROW_H, ROW_STEP, SECTION_GAP, SECTION_HEAD_H,
};
use super::*;
use crate::media::audio_cache::{format_cache_bytes, normalize_cap_mb, CACHE_CAPS_MB};

#[cfg(test)]
use crate::shell::DesktopLyricsStyle;
#[cfg(test)]
pub(super) fn desktop_style_desc(style: DesktopLyricsStyle) -> &'static str {
    match style {
        DesktopLyricsStyle::Classic => "居中单/双行逐字高亮与自适应对比度，支持拖拽与锁定穿透",
        DesktopLyricsStyle::LeftFisheye => "左侧对齐的圆柱透视堆叠与弹性切行，长句自动智能分词断行",
    }
}

impl Scene {
    pub(super) fn settings_audio_cache(&mut self, m: &mut Model, top: f32) -> Result<f32> {
        let w = (self.w - X - 36.).max(320.);
        let (ix, iw) = (X + PAD_X, w - PAD_X * 2.);
        let ir = ix + iw;

        let card_top = top + SECTION_HEAD_H;
        let card_h = stacked_card_height(3);
        if !visible_in_viewport(card_top, card_top + card_h, self.h) {
            return Ok(card_top + card_h + SECTION_GAP);
        }
        let card = rect(X, card_top, w, card_h);
        self.p.fill(card, CARD_RADIUS, index::paper(m), 1.);

        let enabled = m.shell.prefs.audio_cache_enabled;
        let cap_mb = normalize_cap_mb(m.shell.prefs.audio_cache_max_mb);
        let (used_bytes, count) = m
            .shell
            .audio_cache
            .as_ref()
            .map_or((0, 0), crate::media::AudioCache::stats);

        self.group_title(m, top, 3, "音频缓存", &format!("{count} TRACKS"))?;
        self.index_toggle(
            m,
            card,
            rect(X, card_top, w, ROW_STEP),
            enabled,
            Cmd::AudioCacheToggle,
        )?;
        for (i, label) in ["缓存已播音轨", "容量上限", "已用空间"]
            .into_iter()
            .enumerate()
        {
            let y = stacked_row_y(card_top, i);
            if i > 0 {
                self.draw_card_divider(m, ix, iw, stacked_divider_y(card_top, i - 1));
            }
            self.p
                .text(label, rect(ix, y, 115., ROW_H), 15., Text, ink(m), 1.)?;
        }
        let sw = (iw - 94.).min(328.);
        let opts = std::array::from_fn::<_, 4, _>(|i| {
            let v = CACHE_CAPS_MB[i];
            (
                ["256 MB", "512 MB", "1 GB", "2 GB"][i],
                Cmd::AudioCacheCap(v),
                cap_mb == v,
            )
        });
        self.segment(m, rect(ir - sw, card_top + 56., sw, 32.), &opts, false)?;
        let y = card_top + 120.;
        let cap = cap_mb as u64 * 1024 * 1024;
        let value = format!(
            "{} / {}",
            format_cache_bytes(used_bytes),
            format_cache_bytes(cap)
        );
        let clear_w = self.index_action_width("清空缓存…");
        let clear_r = rect(ir - clear_w, y - 15., clear_w, 30.);
        let tw = self.p.measure_width(&value, 13., Mono) + 6.;
        let width = (clear_r.left - 14. - tw - (ix + 100.) - 12.).max(0.);
        if width >= 100. && cap > 0 && m.shell.audio_cache.is_some() {
            let start = ix + 100.;
            let point = (used_bytes as f32 / cap as f32).clamp(0., 1.);
            let n = (width / 6.).floor() as usize;
            for j in 0..=n {
                let t = j as f32 / n as f32;
                let h = if j % 5 == 0 { 10. } else { 5.5 };
                self.p.fill(
                    rect(start + width * t, y - h / 2., 1., h),
                    0.5,
                    ink(m),
                    if t <= point { 0.58 } else { 0.22 },
                );
            }
            self.p.fill(
                rect(start + width * point - 1.25, y - 7., 2.5, 14.),
                1.25,
                index::red(m),
                1.,
            );
        }
        index::right(
            &self.p,
            &value,
            rect(ix + 86., y - 15., (clear_r.left - 14. - (ix + 86.)).max(1.), 30.),
            13.,
            Mono,
            index::muted(m),
        )?;
        self.index_action(
            m,
            clear_r,
            "清空缓存…",
            Cmd::Pop(Panel::ClearCache),
            false,
            false,
        )?;
        Ok(card_top + card_h + SECTION_GAP)
    }

    pub(super) fn settings_diagnostics(&mut self, m: &mut Model, top: f32) -> Result<f32> {
        let w = (self.w - X - 36.).max(320.);
        let (ix, iw) = (X + PAD_X, w - PAD_X * 2.);
        let ir = ix + iw;

        self.group_title(m, top, 5, "诊断与日志", "")?;
        let card_top = top + SECTION_HEAD_H;
        let card_h = stacked_card_height(1);
        if !visible_in_viewport(card_top, card_top + card_h, self.h) {
            return Ok(card_top + card_h + SECTION_GAP);
        }
        self.p.fill(
            rect(X, card_top, w, card_h),
            CARD_RADIUS,
            index::paper(m),
            1.,
        );

        self.settings_pills_row(
            m,
            (ix, ir, stacked_row_y(card_top, 0), 38.),
            "离线诊断与异常报告",
            "纯离线保存，自动脱敏凭据与签名参数，绝不上传任何数据",
            (30., 26.),
            [
                ("导出诊断日志", Cmd::ExportLogs, false),
                ("打开日志目录", Cmd::OpenLogsDir, false),
            ],
        )?;

        Ok(card_top + card_h + SECTION_GAP)
    }
}
