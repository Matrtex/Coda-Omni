// 诊断日志脱敏规则、转义/驼峰 JSON 凭据防护、轮转上限与离线诊断包组装单元测试。
use super::*;

#[test]
fn redaction_strips_cookies_tokens_auth_passwords_and_signed_queries() {
    let raw = concat!(
        "Cookie: MUSIC_U=abc123def456; __csrf=xyz999\n",
        "Authorization: Bearer super_secret_jwt_token\n",
        "X-Coda-Session: 0123456789abcdef\n",
        "proxy=http://alice:hunter2@127.0.0.1:7890/path\n",
        "url=https://cdn.example.test/a.flac?vkey=VKEY999&sign=SIG888&token=TOK777&X-Amz-Signature=AWS666&quality=lossless\n",
        r#"{"password":"mySecretPass","token":"tok_abc","cookie":"MUSIC_U=deadbeef","title":"晴天"}"#,
    );
    let cleaned = redact(raw);

    for leaked in [
        "abc123def456",
        "xyz999",
        "super_secret_jwt_token",
        "0123456789abcdef",
        "alice:hunter2",
        "hunter2",
        "VKEY999",
        "SIG888",
        "TOK777",
        "AWS666",
        "mySecretPass",
        "tok_abc",
        "deadbeef",
    ] {
        assert!(!cleaned.contains(leaked), "脱敏后仍泄露敏感值 {leaked}:\n{cleaned}");
    }
    assert!(cleaned.contains("quality=lossless"), "普通业务参数应保留");
    assert!(cleaned.contains("\"title\":\"晴天\""), "非敏感字段应保留");
    assert!(cleaned.contains("[REDACTED]"));
}

#[test]
fn redaction_covers_camelcase_escaped_double_escaped_json_and_unknown_url_queries() {
    let raw = concat!(
        r#"{"accessToken":"SYN_AT_1","refreshToken":"SYN_RT_2","mediaUserToken":"SYN_MUT_3","csrfToken":"SYN_CSRF_4","qplugCredential":"SYN_QPLUG_5","sessionToken":"SYN_SESS_6","uin":1234567890,"title":"保留标题"}"#,
        "\n",
        r#"{"msg":"{\"accessToken\":\"SYN_ESC_AT\",\"refreshToken\":\"SYN_ESC_RT\",\"musickey\":\"SYN_ESC_MK\",\"p_skey\":\"SYN_ESC_PSKEY\"}"}"#,
        "\n",
        r#"double_escaped="{\\"cookie\\":\\"MUSIC_U=SYN_DBL_MU; qm_keyst=SYN_DBL_QM\\",\\"ptsigx\\":\\"SYN_DBL_PT\\"}"#,
        "\n",
        r#"triple="{\\\"accessToken\\\":\\\"SYN_TRI_AT\\\",\\\"secret\\\":\\\"SYN_TRI_SEC\\\"}"#,
        "\n",
        "url=https://api.example.test/track?foo=SYN_UNKNOWN_FOO&bar=SYN_UNKNOWN_BAR&sig=SYN_SIG_VAL&quality=lossless#frag_secret\n",
        "Set-Cookie: MUSIC_U=SYN_SET_COOKIE; Path=/; HttpOnly\n",
        "inline Bearer SYN_STANDALONE_BEARER and Basic SYN_STANDALONE_BASIC\n",
        "kv skey=SYN_SKEY&p_skey=SYN_PSKEY&ptsigx=SYN_PTSIGX&musickey=SYN_MKEY&uin=99887766"
    );
    let cleaned = redact(raw);

    for leaked in [
        "SYN_AT_1",
        "SYN_RT_2",
        "SYN_MUT_3",
        "SYN_CSRF_4",
        "SYN_QPLUG_5",
        "SYN_SESS_6",
        "1234567890",
        "SYN_ESC_AT",
        "SYN_ESC_RT",
        "SYN_ESC_MK",
        "SYN_ESC_PSKEY",
        "SYN_DBL_MU",
        "SYN_DBL_QM",
        "SYN_DBL_PT",
        "SYN_TRI_AT",
        "SYN_TRI_SEC",
        "SYN_UNKNOWN_FOO",
        "SYN_UNKNOWN_BAR",
        "SYN_SIG_VAL",
        "frag_secret",
        "SYN_SET_COOKIE",
        "SYN_STANDALONE_BEARER",
        "SYN_STANDALONE_BASIC",
        "SYN_SKEY",
        "SYN_PSKEY",
        "SYN_PTSIGX",
        "SYN_MKEY",
        "99887766",
    ] {
        assert!(!cleaned.contains(leaked), "深度脱敏后仍泄露 {leaked}:\n{cleaned}");
    }
    assert!(cleaned.contains("保留标题"));
    assert!(cleaned.contains("quality=lossless"));
}

#[test]
fn redact_json_value_scrubs_nested_serialized_bridge_logs() {
    let mut snapshot = serde_json::json!({
        "logs": [
            {
                "pluginId": "demo",
                "level": "warn",
                "message": r#"{"accessToken":"SYN_NESTED_AT","mediaUserToken":"SYN_NESTED_MUT","url":"https://a.test/x?custom=SYN_NESTED_Q"}"#
            },
            {
                "pluginId": "demo",
                "level": "info",
                "message": "ok status=200",
                "sessionToken": "SYN_OBJ_FIELD"
            }
        ]
    });
    redact_json_value(&mut snapshot);
    let text = serde_json::to_string_pretty(&snapshot).unwrap();
    for leaked in [
        "SYN_NESTED_AT",
        "SYN_NESTED_MUT",
        "SYN_NESTED_Q",
        "SYN_OBJ_FIELD",
    ] {
        assert!(!text.contains(leaked), "JSON 结构脱敏仍泄露 {leaked}:\n{text}");
    }
    assert!(text.contains("ok status=200"));
    assert!(text.contains("\"pluginId\": \"demo\""));
}

#[test]
fn diagnostics_bundle_contains_sections_and_zero_secrets() {
    let base = std::env::temp_dir().join(format!("coda-diag-test-{}", std::process::id()));
    let _ = fs::remove_dir_all(&base);
    let logs = base.join("logs");
    fs::create_dir_all(&logs).unwrap();

    fs::write(
        logs.join("runtime.log"),
        "2026-12-26T00:00:00Z [WARN] [playback] failed url=https://a.test/x?sign=SECRET1&token=SECRET2&mystery=SECRET_MYSTERY\n",
    )
    .unwrap();
    fs::write(
        logs.join("crash.log"),
        "2026-12-26T00:01:00Z [PANIC] Cookie: MUSIC_U=SUPERSECRET\n",
    )
    .unwrap();
    let legacy_wd = base.join("hang-watchdog.log");
    fs::write(&legacy_wd, "2026-12-26T00:02:00Z pid=1 HANG stall_ms=3200\n").unwrap();

    let bridge_snapshot = concat!(
        r#"{"logs":[{"msg":"Authorization: Bearer BRIDGE_SECRET","ok":true},"#,
        r#"{"msg":"{\"accessToken\":\"BRIDGE_ESC_AT\",\"qplugCredential\":\"BRIDGE_QPLUG\"}"}]}"#
    );
    let bundle = build_diagnostics_bundle(
        "App: Coda-Omni v0.1.0\nGPU: TestAdapter",
        &logs,
        Some(&legacy_wd),
        Some(bridge_snapshot),
    );
    assert!(bundle.contains("[Environment]"));
    assert!(bundle.contains("[Runtime Log]"));
    assert!(bundle.contains("[Crash Log]"));
    assert!(bundle.contains("[Hang Watchdog Log]"));
    assert!(bundle.contains("[Bridge Logs Snapshot]"));
    assert!(bundle.contains("HANG stall_ms=3200"));
    for secret in [
        "SECRET1",
        "SECRET2",
        "SECRET_MYSTERY",
        "SUPERSECRET",
        "BRIDGE_SECRET",
        "BRIDGE_ESC_AT",
        "BRIDGE_QPLUG",
    ] {
        assert!(!bundle.contains(secret), "诊断包泄露秘密 {secret}");
    }
    let _ = fs::remove_dir_all(&base);
}

#[test]
fn runtime_log_rotation_moves_oversized_file_to_backup() {
    let dir = std::env::temp_dir().join(format!("coda-rot-test-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let log = dir.join("runtime.log");
    fs::write(&log, vec![b'a'; 128]).unwrap();
    append_line(&log, 64, "fresh-line");
    assert!(dir.join("runtime.log.1").is_file());
    assert_eq!(fs::read_to_string(&log).unwrap().trim(), "fresh-line");
    let _ = fs::remove_dir_all(&dir);
}
