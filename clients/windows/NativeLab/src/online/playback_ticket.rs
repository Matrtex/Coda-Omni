// 未交给播放器的票据随回调释放，归档按已确认的插件和账号会话隔离。
use super::{string, Online, Result};
use serde_json::Value;
use sha2::{Digest, Sha256};

pub(super) struct Pending(pub Option<String>);

impl Pending {
    pub fn new(root: &Value, port: u16) -> Self {
        let path = root["audio"]["proxiedUrl"].as_str().unwrap_or_default();
        let url = format!("http://127.0.0.1:{port}{path}");
        Self(coda_native::segments::base(&url).is_some().then_some(url))
    }

    pub fn accept(&mut self) {
        self.0.take();
    }
}

impl Drop for Pending {
    fn drop(&mut self) {
        if let Some(url) = self.0.take() {
            coda_native::segments::release(&url);
        }
    }
}

impl Online {
    pub(super) fn discard_pending(&mut self) {
        if let Some(p) = self.playback.take() {
            coda_native::segments::release(&p.url);
        }
    }

    pub(crate) fn cache_source(&self, source: &str) -> Option<String> {
        let plugin = self
            .plugins
            .iter()
            .find(|p| p.id == source && p.enabled && !p.lx)?;
        if plugin.logged_in && (plugin.owner.is_empty() || plugin.epoch.is_empty()) {
            return None;
        }
        let scope =
            serde_json::to_vec(&(source, &plugin.package, &plugin.owner, &plugin.epoch)).ok()?;
        let digest: String = Sha256::digest(scope)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        Some(format!("account-{digest}"))
    }

    pub(crate) fn bind_cache_scope(&mut self, url: &str, scope: Option<String>) {
        self.archive_scope = scope.map(|s| (url.to_owned(), s));
    }

    pub(crate) fn download_source(&self, source: &str, url: &str) -> Option<String> {
        let (ticket, scope) = self.archive_scope.as_ref()?;
        (url == ticket && self.cache_source(source).as_ref() == Some(scope)).then(|| scope.clone())
    }
}

pub(super) fn is_preview(root: &Value) -> bool {
    root["status"] == "trial_only"
        || root["audio"]["isTrial"] == true
        || root["audio"]["isPreview"] == true
        || root["isPreview"] == true
}

pub(super) fn ticket(root: &Value, port: u16, source: &str, quality: &str) -> Result<String> {
    let audio = &root["audio"];
    if root["sourceId"] != source
        || !matches!(root["status"].as_str(), Some("playable" | "trial_only"))
    {
        return Err("该音乐源暂时无法播放");
    }
    let returned = string(&audio["quality"]);
    if !quality.is_empty() && is_preview(root) {
        return Err("所选档位仅返回试听，已保留当前播放");
    }
    if !quality.is_empty() && returned != quality.trim() {
        return Err("当前曲目暂不支持所选音质");
    }
    let path = audio["proxiedUrl"].as_str().unwrap_or_default();
    let candidate = format!("http://127.0.0.1:{port}{path}");
    if coda_native::segments::base(&candidate).is_some() {
        return Ok(candidate);
    }
    let code = path
        .strip_prefix("/api/proxy/audio?ticket=")
        .unwrap_or_default();
    if code.len() != 32
        || !code
            .bytes()
            .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
    {
        return Err("无效的本机播放票据");
    }
    Ok(format!("http://127.0.0.1:{port}{path}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::online::Plugin;

    #[test]
    fn account_change_never_adopts_an_old_archive() {
        let mut online = Online::default();
        online.plugins.push(Plugin {
            id: "demo".into(),
            enabled: true,
            logged_in: true,
            owner: "alpha".into(),
            epoch: "1".into(),
            ..Default::default()
        });
        let ticket =
            "http://127.0.0.1:1234/api/proxy/stream/0123456789abcdef0123456789abcdef/index.m3u8";
        let scope = online.cache_source("demo").unwrap();
        assert!(!scope.contains("alpha"));
        online.archive_scope = Some((ticket.into(), scope.clone()));
        assert_eq!(online.download_source("demo", ticket), Some(scope));
        let ordinary = "http://127.0.0.1:1234/api/proxy/audio?ticket=0123456789abcdef0123456789abcdef";
        assert!(online.download_source("demo", ordinary).is_none());
        online.archive_scope = Some((ordinary.into(), online.cache_source("demo").unwrap()));
        assert_ne!(online.download_source("demo", ordinary).as_deref(), Some("demo"));
        online.plugins[0].owner = "beta".into();
        assert!(online.download_source("demo", ordinary).is_none());
        assert!(online.download_source("demo", ticket).is_none());
        online.plugins[0].owner = "alpha".into();
        online.plugins[0].epoch = "2".into();
        assert!(online.download_source("demo", ordinary).is_none());
        online.plugins[0].owner.clear();
        assert!(online.cache_source("demo").is_none());
    }
}
