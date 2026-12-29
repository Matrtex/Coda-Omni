// 只信任由本机选定并经 HTTPS 获取的目录，按实际仓库和目录 URL 绑定原生扩展授权。
use super::PluginManager;
use crate::domain::models::{
    parse_and_validate_manifest, PluginInstallProvenance, PluginMetadataEntry,
};
use crate::runtime::{native_addon, zip_util::sha256_hex};
use std::{fs, path::Path};
use url::Url;

fn repository(url: &Url) -> Option<String> {
    let mut path = url.path_segments()?;
    match url.host_str()? {
        "github.com" | "raw.githubusercontent.com" => {}
        "cdn.jsdelivr.net"
        | "fastly.jsdelivr.net"
        | "gcore.jsdelivr.net"
        | "testingcf.jsdelivr.net" => {
            if path.next()? != "gh" {
                return None;
            }
        }
        _ => return None,
    }
    let owner = path.next()?;
    let repo = path.next()?.split('@').next()?;
    if [owner, repo].iter().any(|v| {
        v.is_empty()
            || !v
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
    }) {
        return None;
    }
    Some(format!("{owner}/{repo}").to_ascii_lowercase())
}

fn same_publisher(feed: &Url, package: &Url) -> bool {
    if [feed, package].iter().any(|u| {
        !u.username().is_empty()
            || u.password().is_some()
            || u.fragment().is_some()
            || u.query().is_some()
    }) {
        return false;
    }
    match (repository(feed), repository(package)) {
        (Some(a), Some(b)) => a == b && feed.port().is_none() && package.port().is_none(),
        (None, None) => {
            feed.origin() == package.origin()
                && !matches!(
                    feed.host_str(),
                    Some("github.com" | "raw.githubusercontent.com")
                )
                && !feed
                    .host_str()
                    .is_some_and(|s| s.ends_with(".jsdelivr.net"))
        }
        _ => false,
    }
}

impl PluginManager {
    pub(crate) fn native_publisher(&self, feed: &str, package: &str) -> Option<String> {
        let feed = Url::parse(feed).ok()?;
        let package = Url::parse(package).ok()?;
        if !self.is_trusted_catalog_download_url(&feed)
            || !self.is_trusted_catalog_download_url(&package)
            || !same_publisher(&feed, &package)
        {
            return None;
        }
        Some(sha256_hex(feed.as_str().as_bytes()))
    }

    pub(super) fn verified_previous_approval(entry: &PluginMetadataEntry, publisher: &str) -> bool {
        let Some(binding) = &entry.native_addon_approval else {
            return false;
        };
        if !entry.native_addon_approved
            || entry.native_addon_revoked
            || entry.is_dev_folder
            || entry.install_provenance != Some(PluginInstallProvenance::Catalog)
            || entry.native_publisher.as_deref() != Some(publisher)
            || binding.plugin_id != entry.id
            || !binding.package_sha256.eq_ignore_ascii_case(&entry.sha256)
        {
            return false;
        }
        let dir = Path::new(&entry.directory);
        let manifest = fs::read(dir.join("plugin.json"))
            .ok()
            .and_then(|data| serde_json::from_slice(&data).ok())
            .and_then(|raw| parse_and_validate_manifest(raw).ok());
        let Some(manifest) = manifest.filter(|m| m.id == entry.id) else {
            return false;
        };
        native_addon::compute_disk_package_sha256(dir)
            .is_ok_and(|sha| sha.eq_ignore_ascii_case(&entry.sha256))
            && native_addon::compute_verified_addon_sha256(
                dir,
                &manifest.permissions,
                &manifest.native_addons,
            )
            .is_ok_and(|sha| {
                sha.is_some_and(|s| s.eq_ignore_ascii_case(&binding.native_binary_sha256))
            })
    }
}

#[test]
fn publisher_includes_repo_identity_and_rejects_ambiguous_urls() {
    let feed =
        Url::parse("https://raw.githubusercontent.com/user/repo/main/dist/catalog.json").unwrap();
    for (package, ok) in [
        (
            "https://github.com/user/repo/releases/download/v1/pkg",
            true,
        ),
        (
            "https://github.com/user/other/releases/download/v1/pkg",
            false,
        ),
        (
            "https://raw.githubusercontent.com/other/repo/main/pkg",
            false,
        ),
        ("https://cdn.jsdelivr.net/gh/user/repo@main/pkg", true),
        ("https://user@github.com/user/repo/pkg", false),
        ("https://example.org/user/repo/pkg", false),
    ] {
        assert_eq!(
            same_publisher(&feed, &Url::parse(package).unwrap()),
            ok,
            "{package}"
        );
    }
}

#[test]
fn invalid_or_unknown_previous_binding_cannot_renew() {
    let root = std::env::temp_dir().join(format!("coda-old-binding-{}", uuid::Uuid::new_v4()));
    fs::create_dir_all(root.join("native")).unwrap();
    let library = if cfg!(windows) {
        "native/demo.dll"
    } else if cfg!(target_os = "macos") {
        "native/demo.dylib"
    } else {
        "native/demo.so"
    };
    let target = native_addon::current_target_candidates()[0];
    let binary = sha256_hex(b"known library");
    fs::write(root.join(library), b"known library").unwrap();
    fs::write(root.join("main.js"), b"module.exports = {};").unwrap();
    let manifest = serde_json::json!({
        "coda":1, "id":"demo", "name":"授权验证", "version":"1.0.0", "main":"main.js",
        "permissions":["native-addon"],"nativeAddons":{target:{"path":library,"sha256":binary}},
        "sources":[{"id":"demo","name":"授权验证"}]
    });
    fs::write(root.join("plugin.json"), manifest.to_string()).unwrap();
    let package = native_addon::compute_disk_package_sha256(&root).unwrap();
    let key = "a".repeat(64);
    let old: PluginMetadataEntry = serde_json::from_value(serde_json::json!({
        "id":"demo","format":"coda","mode":"enabled","installedAt":0,"directory":root,
        "sha256":package,"nativeAddonApproved":true,"installProvenance":"catalog","nativePublisher":key,
        "nativeAddonApproval":{"pluginId":"demo","packageSha256":package,"nativeBinarySha256":binary}
    }))
    .unwrap();
    assert!(PluginManager::verified_previous_approval(&old, &key));
    assert!(!PluginManager::verified_previous_approval(
        &old,
        &"b".repeat(64)
    ));
    let mut unknown = old.clone();
    unknown.native_publisher = None;
    assert!(!PluginManager::verified_previous_approval(&unknown, &key));
    let mut bad = old.clone();
    bad.native_addon_approval.as_mut().unwrap().plugin_id = "other".into();
    assert!(!PluginManager::verified_previous_approval(&bad, &key));
    let mut bad = old.clone();
    bad.native_addon_approval
        .as_mut()
        .unwrap()
        .native_binary_sha256 = key.clone();
    assert!(!PluginManager::verified_previous_approval(&bad, &key));
    let mut bad = old.clone();
    bad.native_addon_approval.as_mut().unwrap().package_sha256 = key.clone();
    assert!(!PluginManager::verified_previous_approval(&bad, &key));
    fs::write(root.join("main.js"), b"changed").unwrap();
    assert!(!PluginManager::verified_previous_approval(&old, &key));
    fs::remove_dir_all(root).unwrap();
}
