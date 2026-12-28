// 复用现有密码登录窗口平滑切换两步 2FA 验证码续验，避免新建独立弹出窗。
use super::*;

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
        set(
            self.field(CANCEL),
            if loading { "关闭窗口" } else { "取消" },
        );
        self.view.redraw_children(self.hwnd);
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

    pub(super) unsafe fn apply_two_factor_ui(
        &self,
        active: bool,
        notice: &str,
        is_error: bool,
    ) {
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
                crate::signin::TWO_FACTOR_DEFAULT_PROMPT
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
