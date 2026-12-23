// 匹配发行清单与已安装文件，仅允许下载来自本次发行元数据且摘要明确的更新包。

use serde_json::Value;
use sha2::{Digest, Sha256};
use std::io::Read;
use std::path::Path;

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

pub(super) fn select_delta(
    root: &Path,
    assets: &[Asset],
    current: &str,
    latest: &str,
    full_size: u64,
) -> Option<Asset> {
    if !assets.iter().any(|a| a.name.ends_with(".codadelta")) {
        return None;
    }
    let bytes = std::fs::read(root.join("coda-manifest.json")).ok()?;
    let id = hex::encode(Sha256::digest(&bytes));
    let name = format!("Coda-Omni-{latest}-Windows-x64-from-{id}.codadelta");
    let patch = assets.iter().find(|a| a.name == name && a.size < full_size)?;
    let manifest: Value = serde_json::from_slice(&bytes).ok()?;
    if manifest["version"].as_str()? != current {
        return None;
    }
    let files = manifest["files"].as_object()?;
    if !files.contains_key("CodaOmni.exe") {
        return None;
    }
    // 只有官方资产名精确绑定的基线才做磁盘校验，缺文件或内容改变即退回完整包。
    let mut buf = vec![0u8; 65536];
    for (name, expected) in files {
        if name.contains(['\\', ':']) || name.split('/').any(|p| matches!(p, "." | ".." | "")) {
            return None;
        }
        let mut source = std::fs::File::open(root.join(name)).ok()?;
        let mut hash = Sha256::new();
        loop {
            let n = source.read(&mut buf).ok()?;
            if n == 0 {
                break;
            }
            hash.update(&buf[..n]);
        }
        if hex::encode(hash.finalize()) != expected.as_str()? {
            return None;
        }
    }
    Some(patch.clone())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn delta_requires_exact_baseline() {
        let root = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        std::fs::create_dir(&root).unwrap();
        let binary = root.join("CodaOmni.exe");
        let digest = hex::encode(Sha256::digest(b"demo"));
        let manifest = json!({"version":"1.0.0","files":{"CodaOmni.exe":digest}}).to_string();
        std::fs::write(root.join("coda-manifest.json"), &manifest).unwrap();
        let id = hex::encode(Sha256::digest(manifest.as_bytes()));
        let name = format!("Coda-Omni-1.1.0-Windows-x64-from-{id}.codadelta");
        let release = json!({
            "name":name,"size":70,"digest":format!("sha256:{digest}"),
            "browser_download_url":format!("https://github.com/o/r/releases/download/v1.1.0/{name}")
        });
        let releases = [release];
        assert!(verified(&releases, "other/r", "v1.1.0").is_empty());
        let assets = verified(&releases, "o/r", "v1.1.0");
        let pick = || select_delta(&root, &assets, "1.0.0", "1.1.0", 120);
        assert!(pick().is_none());
        std::fs::write(&binary, b"demo").unwrap();
        assert_eq!(pick().unwrap().name, name);
        std::fs::write(&binary, b"modified").unwrap();
        assert!(pick().is_none());
        std::fs::remove_dir_all(root).unwrap();
    }
}
