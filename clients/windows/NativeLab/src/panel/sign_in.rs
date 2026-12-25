// 平台登录卡直接呈现扫码、渠道和重试，账号凭据仅在隔离的原生输入窗口内处理。
use super::platform_menu::{menu_hit, menu_scroll, menu_thumb};
use super::*;
use crate::signin::Method;
use windows::Win32::Graphics::Direct2D::D2D1_INTERPOLATION_MODE_NEAREST_NEIGHBOR;

fn label_for(method: &Method) -> String {
    match method {
        Method::Qr(_, name) if !name.trim().is_empty() => name.clone(),
        Method::Web => "官方授权页".into(),
        _ => method.label(),
    }
}

fn channels(methods: &[Method]) -> Vec<usize> {
    methods
        .iter()
        .enumerate()
        .filter_map(|(i, m)| matches!(m, Method::Qr(..)).then_some(i))
        .collect()
}

impl Scene {
    pub(super) fn sign_in_panel(&mut self, m: &mut Model) -> Result<()> {
        let k = m.shell.fade.v;
        let Some(view) = &m.online.sign_in else {
            return Ok(());
        };
        if k < 0.001 {
            return Ok(());
        }
        let name = view.plugin.name.clone();
        let logo = view.plugin.icon.clone();
        let method = view.method;
        let methods = view.plugin.methods();
        let tabs = channels(methods);
        let segmented = (2..=3).contains(&tabs.len());
        let more = methods.len() > if segmented { tabs.len() } else { 1 };
        let height = if method.is_some() {
            382. + if segmented { 44. } else { 0. }
        } else {
            100. + methods.len().min(7) as f32 * 46.
        };
        let r = centered_popover_rect(
            self.w,
            self.h,
            368.,
            height.min((self.h - 32.).max(300.)),
            m.shell.slide.v,
        );
        let light = m.light;
        let c = ink(m);
        self.p.fill(
            rect(0., 0., self.w, self.h),
            0.,
            0x030408,
            k * if light { 0.23 } else { 0.38 },
        );
        self.gpu.surface(r, 24., light, k, Variant::Panel, 0.)?;
        let p = &self.p;
        p.layer(r, 24., k)?;
        p.fill(r, 24., if light { 0xfafafc } else { 0x1b1b20 }, 0.74);
        let w = r.right - r.left;
        let title = if name.is_empty() {
            "登录音乐平台".to_owned()
        } else {
            format!("登录 {name}")
        };
        let sub = if let Some(i) = method {
            if !segmented && tabs.len() > 1 {
                label_for(&methods[i])
            } else {
                "使用平台应用扫码登录".to_owned()
            }
        } else {
            "选择登录方式".to_owned()
        };
        m.register(r, Action::Do(Cmd::Block));
        self.platform_logo(m, &logo, &name, rect(r.left + 21., r.top + 20., 40., 40.))?;
        p.text(
            &title,
            rect(r.left + 74., r.top + 16., w - 134., 26.),
            17.,
            Bold,
            c,
            0.97,
        )?;
        p.text(
            &sub,
            rect(r.left + 74., r.top + 42., w - 129., 19.),
            12.,
            Text,
            c,
            0.6,
        )?;
        icon(
            p,
            m,
            rect(r.right - 49., r.top + 18., 31., 31.),
            "close",
            Cmd::Dismiss,
        )?;
        let body = rect(r.left + 16., r.top + 78., w - 32., r.bottom - r.top - 94.);
        let result = if let Some(i) = method {
            let mut card = body;
            if segmented {
                self.qr_channels(m, body, &tabs, i)?;
                card.top += 44.;
            }
            self.code_and_actions(m, card, i, more)
        } else {
            self.method_list(m, body)
        };
        p.pop();
        result
    }

    fn method_list(&self, m: &mut Model, r: Rect) -> Result<()> {
        let c = ink(m);
        let count = m.online.sign_in.as_ref().unwrap().plugin.methods().len();
        let offset = menu_scroll(m, r, count as f32 * 46.);
        self.p.clip(r);
        for i in (offset / 46.) as usize..count {
            let y = r.top + i as f32 * 46. - offset;
            if y >= r.bottom {
                break;
            }
            let method = &m.online.sign_in.as_ref().unwrap().plugin.methods()[i];
            let title = label_for(method);
            let item = rect(r.left + 3., y + 2., r.right - r.left - 6., 42.);
            let action = Action::Do(Cmd::LoginMethod(Some(i)));
            let hit = menu_hit(item, r);
            if hit.bottom > hit.top {
                m.register(hit, action);
            }
            let (face, h, d) = m.effect(Kind::Row, action, item);
            self.p.fill(face, 12., c, 0.045 + h * 0.065 + d * 0.05);
            self.p.text(
                &title,
                rect(face.left + 14., face.top, face.right - face.left - 54., 42.),
                13.5,
                Text,
                c,
                0.95,
            )?;
            self.p.text(
                "chevronRight",
                rect(face.right - 32., face.top, 20., 42.),
                11.,
                Icon,
                c,
                0.55,
            )?;
        }
        self.p.unclip();
        menu_thumb(&self.p, m, r);
        Ok(())
    }

    fn qr_channels(&self, m: &mut Model, r: Rect, ids: &[usize], selected: usize) -> Result<()> {
        let c = ink(m);
        let width = r.right - r.left;
        let step = (width - 6.) / ids.len() as f32;
        self.p.fill(rect(r.left, r.top, width, 34.), 17., c, 0.06);
        for (index, &id) in ids.iter().enumerate() {
            let title = label_for(&m.online.sign_in.as_ref().unwrap().plugin.methods()[id]);
            let item = rect(r.left + 3. + index as f32 * step, r.top + 3., step, 28.);
            let action = Action::Do(Cmd::LoginMethod(Some(id)));
            let (face, h, d) = m.effect(Kind::Button, action, item);
            let active = selected == id;
            if active {
                self.p
                    .fill(item, 14., 0xffffff, if m.light { 0.98 } else { 0.15 });
            } else {
                self.p.fill(face, 14., c, h * 0.05 + d * 0.08);
                m.register(item, action);
            }
            self.p.text(
                &title,
                rect(item.left + 8., item.top, step - 16., 28.),
                12.5,
                if active { CenterBold } else { Center },
                c,
                if active { 0.98 } else { 0.7 },
            )?;
        }
        Ok(())
    }

    fn code_and_actions(&self, m: &mut Model, body: Rect, method: usize, more: bool) -> Result<()> {
        let p = &self.p;
        let c = ink(m);
        let width = body.right - body.left;
        let cx = (body.left + body.right) * 0.5;
        let side = (body.bottom - body.top - 85.).clamp(96., 204.);
        let top = body.top + 1.;
        let card = rect(cx - side * 0.5, top, side, side);
        let cy = top + side * 0.5;
        let view = m.online.sign_in.as_ref().unwrap();
        let mut error = view.error;
        let scanned = view.scanned;
        let mut ready = None;
        if !m.online.refreshing_qr() {
            if let Some((id, path)) = &m.online.qr {
                let key = *id | (1usize << 62);
                p.queue_path(key, path);
                if let Some(bmp) = p.albums.bitmap(key, false) {
                    p.fill(card, 17., 0xffffff, 1.);
                    let box_r = rect(card.left + 12., card.top + 12., side - 24., side - 24.);
                    unsafe {
                        p.dc.DrawBitmap(
                            bmp,
                            Some(&box_r),
                            1.,
                            D2D1_INTERPOLATION_MODE_NEAREST_NEIGHBOR,
                            None,
                            None,
                        );
                    }
                    ready = Some(*id);
                } else if p.albums.unavailable(key) {
                    error = Some("无法读取二维码图片");
                }
            }
        }
        let note = rect(body.left, card.bottom + 6., width, 30.);
        if let Some(e) = error {
            p.fill(card, 18., c, 0.046);
            icon(
                p,
                m,
                rect(cx - 26., cy - 26., 52., 52.),
                "refresh",
                Cmd::LoginMethod(Some(method)),
            )?;
            p.text(e, note, 12., Center, c, 0.8)?;
        } else if ready.is_none() {
            p.fill(card, 18., c, 0.04);
            p.spinner(cx, cy, 26., 2.5, m.loading, m.light, 1.)?;
            p.text(
                if m.online.refreshing_qr() {
                    "正在刷新二维码…"
                } else {
                    "正在获取二维码…"
                },
                note,
                12.,
                Center,
                c,
                0.67,
            )?;
        } else {
            p.text(
                if scanned {
                    "已扫码，请在平台应用中确认"
                } else {
                    "请打开平台应用扫一扫"
                },
                note,
                12.5,
                Center,
                c,
                0.78,
            )?;
        }
        let y = body.bottom - 35.;
        let x = if more { body.left + 4. } else { cx - 102. };
        if let Some(id) = ready {
            label(p, m, rect(x, y, 84., 32.), "刷新", Cmd::RefreshQr(id))?;
            label(
                p,
                m,
                rect(x + 92., y, 112., 32.),
                "复制二维码",
                Cmd::CopyQr(id),
            )?;
        } else if error.is_some() {
            primary(
                p,
                m,
                rect(if more { x } else { cx - 52. }, y, 104., 32.),
                "重新获取",
                Cmd::LoginMethod(Some(method)),
            )?;
        }
        if more {
            label(
                p,
                m,
                rect(body.right - 118., y, 114., 32.),
                "其他登录方式",
                Cmd::LoginMethod(None),
            )?;
        }
        Ok(())
    }
}
