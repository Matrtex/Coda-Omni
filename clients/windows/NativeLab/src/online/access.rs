// 根据插件声明生成可用授权方式，提交前再次核对来源、所属包与当前会话。
use super::{
    array,
    engine::{Group, Task},
    local_auth, plugin_web_auth_window as web, qr, string,
    transport::escape,
    valid_id, Online, Plugin, Result,
};
use crate::signin::{self, active, Choice, Input, ManualOptions, Method};
use serde::Serialize;
use serde_json::Value;
use std::path::Path;

pub(super) fn plain(text: &str, max: usize) -> String {
    text.chars()
        .filter(|ch| {
            !ch.is_control() && !matches!(ch,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}')
        })
        .take(max)
        .collect()
}

fn sanitize_web_hint(raw: &str) -> String {
    let text = plain(raw, 200);
    let lower = text.to_ascii_lowercase();
    const OBSOLETE: [&str; 8] = [
        "f12",
        "控制台",
        "执行命令",
        "提取命令",
        "开发者工具",
        "console",
        "devtools",
        "document.cookie",
    ];
    if text.is_empty() || OBSOLETE.iter().any(|word| lower.contains(word)) {
        String::new()
    } else {
        text
    }
}

fn host_of_https(url: &str) -> String {
    let Some(site) = web::origin(url) else {
        return String::new();
    };
    site.strip_prefix("https://").unwrap_or("").to_owned()
}

fn manual_options(plugin: &Plugin) -> ManualOptions {
    let options = ManualOptions {
        web_url: plugin.web_url.clone(),
        web_host: host_of_https(&plugin.web_url),
        hint: plugin.web_hint.clone(),
        token_label: plugin.web_token_label.clone(),
        ..Default::default()
    };
    if plugin.login_site().is_some() {
        options.with_website_notice()
    } else {
        options
    }
}

fn image(url: &Value) -> String {
    let mut value = string(url);
    if value.starts_with("http://") {
        value.insert(4, 's');
    }
    if web::origin(&value).is_some() {
        value
    } else {
        String::new()
    }
}

fn icon(value: &Value, package: &str) -> String {
    let path = format!("/api/plugins/{package}/icon");
    if value == &path && valid_id(package) && !package.contains(['#', '?', '%']) {
        return path;
    }
    image(value)
}

pub(super) fn account(p: &mut Plugin, root: &Value) -> bool {
    p.owner.clear();
    p.epoch.clear();
    p.nickname.clear();
    p.avatar.clear();
    p.membership.clear();
    p.vip = false;
    p.description.clear();
    p.icon.clear();
    p.can_login = false;
    p.logged_in = false;
    p.has_library = false;
    p.entry.clear();
    p.web_url.clear();
    p.web_title.clear();
    p.web_hint.clear();
    p.web_token_label.clear();
    p.login_label.clear();
    p.methods.clear();
    if p.lx || !p.enabled {
        return false;
    }
    let mut matches = array(&root["platforms"])
        .filter(|v| v["source"]["id"] == p.id && v["source"]["pluginId"] == p.package);
    let Some(row) = matches.next() else {
        return false;
    };
    let a = &row["auth"];
    if matches.next().is_some()
        || !a["loggedIn"].is_boolean()
        || a["enabled"] == false
        || (!a["sourceId"].is_null() && a["sourceId"] != p.id)
        || (!a["pluginId"].is_null() && a["pluginId"] != p.package)
    {
        return false;
    }
    p.description = plain(&string(&a["description"]), 200);
    if let Some(ord) = row["source"]["order"].as_i64().and_then(|v| i32::try_from(v).ok()) {
        p.order = ord;
    }
    p.icon = icon(&row["source"]["iconUrl"], &p.package);
    if p.icon.is_empty() {
        p.icon = icon(&a["iconUrl"], &p.package);
    }
    p.logged_in = a["loggedIn"] == true;
    if p.logged_in {
        let uid = string(&a["profile"]["id"]);
        p.epoch = string(&a["updatedAt"]);
        if uid != "0" {
            p.owner = uid;
        }
        p.nickname = plain(&string(&a["profile"]["nickname"]), 80);
        p.avatar = image(&a["profile"]["avatarUrl"]);
        if p.avatar.is_empty() {
            p.avatar = image(&a["profile"]["avatar"]);
        }
        p.vip = a["membership"]["isVip"] == true;
        p.membership = plain(&string(&a["membership"]["label"]), 64);
    }
    p.has_library = a["hasLibrary"] == true;
    if a["supported"] != true {
        return true;
    }
    let entry = string(&a["webLoginAuthorizeUrl"]);
    if a["webAuthorizationReady"] != false && web::origin(&entry).is_some() {
        p.entry = entry;
        p.methods.push(Method::Web);
    }
    let web_url = string(&a["webLoginUrl"]);
    if web::origin(&web_url).is_some() {
        p.web_url = web_url;
    }
    p.web_title = plain(&string(&a["webLoginTitle"]), 48);
    p.web_hint = sanitize_web_hint(&string(&a["webLoginHint"]));
    p.web_token_label = plain(&string(&a["webLoginTokenLabel"]), 48);
    p.login_label = plain(&string(&a["loginButtonLabel"]), 48);
    if a["qr"] == true {
        let mut explicit = false;
        for channel in array(&a["qrChannels"]).take(64) {
            explicit = true;
            let id = string(&channel["id"]);
            if !valid_id(&id)
                || p.methods
                    .iter()
                    .any(|m| matches!(m, Method::Qr(key, _) if key == &id))
            {
                continue;
            }
            let label = ["label", "name", "id"]
                .iter()
                .map(|key| plain(&string(&channel[*key]), 48))
                .find(|s| !s.is_empty())
                .unwrap_or_default();
            p.methods.push(Method::Qr(id, label));
        }
        if !explicit {
            p.methods.push(Method::Qr(String::new(), String::new()));
        }
    }
    if a["localQuick"] == true {
        p.methods.push(Method::Local);
    }
    if a["sms"] == true {
        p.methods.push(Method::Sms);
    }
    if a["password"] == true {
        p.methods.push(Method::Password);
    }
    if a["cookie"] == true {
        p.methods.push(Method::Manual);
    }
    if p.entry.is_empty() && p.login_site().is_some() {
        p.methods.push(Method::Website);
    }
    p.can_login = !p.methods.is_empty();
    true
}

pub(super) fn verify(task: &Task, expected: &Plugin) -> Result<()> {
    if !task.active() {
        return Err("已取消登录");
    }
    let state = task
        .http
        .get(&format!("/api/sources/{}/auth/state", escape(&expected.id)))?;
    if !task.active() {
        return Err("已取消登录");
    }
    if state["sourceId"] != expected.id || state["pluginId"] != expected.package {
        return Err("插件来源已更改，请重新打开登录窗口");
    }
    let mut now = expected.clone();
    let root = serde_json::json!({"platforms":[{
        "source":{"id":expected.id,"pluginId":expected.package},"auth":state
    }]});
    if !account(&mut now, &root)
        || !now.can_login
        || now.entry != expected.entry
        || now.web_url != expected.web_url
        || now.methods != expected.methods
        || now.logged_in != expected.logged_in
        || (expected.logged_in && (now.owner != expected.owner || now.epoch != expected.epoch))
    {
        return Err("登录方式或账号已更改，请重新打开登录窗口");
    }
    Ok(())
}

#[derive(Serialize)]
#[serde(untagged, rename_all_fields = "camelCase")]
pub(super) enum Body<'a> {
    Send {
        phone: &'a str,
        country_code: &'a str,
    },
    Code {
        phone: &'a str,
        country_code: &'a str,
        code: &'a str,
    },
    Password {
        phone: &'a str,
        country_code: &'a str,
        password: &'a str,
    },
    Local {
        uin: &'a str,
        session_token: &'a str,
    },
    Credential {
        cookie: &'a str,
    },
    WebGrant {
        cookie: &'a str,
        authorization_url: &'a str,
        plugin_id: &'a str,
    },
}

fn request<'a>(plugin: &Plugin, input: &'a Input) -> Result<(&'static str, Body<'a>)> {
    if !plugin.can_login || !plugin.methods.contains(&input.method) {
        return Err("插件未提供所选登录方式");
    }
    let phone = input.account.trim();
    let country_code = input.country.as_str();
    match (&input.method, input.send_sms) {
        (Method::Sms, true) => Ok((
            "sms/send",
            Body::Send {
                phone,
                country_code,
            },
        )),
        (Method::Sms, false) => Ok((
            "sms/login",
            Body::Code {
                phone,
                country_code,
                code: &input.secret,
            },
        )),
        (Method::Password, false) => Ok((
            "password",
            Body::Password {
                phone,
                country_code,
                password: &input.secret,
            },
        )),
        (Method::Manual, false) => Ok((
            "cookie",
            Body::Credential {
                cookie: input.secret.trim(),
            },
        )),
        _ => Err("登录方式无效"),
    }
}

pub(super) fn post(task: &Task, plugin: &Plugin, route: &str, body: Body<'_>) -> Result<()> {
    verify(task, plugin)?;
    let mut bytes = serde_json::to_vec(&body).map_err(|_| "无法编码授权请求")?;
    let path = format!("/api/sources/{}/auth/{route}", escape(&plugin.id));
    let result = if task.active() {
        task.http.send("POST", &path, &bytes)
    } else {
        Err("已取消登录")
    };
    bytes.fill(0);
    std::hint::black_box(bytes);
    let reply = result?;
    if route == "sms/send" {
        if reply["ok"] != true || reply["result"] == false || reply["result"]["ok"] == false {
            return Err("未能发送验证码，请检查号码和网络");
        }
    } else if reply["ok"] != true || reply["loggedIn"] != true {
        return Err("平台未确认登录");
    }
    Ok(())
}

pub(super) fn submit(task: &Task, plugin: &Plugin, mut input: Input) -> Result<()> {
    input.validate()?;
    let (route, body) = request(plugin, &input)?;
    post(task, plugin, route, body)
}

/// 离开作用域时覆写清空敏感令牌字节，避免残留在堆内存中。
pub(super) struct SecretText(String);

impl SecretText {
    pub(super) fn new(value: String) -> Self {
        Self(value)
    }
    pub(super) fn as_str(&self) -> &str {
        &self.0
    }
}

impl Drop for SecretText {
    fn drop(&mut self) {
        let mut bytes = std::mem::take(&mut self.0).into_bytes();
        bytes.fill(0);
        std::hint::black_box(bytes);
    }
}

fn authorize(
    task: &Task,
    dir: &Path,
    plugin: &Plugin,
    method: &Method,
    light: bool,
) -> std::result::Result<(), String> {
    verify(task, plugin).map_err(str::to_owned)?;
    let name = plain(&plugin.name, 65);
    let identity = format!(
        "来源  {}\n插件  {}",
        plain(&plugin.id, 256),
        plain(&plugin.package, 256)
    );
    let manual = manual_options(plugin);
    let choice = signin::choose(
        &plugin.id,
        &name,
        &identity,
        std::slice::from_ref(method),
        &manual,
        light,
        || task.active(),
        |input| submit(task, plugin, input),
    )
    .map_err(str::to_owned)?;
    if !task.active() {
        return Err("已取消登录".into());
    }
    match choice {
        Choice::Web => {
            task.deliver(|o| o.status = "请在独立授权窗口确认登录".into())
                .map_err(str::to_owned)?;
            let credential = SecretText::new(
                web::authorize(&plugin.id, &plugin.entry, light, || task.active())
                    .map_err(str::to_owned)?,
            );
            post(
                task,
                plugin,
                "cookie",
                Body::WebGrant {
                    cookie: credential.as_str(),
                    authorization_url: &plugin.entry,
                    plugin_id: &plugin.package,
                },
            )
            .map_err(str::to_owned)
        }
        Choice::Qr(channel) => qr::login(task, dir, plugin, &channel).map_err(str::to_owned),
        Choice::Local => local_auth::local_login(task, plugin, |methods| {
            let empty = ManualOptions::default();
            match signin::choose(
                &plugin.id,
                &name,
                &identity,
                methods,
                &empty,
                light,
                || task.active(),
                |_| Err("请选择账号"),
            )? {
                Choice::Account(i) => Ok(i),
                _ => Err("已取消登录"),
            }
        }),
        Choice::Account(_) => Err("请重新选择登录方式".into()),
        Choice::Done => Ok(()),
    }
}

#[cfg(test)]
pub(super) fn local_login(
    task: &Task,
    plugin: &Plugin,
    choose: impl FnOnce(&[Method]) -> Result<usize>,
) -> Result<()> {
    local_auth::local_login(task, plugin, choose).map_err(|_| "本机授权不可用，请选择其他方式")
}

// 保存打开时的插件身份和渠道，切换时不能让重排后的索引指向另一个平台。
pub struct SignIn {
    pub plugin: Plugin,
    pub method: Option<usize>,
    pub error: Option<String>,
    pub scanned: bool,
    pub busy: bool,
    pub site_opened: bool,
}

impl SignIn {
    fn new(plugin: Plugin) -> Self {
        Self {
            plugin,
            method: None,
            error: None,
            scanned: false,
            busy: false,
            site_opened: false,
        }
    }
    pub fn origin(&self) -> Option<String> {
        web::origin(&self.plugin.entry)
    }
    pub fn matches(&self, p: &Plugin) -> bool {
        p.enabled
            && !p.logged_in
            && p.can_login
            && !p.lx
            && self.plugin.id == p.id
            && self.plugin.package == p.package
            && self.plugin.version == p.version
            && self.plugin.methods == p.methods
            && self.plugin.entry == p.entry
            && self.plugin.web_url == p.web_url
            && self.plugin.player_origin == p.player_origin
    }
}

impl Online {
    pub fn login(&mut self, index: usize, light: bool) {
        if !self.ready {
            self.status = "插件服务尚未就绪，请稍后刷新".into();
            return;
        }
        let Some(plugin) = self
            .plugins
            .get(index)
            .filter(|p| p.enabled && p.can_login && !p.logged_in && !p.lx && !p.methods.is_empty())
            .cloned()
        else {
            self.status = "该插件未提供可用的登录方式".into();
            return;
        };
        if active::raise_for_source(&plugin.id) {
            self.status = "已将登录窗口置顶".into();
            return;
        }
        self.cancel_login();
        // 有授权回调时优先应用内授权。仅有官网和手动方式时先展示登录边界。
        let website_only = plugin.methods.iter().all(|m| matches!(m, Method::Website | Method::Manual));
        if let Some(web_idx) = plugin.methods.iter().position(|m| {
            *m == Method::Web || (website_only && *m == Method::Website)
        }) {
            let mut view = SignIn::new(plugin);
            view.method = Some(web_idx);
            self.sign_in = Some(view);
            self.status.clear();
            return;
        }
        let first = plugin
            .methods
            .iter()
            .position(|m| matches!(m, Method::Qr(..)))
            .or_else(|| (plugin.methods.len() == 1).then_some(0));
        self.sign_in = Some(SignIn::new(plugin));
        if let Some(i) = first {
            self.select_login(Some(i), light);
        }
    }

    pub fn select_login(&mut self, index: Option<usize>, light: bool) {
        let Some(view) = self.sign_in.as_ref() else {
            return;
        };
        if !self.ready || !self.plugins.iter().any(|p| view.matches(p)) {
            self.cancel_login();
            self.status = "平台状态已更新，请重新登录".into();
            return;
        }
        let plugin = view.plugin.clone();
        if index.is_some_and(|i| i >= plugin.methods.len()) {
            return;
        }
        if let Some(i) = index {
            let method = &plugin.methods[i];
            if matches!(
                method,
                Method::Web | Method::Manual | Method::Sms | Method::Password | Method::Local
            ) && active::raise_for_source(&plugin.id)
            {
                self.status = "已将登录窗口置顶".into();
                return;
            }
        }
        self.cancel_login();
        let Some(i) = index else {
            self.sign_in = Some(SignIn::new(plugin));
            self.status.clear();
            return;
        };
        let method = plugin.methods[i].clone();
        if method == Method::Website {
            let mut view = SignIn::new(plugin);
            view.method = Some(i);
            self.sign_in = Some(view);
            self.status.clear();
            return;
        }
        let keep_in_panel = matches!(method, Method::Qr(..) | Method::Web | Method::Local);
        if keep_in_panel {
            let mut view = SignIn::new(plugin.clone());
            view.method = Some(i);
            view.busy = matches!(method, Method::Web | Method::Local);
            self.sign_in = Some(view);
        }
        self.status = if matches!(method, Method::Local) {
            "正在检测本机客户端登录态…".into()
        } else {
            "正在准备登录…".into()
        };
        let dir = self.root.join("login");
        if !self.submit(Group::Login, move |task| {
            let result = authorize(task, &dir, &plugin, &method, light);
            task.deliver(move |o| {
                o.qr = None;
                o.qr_file = None;
                o.qr_refresh = None;
                if let Some(view) = &mut o.sign_in {
                    view.busy = false;
                }
                match result {
                    Ok(()) => {
                        o.sign_in = None;
                        o.suspend(&plugin.id);
                        o.mutated("登录成功");
                    }
                    Err(e) => {
                        if let Some(view) = &mut o.sign_in {
                            view.error = Some(e.clone());
                        }
                        o.status = e;
                    }
                }
            })
        }) {
            self.sign_in = None;
            self.status = "无法启动登录，请稍后重试".into();
        }
    }
}

#[cfg(test)]
mod tests;
