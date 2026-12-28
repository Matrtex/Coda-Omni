// 验证 Bridge 更新检查仅选版本精确匹配且摘要有效的官方 Full，过滤错包、缺摘要与 .codadelta。

use super::*;

#[test]
fn update_assets_match_only_the_requested_platform() {
    let assets = [
        "Coda-Omni-0.1.19-Windows-x64-Full-Setup.exe",
        "WearOS.apk",
        "Android.apk",
    ]
    .map(|name| {
        json!({"name": name, "browser_download_url": format!("https://example.org/{name}")})
    });
    assert_eq!(
        pick_platform_asset(&assets, "windows").unwrap().0,
        "Coda-Omni-0.1.19-Windows-x64-Full-Setup.exe"
    );
    assert_eq!(pick_platform_asset(&assets, "android").unwrap().0, "Android.apk");
    assert_eq!(pick_platform_asset(&assets, "wear").unwrap().0, "WearOS.apk");
    assert!(pick_platform_asset(&assets, "unknown").is_none());
}

#[test]
fn check_update_picks_exact_official_full_and_rejects_bad_assets() {
    let full_sha = "1".repeat(64);
    let delta_sha = "2".repeat(64);
    let manifest_sha = "3".repeat(64);
    let full_name = "Coda-Omni-0.1.19-Windows-x64-Full-Setup.exe";
    let wrong_ver = "Coda-Omni-0.1.18-Windows-x64-Full-Setup.exe";
    let loose_exe = "Coda-Omni-0.1.19-Windows-x64-Setup.exe";
    let delta_name = format!(
        "Coda-Omni-0.1.19-Windows-x64-from-{}.codadelta",
        "a".repeat(64)
    );
    let manifest_name = "Coda-Omni-0.1.19-Windows-x64-manifest.json";
    let repo = "Matrtex/Coda-Omni";
    let release_page = "https://github.com/Matrtex/Coda-Omni/releases";

    // 1. 0.1.18 无增量升级目标发布形态（仅官方 Full + manifest）
    let body_clean = json!({
        "tag_name": "v0.1.19",
        "html_url": "https://github.com/Matrtex/Coda-Omni/releases/tag/v0.1.19",
        "body": "完整包升级",
        "published_at": "2026-12-28T00:00:00Z",
        "assets": [
            {
                "name": full_name,
                "size": 5_007_536,
                "digest": format!("sha256:{full_sha}"),
                "browser_download_url": format!("https://github.com/{repo}/releases/download/v0.1.19/{full_name}")
            },
            {
                "name": manifest_name,
                "size": 547,
                "digest": format!("sha256:{manifest_sha}"),
                "browser_download_url": format!("https://github.com/{repo}/releases/download/v0.1.19/{manifest_name}")
            }
        ]
    });
    let (resp, downloads) =
        build_check_update_result(&body_clean, repo, "windows", "0.1.18", release_page);
    assert_eq!(resp["hasUpdate"], true);
    assert_eq!(resp["latestVersion"], "0.1.19");
    assert_eq!(resp["assetName"], full_name);
    assert_eq!(resp["assetSha256"], full_sha);
    assert_eq!(resp["assetSize"], 5_007_536);
    assert_eq!(downloads.len(), 1);
    assert_eq!(downloads[0].name, full_name);

    // 2. 即使前置排入错版本包、非 Full 包与 .codadelta，也仅选中版本精确匹配且摘要有效的官方 Full
    let body_noisy = json!({
        "tag_name": "v0.1.19",
        "assets": [
            {
                "name": wrong_ver,
                "size": 5_007_536,
                "digest": format!("sha256:{full_sha}"),
                "browser_download_url": format!("https://github.com/{repo}/releases/download/v0.1.19/{wrong_ver}")
            },
            {
                "name": loose_exe,
                "size": 5_007_536,
                "digest": format!("sha256:{full_sha}"),
                "browser_download_url": format!("https://github.com/{repo}/releases/download/v0.1.19/{loose_exe}")
            },
            {
                "name": delta_name,
                "size": 100_000,
                "digest": format!("sha256:{delta_sha}"),
                "browser_download_url": format!("https://github.com/{repo}/releases/download/v0.1.19/{delta_name}")
            },
            {
                "name": full_name,
                "size": 5_007_536,
                "digest": format!("sha256:{full_sha}"),
                "browser_download_url": format!("https://github.com/{repo}/releases/download/v0.1.19/{full_name}")
            }
        ]
    });
    let (resp2, downloads2) =
        build_check_update_result(&body_noisy, repo, "windows", "0.1.18", release_page);
    assert_eq!(resp2["assetName"], full_name);
    assert_eq!(resp2["assetSha256"], full_sha);
    assert_eq!(downloads2.len(), 1);
    assert_eq!(downloads2[0].name, full_name);

    // 3. 缺摘要、非法摘要或仅有错包时，必须清空返回资产且禁止加入可下载清单
    for bad_assets in [
        json!([
            {
                "name": full_name,
                "size": 5_007_536,
                "browser_download_url": format!("https://github.com/{repo}/releases/download/v0.1.19/{full_name}")
            }
        ]),
        json!([
            {
                "name": full_name,
                "size": 5_007_536,
                "digest": "sha256:not-a-valid-sha",
                "browser_download_url": format!("https://github.com/{repo}/releases/download/v0.1.19/{full_name}")
            }
        ]),
        json!([
            {
                "name": wrong_ver,
                "size": 5_007_536,
                "digest": format!("sha256:{full_sha}"),
                "browser_download_url": format!("https://github.com/{repo}/releases/download/v0.1.19/{wrong_ver}")
            }
        ]),
        json!([
            {
                "name": full_name,
                "size": 5_007_536,
                "digest": format!("sha256:{full_sha}"),
                "browser_download_url": format!("https://evil.example/{full_name}")
            }
        ]),
    ] {
        let body_bad = json!({ "tag_name": "v0.1.19", "assets": bad_assets });
        let (resp_bad, downloads_bad) =
            build_check_update_result(&body_bad, repo, "windows", "0.1.18", release_page);
        assert_eq!(resp_bad["assetName"], "");
        assert_eq!(resp_bad["assetUrl"], "");
        assert_eq!(resp_bad["assetSize"], 0);
        assert!(resp_bad["assetSha256"].is_null());
        assert!(downloads_bad.is_empty());
    }
}

#[test]
fn check_update_query_ignores_legacy_delta_flag() {
    let uri: axum::http::Uri = "/api/update/check?platform=windows&currentVersion=0.1.18&delta=true"
        .parse()
        .unwrap();
    let Query(q) = Query::<CheckUpdateQuery>::try_from_uri(&uri).unwrap();
    assert_eq!(q.platform.as_deref(), Some("windows"));
    assert_eq!(q.current_version.as_deref(), Some("0.1.18"));
}
