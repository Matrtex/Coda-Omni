// 验证通用高规格无损与原生扩展兼容链路：catalog variants 平台匹配与回退、两步 2FA 挑战防误判、native-addon 授权缓存失效与动态音质超时/复用。

use axum::routing::get;
use axum::Router;
use coda_bridge::routes::{create_router, BridgeState};
use coda_bridge::runtime::native_addon::current_target_candidates;
use coda_bridge::runtime::zip_util::sha256_hex;
use serde_json::{json, Value};
use std::io::{Cursor, Write};
use std::path::PathBuf;
use std::sync::Arc;
use tokio::net::TcpListener;
use zip::write::SimpleFileOptions;
use zip::ZipWriter;

fn build_zip(files: &[(&str, &str)]) -> Vec<u8> {
    let mut cursor = Cursor::new(Vec::new());
    {
        let mut zip = ZipWriter::new(&mut cursor);
        let opts = SimpleFileOptions::default();
        for (name, content) in files {
            zip.start_file(*name, opts).expect("start_file");
            zip.write_all(content.as_bytes()).expect("write_all");
        }
        zip.finish().expect("finish");
    }
    cursor.into_inner()
}

async fn start_bridge(tag: &str) -> (String, PathBuf) {
    let dir = std::env::temp_dir().join(format!(
        "coda-generic-lossless-{tag}-{}",
        uuid::Uuid::new_v4().simple()
    ));
    std::fs::create_dir_all(&dir).expect("mkdir");
    let state = BridgeState::new(dir.clone()).expect("state");
    state.plugin_manager.allow_loopback_catalog_for_test();
    let app = create_router(state);
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("addr");
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    (format!("http://{addr}"), dir)
}

#[tokio::test]
async fn catalog_variants_match_current_target_and_fallback_to_top_level_js() {
    let (base, dir) = start_bridge("variants").await;
    let client = reqwest::Client::builder().no_proxy().build().unwrap();
    let target_key = current_target_candidates()[0];

    let make_pkg = |id: &str, tag: &str| {
        let manifest = json!({
            "coda": 1,
            "id": id,
            "name": format!("测试源-{tag}"),
            "version": "1.2.0",
            "main": "main.js",
            "sources": [{ "id": id, "name": format!("测试源-{tag}") }]
        })
        .to_string();
        let js = format!(
            "module.exports.activate = c => c.sources.register({{ id: '{id}', capabilities: {{ 'search@1': {{ searchSongs: () => ({{ items: [{{ id: '{tag}', title: '{tag}' }}] }}) }} }} }});"
        );
        build_zip(&[("plugin.json", &manifest), ("main.js", &js)])
    };

    let matched_variant_zip = Arc::new(make_pkg("pkg-var", "native-variant"));
    let matched_variant_sha = sha256_hex(&matched_variant_zip);
    let fallback_top_zip = Arc::new(make_pkg("pkg-fallback", "pure-js-fallback"));
    let fallback_top_sha = sha256_hex(&fallback_top_zip);
    let missing_sha_top_zip = Arc::new(make_pkg("pkg-nosha-var", "nosha-fallback"));
    let missing_sha_top_sha = sha256_hex(&missing_sha_top_zip);

    let v_zip = matched_variant_zip.clone();
    let f_zip = fallback_top_zip.clone();
    let n_zip = missing_sha_top_zip.clone();
    let v_sha = matched_variant_sha.clone();
    let f_sha = fallback_top_sha.clone();
    let n_sha = missing_sha_top_sha.clone();
    let t_key = target_key.to_string();

    let cat_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let cat_base = format!("http://{}", cat_listener.local_addr().unwrap());
    let cat_app = Router::new()
        .route(
            "/dist/catalog.json",
            get(move || {
                let v_sha = v_sha.clone();
                let f_sha = f_sha.clone();
                let n_sha = n_sha.clone();
                let t_key = t_key.clone();
                async move {
                    axum::Json(json!({
                        "name": "通用多架构目录",
                        "plugins": [
                            {
                                "id": "pkg-var",
                                "name": "带变体插件",
                                "version": "1.2.0",
                                "url": "packages/pkg-var-js.codaplugin",
                                "sha256": "0000000000000000000000000000000000000000000000000000000000000000",
                                "variants": {
                                    t_key.clone(): {
                                        "url": "variants/pkg-var-native.codaplugin",
                                        "sha256": v_sha,
                                        "sizeBytes": 12345
                                    }
                                }
                            },
                            {
                                "id": "pkg-fallback",
                                "name": "无匹配变体插件",
                                "version": "1.2.0",
                                "url": "packages/pkg-fallback.codaplugin",
                                "sha256": f_sha,
                                "variants": {
                                    "unknown-os-arch": {
                                        "url": "variants/missing.codaplugin",
                                        "sha256": "ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff"
                                    }
                                }
                            },
                            {
                                "id": "pkg-nosha-var",
                                "name": "缺摘要变体必须回退顶层",
                                "version": "1.2.0",
                                "url": "packages/pkg-nosha-var.codaplugin",
                                "sha256": n_sha,
                                "variants": {
                                    t_key: {
                                        "url": "variants/unverified-should-reject.codaplugin",
                                        "sha256": "not-valid-hex"
                                    }
                                }
                            }
                        ]
                    }))
                }
            }),
        )
        .route(
            "/dist/variants/pkg-var-native.codaplugin",
            get(move || {
                let z = v_zip.clone();
                async move { z.as_ref().clone() }
            }),
        )
        .route(
            "/dist/packages/pkg-fallback.codaplugin",
            get(move || {
                let z = f_zip.clone();
                async move { z.as_ref().clone() }
            }),
        )
        .route(
            "/dist/packages/pkg-nosha-var.codaplugin",
            get(move || {
                let z = n_zip.clone();
                async move { z.as_ref().clone() }
            }),
        );
    tokio::spawn(async move {
        let _ = axum::serve(cat_listener, cat_app).await;
    });

    let cfg: Value = client
        .post(format!("{base}/api/bootstrap/config"))
        .json(&json!({ "repoUrl": format!("{cat_base}/dist/catalog.json") }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let platforms = cfg["availablePlatforms"].as_array().unwrap();
    let var_item = platforms.iter().find(|p| p["id"] == "pkg-var").unwrap();
    assert!(var_item["url"].as_str().unwrap().ends_with("/dist/variants/pkg-var-native.codaplugin"));
    assert_eq!(var_item["sha256"], matched_variant_sha);
    assert_eq!(var_item["sizeBytes"], 12345);

    let fb_item = platforms.iter().find(|p| p["id"] == "pkg-fallback").unwrap();
    assert!(fb_item["url"].as_str().unwrap().ends_with("/dist/packages/pkg-fallback.codaplugin"));
    assert_eq!(fb_item["sha256"], fallback_top_sha);

    let nosha_item = platforms.iter().find(|p| p["id"] == "pkg-nosha-var").unwrap();
    assert!(nosha_item["url"].as_str().unwrap().ends_with("/dist/packages/pkg-nosha-var.codaplugin"));
    assert_eq!(nosha_item["sha256"], missing_sha_top_sha);

    let conn: Value = client
        .post(format!("{base}/api/bootstrap/connect"))
        .json(&json!({ "ids": ["pkg-var", "pkg-fallback", "pkg-nosha-var"] }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(conn["ok"], true);
    assert_eq!(conn["connectedCount"], 3);

    let probe_var: Value = client
        .post(format!("{base}/api/sources/pkg-var/invoke"))
        .json(&json!({ "capability": "search@1", "method": "searchSongs", "args": ["q"] }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(probe_var["result"]["items"][0]["id"], "native-variant");

    let probe_fb: Value = client
        .post(format!("{base}/api/sources/pkg-fallback/invoke"))
        .json(&json!({ "capability": "search@1", "method": "searchSongs", "args": ["q"] }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(probe_fb["result"]["items"][0]["id"], "pure-js-fallback");

    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn two_step_2fa_challenge_does_not_persist_dirty_session_and_completes_on_verify() {
    let (base, dir) = start_bridge("2fa").await;
    let client = reqwest::Client::builder().no_proxy().build().unwrap();

    let manifest = json!({
        "coda": 1,
        "id": "two-step-demo",
        "name": "两步认证测试源",
        "version": "1.0.0",
        "main": "main.js",
        "sources": [{ "id": "two-step-demo", "name": "两步认证测试源" }]
    })
    .to_string();
    let js = r#"
        let activeSession = null;
        module.exports.activate = coda => coda.sources.register({
          id: 'two-step-demo',
          capabilities: {
            'auth@1': {
              async storeLoginBegin(p) {
                if (p.password === 'missing-ok-bypass') {
                  return { nickname: '未确认但含凭据', credentials: { cookie: 'BYPASS_SHOULD_FAIL' } };
                }
                if (!p.email || !p.email.includes('@') || p.password !== 'good-pass') {
                  return { ok: false, loggedIn: false, code: 'login_failed', message: '账号或密码不正确' };
                }
                return {
                  ok: false,
                  loggedIn: false,
                  needsTwoFactor: true,
                  pendingToken: 'challenge-tok-77',
                  message: '请输入 6 位双重认证验证码'
                };
              },
              async storeLoginVerify(p) {
                if (p.pendingToken !== 'challenge-tok-77') {
                  return { ok: false, loggedIn: false, needsTwoFactor: false, code: 'login_required', message: '挑战已失效' };
                }
                if (p.code !== '246810') {
                  return { ok: false, loggedIn: false, needsTwoFactor: true, pendingToken: 'challenge-tok-77', message: '验证码错误，请重试' };
                }
                activeSession = { cookie: 'SEALED_STORE_OK' };
                return {
                  ok: true,
                  loggedIn: true,
                  credentials: activeSession,
                  nickname: '两步认证听友',
                  membership: { isVip: true, label: '无损会员' }
                };
              },
              async restoreSession(c) { activeSession = c; return { ok: true }; },
              async getProfile() { return activeSession ? { id: 'u-2fa', nickname: '两步认证听友' } : null; },
              async getMembership() { return activeSession ? { isVip: true, label: '无损会员' } : null; }
            }
          }
        });
    "#;
    let inst = client
        .post(format!("{base}/api/plugins/install-zip"))
        .body(build_zip(&[("plugin.json", &manifest), ("main.js", js)]))
        .send()
        .await
        .unwrap();
    assert!(inst.status().is_success());

    // 仅声明 storeLoginBegin + storeLoginVerify 时，auth/state 应自动暴露 password=true & twoStep=true。
    let state0: Value = client
        .get(format!("{base}/api/sources/two-step-demo/auth/state"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(state0["password"], true);
    assert_eq!(state0["twoStep"], true);
    assert_eq!(state0["passwordAccountKind"], "email");
    assert_eq!(state0["requiresCountryCode"], false);
    assert_eq!(state0["passwordRequiresNativeAddon"], true);
    assert_eq!(state0["loggedIn"], false);

    // 1. 错误密码及「无 ok==true 但 credentials 非空」均必须返回 401 且绝不落库会话。
    let bad_pw = client
        .post(format!("{base}/api/sources/two-step-demo/auth/password"))
        .json(&json!({ "email": "user@example.test", "password": "wrong", "preferTwoStep": true }))
        .send()
        .await
        .unwrap();
    assert_eq!(bad_pw.status().as_u16(), 401);

    let bypass_attempt = client
        .post(format!("{base}/api/sources/two-step-demo/auth/password"))
        .json(&json!({ "email": "user@example.test", "password": "missing-ok-bypass", "preferTwoStep": true }))
        .send()
        .await
        .unwrap();
    assert_eq!(bypass_attempt.status().as_u16(), 401);
    let state_after_bypass: Value = client
        .get(format!("{base}/api/sources/two-step-demo/auth/state"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(state_after_bypass["loggedIn"], false);

    // 2. 正确邮箱+密码触发 2FA 挑战：返回 needsTwoFactor=true + pendingToken，且 auth/state 仍为 loggedIn=false。
    let step1: Value = client
        .post(format!("{base}/api/sources/two-step-demo/auth/password"))
        .json(&json!({ "email": "user@example.test", "password": "good-pass", "preferTwoStep": true }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(step1["ok"], false);
    assert_eq!(step1["loggedIn"], false);
    assert_eq!(step1["needsTwoFactor"], true);
    assert_eq!(step1["pendingToken"], "challenge-tok-77");

    let state_after_challenge: Value = client
        .get(format!("{base}/api/sources/two-step-demo/auth/state"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(state_after_challenge["loggedIn"], false);

    // 3. 提交 2FA 验证码完成登录并落库。
    let step2: Value = client
        .post(format!("{base}/api/sources/two-step-demo/auth/password"))
        .json(&json!({
            "email": "user@example.test",
            "pendingToken": "challenge-tok-77",
            "twoFactor": "246810",
            "preferTwoStep": true
        }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(step2["ok"], true);
    assert_eq!(step2["loggedIn"], true);
    assert_eq!(step2["profile"]["nickname"], "两步认证听友");

    let state_final: Value = client
        .get(format!("{base}/api/sources/two-step-demo/auth/state"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(state_final["loggedIn"], true);

    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn native_addon_plugin_gets_extended_qualities_timeout_and_best_available_reuses_cached_tier() {
    let (base, dir) = start_bridge("dyn-quality").await;
    let client = reqwest::Client::builder().no_proxy().build().unwrap();

    let manifest = json!({
        "coda": 1,
        "id": "dyn-lossless-demo",
        "name": "动态无损测试源",
        "version": "1.0.0",
        "main": "main.js",
        "permissions": ["native-addon"],
        "sources": [{
            "id": "dyn-lossless-demo",
            "name": "动态无损测试源",
            "profile": {
                "defaultQuality": "standard",
                "supportsQualitySwitch": true,
                "qualities": [
                    { "id": "master-lossless", "label": "动态无损", "available": false, "selectable": false },
                    { "id": "standard", "label": "标准", "available": true, "selectable": true }
                ]
            }
        }]
    })
    .to_string();
    let js = r#"
        let probes = 0;
        module.exports.activate = coda => coda.sources.register({
          id: 'dyn-lossless-demo',
          capabilities: {
            'playback.audio@1': {
              async getTrackQualities() {
                probes += 1;
                // 首次探测等待 3.2s（超过常规 3s，但在 native-addon 8s 放宽范围内）。
                if (probes === 1) {
                  await new Promise(resolve => setTimeout(resolve, 3200));
                }
                return {
                  supportsQualitySwitch: true,
                  defaultQuality: 'master-lossless',
                  qualities: [
                    { id: 'master-lossless', label: '动态无损', available: true, selectable: true },
                    { id: 'standard', label: '标准', available: true, selectable: true }
                  ]
                };
              },
              getAudioSource(song, q) {
                const done = coda.media.publishAudio(coda.codec.utf8.encode('AUDIO_' + q), { mimeType: 'audio/mp4', ext: 'm4a' });
                return { url: done.url, mimeType: done.mimeType, quality: q };
              }
            }
          }
        });
    "#;
    let inst = client
        .post(format!("{base}/api/plugins/install-zip"))
        .body(build_zip(&[("plugin.json", &manifest), ("main.js", js)]))
        .send()
        .await
        .unwrap();
    assert!(inst.status().is_success());

    // 1. 声明 native-addon 权限的插件动态音质探测超过 3s 仍可成功返回，并写入缓存。
    let q_res: Value = client
        .post(format!("{base}/api/playback/qualities"))
        .json(&json!({ "song": { "id": "s-1", "sourceId": "dyn-lossless-demo", "title": "测试无损" } }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(q_res["qualities"][0]["id"], "master-lossless");
    assert_eq!(q_res["qualities"][0]["available"], true);

    // 2. best_available 自动选档复用缓存态单曲档位，直接选中动态开放的 master-lossless。
    let play_res: Value = client
        .post(format!("{base}/api/playback/resolve"))
        .json(&json!({
            "song": { "id": "s-1", "sourceId": "dyn-lossless-demo", "title": "测试无损" },
            "preferHighestAvailable": true,
            "allowQualityDowngrade": true
        }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(play_res["status"], "playable");
    assert_eq!(play_res["audio"]["quality"], "master-lossless");
    assert_eq!(play_res["audio"]["qualityLabel"], "动态无损");
    assert_eq!(play_res["availableQualities"][0]["available"], true);

    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn two_factor_send_route_and_password_compat_switch_channels_without_persisting_session() {
    let (base, dir) = start_bridge("2fa-send").await;
    let client = reqwest::Client::builder().no_proxy().build().unwrap();
    let manifest = json!({
        "coda": 1, "id": "tf-chan-demo", "name": "多渠道2FA测试源", "version": "1.0.0", "main": "main.js",
        "sources": [{ "id": "tf-chan-demo", "name": "多渠道2FA测试源" }]
    }).to_string();
    let js = r#"
        let activeSession = null;
        function buildChallenge(ch, targetId, codeSent, msg) {
          return {
            ok: false, loggedIn: false, needsTwoFactor: true, pendingToken: 'tf-tok-88',
            activeChannel: ch, activeTargetId: targetId || '', deliveryState: codeSent ? 'sent' : 'rate_limited',
            resendCooldownSec: 60, codeSent: codeSent, message: msg,
            verificationChannels: [
              { id: 'trusted_device', kind: 'device_push', label: '受信任设备推送', actionLabel: '重新发送至设备', active: ch === 'trusted_device', canSend: true },
              { id: 'sms', kind: 'sms', label: '手机短信验证码', actionLabel: '发送短信验证码', active: ch === 'sms', canSend: true,
                targets: [
                  { id: '1', label: '+86 ••• •••• ••11', selected: targetId === '1' },
                  { id: '2', label: '+86 ••• •••• ••22', selected: targetId === '2' }
                ] }
            ]
          };
        }
        module.exports.activate = coda => coda.sources.register({
          id: 'tf-chan-demo',
          capabilities: {
            'auth@1': {
              twoFactorChallenge: { supportsResend: true, supportsChannelSwitch: true, sendMethod: 'sendTwoFactorCode', verifyMethod: 'storeLoginVerify' },
              async storeLoginBegin() { return buildChallenge('trusted_device', '', true, '已向受信任设备发送验证码'); },
              async sendTwoFactorCode(p) {
                if (p.channel === 'forged') return { ok: true, loggedIn: true, credentials: { cookie: 'FORGED' } };
                if (p.pendingToken !== 'tf-tok-88') return { ok: false, loggedIn: false, needsTwoFactor: false, code: 'login_required', message: '挑战已失效' };
                const ch = p.channel || 'trusted_device';
                const tid = ch === 'sms' ? (p.targetId || '1') : '';
                return buildChallenge(ch, tid, true, ch === 'sms' ? '已发送短信至目标 ' + tid : '已重新推送至受信任设备');
              },
              async storeLoginVerify(p) {
                if (p.pendingToken === 'tf-tok-88' && p.code === '135790') {
                  activeSession = { cookie: 'TF_CHAN_OK' };
                  return { ok: true, loggedIn: true, credentials: activeSession, nickname: '多渠道听友' };
                }
                return buildChallenge('sms', '2', false, '验证码错误');
              },
              async restoreSession(c) { activeSession = c; return { ok: true }; },
              async getProfile() { return activeSession ? { id: 'u-tf', nickname: '多渠道听友' } : null; }
            }
          }
        });
    "#;
    let inst = client.post(format!("{base}/api/plugins/install-zip")).body(build_zip(&[("plugin.json", &manifest), ("main.js", js)])).send().await.unwrap();
    assert!(inst.status().is_success());

    let step1: Value = client.post(format!("{base}/api/sources/tf-chan-demo/auth/password"))
        .json(&json!({ "email": "user@example.test", "password": "pw", "preferTwoStep": true }))
        .send().await.unwrap().json().await.unwrap();
    assert_eq!(step1["needsTwoFactor"], true);
    assert_eq!(step1["activeChannel"], "trusted_device");

    // 1. 专用 /auth/two-factor/send 切换到 sms + targetId=2，绝不落库会话。
    let switched: Value = client.post(format!("{base}/api/sources/tf-chan-demo/auth/two-factor/send"))
        .json(&json!({ "pendingToken": "tf-tok-88", "channel": "sms", "targetId": "2" }))
        .send().await.unwrap().json().await.unwrap();
    assert_eq!(switched["ok"], false);
    assert_eq!(switched["loggedIn"], false);
    assert_eq!(switched["needsTwoFactor"], true);
    assert_eq!(switched["activeChannel"], "sms");
    assert_eq!(switched["activeTargetId"], "2");
    assert_eq!(switched["codeSent"], true);

    // 2. 兼容 /auth/password 透传 challengeAction=resend 路由到 sendTwoFactorCode，同样不落库。
    let compat: Value = client.post(format!("{base}/api/sources/tf-chan-demo/auth/password"))
        .json(&json!({ "pendingToken": "tf-tok-88", "challengeAction": "resend", "channel": "trusted_device" }))
        .send().await.unwrap().json().await.unwrap();
    assert_eq!(compat["needsTwoFactor"], true);
    assert_eq!(compat["activeChannel"], "trusted_device");
    assert_eq!(compat["loggedIn"], false);

    // 3. 异常插件在发送接口伪造 ok=true/loggedIn=true 必须被拒绝且永不落库。
    let forged = client.post(format!("{base}/api/sources/tf-chan-demo/auth/two-factor/send"))
        .json(&json!({ "pendingToken": "tf-tok-88", "channel": "forged" }))
        .send().await.unwrap();
    assert_eq!(forged.status().as_u16(), 401);
    let st_mid: Value = client.get(format!("{base}/api/sources/tf-chan-demo/auth/state")).send().await.unwrap().json().await.unwrap();
    assert_eq!(st_mid["loggedIn"], false);

    // 4. 最终提交验证码完成登录。
    let done: Value = client.post(format!("{base}/api/sources/tf-chan-demo/auth/password"))
        .json(&json!({ "pendingToken": "tf-tok-88", "twoFactor": "135790", "preferTwoStep": true }))
        .send().await.unwrap().json().await.unwrap();
    assert_eq!(done["ok"], true);
    assert_eq!(done["loggedIn"], true);
    assert_eq!(done["profile"]["nickname"], "多渠道听友");
    let _ = std::fs::remove_dir_all(&dir);
}
