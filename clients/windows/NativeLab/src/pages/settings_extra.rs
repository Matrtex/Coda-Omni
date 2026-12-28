// 设置页扩展分组：音频缓存（开关、容量上限、实时占用与一键清空）与离线诊断日志导出。
use super::settings::{
    stacked_card_height, stacked_divider_y, stacked_row_y, visible_in_viewport, CARD_RADIUS,
    PAD_X, ROW_H, SECTION_GAP, SECTION_HEAD_H,
};
use super::*;
use crate::{
    media::audio_cache::{format_cache_bytes, normalize_cap_mb, CACHE_CAPS_MB},
    shell::{DesktopLyricsPreset, DesktopLyricsStyle},
};

pub(super) fn desktop_style_desc(style: DesktopLyricsStyle) -> &'static str {
    match style {
        DesktopLyricsStyle::Classic => "居中单/双行逐字高亮与自适应对比度，支持拖拽与锁定穿透",
        DesktopLyricsStyle::LeftFisheye => "左侧对齐的圆柱透视堆叠与弹性切行，长句自动智能分词断行",
    }
}

pub(super) fn desktop_preset_desc(preset: DesktopLyricsPreset) -> &'static str {
    match preset {
        DesktopLyricsPreset::WarmGold => "暖金主角搭配亮白未唱与自适应柔影，杂乱彩色图标上清晰醒目",
        DesktopLyricsPreset::PureMoon => "极简高亮纯白搭配薄荷青扫光与自适应柔影，清透克制耐看",
        DesktopLyricsPreset::ClearCyan => "高明度清透青金搭配纯白未唱与暖杏译文，暖色壁纸反差极佳",
    }
}

impl Scene {
    pub(super) fn settings_desktop_lyrics_rows(
        &mut self,
        m: &mut Model,
        card_top: f32,
        ix: f32,
        iw: f32,
        ir: f32,
    ) -> Result<()> {
        let style = m.shell.prefs.desktop_style;
        self.settings_pills_row(
            m,
            (ix, ir, stacked_row_y(card_top, 4), ROW_H),
            "桌面歌词样式",
            desktop_style_desc(style),
            (28., 24.),
            [
                ("经典居中", Cmd::DesktopStyle(DesktopLyricsStyle::Classic), style == DesktopLyricsStyle::Classic),
                ("左侧鱼眼", Cmd::DesktopStyle(DesktopLyricsStyle::LeftFisheye), style == DesktopLyricsStyle::LeftFisheye),
            ],
        )?;

        self.draw_card_divider(m, ix, iw, stacked_divider_y(card_top, 4));
        let preset = m.shell.prefs.desktop_color_preset;
        self.settings_pills_row(
            m,
            (ix, ir, stacked_row_y(card_top, 5), ROW_H),
            "桌面歌词配色",
            desktop_preset_desc(preset),
            (28., 22.),
            [
                ("暖金护眼", Cmd::DesktopColorPreset(DesktopLyricsPreset::WarmGold), preset == DesktopLyricsPreset::WarmGold),
                ("纯净月白", Cmd::DesktopColorPreset(DesktopLyricsPreset::PureMoon), preset == DesktopLyricsPreset::PureMoon),
                ("清透青金", Cmd::DesktopColorPreset(DesktopLyricsPreset::ClearCyan), preset == DesktopLyricsPreset::ClearCyan),
            ],
        )
    }
    pub(super) fn settings_audio_cache(&mut self, m: &mut Model, top: f32) -> Result<f32> {
        let w = (self.w - X - 36.).max(320.);
        let (ix, iw) = (X + PAD_X, w - PAD_X * 2.);
        let ir = ix + iw;

        self.draw_section_title(m, top, "音频缓存")?;
        let card_top = top + SECTION_HEAD_H;
        let card_h = stacked_card_height(3);
        if !visible_in_viewport(card_top, card_top + card_h, self.h) {
            return Ok(card_top + card_h + SECTION_GAP);
        }
        water_card(&self.p, m, rect(X, card_top, w, card_h), CARD_RADIUS)?;

        let enabled = m.shell.prefs.audio_cache_enabled;
        let cap_mb = normalize_cap_mb(m.shell.prefs.audio_cache_max_mb);
        let (used_bytes, count) = m
            .shell
            .audio_cache
            .as_ref()
            .map_or((0, 0), crate::media::AudioCache::stats);

        let toggle_desc = if enabled {
            "已完整播放的非试听在线音轨自动缓存至本机，重播零等待、零缓冲卡顿"
        } else {
            "关闭后不再写入磁盘缓存，在线曲目每次播放均从当前音源流式加载"
        };
        self.settings_pills_row(
            m,
            (ix, ir, stacked_row_y(card_top, 0), 38.),
            "已播音轨磁盘缓存",
            toggle_desc,
            (30., 28.),
            [(
                if enabled { "已开启" } else { "已关闭" },
                Cmd::AudioCacheToggle,
                enabled,
            )],
        )?;

        self.draw_card_divider(m, ix, iw, stacked_divider_y(card_top, 0));
        self.settings_pills_row(
            m,
            (ix, ir, stacked_row_y(card_top, 1), ROW_H),
            "缓存容量上限",
            "超出上限后按最近最少播放（LRU）自动清理最旧缓存文件",
            (28., 22.),
            [
                ("256 MB", Cmd::AudioCacheCap(CACHE_CAPS_MB[0]), cap_mb == CACHE_CAPS_MB[0]),
                ("512 MB", Cmd::AudioCacheCap(CACHE_CAPS_MB[1]), cap_mb == CACHE_CAPS_MB[1]),
                ("1 GB", Cmd::AudioCacheCap(CACHE_CAPS_MB[2]), cap_mb == CACHE_CAPS_MB[2]),
                ("2 GB", Cmd::AudioCacheCap(CACHE_CAPS_MB[3]), cap_mb == CACHE_CAPS_MB[3]),
            ],
        )?;

        self.draw_card_divider(m, ix, iw, stacked_divider_y(card_top, 1));
        let cap_label = if cap_mb >= 1024 {
            format!("{} GB", cap_mb / 1024)
        } else {
            format!("{cap_mb} MB")
        };
        let usage_desc = format!(
            "当前已缓存 {} / {cap_label} · 共 {count} 首音轨",
            format_cache_bytes(used_bytes)
        );
        self.settings_pills_row(
            m,
            (ix, ir, stacked_row_y(card_top, 2), ROW_H),
            "缓存空间占用",
            &usage_desc,
            (30., 26.),
            [("清空音频缓存", Cmd::AudioCacheClear, false)],
        )?;

        Ok(card_top + card_h + SECTION_GAP)
    }

    pub(super) fn settings_diagnostics(&mut self, m: &mut Model, top: f32) -> Result<f32> {
        let w = (self.w - X - 36.).max(320.);
        let (ix, iw) = (X + PAD_X, w - PAD_X * 2.);
        let ir = ix + iw;

        self.draw_section_title(m, top, "诊断与日志")?;
        let card_top = top + SECTION_HEAD_H;
        let card_h = stacked_card_height(1);
        if !visible_in_viewport(card_top, card_top + card_h, self.h) {
            return Ok(card_top + card_h + SECTION_GAP);
        }
        water_card(&self.p, m, rect(X, card_top, w, card_h), CARD_RADIUS)?;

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
