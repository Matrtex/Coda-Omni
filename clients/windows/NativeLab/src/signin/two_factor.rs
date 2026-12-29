// 通用两步 2FA 挑战状态、验证渠道与脱敏目标选择器模型，保持宿主完全平台无关。

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct VerificationTarget {
    pub id: String,
    pub label: String,
    pub selected: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct VerificationChannel {
    pub id: String,
    pub kind: String,
    pub label: String,
    pub action_label: String,
    pub active: bool,
    pub can_send: bool,
    pub targets: Vec<VerificationTarget>,
}

impl VerificationChannel {
    pub fn resend_caption(&self) -> String {
        if !self.action_label.trim().is_empty() {
            self.action_label.clone()
        } else {
            "重新发送验证码".into()
        }
    }

    pub fn switch_caption(&self) -> String {
        if !self.action_label.trim().is_empty() {
            self.action_label.clone()
        } else if !self.label.trim().is_empty() {
            self.label.clone()
        } else {
            "切换验证渠道".into()
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct TwoFactorSendRequest {
    pub action: String,
    pub channel: String,
    pub target_id: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct TwoFactorChallenge {
    pub pending_token: String,
    pub message: String,
    pub is_retry_error: bool,
    pub active_channel: String,
    pub active_target_id: String,
    pub delivery_state: String,
    pub resend_cooldown_sec: u32,
    pub code_sent: Option<bool>,
    pub verification_channels: Vec<VerificationChannel>,
}

impl TwoFactorChallenge {
    pub fn should_start_cooldown(&self) -> bool {
        self.resend_cooldown_sec > 0
            && (self.code_sent == Some(true)
                || matches!(
                    self.delivery_state.as_str(),
                    "sent" | "rate_limited"
                ))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum SubmitOutcome {
    Done,
    TwoFactorRequired(Box<TwoFactorChallenge>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SubmitError {
    pub message: String,
    pub reset_two_factor: bool,
}

impl From<&'static str> for SubmitError {
    fn from(message: &'static str) -> Self {
        Self {
            message: message.to_owned(),
            reset_two_factor: false,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct TwoFactorState {
    pub pending_token: Option<String>,
    pub account: String,
    pub country: String,
    pub prompt: String,
    pub active_channel: String,
    pub active_target_id: String,
    pub delivery_state: String,
    pub resend_cooldown_sec: u32,
    pub verification_channels: Vec<VerificationChannel>,
}

impl TwoFactorState {
    pub fn is_active(&self) -> bool {
        self.pending_token
            .as_deref()
            .is_some_and(|t| !t.trim().is_empty())
    }

    pub fn has_sendable_channels(&self) -> bool {
        self.verification_channels.iter().any(|c| c.can_send)
    }

    pub fn active_channel_ref(&self) -> Option<&VerificationChannel> {
        if !self.active_channel.is_empty() {
            if let Some(ch) = self
                .verification_channels
                .iter()
                .find(|c| c.id == self.active_channel)
            {
                return Some(ch);
            }
        }
        self.verification_channels
            .iter()
            .find(|c| c.active)
            .or_else(|| self.verification_channels.iter().find(|c| c.can_send))
    }

    pub fn alternate_sendable_channels(&self) -> Vec<&VerificationChannel> {
        let active_id = self
            .active_channel_ref()
            .map(|c| c.id.as_str())
            .unwrap_or(self.active_channel.as_str());
        self.verification_channels
            .iter()
            .filter(|c| c.can_send && c.id != active_id)
            .collect()
    }

    pub fn active_targets(&self) -> &[VerificationTarget] {
        self.active_channel_ref()
            .map(|c| c.targets.as_slice())
            .unwrap_or(&[])
    }

    pub fn enter(
        &mut self,
        pending_token: String,
        account: String,
        country: String,
        prompt: String,
    ) {
        self.enter_challenge(
            account,
            country,
            TwoFactorChallenge {
                pending_token,
                message: prompt,
                ..Default::default()
            },
        );
    }

    pub fn enter_challenge(
        &mut self,
        account: String,
        country: String,
        challenge: TwoFactorChallenge,
    ) {
        self.pending_token = Some(challenge.pending_token);
        if !account.is_empty() {
            self.account = account;
        }
        if !country.is_empty() {
            self.country = country;
        }
        self.prompt = challenge.message;
        if !challenge.active_channel.is_empty() || !challenge.verification_channels.is_empty() {
            self.active_channel = challenge.active_channel;
        }
        if !challenge.active_target_id.is_empty() || !challenge.verification_channels.is_empty() {
            self.active_target_id = challenge.active_target_id;
        }
        self.delivery_state = challenge.delivery_state;
        self.resend_cooldown_sec = challenge.resend_cooldown_sec;
        if !challenge.verification_channels.is_empty() {
            self.verification_channels = challenge.verification_channels;
        }
    }

    pub fn reset(&mut self) {
        if let Some(mut tok) = self.pending_token.take() {
            let mut bytes = std::mem::take(&mut tok).into_bytes();
            bytes.fill(0);
            std::hint::black_box(bytes);
        }
        self.prompt.clear();
        self.active_channel.clear();
        self.active_target_id.clear();
        self.delivery_state.clear();
        self.resend_cooldown_sec = 0;
        self.verification_channels.clear();
    }

    pub fn apply_outcome(&mut self, account: &str, country: &str, outcome: &SubmitOutcome) -> bool {
        match outcome {
            SubmitOutcome::Done => {
                self.reset();
                false
            }
            SubmitOutcome::TwoFactorRequired(challenge) => {
                self.enter_challenge(account.to_owned(), country.to_owned(), (**challenge).clone());
                true
            }
        }
    }

    pub fn apply_error(&mut self, err: &SubmitError) -> bool {
        if self.is_active() && err.reset_two_factor {
            self.reset();
            true
        } else {
            false
        }
    }
}

impl Drop for TwoFactorState {
    fn drop(&mut self) {
        self.reset();
    }
}
