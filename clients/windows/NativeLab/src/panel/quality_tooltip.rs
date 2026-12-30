// 动态音质菜单行模型、禁用档位文案归一化与悬停提示气泡绘制。
use crate::{
    model::Model,
    paint::{Font::*, *},
};
use windows::core::Result;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct QualityRow {
    pub label: String,
    pub right: String,
    pub tooltip: String,
    pub selected: bool,
    pub cmd_index: Option<usize>,
}

/// 归一化禁用音质档位的悬停提示：优先保留插件声明原因，缺省兜底「暂不可用」。
pub(crate) fn disabled_quality_tooltip(reason: &str) -> String {
    let trimmed = reason.trim();
    if trimmed.is_empty() {
        "暂不可用".to_owned()
    } else {
        trimmed.to_owned()
    }
}

/// 将在线插件返回的动态音质目录映射为可绘制项，保留不可用档位原因且严格对齐 Cmd::Quality 索引。
pub(crate) fn build_quality_rows(m: &Model) -> Vec<QualityRow> {
    let (active_id, active_label) = crate::stage::playing_quality(m);
    let mut rows = Vec::new();
    if m.online.quality_options.is_empty() {
        for (i, id) in m.online.qualities.iter().enumerate() {
            rows.push(QualityRow {
                label: crate::stage::localized_quality_label(id, "").to_owned(),
                right: String::new(),
                tooltip: String::new(),
                selected: id == active_id,
                cmd_index: Some(i),
            });
        }
    } else {
        for opt in &m.online.quality_options {
            let cmd_index = (opt.available && opt.selectable)
                .then(|| m.online.qualities.iter().position(|id| id == &opt.id))
                .flatten();
            let selected = opt.id == active_id;
            let tooltip = if cmd_index.is_none() {
                disabled_quality_tooltip(&opt.reason)
            } else {
                String::new()
            };
            let right = if selected && m.online.current_preview {
                "当前试听".into()
            } else if cmd_index.is_none() {
                tooltip.clone()
            } else if !opt.badge.is_empty() {
                opt.badge.clone()
            } else if opt.requires_vip && opt.detail.is_empty() {
                "需会员".into()
            } else {
                opt.detail.clone()
            };
            rows.push(QualityRow {
                label: crate::stage::localized_quality_label(&opt.id, &opt.label).to_owned(),
                right,
                tooltip,
                selected,
                cmd_index,
            });
        }
    }
    if let Some(current) = rows.iter_mut().find(|row| row.selected) {
        current.label = active_label.to_owned();
    } else if !rows.is_empty() && !active_id.is_empty() {
        // 回执可能包含无法主动请求的扩展档位。只加入显示列表，不参与切换命令编号。
        rows.insert(0, QualityRow {
            label: active_label.to_owned(),
            right: "当前播放".into(),
            tooltip: String::new(),
            selected: true,
            cmd_index: None,
        });
    }
    rows
}

pub(crate) fn quality_source_name(m: &Model) -> Option<&str> {
    let id = m.display_index();
    let stream = m.shell.streams.get(&id)?;
    m.online
        .plugins
        .iter()
        .find(|p| p.id == stream.source)
        .map(|p| p.name.as_str())
}

const TOOLTIP_PAD_X: f32 = 10.;

/// 计算禁用音质项悬停提示胶囊的屏幕矩形，优先展示在行上方并在贴顶时自动下翻。
pub(crate) fn disabled_tooltip_rect_with_width(
    anchor: Rect,
    text_w: f32,
    bounds_w: f32,
    bounds_h: f32,
) -> Rect {
    let w = (text_w + TOOLTIP_PAD_X * 2.).clamp(66., (bounds_w - 16.).max(66.));
    let h = 24.;
    let cx = (anchor.left + anchor.right) * 0.5;
    let left = (cx - w * 0.5).clamp(8., (bounds_w - w - 8.).max(8.));
    let top = if anchor.top - h - 6. >= 8. {
        anchor.top - h - 6.
    } else {
        (anchor.bottom + 6.).min((bounds_h - h - 8.).max(8.))
    };
    rect(left, top, w, h)
}

/// 计算禁用音质项悬停提示胶囊的屏幕矩形（供无 Paint 上下文单测复用）。
#[cfg(test)]
pub(crate) fn disabled_tooltip_rect(anchor: Rect, text: &str, bounds_w: f32, bounds_h: f32) -> Rect {
    let text_w: f32 = text
        .chars()
        .map(|ch| if ch.is_ascii() { 6.6 } else { 11.5 })
        .sum();
    disabled_tooltip_rect_with_width(anchor, text_w, bounds_w, bounds_h)
}

/// 绘制禁用音质项悬停提示胶囊（需在浮层裁切出栈后调用，避免被列表容器裁剪）。
pub(crate) fn draw_disabled_tooltip(
    p: &Paint,
    anchor: Rect,
    text: &str,
    light: bool,
    bounds_w: f32,
    bounds_h: f32,
) -> Result<()> {
    if text.trim().is_empty() {
        return Ok(());
    }
    let text_w = p.measure_width(text, 11., Center);
    let tip = disabled_tooltip_rect_with_width(anchor, text_w, bounds_w, bounds_h);
    let (bg, bg_a, border, border_a, fg) = if light {
        (0x181b24, 0.94, 0xffffff, 0.14, 0xffffff)
    } else {
        (0x161822, 0.96, 0xffffff, 0.22, 0xffffff)
    };
    p.fill(tip, 8., bg, bg_a);
    p.edge(tip, 8., border, border_a);
    let inner = rect(
        tip.left + TOOLTIP_PAD_X,
        tip.top,
        (tip.right - tip.left - TOOLTIP_PAD_X * 2.).max(16.),
        tip.bottom - tip.top,
    );
    p.text(text, inner, 11., Center, fg, 0.96)
}
