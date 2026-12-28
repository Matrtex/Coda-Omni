// 匹配发行清单中的可信完整包，拒绝非官方链接、无效摘要、版本错配及 .codadelta 增量产物。

use serde_json::Value;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Asset {
    pub name: String,
    pub url: String,
    pub digest: String,
    pub size: u64,
}

fn valid_semver_triplet(raw: &str) -> bool {
    let mut parts = raw.split('.');
    for _ in 0..3 {
        let Some(part) = parts.next() else {
            return false;
        };
        let Ok(num) = part.parse::<u16>() else {
            return false;
        };
        if part != num.to_string() {
            return false;
        }
    }
    parts.next().is_none()
}

pub(super) fn verified(assets: &[Value], repo: &str, tag: &str) -> Vec<Asset> {
    assets
        .iter()
        .filter_map(|asset| {
            let name = asset["name"].as_str()?;
            let url = asset["browser_download_url"].as_str()?;
            let digest = asset["digest"].as_str()?.strip_prefix("sha256:")?;
            let size = asset["size"].as_u64()?;
            if size == 0
                || name.is_empty()
                || name.starts_with('.')
                || name.to_ascii_lowercase().ends_with(".codadelta")
                || !name
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b".-_".contains(&b))
                || url != format!("https://github.com/{repo}/releases/download/{tag}/{name}")
                || digest.len() != 64
                || !digest.bytes().all(|b| b.is_ascii_hexdigit())
            {
                return None;
            }
            Some(Asset {
                name: name.into(),
                url: url.into(),
                digest: digest.to_ascii_lowercase(),
                size,
            })
        })
        .collect()
}

/// 仅从已验证发行资产中选出与目标版本精确匹配的官方 Windows Full 完整安装包。
pub(super) fn select_windows_full(verified: &[Asset], tag: &str, latest: &str) -> Option<Asset> {
    if !valid_semver_triplet(latest) || tag != format!("v{latest}") {
        return None;
    }
    let expected = format!("Coda-Omni-{latest}-Windows-x64-Full-Setup.exe");
    verified.iter().find(|a| a.name == expected).cloned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn verified_excludes_codadelta_and_selects_only_exact_windows_full() {
        let digest = "a".repeat(64);
        let delta_name = format!("Coda-Omni-0.1.19-Windows-x64-from-{digest}.codadelta");
        let wrong_ver = "Coda-Omni-0.1.18-Windows-x64-Full-Setup.exe";
        let full_name = "Coda-Omni-0.1.19-Windows-x64-Full-Setup.exe";
        let manifest_name = "Coda-Omni-0.1.19-Windows-x64-manifest.json";
        let releases = [
            json!({
                "name": delta_name,
                "size": 70,
                "digest": format!("sha256:{digest}"),
                "browser_download_url": format!("https://github.com/o/r/releases/download/v0.1.19/{delta_name}")
            }),
            json!({
                "name": wrong_ver,
                "size": 5_000_000,
                "digest": format!("sha256:{digest}"),
                "browser_download_url": format!("https://github.com/o/r/releases/download/v0.1.19/{wrong_ver}")
            }),
            json!({
                "name": full_name,
                "size": 5_000_000,
                "digest": format!("sha256:{digest}"),
                "browser_download_url": format!("https://github.com/o/r/releases/download/v0.1.19/{full_name}")
            }),
            json!({
                "name": manifest_name,
                "size": 547,
                "digest": format!("sha256:{digest}"),
                "browser_download_url": format!("https://github.com/o/r/releases/download/v0.1.19/{manifest_name}")
            }),
        ];
        assert!(verified(&releases, "other/r", "v0.1.19").is_empty());
        let assets = verified(&releases, "o/r", "v0.1.19");
        let names: Vec<_> = assets.iter().map(|a| a.name.as_str()).collect();
        assert_eq!(names, vec![wrong_ver, full_name, manifest_name]);
        assert!(!names.iter().any(|n| n.ends_with(".codadelta")));

        let picked = select_windows_full(&assets, "v0.1.19", "0.1.19").unwrap();
        assert_eq!(picked.name, full_name);
        assert!(select_windows_full(&assets, "0.1.19", "0.1.19").is_none());
        assert!(select_windows_full(&assets, "v0.1.20", "0.1.20").is_none());
    }

    #[test]
    fn verified_rejects_missing_or_invalid_digest_and_zero_size() {
        let full_name = "Coda-Omni-0.1.19-Windows-x64-Full-Setup.exe";
        let url = format!("https://github.com/o/r/releases/download/v0.1.19/{full_name}");
        let bad = [
            json!({"name": full_name, "size": 5_000_000, "browser_download_url": url}),
            json!({"name": full_name, "size": 5_000_000, "digest": "", "browser_download_url": url}),
            json!({"name": full_name, "size": 5_000_000, "digest": "sha256:1234", "browser_download_url": url}),
            json!({"name": full_name, "size": 5_000_000, "digest": format!("md5:{}", "a".repeat(64)), "browser_download_url": url}),
            json!({"name": full_name, "size": 0, "digest": format!("sha256:{}", "a".repeat(64)), "browser_download_url": url}),
        ];
        assert!(verified(&bad, "o/r", "v0.1.19").is_empty());
    }
}
