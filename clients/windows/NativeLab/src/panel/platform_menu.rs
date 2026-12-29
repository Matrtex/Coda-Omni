// 平台偏好和更多操作跟随触发按钮，弹出时不改变卡片高度或列表滚动位置。
use super::index_menu::{compact, source_items};
use super::*;
use crate::online::QualityOption;
use crate::pages::hub::selected;
use crate::pages::index;

const ROW: f32 = 43.;
const HEADER: f32 = 40.;
const FOOT: f32 = 36.;

pub(super) fn can_set_primary(m: &Model, i: usize) -> bool {
    m.online
        .plugins
        .get(i)
        .is_some_and(|p| p.enabled && !p.lx && m.online.primary_source_id() != Some(p.id.as_str()))
}

pub(super) fn has_native_addon_toggle(m: &Model, i: usize) -> bool {
    m.online
        .plugins
        .get(i)
        .is_some_and(|p| p.enabled && !p.lx && p.has_native_addon && p.native_addon_error.is_empty())
}

#[allow(clippy::too_many_arguments)]
pub(super) fn render_native_addon_body(
    p: &Paint,
    m: &mut Model,
    i: usize,
    x: f32,
    w: f32,
    t: f32,
    c: u32,
) -> Result<()> {
    let (_, name, next_approved) = m
        .shell
        .native_addon_target
        .clone()
        .unwrap_or_else(|| (String::new(), "当前插件".into(), true));
    let lines = if next_approved {
        [
            format!("「{name}」包含原生扩展模块，将在独立隔离进程中运行。"),
            "请确认信任此插件来源后再启用；插件更新或内容变更后将自动重置，需重新授权。".into(),
        ]
    } else {
        [
            format!("停用后将禁止「{name}」调用原生扩展模块，插件其余功能不受影响。"),
            "后续可随时在此卡片重新确认启用；插件更新或变更后同样需要重新授权。".into(),
        ]
    };
    p.wrapped(&lines[0], rect(x, t, w, 38.), 13., c, 0.88)?;
    p.wrapped(&lines[1], rect(x, t + 42., w, 40.), 12., c, 0.68)?;
    label(
        p,
        m,
        rect(x + w - 196., t + 96., 86., 34.),
        "取消",
        Cmd::Dismiss,
    )?;
    primary(
        p,
        m,
        rect(x + w - 100., t + 96., 100., 34.),
        if next_approved {
            "确认启用"
        } else {
            "确认停用"
        },
        Cmd::SetNativeAddon(i, next_approved),
    )?;
    Ok(())
}

pub(super) fn anchored(w: f32, h: f32, anchor: Rect, width: f32, height: f32) -> Rect {
    let width = width.min((w - 24.).max(1.));
    let x = (anchor.right - width).clamp(12., (w - width - 12.).max(12.));
    let up = anchor.top - 20.;
    let down = h - anchor.bottom - 20.;
    let below = down >= height || down >= up;
    let space = if below { down } else { up };
    let height = height
        .min(space.max(HEADER + FOOT + ROW * 2.))
        .min((h - 24.).max(1.));
    let y = if below {
        anchor.bottom + 8.
    } else {
        anchor.top - 8. - height
    };
    rect(x, y.clamp(12., (h - 12. - height).max(12.)), width, height)
}

fn subtitle(q: &QualityOption) -> String {
    if !q.available || !q.selectable {
        return if q.reason.is_empty() {
            "当前不可用".into()
        } else {
            q.reason.clone()
        };
    }
    let text = if q.detail.is_empty() {
        &q.badge
    } else {
        &q.detail
    };
    if q.requires_vip && !text.to_ascii_uppercase().contains("VIP") && !text.contains("会员") {
        if text.is_empty() {
            "会员".into()
        } else {
            format!("{text} · 会员")
        }
    } else {
        text.clone()
    }
}

impl Model {
    // 菜单用逻辑行遍历，不能只轮换当前可见的热点，否则长列表末尾无法用键盘到达。
    pub fn move_menu_focus(&mut self, reverse: bool) {
        let mut entries = Vec::new();
        let mut height = 0.;
        let mut rows = 0;
        match self.shell.panel {
            Some(Panel::PlatformQuality) => {
                let Some((i, p)) = self
                    .online
                    .plugins
                    .iter()
                    .enumerate()
                    .find(|(_, p)| self.shell.editing_source.as_ref() == Some(&p.id))
                else {
                    return;
                };
                height = ROW;
                rows = p.levels.len() + 1;
                entries.push((0, Cmd::Prefer(i, None)));
                for (n, level) in p.levels.iter().enumerate() {
                    if level.selectable && level.available {
                        entries.push((n + 1, Cmd::Prefer(i, Some(n))));
                    }
                }
            }
            Some(Panel::Qr)
                if self
                    .online
                    .sign_in
                    .as_ref()
                    .is_some_and(|v| v.method.is_none()) =>
            {
                height = 46.;
                rows = self.online.sign_in.as_ref().unwrap().plugin.methods().len();
                entries.extend((0..rows).map(|i| (i, Cmd::LoginMethod(Some(i)))));
            }
            Some(Panel::ScaleMenu) => {
                entries.extend(
                    crate::ui_scale::OPTIONS
                        .iter()
                        .enumerate()
                        .map(|(n, v)| (n, Cmd::UiScale(v.0))),
                );
            }
            Some(Panel::PlatformActions) => {
                if let Some(i) = self
                    .online
                    .plugins
                    .iter()
                    .position(|p| Some(&p.id) == self.shell.editing_source.as_ref())
                {
                    entries.extend(
                        source_items(self, i)
                            .into_iter()
                            .enumerate()
                            .map(|(n, (_, c))| (n, c)),
                    );
                }
            }
            Some(Panel::Qr) => {
                for (_, action) in &self.hotspots {
                    if let Action::Do(
                        cmd @ (Cmd::LoginMethod(_)
                        | Cmd::OpenLoginSite
                        | Cmd::CopyQr(_)
                        | Cmd::RefreshQr(_)
                        | Cmd::SetPrimarySource(_)
                        | Cmd::Enable(_)
                        | Cmd::Pop(Panel::NativeAddon(_))
                        | Cmd::Pop(Panel::RemovePlugin(_))),
                    ) = *action
                    {
                        if !entries.contains(&(0, cmd)) {
                            entries.push((0, cmd));
                        }
                    }
                }
            }
            _ => return,
        }
        if entries.is_empty() || self.shell.leaving {
            return;
        }
        let s = &mut self.shell;
        let len = entries.len();
        let prev = entries
            .iter()
            .position(|&(_, c)| s.focus == Some(Action::Do(c)));
        let next = if reverse {
            (prev.unwrap_or(0) + len - 1) % len
        } else {
            prev.map_or(0, |i| (i + 1) % len)
        };
        let (row, cmd) = entries[next];
        s.focus = Some(Action::Do(cmd));
        if height > 0. && s.panel_limit > 0. {
            let top = row as f32 * height;
            let visible = (rows as f32 * height - s.panel_limit).max(height);
            s.scroll_to = s
                .scroll_to
                .clamp(top + height - visible, top)
                .clamp(0., s.panel_limit);
            s.offset = s.scroll_to;
        }
    }
}

impl Scene {
    pub(super) fn platform_menu_rect(&self, m: &Model, panel: Panel) -> Option<(usize, Rect)> {
        if panel == Panel::ScaleMenu && m.page == Page::Settings {
            return Some((
                0,
                compact(self.w, self.h, m.shell.platform_anchor?, 200., 332.),
            ));
        }
        if m.page != Page::Sources {
            return None;
        }
        let id = m.shell.editing_source.as_ref()?;
        let (i, p) = m
            .online
            .plugins
            .iter()
            .enumerate()
            .find(|(_, p)| p.id == *id)?;
        let anchor = m.shell.platform_anchor?;
        let (w, h) = match panel {
            Panel::PlatformQuality if p.enabled && !p.lx && p.levels.len() > 1 => (
                278.,
                HEADER + FOOT + ROW * (p.levels.len() + 1).min(8) as f32,
            ),
            Panel::PlatformActions => {
                return Some((
                    i,
                    compact(
                        self.w,
                        self.h,
                        anchor,
                        268.,
                        82. + 32. * source_items(m, i).len() as f32,
                    ),
                ));
            }
            _ => return None,
        };
        Some((i, anchored(self.w, self.h, anchor, w, h)))
    }

    pub(super) fn platform_menu(&mut self, m: &mut Model, panel: Panel) -> Result<()> {
        let Some((i, base)) = self.platform_menu_rect(m, panel) else {
            m.hide_panel();
            return Ok(());
        };
        let k = m.shell.fade.v;
        if k < 0.001 {
            return Ok(());
        }
        let slide = m.shell.slide.v.clamp(0., 1.);
        let sign = if m
            .shell
            .platform_anchor
            .is_some_and(|a| base.top >= a.bottom)
        {
            -1.
        } else {
            1.
        };
        let r = scaled(base, 1., sign * 6. * (1. - slide));
        m.register(r, Action::Do(Cmd::Block));
        self.gpu.surface(r, 18., m.light, k, Variant::Panel, 0.)?;
        self.p.layer(r, 18., k)?;
        self.p
            .fill(r, 18., if m.light { 0xffffff } else { 0x1a1b20 }, 0.64);
        let mut hovered_tip = None;
        let result = if panel == Panel::PlatformQuality {
            match self.platform_levels(m, i, r) {
                Ok(tip) => {
                    hovered_tip = tip;
                    Ok(())
                }
                Err(e) => Err(e),
            }
        } else {
            self.index_menu(m, i, r, panel)
        };
        self.p.pop();
        if let Some((anchor, tip)) = hovered_tip {
            draw_disabled_tooltip(&self.p, anchor, &tip, m.light, self.w, self.h)?;
        }
        result
    }

    fn platform_levels(&self, m: &mut Model, i: usize, r: Rect) -> Result<Option<(Rect, String)>> {
        let c = ink(m);
        let w = r.right - r.left;
        let p = &m.online.plugins[i];
        let current = selected(p, m.shell.prefs.platform_qualities.get(&p.id));
        let count = p.levels.len() + 1;
        let top = r.top + HEADER;
        let bottom = r.bottom - FOOT;
        self.p.text(
            &format!("QUALITY   {}", p.name),
            rect(r.left + 17., r.top + 4., w - 34., 34.),
            12.,
            Bold,
            c,
            0.66,
        )?;
        let clip = rect(r.left, top, w, bottom - top);
        let opening = m.shell.panel_limit == 0.;
        let mut offset = menu_scroll(m, clip, ROW * count as f32);
        if opening && m.shell.panel_limit > 0. {
            if let Some(index) = current {
                offset = ((index + 2) as f32 * ROW - (bottom - top)).clamp(0., m.shell.panel_limit);
                m.shell.scroll_to = offset;
                m.shell.offset = offset;
            }
        }
        self.p.clip(clip);
        let start = (offset / ROW).floor() as usize;
        let mut hovered_tip = None;
        for n in start..count {
            let y = top + n as f32 * ROW - offset;
            if y >= bottom {
                break;
            }
            let opt = n.checked_sub(1);
            let active = opt == current;
            let action = Action::Do(Cmd::Prefer(i, opt));
            let item = rect(r.left + 7., y, w - 14., ROW);
            let q = opt.map(|idx| &m.online.plugins[i].levels[idx]);
            let enabled = q.is_none_or(|v| v.available && v.selectable);
            let detail = q.map_or_else(|| "自动匹配账号和歌曲".to_owned(), subtitle);
            let disabled_tip = (!enabled)
                .then(|| q.map(|lv| disabled_quality_tooltip(&lv.reason)))
                .flatten();
            let area = menu_hit(item, clip);
            let (face, h, d) = if enabled {
                m.register(area, action);
                m.effect(Kind::Row, action, item)
            } else {
                if area.bottom > area.top {
                    m.register(area, Action::Do(Cmd::Block));
                    if inside(area, m.cursor.0, m.cursor.1) {
                        if let Some(tip) = disabled_tip {
                            hovered_tip = Some((area, tip));
                        }
                    }
                }
                (item, 0., 0.)
            };
            let name = opt.map_or("最高可用", |idx| {
                let lv = &m.online.plugins[i].levels[idx];
                crate::stage::localized_quality_label(&lv.id, &lv.label)
            });
            let a = if enabled { 1. } else { 0.4 };
            self.p.fill(
                face,
                11.,
                c,
                if active {
                    0.095 + 0.04 * h + 0.065 * d
                } else {
                    0.062 * h + 0.07 * d
                },
            );
            let empty = detail.is_empty() || detail == name;
            let inline = !empty
                && enabled
                && self.p.measure_width(name, 13., Text)
                    + self.p.measure_width(&detail, 11.5, Mono)
                    + 84.
                    < w;
            let single = empty || inline;
            self.p.text(
                name,
                rect(
                    face.left + 12.,
                    face.top + if single { 0. } else { 2. },
                    w - 64.,
                    if single { ROW } else { 21. },
                ),
                13.,
                if active { Bold } else { Text },
                c,
                a * 0.94,
            )?;
            if inline {
                index::right(
                    &self.p,
                    &detail,
                    rect(face.left + 12., face.top, w - 64., ROW),
                    11.5,
                    Mono,
                    index::muted(m),
                )?;
            } else if !single {
                self.p.text(
                    &detail,
                    rect(face.left + 12., face.top + 21., w - 64., 18.),
                    11.,
                    Text,
                    c,
                    0.59 * a,
                )?;
            }
            if active {
                crate::glyphs::draw_checkmark(
                    &self.p.dc,
                    rect(face.right - 25., face.top + 16., 12., 11.),
                    rgba(index::red(m), 1.),
                )?;
            }
        }
        self.p.unclip();
        menu_thumb(&self.p, m, clip);
        self.p
            .fill(rect(r.left + 16., bottom + 3., w - 32., 0.8), 0., c, 0.085);
        self.p.text(
            "账号或歌曲不支持时，自动降至可用音质",
            rect(r.left + 16., bottom + 4., w - 32., 27.),
            11.,
            Text,
            c,
            0.59,
        )?;
        Ok(hovered_tip)
    }
}

pub(super) fn menu_scroll(m: &mut Model, area: Rect, total: f32) -> f32 {
    let s = &mut m.shell;
    s.panel_limit = (total - (area.bottom - area.top)).max(0.);
    s.scroll_to = s.scroll_to.clamp(0., s.panel_limit);
    s.offset = s.offset.clamp(0., s.panel_limit);
    s.offset
}
pub(super) fn menu_hit(r: Rect, clip: Rect) -> Rect {
    Rect {
        top: r.top.max(clip.top),
        bottom: r.bottom.min(clip.bottom),
        ..r
    }
}
pub(super) fn menu_thumb(p: &Paint, m: &Model, r: Rect) {
    let limit = m.shell.panel_limit;
    if limit < 1. {
        return;
    }
    let h = r.bottom - r.top;
    let thumb = (h * h / (h + limit)).max(24.);
    p.fill(
        rect(
            r.right - 5.,
            r.top + (h - thumb) * m.shell.offset / limit,
            3.,
            thumb,
        ),
        1.5,
        ink(m),
        0.29,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn menu_flips_without_moving_its_trigger() {
        let a = rect(740., 90., 156., 32.);
        let b = rect(740., 550., 156., 32.);
        let down = anchored(1000., 640., a, 278., 332.);
        let up = anchored(1000., 640., b, 278., 332.);
        assert_eq!((down.right, down.top), (a.right, a.bottom + 8.));
        assert_eq!((up.right, up.bottom), (b.right, b.top - 8.));
        let small = anchored(780., 430., rect(570., 212., 154., 32.), 278., 420.);
        assert!(small.top >= 12. && small.bottom <= 418.);
    }
    #[test]
    fn member_caption_does_not_repeat_plugin_badge() {
        let mut q = QualityOption {
            available: true,
            selectable: true,
            requires_vip: true,
            detail: "FLAC 16bit（登录 VIP）".into(),
            ..Default::default()
        };
        assert_eq!(subtitle(&q), q.detail);
        q.selectable = false;
        assert_eq!(subtitle(&q), "当前不可用");
    }

    #[test]
    fn overflow_menu_offers_set_primary_only_for_non_primary_active_sources() {
        let mut m = Model::new();
        for (id, enabled) in [("itunes", true), ("alpha", true), ("off", false)] {
            let mut p = crate::online::Plugin::default();
            p.id = id.into();
            p.enabled = enabled;
            m.online.plugins.push(p);
        }
        assert!(!can_set_primary(&m, 0));
        assert!(can_set_primary(&m, 1));
        assert!(!can_set_primary(&m, 2));
    }

    #[test]
    fn native_addon_toggle_and_dialog_only_appear_for_declared_plugins() {
        let mut m = Model::new();
        let mut plain_plugin = crate::online::Plugin::default();
        plain_plugin.id = "plain".into();
        plain_plugin.name = "纯脚本插件".into();
        plain_plugin.enabled = true;
        let mut native_plugin = crate::online::Plugin::default();
        native_plugin.id = "native-pack".into();
        native_plugin.name = "原生扩展插件".into();
        native_plugin.enabled = true;
        native_plugin.has_native_addon = true;
        native_plugin.native_addon_approved = false;
        m.online.plugins.push(plain_plugin);
        m.online.plugins.push(native_plugin);

        assert!(!has_native_addon_toggle(&m, 0));
        assert!(has_native_addon_toggle(&m, 1));
        m.show_panel(Panel::NativeAddon(1));
        assert_eq!(
            m.shell.native_addon_target,
            Some(("native-pack".into(), "原生扩展插件".into(), true))
        );
        m.online.plugins[1].native_addon_approved = true;
        m.show_panel(Panel::NativeAddon(1));
        assert_eq!(
            m.shell.native_addon_target,
            Some(("native-pack".into(), "原生扩展插件".into(), false))
        );

        // 磁盘哈希校验失败时，不再展示启停开关（引导用户重新安装）。
        m.online.plugins[1].native_addon_error = "原生扩展校验失败，请重新安装插件".into();
        assert!(!has_native_addon_toggle(&m, 1));
    }
}
