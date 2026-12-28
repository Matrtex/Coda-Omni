// 匹配发行清单中的可信完整包，拒绝非官方链接、无效摘要及 .codadelta 增量产物。

use serde_json::Value;

#[derive(Clone, Debug)]
pub(super) struct Asset {
    pub name: String,
    pub url: String,
    pub digest: String,
    pub size: u64,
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
                || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b".-_".contains(&b))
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

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn verified_excludes_codadelta_and_keeps_full_setup() {
        let digest = "a".repeat(64);
        let delta_name = format!("Coda-Omni-0.1.19-Windows-x64-from-{digest}.codadelta");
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
        assert_eq!(names, vec![full_name, manifest_name]);
        assert!(!names.iter().any(|n| n.ends_with(".codadelta")));
    }
}
