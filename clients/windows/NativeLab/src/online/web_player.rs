// 仅将已安装插件声明的 HTTPS 播放器原点与曲目的公开相对路径组合，交给系统浏览器。
use super::{array, challenge, Online, Plugin, Song};
use crate::model::Model;
use crate::signin::Method;
use serde_json::Value;

pub(super) fn declared_origin(manifest: &Value, id: &str) -> Option<String> {
    if manifest["coda"] != 1 || !array(&manifest["permissions"]).any(|p| p == "ui.web") {
        return None;
    }
    let mut sources = array(&manifest["sources"]).filter(|s| s["id"] == id);
    let player = &sources.next()?["profile"]["playback"]["webPlayer"];
    let raw = player["openOrigin"].as_str()?;
    let origin = challenge::origin(raw)?;
    let host = origin.strip_prefix("https://")?;
    let (_, suffix) = host.rsplit_once('.')?;
    if sources.next().is_some()
        || origin != raw
        || host.contains(':')
        || !suffix.bytes().all(|b| b.is_ascii_alphabetic())
        || matches!(suffix, "localhost" | "local" | "internal" | "lan" | "home")
        || !array(&manifest["hosts"]).any(|v| v.as_str() == Some(host))
    {
        return None;
    }
    Some(origin)
}

fn public_path(song: &Song) -> Option<&str> {
    let raw = song.data["webPlayerPath"].as_str()?;
    if raw.len() > 512 {
        return None;
    }
    // 不转发自由查询串、转义分隔符、片段或导航参数。仅接受公开目录路径和数字曲目索引。
    let path = if let Some((path, query)) = raw.split_once('?') {
        let index = query.strip_prefix("i=")?;
        if index.is_empty() || index.len() > 19 || !index.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        path
    } else {
        raw
    };
    path.strip_prefix('/')?
        .split('/')
        .all(|s| {
            !s.is_empty()
                && s.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
        })
        .then_some(raw)
}

impl Plugin {
    /// 官网只能指向已校验的播放器主机，拒绝带查询、跳转参数或片段的登录链接。
    pub(super) fn login_site(&self) -> Option<&str> {
        let origin = self.player_origin.as_deref()?;
        let path = self.web_url.strip_prefix(origin)?.strip_prefix('/')?;
        if !self.installed || path.len() > 512 || path.starts_with('/') {
            return None;
        }
        path.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'/' | b'-' | b'_'))
            .then_some(self.web_url.as_str())
    }
}

impl Online {
    pub(crate) fn open_login_site(&mut self, open: impl FnOnce(&str) -> bool) {
        let Some(view) = self.sign_in.as_mut() else {
            return;
        };
        if view.method.and_then(|i| view.plugin.methods.get(i)) != Some(&Method::Website) {
            return;
        }
        let mut matches = self
            .plugins
            .iter()
            .filter(|p| p.id == view.plugin.id && p.enabled && !p.lx);
        let target = matches
            .next()
            .filter(|p| self.ready && view.matches(p))
            .and_then(Plugin::login_site)
            .filter(|_| matches.next().is_none());
        view.site_opened = false;
        view.error = match target {
            None => Some("登录入口已变化，请关闭弹窗后重新打开。".into()),
            Some(url) if !open(url) => Some("无法打开官网，请检查系统默认浏览器。".into()),
            Some(_) => {
                view.site_opened = true;
                None
            }
        };
    }

    pub(super) fn player_target(&self, song: &Song) -> Option<String> {
        let mut sources = self
            .plugins
            .iter()
            .filter(|p| p.id == song.source && p.enabled && !p.lx);
        let plugin = sources.next()?;
        if !plugin.installed || sources.next().is_some() {
            return None;
        }
        let origin = plugin.player_origin.as_deref()?;
        Some(format!("{origin}{}", public_path(song)?))
    }
}

impl Model {
    pub(crate) fn player_url(&self, index: usize) -> Option<String> {
        self.online.player_target(self.shell.streams.get(&index)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::online::{access, catalog};
    use serde_json::json;

    fn manifest() -> Value {
        json!({"coda":1, "permissions":["ui.web"], "hosts":["player.example.test"],
        "sources":[{"id":"mock","profile":{"supportsQualitySwitch":false,"playback":{
            "webPlayer":{"openOrigin":"https://player.example.test","embedOrigin":"https://other.example.test"}
        }}}]})
    }

    #[test]
    fn browser_target_requires_installed_matching_source_and_public_path() {
        let plugins = json!({"plugins":[{"id":"demo","manifest":manifest(),"registeredSources":[{"id":"mock"}]}]});
        let mut online = Online::default();
        online.plugins = catalog::installed(&plugins, &json!({"sources":[]})).unwrap();
        let mut song = Song {
            source: "mock".into(),
            ..Default::default()
        };
        for path in ["/cn/album/99?i=123", "/us/song/123"] {
            song.data = json!({"webPlayerPath":path,"url":"https://untrusted.example.test"});
            assert_eq!(
                online.player_target(&song).unwrap(),
                format!("https://player.example.test{path}")
            );
        }
        online.plugins[0].enabled = false;
        assert!(online.player_target(&song).is_none());
        online.plugins[0].enabled = true;
        for bad in [
            "//other.test",
            "/a\\b",
            "/../a",
            "/a%2fb",
            "/song/1?next=x",
            "/song/1?i=1&x=2",
            "/a#b",
            "/a\n",
            "https://other.test",
            "/song/1?i=",
        ] {
            song.data = json!({"webPlayerPath":bad});
            assert!(online.player_target(&song).is_none());
        }
        let summary =
            |auth| json!({"platforms":[{"source":{"id":"mock","pluginId":"demo"},"auth":auth}]});
        let p = &mut online.plugins[0];
        assert!(access::account(
            p,
            &summary(json!({"loggedIn":false,"supported":true,"cookie":true,
                "webLoginHint":"仅使用已授权的会话","webLoginTokenLabel":"授权信息"}))
        ));
        assert!(p.can_login && !p.logged_in);
        assert!(matches!(
            p.methods.as_slice(),
            [crate::signin::Method::Manual]
        ));
        assert_eq!(p.web_hint, "仅使用已授权的会话");
        assert_eq!(p.web_token_label, "授权信息");
        assert!(access::account(
            p,
            &summary(json!({"loggedIn":true,"supported":true,
            "membership":{"label":"已登录"},"webLoginAuthorizeUrl":"https://account.example.test/auth"}))
        ));
        assert!(p.logged_in && p.can_login && !p.vip);
    }

    #[test]
    fn adding_a_player_does_not_log_out_an_existing_library_session() {
        let mut o = Online::default();
        let mut old = super::super::Plugin {
            id: "mock".into(),
            package: "demo".into(),
            version: "1".into(),
            enabled: true,
            installed: true,
            ..Default::default()
        };
        let summary = json!({"platforms":[{"source":{"id":"mock","pluginId":"demo"},
            "auth":{"loggedIn":true,"supported":true,"cookie":true,"updatedAt":1,
                "hasLibrary":true,"profile":{"id":"user","nickname":"示例用户"}}}]});
        assert!(access::account(&mut old, &summary));
        let mut next = super::super::Plugin {
            id: old.id.clone(),
            package: old.package.clone(),
            version: "2".into(),
            enabled: true,
            installed: true,
            ..Default::default()
        };
        next.player_origin = declared_origin(&manifest(), "mock");
        o.plugins.push(old);
        o.replace_plugins(vec![next]);
        o.replace_accounts(&json!({"platforms":[]}));
        assert!(o.plugins[0].logged_in && o.plugins[0].owner == "user");
        o.replace_accounts(&summary);
        let p = &o.plugins[0];
        assert!(p.logged_in && p.has_library && p.can_login && !p.vip);
        assert_eq!(p.nickname, "示例用户");
        assert!(o.take_invalidated_source().is_none());
    }

    #[test]
    fn opening_player_requires_a_click_and_rechecks_source_when_dispatched() {
        let mut m = Model::fixture();
        let plugins = json!({"plugins":[{"id":"demo","manifest":manifest(),"registeredSources":[{"id":"mock"}]}]});
        m.online.plugins = catalog::installed(&plugins, &json!({"sources":[]})).unwrap();
        m.shell.streams.insert(
            0,
            Song {
                source: "mock".into(),
                data: json!({"webPlayerPath":"/cn/song/123"}),
                ..Default::default()
            },
        );
        m.online.current_preview = true;
        assert_eq!(
            crate::stage::quality_badge_text(&m, true).as_deref(),
            Some("试听 · 平台仅返回片段")
        );
        // 解析中即使曲目具备官方播放器路径，也不得提前闪成「官方播放器 ↗」；仅确认为试听回退后才展示。
        m.shell.resolve = Some((0, None));
        let (resolving, _, _, _) = crate::stage::quality_trigger_width_for_test(&m, 0, true, true);
        assert_eq!(resolving, "demo · 正在解析…");
        m.shell.resolve = None;
        let (trial_player, _, _, _) =
            crate::stage::quality_trigger_width_for_test(&m, 0, true, true);
        assert_eq!(trial_player, "试听 · 官方播放器 ↗ · demo");
        m.online.current_preview = false;
        m.online.current_quality_id = "lossless".into();
        m.online.current_actual_quality_id = "alac".into();
        let (full_track, _, _, _) =
            crate::stage::quality_trigger_width_for_test(&m, 0, true, true);
        assert_eq!(full_track, "demo · 无损");
        m.online.current_preview = true;
        assert!(m.shell.pending.is_none());
        assert!(m.player_url(0).is_some());
        let cmd = crate::shell::Cmd::OpenPlayer(0);
        m.command(cmd);
        assert_eq!(m.shell.pending.take(), Some(cmd));
        m.online.plugins.clear();
        assert!(m.player_url(0).is_none());
    }

    #[test]
    fn reject_undeclared_or_non_public_origins() {
        let mut m = manifest();
        m["permissions"] = json!([]);
        assert!(declared_origin(&m, "mock").is_none());
        for host in [
            "localhost",
            "127.0.0.1",
            "[::1]",
            "user@player.example.test",
            "player.example.test:8443",
            "player.example.test/page",
            "app.local",
            "example.test?x",
        ] {
            let mut m = manifest();
            m["hosts"] = json!([host]);
            m["sources"][0]["profile"]["playback"]["webPlayer"]["openOrigin"] =
                json!(format!("https://{host}"));
            assert!(declared_origin(&m, "mock").is_none());
        }
        let mut m = manifest();
        m["hosts"] = json!(["*.example.test"]);
        assert!(declared_origin(&m, "mock").is_none());
    }
}
