// 插件授权选择与手动输入校验，口令仅在当前操作的私有窗口和回环请求之间传递。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Method {
    Web,
    Website,
    Local,
    Account(usize, String),
    Qr(String, String),
    Sms,
    Password,
    Manual,
}

impl Method {
    pub fn label(&self) -> String {
        match self {
            Self::Local => "本机快捷登录".into(),
            Self::Account(_, name) => name.clone(),
            Self::Web => "网页授权".into(),
            Self::Website => "前往官网登录".into(),
            Self::Qr(_, label) if label.is_empty() => "扫码登录".into(),
            Self::Qr(_, label) => format!("扫码 · {label}"),
            Self::Sms => "短信验证".into(),
            Self::Password => "账号密码".into(),
            Self::Manual => "手动凭据".into(),
        }
    }
}
type Result<T> = std::result::Result<T, &'static str>;

pub(crate) enum Choice {
    Web,
    Qr(String),
    Local,
    Account(usize),
    Done,
}

pub(crate) const TWO_FACTOR_CODE_LABEL: &str = "双重认证验证码（4 至 8 位）";
pub(crate) const TWO_FACTOR_DEFAULT_PROMPT: &str = "请输入 4 至 8 位数字验证码完成登录。";
pub(crate) const TWO_FACTOR_CODE_ERR: &str = "请输入 4 至 8 位数字验证码";
pub(crate) const NATIVE_ADDON_TAMPER_NOTICE: &str = "原生扩展校验失败，请重新安装插件";
pub(crate) const NATIVE_ADDON_LOGIN_NOTICE: &str =
    "此插件的原生扩展模块未启用，请在「更多」菜单选择「启用原生扩展」重新授权";

/// 通用密码登录账号输入形态，由插件 auth@1 声明决定是否展示区号输入框。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum PasswordAccountMode {
    #[default]
    Phone,
    Email,
    Account,
}

impl PasswordAccountMode {
    pub fn shows_country_code(self) -> bool {
        matches!(self, Self::Phone)
    }

    pub fn account_label(self) -> &'static str {
        match self {
            Self::Phone => "手机号 / 邮箱",
            Self::Email => "邮箱",
            Self::Account => "邮箱 / 账号",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum SubmitOutcome {
    Done,
    TwoFactorRequired {
        pending_token: String,
        message: String,
        is_retry_error: bool,
    },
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
}

impl TwoFactorState {
    pub fn is_active(&self) -> bool {
        self.pending_token
            .as_deref()
            .is_some_and(|t| !t.trim().is_empty())
    }

    pub fn enter(&mut self, pending_token: String, account: String, country: String, prompt: String) {
        self.pending_token = Some(pending_token);
        if !account.is_empty() {
            self.account = account;
        }
        if !country.is_empty() {
            self.country = country;
        }
        self.prompt = prompt;
    }

    pub fn reset(&mut self) {
        if let Some(mut tok) = self.pending_token.take() {
            let mut bytes = std::mem::take(&mut tok).into_bytes();
            bytes.fill(0);
            std::hint::black_box(bytes);
        }
        self.prompt.clear();
    }

    pub fn apply_outcome(&mut self, account: &str, country: &str, outcome: &SubmitOutcome) -> bool {
        match outcome {
            SubmitOutcome::Done => {
                self.reset();
                false
            }
            SubmitOutcome::TwoFactorRequired {
                pending_token,
                message,
                ..
            } => {
                self.enter(
                    pending_token.clone(),
                    account.to_owned(),
                    country.to_owned(),
                    message.clone(),
                );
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

pub(crate) struct Input {
    pub method: Method,
    pub send_sms: bool,
    pub account: String,
    pub secret: String,
    pub country: String,
    pub pending_token: String,
}

fn number(s: &str) -> Result<String> {
    let mut digits: String = s
        .chars()
        .map(|c| match c {
            '０'..='９' => (b'0' + (c as u32 - '０' as u32) as u8) as char,
            '＋' => '+',
            _ => c,
        })
        .filter(|c| !c.is_whitespace() && !matches!(c, '-' | '(' | ')' | '（' | '）' | '－'))
        .collect();
    for prefix in ["+86", "0086", "86"] {
        if digits.len() == prefix.len() + 11 && digits.starts_with(prefix) {
            digits.drain(..prefix.len());
            break;
        }
    }
    if digits.len() != 11
        || !digits.starts_with('1')
        || digits.as_bytes()[1] < b'3'
        || !digits.bytes().all(|b| b.is_ascii_digit())
    {
        return Err("请输入正确的 11 位手机号");
    }
    Ok(digits)
}

fn valid_email(raw: &str) -> bool {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.chars().any(char::is_whitespace) {
        return false;
    }
    let Some((local, domain)) = trimmed.split_once('@') else {
        return false;
    };
    !local.is_empty()
        && !domain.is_empty()
        && !domain.contains('@')
        && domain.contains('.')
        && !domain.starts_with('.')
        && !domain.ends_with('.')
}

impl Input {
    pub fn is_two_factor_step(&self) -> bool {
        self.method == Method::Password && !self.pending_token.trim().is_empty()
    }

    #[cfg(test)]
    pub fn validate(&mut self) -> Result<()> {
        self.validate_for(PasswordAccountMode::Phone)
    }

    pub fn validate_for(&mut self, mode: PasswordAccountMode) -> Result<()> {
        if self.send_sms && self.method != Method::Sms {
            return Err("请先选择短信验证");
        }
        if self.secret.len() > 65536 || self.secret.chars().any(char::is_control) {
            return Err("输入过长或包含换行符");
        }
        match self.method {
            Method::Sms => {
                self.country = "86".into();
                self.account = number(&self.account)?;
                if !self.send_sms
                    && (!(4..=6).contains(&self.secret.len())
                        || !self.secret.bytes().all(|b| b.is_ascii_digit()))
                {
                    return Err("请输入 4 至 6 位数字验证码");
                }
            }
            Method::Password if !self.pending_token.trim().is_empty() => {
                let code = self.secret.trim();
                if !(4..=8).contains(&code.len()) || !code.bytes().all(|b| b.is_ascii_digit()) {
                    return Err(TWO_FACTOR_CODE_ERR);
                }
                self.secret = code.to_owned();
                let country = self.country.trim().trim_start_matches('+');
                self.country = if !mode.shows_country_code() && country.is_empty() {
                    String::new()
                } else if country.is_empty() {
                    "86".into()
                } else {
                    country.to_owned()
                };
            }
            Method::Password => {
                let acct = self.account.trim();
                if acct.is_empty() || self.secret.trim().is_empty() {
                    return Err(if mode == PasswordAccountMode::Email {
                        "请填写完整的邮箱和密码"
                    } else {
                        "请填写完整的账号和密码"
                    });
                }
                let country = self.country.trim().trim_start_matches('+');
                if mode == PasswordAccountMode::Email {
                    if !valid_email(acct) {
                        return Err("请输入有效的邮箱地址");
                    }
                    self.country.clear();
                } else if mode == PasswordAccountMode::Account {
                    if acct.contains('@') && !valid_email(acct) {
                        return Err("请输入有效的邮箱地址");
                    }
                    self.country.clear();
                } else if acct.contains('@') {
                    if !valid_email(acct) {
                        return Err("请输入有效的邮箱地址");
                    }
                    if !country.is_empty()
                        && (!(1..=4).contains(&country.len())
                            || !country.bytes().all(|b| b.is_ascii_digit()))
                    {
                        return Err("请填写正确的国家或地区代码");
                    }
                    self.country = if country.is_empty() {
                        "86".into()
                    } else {
                        country.to_owned()
                    };
                } else {
                    if !(1..=4).contains(&country.len())
                        || !country.bytes().all(|b| b.is_ascii_digit())
                    {
                        return Err("请填写正确的国家或地区代码");
                    }
                    self.country = country.to_owned();
                }
            }
            Method::Manual => {
                if self.secret.trim().is_empty() {
                    return Err("请输入插件支持的授权凭据");
                }
            }
            _ => return Err("请选择授权方式"),
        }
        Ok(())
    }
}

impl Drop for Input {
    fn drop(&mut self) {
        for field in [&mut self.secret, &mut self.pending_token] {
            let mut bytes = std::mem::take(field).into_bytes();
            bytes.fill(0);
            std::hint::black_box(bytes);
        }
    }
}

#[derive(Clone, Default)]
pub(crate) struct ManualOptions {
    pub web_url: String,
    pub web_host: String,
    pub hint: String,
    pub token_label: String,
    pub password_warning: String,
    pub password_mode: PasswordAccountMode,
    pub native_addon_notice: String,
}

impl ManualOptions {
    // 官网说明由宿主提供，只从已过滤的提示末尾保留简短的账号名称。
    pub fn with_website_notice(mut self) -> Self {
        let issuer = self.hint.trim_end().strip_suffix(" 账号密码。")
            .and_then(|s| s.rsplit_once("请勿输入 "))
            .map(|(_, name)| name)
            .filter(|name| !name.is_empty() && name.len() <= 16 && name.bytes().all(|c| c.is_ascii_alphanumeric()));
        self.password_warning = match issuer {
            Some(name) => format!("请勿输入 {name} 账号密码。"),
            None => "请勿输入账号密码。".into(),
        };
        self.hint = "仅使用已有的独立授权凭据。请勿复制网站会话。".into();
        self
    }
}

pub(crate) mod active;
mod window;
pub(crate) use window::{choose, px, work_area, Canvas};

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sms_accepts_only_valid_numbers_and_codes() {
        for n in [
            "１３８００００００００",
            "0086 138-0000-0000",
            "+86 (138) 0000 0000",
        ] {
            assert_eq!(number(n).unwrap(), "13800000000");
        }
        for n in ["+888613800000000", "12", "12800000000", "1380000000x", "１"] {
            assert!(number(n).is_err());
        }
        let mut input = Input {
            method: Method::Sms,
            account: "13800000000".into(),
            country: String::new(),
            secret: "123x".into(),
            send_sms: false,
            pending_token: String::new(),
        };
        assert!(input.validate().is_err());
        input.secret = "1234".into();
        assert!(input.validate().is_ok());
        assert_eq!(input.country, "86");
        input.method = Method::Password;
        input.send_sms = true;
        assert!(input.validate().is_err());
        input.send_sms = false;
        input.secret = " test ".into();
        assert!(input.validate().is_ok());
        assert_eq!(input.secret, " test ");
    }

    #[test]
    fn password_supports_email_and_two_factor_state_machine() {
        let mut email_in = Input {
            method: Method::Password,
            send_sms: false,
            account: "listener@example.test".into(),
            secret: "secret-pass".into(),
            country: String::new(),
            pending_token: String::new(),
        };
        assert!(email_in.validate().is_ok());
        assert_eq!(email_in.country, "86");

        let mut bad_email = Input {
            method: Method::Password,
            send_sms: false,
            account: "bad@@example".into(),
            secret: "secret-pass".into(),
            country: String::new(),
            pending_token: String::new(),
        };
        assert!(bad_email.validate().is_err());

        let mut tf = TwoFactorState::default();
        assert!(!tf.is_active());
        let entered = tf.apply_outcome(
            "listener@example.test",
            "86",
            &SubmitOutcome::TwoFactorRequired {
                pending_token: "tok-123".into(),
                message: "请输入 6 位验证码".into(),
                is_retry_error: false,
            },
        );
        assert!(entered && tf.is_active());
        assert_eq!(tf.pending_token.as_deref(), Some("tok-123"));

        for bad in ["", "123", "123456789", "12ab56"] {
            let mut otp_bad = Input {
                method: Method::Password,
                send_sms: false,
                account: tf.account.clone(),
                secret: bad.into(),
                country: tf.country.clone(),
                pending_token: tf.pending_token.clone().unwrap(),
            };
            assert_eq!(otp_bad.validate().unwrap_err(), TWO_FACTOR_CODE_ERR);
        }

        for good in ["1234", " 654321 ", "12345678"] {
            let mut otp_ok = Input {
                method: Method::Password,
                send_sms: false,
                account: tf.account.clone(),
                secret: good.into(),
                country: tf.country.clone(),
                pending_token: tf.pending_token.clone().unwrap(),
            };
            assert!(otp_ok.validate().is_ok());
            assert_eq!(otp_ok.secret, good.trim());
        }

        // 重试返回刷新后的 pending_token 时保持 2FA 状态并更新令牌；普通错误保持 2FA 状态；挑战失效时退回密码态。
        assert!(tf.apply_outcome(
            "listener@example.test",
            "86",
            &SubmitOutcome::TwoFactorRequired {
                pending_token: "tok-retry-2".into(),
                message: "验证码错误，请重试".into(),
                is_retry_error: true,
            },
        ));
        assert_eq!(tf.pending_token.as_deref(), Some("tok-retry-2"));
        assert!(!tf.apply_error(&SubmitError {
            message: "验证码错误".into(),
            reset_two_factor: false,
        }));
        assert!(tf.is_active());
        assert!(tf.apply_error(&SubmitError {
            message: "挑战已失效".into(),
            reset_two_factor: true,
        }));
        assert!(!tf.is_active());
    }
}
