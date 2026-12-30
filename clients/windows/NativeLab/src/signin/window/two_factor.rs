// 复用现有密码登录窗口平滑切换两步 2FA 验证码续验、通用多渠道重发/切换与脱敏目标选择器。
use super::*;
use crate::signin::TwoFactorSendRequest;

pub(super) const TF_RESEND: i32 = 108;
pub(super) const TF_SWITCH_BASE: i32 = 110;
pub(super) const TF_SWITCH_COUNT: i32 = 3;
pub(super) const TF_TARGET_BASE: i32 = 120;
pub(super) const TF_TARGET_COUNT: i32 = 6;

pub(super) fn is_tf_button(id: i32) -> bool {
    id == TF_RESEND
        || (TF_SWITCH_BASE..TF_SWITCH_BASE + TF_SWITCH_COUNT).contains(&id)
        || (TF_TARGET_BASE..TF_TARGET_BASE + TF_TARGET_COUNT).contains(&id)
}

pub(super) fn all_tf_button_ids() -> impl Iterator<Item = i32> {
    std::iter::once(TF_RESEND)
        .chain(TF_SWITCH_BASE..TF_SWITCH_BASE + TF_SWITCH_COUNT)
        .chain(TF_TARGET_BASE..TF_TARGET_BASE + TF_TARGET_COUNT)
}

#[derive(Clone, Debug, Default)]
pub(super) struct TwoFactorSlot {
    pub id: i32,
    pub label: String,
    pub area: [i32; 4],
    pub channel: String,
    pub target_id: String,
    pub action: String,
    pub selected: bool,
    pub is_target: bool,
}

#[derive(Clone, Debug, Default)]
pub(super) struct TwoFactorPanel {
    pub extra_height: i32,
    pub slots: Vec<TwoFactorSlot>,
    pub resend_base_label: String,
}

pub(super) unsafe fn create_tf_button_pool(parent: HWND, layered: bool) -> WinResult<()> {
    let ex = if layered {
        WS_EX_LAYERED
    } else {
        WINDOW_EX_STYLE::default()
    };
    let inst = GetModuleHandleW(None)?.into();
    for id in all_tf_button_ids() {
        let child = CreateWindowExW(
            ex,
            w!("BUTTON"),
            w!(""),
            WS_CHILD | WS_TABSTOP | WINDOW_STYLE(BS_OWNERDRAW as u32),
            0,
            0,
            0,
            0,
            Some(parent),
            Some(HMENU(id as usize as *mut _)),
            Some(inst),
            None,
        )?;
        if layered {
            let _ = SetLayeredWindowAttributes(child, COLORREF(0), 255, LWA_ALPHA);
        }
    }
    Ok(())
}

impl View {
    pub(super) unsafe fn place_tf_slots(&self, hwnd: HWND, dpi: u32, font: Option<HFONT>) {
        let panel = self.tf_panel.borrow();
        let off = px(self.inset(), dpi);
        let flags = SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED;
        for id in all_tf_button_ids() {
            let Ok(child) = GetDlgItem(Some(hwnd), id) else {
                continue;
            };
            if let Some(slot) = panel.slots.iter().find(|s| s.id == id) {
                let [x, y, w, h] = slot.area.map(|d| px(d, dpi));
                if let Some(f) = font {
                    SendMessageW(child, WM_SETFONT, Some(WPARAM(f.0 as usize)), None);
                }
                set(child, &slot.label);
                let _ = ShowWindow(child, SW_SHOW);
                let _ = SetWindowPos(child, None, x + off, y + off, w, h, flags);
                if self.framed.get() {
                    let _ = SetLayeredWindowAttributes(child, COLORREF(0), 255, LWA_ALPHA);
                }
                let _ = InvalidateRect(Some(child), None, false);
            } else {
                let _ = ShowWindow(child, SW_HIDE);
            }
        }
    }
}

pub(super) fn build_two_factor_panel(layout: &Layout, two_factor: &TwoFactorState) -> TwoFactorPanel {
    if !two_factor.is_active() || !two_factor.has_sendable_channels() {
        return TwoFactorPanel::default();
    }
    let Some(secret_ctrl) = layout.controls.iter().find(|c| c.id == SECRET) else {
        return TwoFactorPanel::default();
    };
    let secret_bottom = secret_ctrl.area[1] + secret_ctrl.area[3];
    let mut cur_y = secret_bottom + 8;
    let mut slots = Vec::new();
    let mut resend_base_label = String::new();

    // 1. 收集当前渠道重发按钮 + 其它可发送渠道切换文字链（严格平台无关，完全由插件 verificationChannels 驱动）。
    let mut link_items: Vec<(i32, String, String, String, String)> = Vec::new();
    if let Some(active_ch) = two_factor.active_channel_ref().filter(|c| c.can_send) {
        let cap = active_ch.resend_caption();
        resend_base_label = cap.clone();
        link_items.push((
            TF_RESEND,
            cap,
            active_ch.id.clone(),
            two_factor.active_target_id.clone(),
            "resend".into(),
        ));
    }
    for (idx, ch) in two_factor
        .alternate_sendable_channels()
        .into_iter()
        .take(TF_SWITCH_COUNT as usize)
        .enumerate()
    {
        let default_tid = ch
            .targets
            .iter()
            .find(|t| t.selected)
            .or_else(|| ch.targets.first())
            .map(|t| t.id.clone())
            .unwrap_or_default();
        link_items.push((
            TF_SWITCH_BASE + idx as i32,
            ch.switch_caption(),
            ch.id.clone(),
            default_tid,
            "switch_channel".into(),
        ));
    }

    if !link_items.is_empty() {
        let link_h = 28;
        let gap = 8;
        let cols = if link_items.len() == 1 { 1 } else { 2 };
        let col_w = (INNER - gap * (cols - 1)) / cols;
        for (i, (id, label, channel, target_id, action)) in link_items.into_iter().enumerate() {
            let row = (i as i32) / cols;
            let col = (i as i32) % cols;
            let x = MARGIN + col * (col_w + gap);
            let y = cur_y + row * (link_h + 4);
            slots.push(TwoFactorSlot {
                id,
                label,
                area: [x, y, col_w, link_h],
                channel,
                target_id,
                action,
                selected: false,
                is_target: false,
            });
        }
        let rows = (slots.len() as i32 + cols - 1) / cols;
        cur_y += rows * link_h + (rows - 1).max(0) * 4;
    }

    // 2. 若活跃渠道含脱敏目标（如多个受信任手机号），展示紧凑脱敏号码选择列表。
    let targets = two_factor.active_targets();
    if !targets.is_empty() {
        cur_y += 8;
        let active_ch_id = two_factor
            .active_channel_ref()
            .map(|c| c.id.clone())
            .unwrap_or_else(|| two_factor.active_channel.clone());
        let chip_h = 30;
        let gap = 8;
        let shown: Vec<_> = targets.iter().take(TF_TARGET_COUNT as usize).collect();
        let cols = if shown.len() == 1 { 1 } else { 2 };
        let col_w = (INNER - gap * (cols - 1)) / cols;
        for (idx, t) in shown.iter().enumerate() {
            let row = (idx as i32) / cols;
            let col = (idx as i32) % cols;
            let x = MARGIN + col * (col_w + gap);
            let y = cur_y + row * (chip_h + 6);
            let selected = if !two_factor.active_target_id.is_empty() {
                t.id == two_factor.active_target_id
            } else {
                t.selected || idx == 0
            };
            slots.push(TwoFactorSlot {
                id: TF_TARGET_BASE + idx as i32,
                label: t.label.clone(),
                area: [x, y, col_w, chip_h],
                channel: active_ch_id.clone(),
                target_id: t.id.clone(),
                action: "switch_channel".into(),
                selected,
                is_target: true,
            });
        }
        let rows = (shown.len() as i32 + cols - 1) / cols;
        cur_y += rows * chip_h + (rows - 1).max(0) * 6;
    }

    let extra_height = (cur_y - secret_bottom).max(0);
    TwoFactorPanel {
        extra_height,
        slots,
        resend_base_label,
    }
}

impl Form {
    pub(super) unsafe fn apply_blocked_ui(&self) {
        for id in [COUNTRY, ACCOUNT, SECRET, SUBMIT] {
            if let Ok(field) = GetDlgItem(Some(self.hwnd), id) {
                let _ = EnableWindow(field, false);
            }
        }
        self.view.invalid.set(NOTICE);
    }

    pub(super) unsafe fn busy(&self, loading: bool, lock_account: bool) {
        for id in [COUNTRY, ACCOUNT, SECRET, SUBMIT, PASTE, SEND, OPEN_WEB] {
            if let Ok(field) = GetDlgItem(Some(self.hwnd), id) {
                let locked = loading || (lock_account && matches!(id, COUNTRY | ACCOUNT));
                let _ = EnableWindow(field, !locked);
            }
        }
        for slot in &self.view.tf_panel.borrow().slots {
            if let Ok(btn) = GetDlgItem(Some(self.hwnd), slot.id) {
                let _ = EnableWindow(btn, !loading);
            }
        }
        set(
            self.field(CANCEL),
            if loading { "关闭窗口" } else { "取消" },
        );
        self.view.redraw_children(self.hwnd);
    }

    pub(super) unsafe fn sync_two_factor_cooldown(&self, loading: bool, remaining_sec: u64) {
        let base = self.view.tf_panel.borrow().resend_base_label.clone();
        if base.is_empty() {
            return;
        }
        if let Ok(btn) = GetDlgItem(Some(self.hwnd), TF_RESEND) {
            let clickable = !loading && remaining_sec == 0;
            let _ = EnableWindow(btn, clickable);
            set(
                btn,
                &if remaining_sec == 0 {
                    base
                } else {
                    format!("{remaining_sec} 秒后重发")
                },
            );
        }
    }

    pub(super) unsafe fn two_factor_send_input(
        &self,
        action_id: i32,
        two_factor: &TwoFactorState,
        remaining_sec: u64,
    ) -> Option<Input> {
        if !two_factor.is_active() {
            return None;
        }
        let slot = self
            .view
            .tf_panel
            .borrow()
            .slots
            .iter()
            .find(|s| s.id == action_id)?
            .clone();
        if action_id == TF_RESEND && remaining_sec > 0 {
            return None;
        }
        if slot.is_target && slot.selected && remaining_sec > 0 {
            return None;
        }
        Some(Input {
            method: Method::Password,
            send_sms: false,
            account: two_factor.account.clone(),
            secret: String::new(),
            country: two_factor.country.clone(),
            pending_token: two_factor.pending_token.clone().unwrap_or_default(),
            two_factor_send: Some(TwoFactorSendRequest {
                action: slot.action,
                channel: slot.channel,
                target_id: slot.target_id,
            }),
        })
    }

    pub(super) unsafe fn input(
        &self,
        method: &Method,
        send_sms: bool,
        two_factor: &TwoFactorState,
    ) -> Option<Input> {
        if *method == Method::Password && self.view.layout.is_blocked() {
            self.status(&self.view.layout.blocked_notice, NOTICE);
            return None;
        }
        let mut input = if *method == Method::Password && two_factor.is_active() {
            Input {
                method: Method::Password,
                send_sms: false,
                account: two_factor.account.clone(),
                secret: text(self.field(SECRET)),
                country: two_factor.country.clone(),
                pending_token: two_factor.pending_token.clone().unwrap_or_default(),
                two_factor_send: None,
            }
        } else {
            let country = if *method == Method::Password {
                if self.view.country_hidden.get() {
                    String::new()
                } else {
                    GetDlgItem(Some(self.hwnd), COUNTRY)
                        .map(|h| text(h))
                        .unwrap_or_default()
                }
            } else {
                "86".into()
            };
            Input {
                method: method.clone(),
                send_sms,
                account: if *method == Method::Manual {
                    String::new()
                } else {
                    text(self.field(ACCOUNT))
                },
                secret: if send_sms {
                    String::new()
                } else {
                    text(self.field(SECRET))
                },
                country,
                pending_token: String::new(),
                two_factor_send: None,
            }
        };
        if let Err(err) = input.validate_for(self.view.layout.password_mode) {
            let id = match method {
                Method::Sms if crate::signin::number(&input.account).is_err() => ACCOUNT,
                Method::Password => self.invalid_field_for_password(&input, err),
                _ => SECRET,
            };
            self.status(err, id);
            None
        } else {
            Some(input)
        }
    }

    pub(super) unsafe fn apply_two_factor_state(
        &self,
        two_factor: &TwoFactorState,
        notice: &str,
        is_error: bool,
    ) {
        let active = two_factor.is_active();
        let next_panel = build_two_factor_panel(&self.view.layout, two_factor);
        let height_changed = self.view.tf_panel.borrow().extra_height != next_panel.extra_height;
        *self.view.tf_panel.borrow_mut() = next_panel;

        if height_changed {
            let dpi = self.view.dpi.get().max(96);
            let mut current = RECT::default();
            let anchor = anchor_work_area()
                .ok()
                .map(|(a, _, _)| a)
                .or_else(|| GetWindowRect(self.hwnd, &mut current).ok().map(|_| current));
            if let Some(anchor) = anchor {
                let _ = self.view.resize(self.hwnd, dpi, anchor, true);
            }
        } else {
            let dpi = self.view.dpi.get().max(96);
            self.view.place_tf_slots(self.hwnd, dpi, None);
        }

        for id in [COUNTRY, ACCOUNT] {
            if let Ok(field) = GetDlgItem(Some(self.hwnd), id) {
                let _ = EnableWindow(field, !active);
            }
        }
        if let Ok(lbl) = GetDlgItem(Some(self.hwnd), LABEL + 2) {
            set(
                lbl,
                if active {
                    crate::signin::TWO_FACTOR_CODE_LABEL
                } else {
                    "密码"
                },
            );
        }
        if let Ok(secret) = GetDlgItem(Some(self.hwnd), SECRET) {
            let mask = if active { 0usize } else { '●' as usize };
            SendMessageW(secret, EM_SETPASSWORDCHAR, Some(WPARAM(mask)), None);
            let _ = InvalidateRect(Some(secret), None, true);
        }
        if let Ok(submit_btn) = GetDlgItem(Some(self.hwnd), SUBMIT) {
            set(submit_btn, if active { "验证并登录" } else { "登录" });
        }
        let msg = if notice.trim().is_empty() {
            if active {
                if two_factor.prompt.trim().is_empty() {
                    crate::signin::TWO_FACTOR_DEFAULT_PROMPT
                } else {
                    &two_factor.prompt
                }
            } else {
                &self.view.layout.hint
            }
        } else {
            notice
        };
        self.status(msg, if is_error { SECRET } else { 0 });
        let _ = SetFocus(Some(self.field(SECRET)));
        self.view.redraw_children(self.hwnd);
    }

    #[cfg(test)]
    pub(super) unsafe fn apply_two_factor_ui(&self, active: bool, notice: &str, is_error: bool) {
        let mut state = TwoFactorState::default();
        if active {
            state.enter("test-tok".into(), String::new(), String::new(), String::new());
        }
        self.apply_two_factor_state(&state, notice, is_error);
    }

    pub(super) unsafe fn handle_submit_reply(
        &self,
        kind: u8,
        reply: std::result::Result<SubmitOutcome, SubmitError>,
        two_factor: &mut TwoFactorState,
        last_account: &(String, String),
        cooldown: &mut Option<Instant>,
        tf_cooldown: &mut Option<(Instant, u64)>,
        last_tf: &mut Option<(u64, bool)>,
    ) {
        match reply {
            Ok(SubmitOutcome::Done) if kind == 1 => {
                self.busy(false, two_factor.is_active());
                *cooldown = Some(Instant::now());
                self.status("验证码已发送，请输入收到的短信验证码。", 0);
                let _ = SetFocus(Some(self.field(SECRET)));
            }
            Ok(SubmitOutcome::Done) => {
                self.busy(false, two_factor.is_active());
                self.status("发送验证码失败，请稍后重试。", SECRET);
            }
            Ok(outcome @ SubmitOutcome::TwoFactorRequired(_)) => {
                let (msg, is_retry, start_cool, cool_sec) = match &outcome {
                    SubmitOutcome::TwoFactorRequired(ch) => (
                        ch.message.clone(),
                        ch.is_retry_error,
                        ch.should_start_cooldown(),
                        ch.resend_cooldown_sec as u64,
                    ),
                    SubmitOutcome::Done => (String::new(), false, false, 0),
                };
                two_factor.apply_outcome(&last_account.0, &last_account.1, &outcome);
                if start_cool {
                    *tf_cooldown = Some((Instant::now(), cool_sec));
                }
                self.busy(false, two_factor.is_active());
                self.apply_two_factor_state(two_factor, &msg, is_retry);
                *last_tf = None;
            }
            Err(err) => {
                let reset = two_factor.apply_error(&err);
                self.busy(false, two_factor.is_active());
                if reset {
                    *tf_cooldown = None;
                    self.apply_two_factor_state(two_factor, &err.message, true);
                } else {
                    self.status(&err.message, if kind == 1 { ACCOUNT } else { SECRET });
                }
            }
        }
    }

    pub(super) unsafe fn invalid_field_for_password(&self, input: &Input, err: &str) -> i32 {
        if input.is_two_factor_step() {
            return SECRET;
        }
        if input.account.trim().is_empty() || err.contains("邮箱") {
            return ACCOUNT;
        }
        if (err.contains("国家") || err.contains("地区")) && !self.view.country_hidden.get() {
            return COUNTRY;
        }
        SECRET
    }
}
