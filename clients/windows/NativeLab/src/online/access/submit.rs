// 通用登录请求体构造、敏感字节零化与两步 2FA 挑战/错误解析，复用于密码、短信与凭据提交。
use super::{plain, verify};
use crate::online::{array, engine::Task, string, transport::escape, Plugin, Result};
use crate::signin::{
    Input, Method, SubmitError, SubmitOutcome, TwoFactorChallenge, VerificationChannel,
    VerificationTarget,
};
use serde::Serialize;
use serde_json::Value;

#[derive(Serialize)]
#[serde(untagged, rename_all_fields = "camelCase")]
pub(in crate::online) enum Body<'a> {
    Send {
        phone: &'a str,
        country_code: &'a str,
    },
    Code {
        phone: &'a str,
        country_code: &'a str,
        code: &'a str,
    },
    Password {
        #[serde(skip_serializing_if = "Option::is_none")]
        phone: Option<&'a str>,
        #[serde(skip_serializing_if = "Option::is_none")]
        email: Option<&'a str>,
        account: &'a str,
        country_code: &'a str,
        #[serde(skip_serializing_if = "Option::is_none")]
        password: Option<&'a str>,
        #[serde(skip_serializing_if = "Option::is_none")]
        two_factor: Option<&'a str>,
        #[serde(skip_serializing_if = "Option::is_none")]
        code: Option<&'a str>,
        #[serde(skip_serializing_if = "Option::is_none")]
        pending_token: Option<&'a str>,
        prefer_two_step: bool,
    },
    TwoFactorSend {
        pending_token: &'a str,
        #[serde(skip_serializing_if = "Option::is_none")]
        channel: Option<&'a str>,
        #[serde(skip_serializing_if = "Option::is_none")]
        target_id: Option<&'a str>,
        #[serde(skip_serializing_if = "Option::is_none")]
        challenge_action: Option<&'a str>,
    },
    Local {
        uin: &'a str,
        session_token: &'a str,
    },
    Credential {
        cookie: &'a str,
    },
    WebGrant {
        cookie: &'a str,
        authorization_url: &'a str,
        plugin_id: &'a str,
    },
}

pub(super) fn request<'a>(plugin: &Plugin, input: &'a Input) -> Result<(&'static str, Body<'a>)> {
    if !plugin.can_login || !plugin.methods.contains(&input.method) {
        return Err("插件未提供所选登录方式");
    }
    if input.method == Method::Password && plugin.password_needs_native_addon_approval() {
        return Err(if !plugin.native_addon_error.is_empty() {
            crate::signin::NATIVE_ADDON_TAMPER_NOTICE
        } else {
            crate::signin::NATIVE_ADDON_LOGIN_NOTICE
        });
    }
    let account = input.account.trim();
    let country_code = input.country.as_str();
    match (&input.method, input.send_sms) {
        (Method::Sms, true) => Ok((
            "sms/send",
            Body::Send {
                phone: account,
                country_code,
            },
        )),
        (Method::Sms, false) => Ok((
            "sms/login",
            Body::Code {
                phone: account,
                country_code,
                code: &input.secret,
            },
        )),
        (Method::Password, false) => {
            let email = account.contains('@').then_some(account);
            let pending = input.pending_token.trim();
            if !pending.is_empty() {
                if let Some(send_req) = input.two_factor_send.as_ref() {
                    let ch = send_req.channel.trim();
                    let tid = send_req.target_id.trim();
                    let act = send_req.action.trim();
                    return Ok((
                        "two-factor/send",
                        Body::TwoFactorSend {
                            pending_token: pending,
                            channel: (!ch.is_empty()).then_some(ch),
                            target_id: (!tid.is_empty()).then_some(tid),
                            challenge_action: (!act.is_empty()).then_some(act),
                        },
                    ));
                }
                let code = input.secret.trim();
                Ok((
                    "password",
                    Body::Password {
                        phone: Some(account),
                        email,
                        account,
                        country_code,
                        password: None,
                        two_factor: Some(code),
                        code: Some(code),
                        pending_token: Some(pending),
                        prefer_two_step: true,
                    },
                ))
            } else {
                Ok((
                    "password",
                    Body::Password {
                        phone: Some(account),
                        email,
                        account,
                        country_code,
                        password: Some(&input.secret),
                        two_factor: None,
                        code: None,
                        pending_token: None,
                        prefer_two_step: true,
                    },
                ))
            }
        }
        (Method::Manual, false) => Ok((
            "cookie",
            Body::Credential {
                cookie: input.secret.trim(),
            },
        )),
        _ => Err("登录方式无效"),
    }
}

fn parse_verification_channels(reply: &Value) -> Vec<VerificationChannel> {
    array(&reply["verificationChannels"])
        .take(12)
        .filter_map(|item| {
            let id = plain(&string(&item["id"]), 48);
            if id.is_empty() {
                return None;
            }
            let targets = array(&item["targets"])
                .take(12)
                .filter_map(|t| {
                    let tid = plain(&string(&t["id"]), 48);
                    let label = plain(&string(&t["label"]), 64);
                    if tid.is_empty() || label.is_empty() {
                        return None;
                    }
                    Some(VerificationTarget {
                        id: tid,
                        label,
                        selected: t["selected"] == true,
                    })
                })
                .collect();
            Some(VerificationChannel {
                id,
                kind: plain(&string(&item["kind"]), 32),
                label: plain(&string(&item["label"]), 48),
                action_label: plain(&string(&item["actionLabel"]), 48),
                active: item["active"] == true,
                can_send: item["canSend"] == true,
                targets,
            })
        })
        .collect()
}

pub(super) fn interpret_reply(
    route: &str,
    reply: &Value,
    is_two_factor_step: bool,
) -> std::result::Result<SubmitOutcome, SubmitError> {
    if route == "sms/send" {
        if reply["ok"] != true || reply["result"] == false || reply["result"]["ok"] == false {
            return Err("未能发送验证码，请检查号码和网络".into());
        }
        return Ok(SubmitOutcome::Done);
    }
    if reply["needsTwoFactor"] == true {
        let token = ["pendingToken", "challengeId", "flowId"]
            .iter()
            .map(|k| string(&reply[*k]))
            .find(|s| !s.is_empty())
            .unwrap_or_default();
        if token.is_empty() {
            return Err(SubmitError {
                message: "插件要求双重认证但未返回有效挑战标识".into(),
                reset_two_factor: false,
            });
        }
        let msg = plain(&string(&reply["message"]), 120);
        let delivery_state = plain(&string(&reply["deliveryState"]), 32).to_ascii_lowercase();
        let code_sent = reply["codeSent"].as_bool();
        let resend_cooldown_sec = reply["resendCooldownSec"]
            .as_u64()
            .map(|v| v.min(600) as u32)
            .unwrap_or(0);
        let is_retry_error = if route == "two-factor/send" {
            code_sent == Some(false) || matches!(delivery_state.as_str(), "failed" | "rate_limited")
        } else {
            is_two_factor_step
        };
        return Ok(SubmitOutcome::TwoFactorRequired(Box::new(
            TwoFactorChallenge {
                pending_token: token,
                message: if msg.is_empty() {
                    crate::signin::TWO_FACTOR_DEFAULT_PROMPT.into()
                } else {
                    msg
                },
                is_retry_error,
                active_channel: plain(&string(&reply["activeChannel"]), 48),
                active_target_id: plain(&string(&reply["activeTargetId"]), 48),
                delivery_state,
                resend_cooldown_sec,
                code_sent,
                verification_channels: parse_verification_channels(reply),
            },
        )));
    }
    if route != "two-factor/send" && reply["ok"] == true && reply["loggedIn"] == true {
        return Ok(SubmitOutcome::Done);
    }
    let msg = plain(
        &[&reply["message"], &reply["error"]]
            .iter()
            .map(|v| string(v))
            .find(|s| !s.is_empty())
            .unwrap_or_default(),
        120,
    );
    let reset = is_two_factor_step
        && (reply["needsTwoFactor"] == false
            || string(&reply["code"]).eq_ignore_ascii_case("login_required"));
    Err(SubmitError {
        message: if msg.is_empty() {
            "平台未确认登录".into()
        } else {
            msg
        },
        reset_two_factor: reset,
    })
}

pub(in crate::online) fn post(
    task: &Task,
    plugin: &Plugin,
    route: &str,
    body: Body<'_>,
) -> Result<()> {
    post_outcome(task, plugin, route, body, false).map(|_| ()).map_err(|_| "平台未确认登录")
}

pub(super) fn post_outcome(
    task: &Task,
    plugin: &Plugin,
    route: &str,
    body: Body<'_>,
    is_two_factor_step: bool,
) -> std::result::Result<SubmitOutcome, SubmitError> {
    verify(task, plugin).map_err(SubmitError::from)?;
    let mut bytes = serde_json::to_vec(&body).map_err(|_| SubmitError::from("无法编码授权请求"))?;
    let path = format!("/api/sources/{}/auth/{route}", escape(&plugin.id));
    let result = if task.active() {
        task.http.send_with_error_json("POST", &path, &bytes)
    } else {
        Err((None, "已取消登录"))
    };
    bytes.fill(0);
    std::hint::black_box(bytes);
    match result {
        Ok(reply) => interpret_reply(route, &reply, is_two_factor_step),
        Err((Some(err_json), fallback)) => {
            let msg = plain(
                &[&err_json["message"], &err_json["error"]]
                    .iter()
                    .map(|v| string(v))
                    .find(|s| !s.is_empty())
                    .unwrap_or_default(),
                120,
            );
            let reset = is_two_factor_step
                && (err_json["needsTwoFactor"] == false
                    || string(&err_json["code"]).eq_ignore_ascii_case("login_required"));
            Err(SubmitError {
                message: if msg.is_empty() {
                    fallback.to_owned()
                } else {
                    msg
                },
                reset_two_factor: reset,
            })
        }
        Err((None, fallback)) => Err(SubmitError::from(fallback)),
    }
}

pub(super) fn submit(
    task: &Task,
    plugin: &Plugin,
    mut input: Input,
) -> std::result::Result<SubmitOutcome, SubmitError> {
    input
        .validate_for(plugin.password_account_mode())
        .map_err(SubmitError::from)?;
    let is_two_factor = input.is_two_factor_step();
    let (route, body) = request(plugin, &input).map_err(SubmitError::from)?;
    post_outcome(task, plugin, route, body, is_two_factor)
}

/// 离开作用域时覆写清空敏感令牌字节，避免残留在堆内存中。
pub(in crate::online) struct SecretText(String);

impl SecretText {
    pub(in crate::online) fn new(value: String) -> Self {
        Self(value)
    }
    pub(in crate::online) fn as_str(&self) -> &str {
        &self.0
    }
}

impl Drop for SecretText {
    fn drop(&mut self) {
        let mut bytes = std::mem::take(&mut self.0).into_bytes();
        bytes.fill(0);
        std::hint::black_box(bytes);
    }
}
