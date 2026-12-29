// 验证插件登录方式解析、网页授权优先展示、过期提示过滤及登出状态清理。
use super::*;
use serde_json::json;

fn plugin() -> Plugin {
    Plugin {
        id: "alpha".into(),
        package: "test-pack".into(),
        enabled: true,
        ..Default::default()
    }
}

fn summary(auth: Value) -> Value {
    json!({"platforms":[{"source":{"id":"alpha","pluginId":"test-pack"},"auth":auth}]})
}

#[test]
fn methods_are_strictly_declared_and_channeled() {
    let mut p = plugin();
    let state = summary(json!({
        "loggedIn":false,"supported":true,"qr":true,
        "qrChannels":[{"id":"one","label":"应用扫码"},{"id":"one","name":"重复"},{"id":"two","name":"网页扫码"},{"id":"../bad"}],
        "localQuick":true, "password":true, "sms":true, "cookie":true,
        "webLoginAuthorizeUrl":"https://login.example.test/",
        "webLoginUrl":"https://official.example.test/login",
        "webLoginHint":"请在官方页面完成授权。",
        "webLoginTokenLabel":"官方授权凭据"
    }));
    assert!(account(&mut p, &state));
    assert_eq!(
        p.auth_hint(),
        "网页授权 / 扫码 · 应用扫码 / 扫码 · 网页扫码 / 本机快捷登录 / 短信验证 / 账号密码 / 手动凭据"
    );
    assert_eq!(p.web_url, "https://official.example.test/login");
    assert_eq!(p.web_hint, "请在官方页面完成授权。");
    assert_eq!(p.web_token_label, "官方授权凭据");
    assert!(p.can_login);
    assert!(p
        .methods
        .contains(&Method::Qr("two".into(), "网页扫码".into())));
    let local_only = summary(json!({"loggedIn":false,"supported":true,"localQuick":true}));
    assert!(account(&mut p, &local_only));
    assert!(p.can_login && p.methods == [Method::Local]);
    let obsolete_hint = summary(json!({
        "loggedIn":false,"supported":true,"cookie":true,
        "webLoginHint":"按 F12 在控制台运行 document.cookie"
    }));
    assert!(account(&mut p, &obsolete_hint));
    assert!(p.web_hint.is_empty());
    let unsupported = summary(json!({"loggedIn":false,"supported":true,"localQuick":false,
        "webLoginAuthorizeUrl":"http://example.test", "qr":true,"qrChannels":[{"id":".."}]}));
    assert!(account(&mut p, &unsupported));
    assert!(!p.can_login);
    assert!(p.methods.is_empty());
    let mut duplicate = state.clone();
    duplicate["platforms"]
        .as_array_mut()
        .unwrap()
        .push(state["platforms"][0].clone());
    assert!(!account(&mut p, &duplicate));
    assert!(!p.can_login);
}

#[test]
fn membership_requires_an_explicit_boolean_for_the_active_login() {
    let mut p = plugin();
    for (logged, flag, expected) in [
        (true, json!(true), true),
        (true, json!(null), false),
        (true, json!("true"), false),
        (true, json!(false), false),
        (false, json!(true), false),
    ] {
        assert!(account(&mut p, &summary(json!({
            "loggedIn":logged, "supported":true,
            "profile":{"isVip":true}, "membership":{"label":"VIP", "isVip":flag}
        }))));
        assert_eq!(p.vip, expected);
    }
}

#[test]
fn public_profile_reset_on_logout_and_no_secret_fields_reflected() {
    let mut p = plugin();
    let state = summary(json!({
        "loggedIn":true,"supported":true,"profile":{"id":"17","nickname":"试听\n用户","avatar":"http://images.example.test/avatar"},
        "membership":{"label":"已订阅"},"description":"模拟资料","updatedAt":17,
        "iconUrl":"file:///C:/demo.png","credentials":{"test":"fixture"},"password":true
    }));
    assert!(account(&mut p, &state));
    assert_eq!(p.nickname, "试听用户");
    assert_eq!(p.avatar, "https://images.example.test/avatar");
    assert_eq!(p.membership, "已订阅");
    assert!(p.icon.is_empty());
    assert_eq!(
        icon(&json!("/api/plugins/test-pack/icon"), "test-pack"),
        "/api/plugins/test-pack/icon"
    );
    assert!(icon(&json!("/api/plugins/other/icon"), "test-pack").is_empty());
    assert_eq!(p.auth_hint(), "账号密码");
    let mut o = Online::default();
    o.plugins.push(p);
    o.invalidate("alpha");
    let p = &o.plugins[0];
    assert!(
        !p.logged_in && p.nickname.is_empty() && p.avatar.is_empty() && p.membership.is_empty()
    );
    assert!(p.owner.is_empty() && p.epoch.is_empty());
}

#[test]
fn disabled_methods_cannot_submit_and_sms_sender_excludes_code() {
    let mut p = plugin();
    let input = crate::signin::Input {
        method: Method::Sms,
        send_sms: true,
        account: "13800000000".into(),
        secret: "not-sent".into(),
        country: "86".into(),
        pending_token: String::new(),
        two_factor_send: None,
    };
    assert!(request(&p, &input).is_err());
    assert!(account(
        &mut p,
        &summary(json!({"loggedIn":false,"supported":true,"sms":true}))
    ));
    let (path, body) = request(&p, &input).unwrap();
    assert_eq!(path, "sms/send");
    assert_eq!(
        serde_json::to_value(body).unwrap(),
        json!({"phone":"13800000000","countryCode":"86"})
    );
}

#[test]
fn login_site_is_external_only_and_requires_the_installed_player_origin() {
    let mut o = Online { ready: true, ..Default::default() };
    let mut p = plugin();
    p.installed = true;
    p.player_origin = Some("https://player.example.test".into());
    let auth = |url: &str| summary(json!({
        "loggedIn":false, "supported":true, "cookie":true, "webLoginUrl":url,
        "webLoginAuthorizeUrl":"https://auth.example.test/grant", "webAuthorizationReady":false
    }));
    for url in ["https://other.test/login","https://player.example.test.evil.test/login",
        "https://player.example.test/a?return=b","https://player.example.test/../bad",
        "https://player.example.test//evil","https://player.example.test/%2f"] {
        assert!(account(&mut p,&auth(url)));
        assert_eq!(p.methods, [Method::Manual]);
    }
    let site = "https://player.example.test/cn/login";
    assert!(account(&mut p,&auth(site)));
    assert_eq!(p.methods,[Method::Manual,Method::Website]);
    assert!(manual_options(&p).hint.contains("请勿复制网站会话"));
    assert_eq!(manual_options(&p).password_warning, "请勿输入账号密码。");
    p.web_hint = "很长的说明。请勿输入 Example 账号密码。".into();
    assert_eq!(manual_options(&p).password_warning, "请勿输入 Example 账号密码。");
    p.web_hint = "请勿输入 example.com/redirect 账号密码。".into();
    assert_eq!(manual_options(&p).password_warning, "请勿输入账号密码。");
    o.plugins.push(p);
    o.login(0,false);
    assert_eq!(o.sign_in.as_ref().unwrap().method, Some(1));
    o.open_login_site(|_| false);
    assert!(o.sign_in.as_ref().unwrap().error.is_some());
    o.open_login_site(|url| url == site);
    assert!(o.sign_in.as_ref().unwrap().site_opened);
    assert!(!o.plugins[0].logged_in && !o.plugins[0].vip);
    o.plugins[0].enabled = false;
    o.open_login_site(|_| panic!("停用后不应打开网页"));
    assert!(o.sign_in.as_ref().unwrap().error.is_some());
    o.cancel_login();
    o.open_login_site(|_| panic!("取消后不应打开网页"));
    assert!(o.sign_in.is_none());
}

#[test]
fn web_login_opens_in_panel_before_launching_and_preserves_manual_fallback() {
    let mut o = Online {
        ready: true,
        ..Default::default()
    };
    let mut p = plugin();
    assert!(account(
        &mut p,
        &summary(json!({
            "loggedIn": false,
            "supported": true,
            "cookie": true,
            "webLoginAuthorizeUrl": "https://auth.example.test/consent",
            "loginButtonLabel": "授权测试平台"
        }))
    ));
    o.plugins.push(p);
    o.login(0, false);
    let view = o.sign_in.as_ref().expect("should open web login card");
    assert_eq!(view.method, Some(0));
    assert!(!view.busy);
    assert_eq!(view.origin().as_deref(), Some("https://auth.example.test"));
    assert_eq!(view.plugin.methods(), &[Method::Web, Method::Manual]);
    assert!(!o.preparing_qr());
}

#[test]
fn password_request_and_reply_handle_email_and_two_factor_challenge() {
    use crate::signin::{
        Input, SubmitOutcome, TwoFactorChallenge, TwoFactorSendRequest, VerificationChannel,
        VerificationTarget,
    };

    let mut p = plugin();
    assert!(account(
        &mut p,
        &summary(json!({"loggedIn": false, "supported": true, "password": true}))
    ));
    let step1 = Input {
        method: Method::Password,
        send_sms: false,
        account: "user@example.test".into(),
        secret: "pw-secret".into(),
        country: "86".into(),
        pending_token: String::new(),
        two_factor_send: None,
    };
    let (route1, body1) = request(&p, &step1).unwrap();
    assert_eq!(route1, "password");
    let v1 = serde_json::to_value(body1).unwrap();
    assert_eq!(v1["email"], "user@example.test");
    assert_eq!(v1["account"], "user@example.test");
    assert_eq!(v1["password"], "pw-secret");
    assert_eq!(v1["preferTwoStep"], true);
    assert!(v1.get("pendingToken").is_none());

    let challenge = interpret_reply(
        "password",
        &json!({
            "ok": false,
            "loggedIn": false,
            "needsTwoFactor": true,
            "pendingToken": "tok-abc",
            "activeChannel": "trusted_device",
            "deliveryState": "sent",
            "resendCooldownSec": 60,
            "verificationChannels": [
                {
                    "id": "trusted_device",
                    "kind": "device_push",
                    "label": "受信任设备推送",
                    "actionLabel": "重新发送至设备",
                    "active": true,
                    "canSend": true
                },
                {
                    "id": "sms",
                    "kind": "sms",
                    "label": "手机短信验证码",
                    "actionLabel": "发送短信验证码",
                    "active": false,
                    "canSend": true,
                    "targets": [
                        { "id": "1", "label": "+86 ••• •••• ••11", "selected": false },
                        { "id": "2", "label": "+86 ••• •••• ••22", "selected": false }
                    ]
                }
            ]
        }),
        false,
    )
    .unwrap();
    assert_eq!(
        challenge,
        SubmitOutcome::TwoFactorRequired(Box::new(TwoFactorChallenge {
            pending_token: "tok-abc".into(),
            message: crate::signin::TWO_FACTOR_DEFAULT_PROMPT.into(),
            is_retry_error: false,
            active_channel: "trusted_device".into(),
            active_target_id: String::new(),
            delivery_state: "sent".into(),
            resend_cooldown_sec: 60,
            code_sent: None,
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
        }))
    );

    // 切换渠道发送请求走 two-factor/send，且永不将发送响应误判为 Done。
    let send_in = Input {
        method: Method::Password,
        send_sms: false,
        account: "user@example.test".into(),
        secret: String::new(),
        country: String::new(),
        pending_token: "tok-abc".into(),
        two_factor_send: Some(TwoFactorSendRequest {
            action: "switch_channel".into(),
            channel: "sms".into(),
            target_id: "2".into(),
        }),
    };
    let (route_send, body_send) = request(&p, &send_in).unwrap();
    assert_eq!(route_send, "two-factor/send");
    let vs = serde_json::to_value(body_send).unwrap();
    assert_eq!(vs["pendingToken"], "tok-abc");
    assert_eq!(vs["channel"], "sms");
    assert_eq!(vs["targetId"], "2");
    assert_eq!(vs["challengeAction"], "switch_channel");
    assert!(interpret_reply("two-factor/send", &json!({"ok": true, "loggedIn": true}), true).is_err());

    let retry = interpret_reply(
        "password",
        &json!({
            "ok": false,
            "loggedIn": false,
            "needsTwoFactor": true,
            "pendingToken": "tok-abc-2",
            "message": "验证码错误，请重试"
        }),
        true,
    )
    .unwrap();
    assert_eq!(
        retry,
        SubmitOutcome::TwoFactorRequired(Box::new(TwoFactorChallenge {
            pending_token: "tok-abc-2".into(),
            message: "验证码错误，请重试".into(),
            is_retry_error: true,
            ..Default::default()
        }))
    );

    let step2 = Input {
        method: Method::Password,
        send_sms: false,
        account: "user@example.test".into(),
        secret: "123456".into(),
        country: "86".into(),
        pending_token: "tok-abc".into(),
        two_factor_send: None,
    };
    let (route2, body2) = request(&p, &step2).unwrap();
    assert_eq!(route2, "password");
    let v2 = serde_json::to_value(body2).unwrap();
    assert_eq!(v2["pendingToken"], "tok-abc");
    assert_eq!(v2["twoFactor"], "123456");
    assert_eq!(v2["code"], "123456");
    assert!(v2.get("password").is_none());

    let expired = interpret_reply(
        "password",
        &json!({
            "ok": false,
            "loggedIn": false,
            "needsTwoFactor": false,
            "code": "login_required",
            "message": "双重认证挑战已失效"
        }),
        true,
    )
    .unwrap_err();
    assert!(expired.reset_two_factor);
    assert_eq!(expired.message, "双重认证挑战已失效");
}

#[test]
fn password_mode_and_native_addon_guard_follow_generic_auth_metadata() {
    use crate::signin::{Input, PasswordAccountMode, NATIVE_ADDON_LOGIN_NOTICE};

    // 1. 声明 sms + password（老国内平台插件，无新字段）保留手机区号模式。
    let mut phone_plugin = plugin();
    assert!(account(
        &mut phone_plugin,
        &summary(json!({"loggedIn": false, "supported": true, "sms": true, "password": true}))
    ));
    assert_eq!(phone_plugin.password_account_mode(), PasswordAccountMode::Phone);
    assert!(manual_options(&phone_plugin).password_mode.shows_country_code());

    // 2. 声明 twoStep + password（无 sms，老插件不改代码）自动识别为邮箱模式，隐藏 +86。
    let mut email_plugin = plugin();
    assert!(account(
        &mut email_plugin,
        &summary(json!({"loggedIn": false, "supported": true, "password": true, "twoStep": true}))
    ));
    assert_eq!(email_plugin.password_account_mode(), PasswordAccountMode::Email);
    assert!(!manual_options(&email_plugin).password_mode.shows_country_code());

    // 3. 显式声明 requiresCountryCode=false / passwordAccountKind=email 或 account 均生效。
    let mut explicit_account = plugin();
    assert!(account(
        &mut explicit_account,
        &summary(json!({
            "loggedIn": false, "supported": true, "password": true,
            "requiresCountryCode": false, "passwordAccountKind": "account"
        }))
    ));
    assert_eq!(explicit_account.password_account_mode(), PasswordAccountMode::Account);

    // 4. 声明 native-addon 且未授权时给出前置提示并拦截提交；篡改告警优先提示重装；授权后放行；显式不依赖原生能力则不误拦。
    email_plugin.has_native_addon = true;
    email_plugin.native_addon_approved = false;
    assert!(email_plugin.password_needs_native_addon_approval());
    assert_eq!(manual_options(&email_plugin).native_addon_notice, NATIVE_ADDON_LOGIN_NOTICE);
    let email_input = Input {
        method: Method::Password,
        send_sms: false,
        account: "listener@example.test".into(),
        secret: "pw-1234".into(),
        country: String::new(),
        pending_token: String::new(),
        two_factor_send: None,
    };
    assert_eq!(request(&email_plugin, &email_input).err(), Some(NATIVE_ADDON_LOGIN_NOTICE));

    email_plugin.native_addon_error = crate::signin::NATIVE_ADDON_TAMPER_NOTICE.into();
    assert_eq!(
        manual_options(&email_plugin).native_addon_notice,
        crate::signin::NATIVE_ADDON_TAMPER_NOTICE
    );
    assert_eq!(
        request(&email_plugin, &email_input).err(),
        Some(crate::signin::NATIVE_ADDON_TAMPER_NOTICE)
    );
    email_plugin.native_addon_error.clear();

    email_plugin.native_addon_approved = true;
    assert!(!email_plugin.password_needs_native_addon_approval());
    assert!(manual_options(&email_plugin).native_addon_notice.is_empty());
    assert!(request(&email_plugin, &email_input).is_ok());

    let mut non_native_pwd = plugin();
    non_native_pwd.has_native_addon = true;
    non_native_pwd.native_addon_approved = false;
    assert!(account(
        &mut non_native_pwd,
        &summary(json!({
            "loggedIn": false, "supported": true, "password": true,
            "passwordRequiresNativeAddon": false
        }))
    ));
    assert!(!non_native_pwd.password_needs_native_addon_approval());
    assert!(request(&non_native_pwd, &email_input).is_ok());
}
