// 插件版本比对、强制更新悬浮条自动收起与友好文案映射单测。
use super::*;

fn pkg(id: &str, package: &str, version: &str) -> Plugin {
    Plugin {
        id: id.into(),
        package: package.into(),
        name: id.into(),
        version: version.into(),
        installed: true,
        enabled: true,
        ..Default::default()
    }
}

#[test]
fn compares_semver_and_deduplicates_multi_source_updates() {
    assert!(is_newer_version("1.2.0", "1.1.9"));
    assert!(is_newer_version("v0.2.0", "0.1.99"));
    assert!(!is_newer_version("1.1.0", "1.2.0"));
    assert!(!is_newer_version("1.2.0", "1.2"));

    let mut plugins = vec![
        pkg("src-a", "pack-one", "1.0.0"),
        pkg("src-b", "pack-one", "1.0.0"),
        // 音源 ID 与另一目录包 ID 同名，绝不可误匹配。
        pkg("pack-other", "unrelated-pack", "0.1.0"),
    ];
    let mut catalog = vec![
        Plugin {
            id: "pack-one".into(),
            name: "扩展包".into(),
            version: "1.1.0".into(),
            update: true,
            ..Default::default()
        },
        Plugin {
            id: "pack-other".into(),
            name: "同名其他包".into(),
            version: "2.0.0".into(),
            update: true,
            ..Default::default()
        },
    ];
    let (count, details) = reconcile_catalog_updates(&mut catalog, &mut plugins, false);
    assert_eq!(count, 1);
    assert_eq!(details, "扩展包  1.0.0 → 1.1.0");
    assert!(catalog[0].installed && catalog[0].update);
    assert_eq!(catalog[0].installed_version, "1.0.0");
    assert!(!catalog[1].installed && !catalog[1].update);
    assert!(plugins[0].update && plugins[0].latest_version == "1.1.0");
    assert!(plugins[1].update && plugins[1].latest_version == "1.1.0");
    assert!(!plugins[2].update);

    // 缓存目录不发出更新提醒角标。
    let (stale_count, stale_details) =
        reconcile_catalog_updates(&mut catalog, &mut plugins, true);
    assert_eq!(stale_count, 0);
    assert!(stale_details.is_empty());
    assert!(!plugins[0].update);
}

#[test]
fn background_check_pauses_when_hidden_and_respects_interval() {
    let mut o = Online::default();
    assert!(!o.check_updates_if_due(true));
    o.ready = true;
    assert!(!o.check_updates_if_due(false));
    o.updates.next_check = Some(Instant::now() + CHECK_INTERVAL);
    assert!(!o.check_updates_if_due(true));
    assert_eq!(o.update_badge(), "");
    o.updates.count = 120;
    assert_eq!(o.update_badge(), "插件更新 99+");

    // 后台自动刷新目录静默更新，不弹出「插件目录已更新」提示；仅手动刷新/配置时写入状态。
    let root = serde_json::json!({
        "repoUrl": "https://repo.example.test/catalog.json",
        "availablePlatforms": []
    });
    o.status.clear();
    assert!(o.apply_hub(&root, true));
    assert!(o.status.is_empty());
    assert!(o.apply_hub(&root, false));
    assert_eq!(o.status, "插件目录已更新");
    assert!(o.take_update_notice().is_none());
}

#[test]
fn manual_update_check_emits_explicit_toast_and_status_while_background_stays_silent() {
    let mut o = Online {
        plugins: vec![
            pkg("netease", "netease", "1.0.5"),
            pkg("qq", "qqmusic", "1.1.8"),
        ],
        ..Default::default()
    };

    // 1. 后台自动巡检发现 0 更新：保持完全静默（不改状态、不弹 Toast）
    let up_to_date = serde_json::json!({
        "repoUrl": "https://repo.example.test/catalog.json",
        "availablePlatforms": [
            { "id": "netease", "name": "网易云音乐", "version": "1.0.5", "url": "https://repo.example.test/ne.codaplugin" },
            { "id": "qqmusic", "name": "QQ 音乐", "version": "1.1.8", "url": "https://repo.example.test/qq.codaplugin" }
        ]
    });
    o.status.clear();
    assert!(o.apply_hub(&up_to_date, true));
    assert!(o.status.is_empty());
    assert!(o.take_update_notice().is_none());

    // 2. 手动点击「检查更新」且 0 更新：明确提示「当前已是最新版本」
    o.finish_manual_update_check(&up_to_date);
    assert_eq!(o.update_count(), 0);
    assert_eq!(o.status, "当前已是最新版本");
    assert_eq!(o.take_update_notice().as_deref(), Some("当前已是最新版本"));
    assert!(o.take_update_notice().is_none());

    // 3. 手动点击「检查更新」且发现 2 个更新：明确提示「发现 2 个插件更新」
    let two_updates = serde_json::json!({
        "repoUrl": "https://repo.example.test/catalog.json",
        "availablePlatforms": [
            { "id": "netease", "name": "网易云音乐", "version": "1.0.6", "url": "https://repo.example.test/ne.codaplugin" },
            { "id": "qqmusic", "name": "QQ 音乐", "version": "1.2.0", "url": "https://repo.example.test/qq.codaplugin" }
        ]
    });
    o.finish_manual_update_check(&two_updates);
    assert_eq!(o.update_count(), 2);
    assert_eq!(o.status, "发现 2 个插件更新");
    assert_eq!(o.take_update_notice().as_deref(), Some("发现 2 个插件更新"));

    // 4. 后台再次静默巡检发现更新：仅更新角标计数，绝不触发 Toast
    o.status.clear();
    assert!(o.apply_hub(&two_updates, true));
    assert_eq!(o.update_count(), 2);
    assert!(o.status.is_empty());
    assert!(o.take_update_notice().is_none());
}

#[test]
fn local_dev_repo_ssrf_failure_shows_actionable_reset_guidance() {
    let mut o = Online::default();
    let blocked = serde_json::json!({
        "configured": true,
        "stale": false,
        "discoveryMode": "custom",
        "repoUrl": "http://127.0.0.1:47900/catalog.json",
        "availablePlatforms": [],
        "errorCode": "local_repo_blocked",
        "error": "当前插件源指向本地或内网地址并被安全规则拦截，请在高级选项留空重置为默认社区源"
    });
    o.finish_manual_update_check(&blocked);
    assert_eq!(o.hub, "http://127.0.0.1:47900/catalog.json");
    assert!(o.status.contains("本地地址并被拦截"));
    assert!(o.status.contains("高级选项留空重置"));
    assert_eq!(o.take_update_notice().as_deref(), Some(o.status.as_str()));

    let legacy_local = serde_json::json!({
        "repoUrl": "http://localhost:47900/catalog.json",
        "availablePlatforms": [],
        "error": "拉取插件源失败"
    });
    assert!(hub_failure_message(&legacy_local, true).contains("本地地址并被拦截"));
    assert!(is_local_or_private_repo_url("http://192.168.1.10:8080/catalog.json"));
    assert!(!is_local_or_private_repo_url("https://cdn.jsdelivr.net/gh/demo/pack@main/dist/catalog.json"));

    let custom_err = serde_json::json!({
        "repoUrl": "https://hub.example.test/catalog.json",
        "availablePlatforms": [],
        "errorCode": "custom_repo_failed",
        "error": "拉取插件源失败: timeout"
    });
    assert!(hub_failure_message(&custom_err, true).contains("自定义插件源不可达"));
    let generic_err = serde_json::json!({
        "availablePlatforms": [],
        "error": "社区扩展自动发现网络不可达"
    });
    assert_eq!(
        hub_failure_message(&generic_err, true),
        "检查更新失败，已保留已有列表"
    );
}

#[test]
fn force_update_status_exposes_updating_failed_and_clears_on_recovery() {
    let mut o = Online::default();
    o.apply_force_update_status(&json!({ "state": "updating", "blocking": true, "revision": 1, "message": "正在更新必要插件…" }));
    assert_eq!(o.force_update_banner(), Some(("正在更新必要插件…", false)));
    assert_eq!(o.update_badge(), "更新插件…");
    o.apply_force_update_status(&json!({ "state": "failed", "blocking": true, "revision": 2, "failedCount": 1, "message": "插件更新失败，请重试" }));
    assert_eq!(o.force_update_banner(), Some(("插件更新失败，请重试", true)));
    assert_eq!(o.update_badge(), "更新失败");
    assert_eq!(o.take_update_notice().as_deref(), Some("插件更新失败，请重试"));
    o.apply_force_update_status(&json!({ "state": "up_to_date", "blocking": false, "revision": 3, "updatedIds": ["demo"], "message": "已自动更新 1 个插件" }));
    assert_eq!(o.force_update_banner(), None);
    assert_eq!(o.take_update_notice().as_deref(), Some("已自动更新 1 个插件"));
}

#[test]
fn failed_banner_maps_raw_network_error_and_auto_dismisses_and_resets_badge() {
    assert_eq!(
        friendly_update_error_message(
            "插件更新失败（Apple Music）：下载插件失败: error sending request for url (https://github.com/CICDGO/audio-plugin-pack/releases/download/v1.4.9/itunes-windows-x86_64.codaplugin)"
        ),
        "插件更新失败（Apple Music）：网络连接超时或受阻，请检查网络或代理后重试"
    );
    assert_eq!(
        friendly_update_error_message(
            "下载插件失败: error sending request for url (https://github.com/foo)"
        ),
        "下载插件失败：网络连接超时或受阻，请检查网络或代理后重试"
    );

    let mut o = Online::default();
    o.apply_force_update_status(&json!({
        "state": "failed",
        "blocking": true,
        "revision": 10,
        "failedCount": 1,
        "message": "插件更新失败（Apple Music）：下载插件失败: error sending request for url (https://github.com/foo)"
    }));
    let (msg, failed) = o.force_update_banner().expect("banner should appear");
    assert!(failed);
    assert!(!msg.contains("error sending request"));
    assert!(msg.contains("网络连接超时或受阻"));
    assert_eq!(o.update_badge(), "更新失败");
    assert!(o.force_update_banner_remaining().is_some());

    // 到达 6 秒展示期限后一次性自动收起并复位侧栏徽标。
    let future = Instant::now() + FAILED_BANNER_AUTO_DISMISS + Duration::from_millis(50);
    assert!(o.expire_force_update_banner(future));
    assert_eq!(o.force_update_banner(), None);
    assert_eq!(o.update_badge(), "");
    assert!(o.force_update_banner_remaining().is_none());
    // 再次调用幂等不标脏。
    assert!(!o.expire_force_update_banner(future));
}
