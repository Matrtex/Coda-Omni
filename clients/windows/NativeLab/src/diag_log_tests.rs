// 诊断日志脱敏规则、轮转上限与离线诊断包组装单元测试。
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
fn diagnostics_bundle_contains_sections_and_zero_secrets() {
    let base = std::env::temp_dir().join(format!("coda-diag-test-{}", std::process::id()));
    let _ = fs::remove_dir_all(&base);
    let logs = base.join("logs");
    fs::create_dir_all(&logs).unwrap();

    fs::write(
        logs.join("runtime.log"),
        "2026-12-26T00:00:00Z [WARN] [playback] failed url=https://a.test/x?sign=SECRET1&token=SECRET2\n",
    )
    .unwrap();
    fs::write(
        logs.join("crash.log"),
        "2026-12-26T00:01:00Z [PANIC] Cookie: MUSIC_U=SUPERSECRET\n",
    )
    .unwrap();
    let legacy_wd = base.join("hang-watchdog.log");
    fs::write(&legacy_wd, "2026-12-26T00:02:00Z pid=1 HANG stall_ms=3200\n").unwrap();

    let bridge_snapshot = r#"{"logs":[{"msg":"Authorization: Bearer BRIDGE_SECRET","ok":true}]}"#;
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
    for secret in ["SECRET1", "SECRET2", "SUPERSECRET", "BRIDGE_SECRET"] {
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
