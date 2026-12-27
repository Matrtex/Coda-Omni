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

pub(crate) struct Input {
    pub method: Method,
    pub send_sms: bool,
    pub account: String,
    pub secret: String,
    pub country: String,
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

impl Input {
    pub fn validate(&mut self) -> Result<()> {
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
            Method::Password => {
                if self.account.trim().is_empty() || self.secret.trim().is_empty() {
                    return Err("请填写完整的账号和密码");
                }
                let country = self.country.trim().trim_start_matches('+');
                if !(1..=4).contains(&country.len()) || !country.bytes().all(|b| b.is_ascii_digit())
                {
                    return Err("请填写正确的国家或地区代码");
                }
                self.country = country.to_owned();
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
        let mut bytes = std::mem::take(&mut self.secret).into_bytes();
        bytes.fill(0);
        std::hint::black_box(bytes);
    }
}

#[derive(Clone, Default)]
pub(crate) struct ManualOptions {
    pub web_url: String,
    pub web_host: String,
    pub hint: String,
    pub token_label: String,
    pub password_warning: String,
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
}
