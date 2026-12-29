// 验证通用密码登录弹窗：按需隐显 +86 区号、动态邮箱输入切换、2FA 续验与原生扩展未授权前置拦截。
use super::*;
use crate::signin::{PasswordAccountMode, NATIVE_ADDON_LOGIN_NOTICE};
use windows::Win32::UI::Controls::EM_GETPASSWORDCHAR;

#[test]
fn email_mode_hides_country_code_spans_full_width_and_supports_two_factor() -> WinResult<()> {
    unsafe {
        let manual = ManualOptions {
            password_mode: PasswordAccountMode::Email,
            ..Default::default()
        };
        let f = Form::new("通用邮箱插件", "来源  demo\n插件  demo", &[Method::Password], &manual, false)?;
        assert!(f.field(COUNTRY).is_invalid());
        assert!(f.field(LABEL).is_invalid());
        assert_eq!(text(f.field(LABEL + 1)), "邮箱");

        let acct_ctrl = f.view.layout.controls.iter().find(|c| c.id == ACCOUNT).unwrap();
        let secret_ctrl = f.view.layout.controls.iter().find(|c| c.id == SECRET).unwrap();
        assert_eq!(acct_ctrl.area[0], secret_ctrl.area[0]);
        assert_eq!(acct_ctrl.area[2], secret_ctrl.area[2]);

        set(f.field(ACCOUNT), "not-an-email");
        set(f.field(SECRET), "secret-123");
        assert!(f.input(&Method::Password, false, &TwoFactorState::default()).is_none());
        assert_eq!(f.view.invalid.get(), ACCOUNT);

        set(f.field(ACCOUNT), "listener@example.test");
        let step1 = f.input(&Method::Password, false, &TwoFactorState::default()).unwrap();
        assert_eq!(step1.account, "listener@example.test");
        assert!(step1.country.is_empty());

        let mut tf = TwoFactorState::default();
        tf.enter("tok-email-1".into(), step1.account.clone(), step1.country.clone(), "请输入 6 位验证码".into());
        f.apply_two_factor_ui(true, "", false);
        assert!(!IsWindowEnabled(f.field(ACCOUNT)).as_bool());
        assert_eq!(SendMessageW(f.field(SECRET), EM_GETPASSWORDCHAR, None, None).0, 0);
        assert_eq!(text(f.field(SUBMIT)), "验证并登录");

        set(f.field(SECRET), "654321");
        let step2 = f.input(&Method::Password, false, &tf).unwrap();
        assert_eq!(step2.pending_token, "tok-email-1");
        assert_eq!(step2.secret, "654321");
        assert!(step2.country.is_empty());

        f.apply_two_factor_ui(false, "挑战已失效", true);
        assert!(IsWindowEnabled(f.field(ACCOUNT)).as_bool());
        assert_ne!(SendMessageW(f.field(SECRET), EM_GETPASSWORDCHAR, None, None).0, 0);
        assert_eq!(text(f.field(SUBMIT)), "登录");
    }
    Ok(())
}

#[test]
fn account_mode_accepts_plain_account_or_email_without_country_code() -> WinResult<()> {
    unsafe {
        let manual = ManualOptions {
            password_mode: PasswordAccountMode::Account,
            ..Default::default()
        };
        let f = Form::new("通用账号插件", "来源  demo\n插件  demo", &[Method::Password], &manual, true)?;
        assert!(f.field(COUNTRY).is_invalid());
        assert_eq!(text(f.field(LABEL + 1)), "邮箱 / 账号");

        set(f.field(ACCOUNT), "demo_user_01");
        set(f.field(SECRET), "pw-ok");
        let out = f.input(&Method::Password, false, &TwoFactorState::default()).unwrap();
        assert_eq!(out.account, "demo_user_01");
        assert!(out.country.is_empty());
    }
    Ok(())
}

#[test]
fn phone_mode_keeps_country_code_and_auto_hides_when_typing_email() -> WinResult<()> {
    unsafe {
        let f = Form::new("手机密码插件", "来源  demo\n插件  demo", &[Method::Password], &ManualOptions::default(), false)?;
        let country = f.field(COUNTRY);
        assert!(!country.is_invalid());
        assert!(!f.view.country_hidden.get());

        // 手机号模式保留 +86 校验，兼容国内平台。
        set(f.field(ACCOUNT), "13800000000");
        set(f.field(SECRET), "pw-phone");
        let phone_in = f.input(&Method::Password, false, &TwoFactorState::default()).unwrap();
        assert_eq!(phone_in.country, "86");

        // 输入含 @ 邮箱时自动收起区号框，账号输入框占满整行。
        set(f.field(ACCOUNT), "user@example.test");
        assert!(f.view.country_hidden.get());
        assert_eq!(text(f.field(LABEL + 1)), "邮箱");
        let acct_ctrl = f.view.layout.controls.iter().find(|c| c.id == ACCOUNT).unwrap();
        let secret_ctrl = f.view.layout.controls.iter().find(|c| c.id == SECRET).unwrap();
        assert_eq!(f.view.effective_area(acct_ctrl).unwrap()[0], secret_ctrl.area[0]);
        assert_eq!(f.view.effective_area(acct_ctrl).unwrap()[2], secret_ctrl.area[2]);
        let email_in = f.input(&Method::Password, false, &TwoFactorState::default()).unwrap();
        assert_eq!(email_in.account, "user@example.test");

        // 删回手机号时自动恢复区号框。
        set(f.field(ACCOUNT), "13800000000");
        assert!(!f.view.country_hidden.get());
        assert_eq!(text(f.field(LABEL + 1)), "手机号 / 邮箱");
    }
    Ok(())
}

#[test]
fn native_addon_unapproved_shows_upfront_notice_and_blocks_submission() -> WinResult<()> {
    unsafe {
        let manual = ManualOptions {
            password_mode: PasswordAccountMode::Email,
            native_addon_notice: NATIVE_ADDON_LOGIN_NOTICE.into(),
            ..Default::default()
        };
        let f = Form::new("原生扩展插件", "来源  demo\n插件  demo", &[Method::Password], &manual, true)?;
        assert!(f.view.layout.is_blocked());
        assert_eq!(f.view.invalid.get(), NOTICE);
        assert_eq!(text(f.field(NOTICE)), NATIVE_ADDON_LOGIN_NOTICE);
        assert_eq!(text(f.field(CANCEL)), "关闭");
        assert!(!IsWindowEnabled(f.field(ACCOUNT)).as_bool());
        assert!(!IsWindowEnabled(f.field(SECRET)).as_bool());
        assert!(!IsWindowEnabled(f.field(SUBMIT)).as_bool());
        assert!(f.input(&Method::Password, false, &TwoFactorState::default()).is_none());
    }
    Ok(())
}

#[test]
fn two_factor_channels_render_resend_switch_and_masked_targets_generically() -> WinResult<()> {
    use crate::signin::{TwoFactorChallenge, VerificationChannel, VerificationTarget};
    unsafe {
        let manual = ManualOptions {
            password_mode: PasswordAccountMode::Email,
            ..Default::default()
        };
        let f = Form::new("多渠道插件", "来源  demo\n插件  demo", &[Method::Password], &manual, true)?;
        let base_height = f.view.total_height();

        let mut tf = TwoFactorState::default();
        tf.enter_challenge(
            "listener@example.test".into(),
            String::new(),
            TwoFactorChallenge {
                pending_token: "tok-ch-1".into(),
                message: "已向受信任设备发送验证码".into(),
                active_channel: "trusted_device".into(),
                delivery_state: "sent".into(),
                resend_cooldown_sec: 60,
                code_sent: Some(true),
                verification_channels: vec![
                    VerificationChannel {
                        id: "trusted_device".into(),
                        kind: "device_push".into(),
                        label: "受信任设备推送".into(),
                        action_label: "重新发送至设备".into(),
                        active: true,
                        can_send: true,
                        targets: vec![],
                    },
                    VerificationChannel {
                        id: "sms".into(),
                        kind: "sms".into(),
                        label: "手机短信验证码".into(),
                        action_label: "发送短信验证码".into(),
                        active: false,
                        can_send: true,
                        targets: vec![
                            VerificationTarget {
                                id: "1".into(),
                                label: "+86 ••• •••• ••11".into(),
                                selected: false,
                            },
                            VerificationTarget {
                                id: "2".into(),
                                label: "+86 ••• •••• ••22".into(),
                                selected: false,
                            },
                        ],
                    },
                ],
                ..Default::default()
            },
        );
        f.apply_two_factor_state(&tf, "", false);
        assert!(f.view.total_height() > base_height);
        assert_eq!(text(f.field(TF_RESEND)), "重新发送至设备");
        assert_eq!(text(f.field(TF_SWITCH_BASE)), "发送短信验证码");
        assert!(!IsWindowVisible(f.field(TF_TARGET_BASE)).as_bool());

        // 冷却期间重发被禁用且文案切换为倒计时，但切换至短信渠道仍可点击。
        f.sync_two_factor_cooldown(false, 45);
        assert!(!IsWindowEnabled(f.field(TF_RESEND)).as_bool());
        assert_eq!(text(f.field(TF_RESEND)), "45 秒后重发");
        assert!(f.two_factor_send_input(TF_RESEND, &tf, 45).is_none());
        let switch_in = f.two_factor_send_input(TF_SWITCH_BASE, &tf, 45).unwrap();
        let req = switch_in.two_factor_send.as_ref().unwrap();
        assert_eq!(req.channel, "sms");
        assert_eq!(req.action, "switch_channel");

        // 切换至短信渠道后展示两个脱敏号码选择器，点击第二个号码携带 targetId="2"。
        tf.active_channel = "sms".into();
        tf.active_target_id = "1".into();
        tf.verification_channels[0].active = false;
        tf.verification_channels[1].active = true;
        tf.verification_channels[1].targets[0].selected = true;
        f.apply_two_factor_state(&tf, "已发送短信验证码", false);
        assert_eq!(text(f.field(TF_TARGET_BASE)), "+86 ••• •••• ••11");
        assert_eq!(text(f.field(TF_TARGET_BASE + 1)), "+86 ••• •••• ••22");
        assert!(f.two_factor_send_input(TF_TARGET_BASE, &tf, 45).is_none());
        let target_in = f.two_factor_send_input(TF_TARGET_BASE + 1, &tf, 45).unwrap();
        assert_eq!(target_in.two_factor_send.as_ref().unwrap().target_id, "2");

        // 退出 2FA 后恢复原始高度并隐藏全部渠道控件。
        tf.reset();
        f.apply_two_factor_state(&tf, "挑战已失效", true);
        assert_eq!(f.view.total_height(), base_height);
        assert!(!IsWindowVisible(f.field(TF_RESEND)).as_bool());
        assert!(!IsWindowVisible(f.field(TF_TARGET_BASE)).as_bool());
    }
    Ok(())
}
