// 目录发布来源识别：核验目录与包地址同源或归属同一仓库。
use super::PluginManager;
use crate::runtime::zip_util::sha256_hex;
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
