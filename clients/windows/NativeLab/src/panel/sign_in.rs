// 平台登录卡直接呈现扫码、网页授权、本机快捷检测与重试，账号凭据仅在隔离窗口内处理。
use super::platform_menu::{menu_hit, menu_scroll, menu_thumb};
use super::*;
use crate::signin::{active, Method};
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
        let selected = method.and_then(|i| methods.get(i)).cloned();
        let tabs = channels(methods);
        let segmented =
            matches!(selected.as_ref(), Some(Method::Qr(..))) && (2..=3).contains(&tabs.len());
        let more = methods.len() > if segmented { tabs.len() } else { 1 };
        let height = match selected.as_ref() {
            Some(Method::Qr(..)) => 382. + if segmented { 44. } else { 0. },
            Some(Method::Web | Method::Website) => 332.,
            Some(Method::Local) => 296.,
            _ => 100. + methods.len().min(7) as f32 * 46.,
        };
        let r = centered_popover_rect(
            self.w,
            self.h,
            368.,
            height.min((self.h - 32.).max(260.)),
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
        let sub = match selected.as_ref() {
            Some(Method::Qr(..)) => {
                if !segmented && tabs.len() > 1 {
                    label_for(&methods[method.unwrap()])
                } else {
                    "使用平台应用扫码登录".to_owned()
                }
            }
            Some(Method::Web) => "授权后登录此应用".to_owned(),
            Some(Method::Website) => "应用未登录 · 官网使用独立会话".to_owned(),
            Some(Method::Local) => "本机桌面客户端快捷登录".to_owned(),
            _ => "选择登录方式".to_owned(),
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
        let result = match (method, selected.as_ref()) {
            (Some(i), Some(Method::Qr(..))) => {
                let mut card = body;
                if segmented {
                    self.qr_channels(m, body, &tabs, i)?;
                    card.top += 44.;
                }
                self.code_and_actions(m, card, i, more)
            }
            (Some(i), Some(Method::Web)) => self.web_auth_view(m, body, i, more),
            (_, Some(Method::Website)) => self.website_view(m, body, more),
            (Some(i), Some(Method::Local)) => self.local_auth_view(m, body, i, more),
            _ => self.method_list(m, body),
        };
        p.pop();
        result
    }

    fn website_view(&self, m: &mut Model, body: Rect, more: bool) -> Result<()> {
        let p = &self.p;
        let c = ink(m);
        let w = body.right - body.left;
        let view = m.online.sign_in.as_ref().unwrap();
        let host = view.plugin.player_origin.as_deref().unwrap_or_default();
        let opened = view.site_opened;
        let card = rect(body.left, body.top + 2., w, 108.);
        p.fill(card, 16., c, 0.048);
        p.text("官方播放器", rect(card.left + 14., card.top + 11., w - 28., 18.), 11.5, Bold, c, 0.6)?;
        p.text(host, rect(card.left + 14., card.top + 31., w - 28., 22.), 13.5, Bold, c, 0.96)?;
        p.wrapped(
            "此插件未提供可用的应用授权回调。官网登录后，可在浏览器中查看订阅和整曲播放权限。",
            rect(card.left + 14., card.top + 56., w - 28., 44.), 12., c, 0.78,
        )?;
        let note = rect(body.left + 4., card.bottom + 8., w - 8., 38.);
        if let Some(err) = &view.error {
            p.wrapped(err, note, 12., if m.light { 0xb71436 } else { 0xff8295 }, 0.96)?;
        } else {
            let text = if opened {
                "已请求打开浏览器。应用无法读取官网登录状态，也不会自动同步资料库。"
            } else {
                "官网登录不会登录此应用或解锁应用内整曲。无需复制或粘贴网站凭据。"
            };
            p.wrapped(text, note, 12., c, 0.76)?;
        }
        primary(
            p, m, rect(body.left, body.bottom - 80., w, 38.),
            if opened { "重新打开官网" } else { "在浏览器中打开官网" },
            Cmd::OpenLoginSite,
        )?;
        let secondary = rect(body.left, body.bottom - 34., w, 32.);
        if more {
            label(p, m, secondary, "其他登录方式", Cmd::LoginMethod(None))?;
        } else {
            label(p, m, secondary, "关闭", Cmd::Dismiss)?;
        }
        Ok(())
    }

    fn web_auth_view(&self, m: &mut Model, body: Rect, method: usize, more: bool) -> Result<()> {
        let p = &self.p;
        let c = ink(m);
        let w = body.right - body.left;
        let view = m.online.sign_in.as_ref().unwrap();
        let origin = view.origin().unwrap_or_default();
        let busy = view.busy;
        let active_win = active::has_active_for(&view.plugin.id);
        let error = view.error.clone();
        let manual_idx = view
            .plugin
            .methods()
            .iter()
            .position(|item| *item == Method::Manual);
        let btn_label = if active_win {
            "前置授权窗口".to_owned()
        } else if busy {
            "正在启动授权窗口…".to_owned()
        } else if error.is_some() {
            "重试授权".to_owned()
        } else if !view.plugin.login_label.is_empty() {
            view.plugin.login_label.clone()
        } else {
            format!("授权登录 {}", view.plugin.name)
        };
        let card = rect(body.left, body.top + 2., w, 108.);
        p.fill(card, 16., c, 0.048);
        p.text(
            "插件授权站点",
            rect(card.left + 14., card.top + 12., w - 28., 18.),
            11.5,
            Bold,
            c,
            0.58,
        )?;
        p.text(
            if origin.is_empty() {
                "无效授权地址"
            } else {
                &origin
            },
            rect(card.left + 14., card.top + 32., w - 28., 22.),
            13.5,
            Bold,
            c,
            0.95,
        )?;
        p.wrapped(
            "请在独立窗口确认授权。插件验证并恢复会话后，应用才会显示已登录。授权请求 5 分钟内有效。",
            rect(card.left + 14., card.top + 56., w - 28., 44.),
            11.8,
            c,
            0.66,
        )?;
        let note_rect = rect(body.left + 4., card.bottom + 10., w - 8., 38.);
        if let Some(err) = error.as_deref() {
            let err_color = if m.light { 0xb71436 } else { 0xff8295 };
            p.wrapped(err, note_rect, 12., err_color, 0.96)?;
        } else if busy {
            p.spinner(
                body.left + 16.,
                note_rect.top + 16.,
                16.,
                2.,
                m.loading,
                m.light,
                1.,
            )?;
            p.text(
                "请在独立授权窗口中完成登录…",
                rect(body.left + 32., note_rect.top, w - 36., 32.),
                12.,
                Text,
                c,
                0.76,
            )?;
        }
        let primary_y = body.bottom - if manual_idx.is_some() || more { 80. } else { 40. };
        primary(
            p,
            m,
            rect(body.left, primary_y, w, 38.),
            &btn_label,
            Cmd::LoginMethod(Some(method)),
        )?;
        if let Some(manual) = manual_idx {
            let secondary_y = body.bottom - 34.;
            if more && m.online.sign_in.as_ref().unwrap().plugin.methods().len() > 2 {
                let half = (w - 8.) * 0.5;
                label(
                    p,
                    m,
                    rect(body.left, secondary_y, half, 32.),
                    "手动凭据",
                    Cmd::LoginMethod(Some(manual)),
                )?;
                label(
                    p,
                    m,
                    rect(body.left + half + 8., secondary_y, half, 32.),
                    "其他登录方式",
                    Cmd::LoginMethod(None),
                )?;
            } else {
                label(
                    p,
                    m,
                    rect(body.left, secondary_y, w, 32.),
                    "使用已有凭据（手动登录）",
                    Cmd::LoginMethod(Some(manual)),
                )?;
            }
        } else if more {
            label(
                p,
                m,
                rect(body.left, body.bottom - 34., w, 32.),
                "其他登录方式",
                Cmd::LoginMethod(None),
            )?;
        }
        Ok(())
    }

    fn local_auth_view(&self, m: &mut Model, body: Rect, method: usize, more: bool) -> Result<()> {
        let p = &self.p;
        let c = ink(m);
        let w = body.right - body.left;
        let view = m.online.sign_in.as_ref().unwrap();
        let busy = view.busy;
        let error = view.error.clone();
        let qr_idx = view
            .plugin
            .methods()
            .iter()
            .position(|item| matches!(item, Method::Qr(..)));
        let card = rect(body.left, body.top + 4., w, 128.);
        p.fill(card, 16., c, 0.048);
        if busy {
            let cx = (card.left + card.right) * 0.5;
            p.spinner(cx, card.top + 46., 24., 2.4, m.loading, m.light, 1.)?;
            p.text(
                "正在检测本机客户端登录态…",
                rect(card.left + 14., card.top + 78., w - 28., 28.),
                12.5,
                Center,
                c,
                0.76,
            )?;
        } else {
            let msg = error
                .as_deref()
                .unwrap_or("未检测到可用的本机快捷登录账号，请改用其他登录方式。");
            p.text(
                "本机快捷登录暂不可用",
                rect(card.left + 14., card.top + 14., w - 28., 22.),
                13.5,
                Bold,
                c,
                0.95,
            )?;
            p.wrapped(
                msg,
                rect(card.left + 14., card.top + 42., w - 28., 76.),
                12.,
                c,
                0.76,
            )?;
        }
        let y = body.bottom - 36.;
        if let Some(qr) = qr_idx {
            let half = (w - 8.) * 0.5;
            primary(
                p,
                m,
                rect(body.left, y, half, 34.),
                "切换扫码登录",
                Cmd::LoginMethod(Some(qr)),
            )?;
            label(
                p,
                m,
                rect(body.left + half + 8., y, half, 34.),
                "重新检测",
                Cmd::LoginMethod(Some(method)),
            )?;
        } else {
            primary(
                p,
                m,
                rect(body.left, y, if more { (w - 8.) * 0.5 } else { w }, 34.),
                "重新检测",
                Cmd::LoginMethod(Some(method)),
            )?;
            if more {
                label(
                    p,
                    m,
                    rect(body.left + (w - 8.) * 0.5 + 8., y, (w - 8.) * 0.5, 34.),
                    "其他登录方式",
                    Cmd::LoginMethod(None),
                )?;
            }
        }
        Ok(())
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
        let mut error = view.error.clone();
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
                    error = Some("无法读取二维码图片".into());
                }
            }
        }
        let note = rect(body.left, card.bottom + 6., width, 30.);
        if let Some(e) = error.as_deref() {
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
