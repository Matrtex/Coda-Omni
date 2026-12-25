// 根据插件声明生成可用授权方式，提交前再次核对来源、所属包与当前会话。
use super::{
    array,
    engine::{Group, Task},
    plugin_web_auth_window as web, qr, string,
    transport::escape,
    valid_id, Online, Plugin, Result,
};
use crate::signin::{self, Choice, Input, Method};
use serde::Serialize;
use serde_json::Value;
use std::path::Path;

fn plain(text: &str, max: usize) -> String {
    text.chars()
        .filter(|ch| {
            !ch.is_control() && !matches!(ch,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}')
        })
        .take(max)
        .collect()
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
    if web::origin(&entry).is_some() {
        p.entry = entry;
        p.methods.push(Method::Web);
    }
    if a["qr"] == true {
        let mut explicit = false;
        for channel in array(&a["qrChannels"]).take(64) {
            explicit = true;
            let id = string(&channel["id"]);
            if !valid_id(&id)
                || p.methods
                    .iter()
                    .any(|m| matches!(m,Method::Qr(key,_) if key==&id))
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
enum Body<'a> {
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

fn post(task: &Task, plugin: &Plugin, route: &str, body: Body<'_>) -> Result<()> {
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

fn authorize(task: &Task, dir: &Path, plugin: &Plugin, method: &Method, light: bool) -> Result<()> {
    verify(task, plugin)?;
    let name = plain(&plugin.name, 65);
    let identity = format!(
        "来源  {}\n插件  {}",
        plain(&plugin.id, 256),
        plain(&plugin.package, 256)
    );
    let choice = signin::choose(
        &name,
        &identity,
        std::slice::from_ref(method),
        light,
        || task.active(),
        |input| submit(task, plugin, input),
    )?;
    if !task.active() {
        return Err("已取消登录");
    }
    match choice {
        Choice::Web => {
            task.deliver(|o| o.status = "请在独立授权窗口确认登录".into())?;
            let credential = web::authorize(&plugin.entry, || task.active())?;
            post(
                task,
                plugin,
                "cookie",
                Body::Credential {
                    cookie: &credential,
                },
            )
        }
        Choice::Qr(channel) => qr::login(task, dir, plugin, &channel),
        Choice::Local => local_login(task, plugin, |methods| {
            match signin::choose(
                &name,
                &identity,
                methods,
                light,
                || task.active(),
                |_| Err("请选择账号"),
            )? {
                Choice::Account(i) => Ok(i),
                _ => Err("已取消登录"),
            }
        }),
        Choice::Account(_) => Err("请重新选择登录方式"),
        Choice::Done => Ok(()),
    }
}

// 仅在用户主动选择快捷登录后查询插件。临时会话留在当前任务内，界面只接收账号标签和下标。
pub(super) fn local_login(
    task: &Task,
    plugin: &Plugin,
    choose: impl FnOnce(&[Method]) -> Result<usize>,
) -> Result<()> {
    if !plugin.methods.contains(&Method::Local) {
        return Err("该插件未声明快捷登录");
    }
    verify(task, plugin)?;
    let row = task.http.get(&format!(
        "/api/sources/{}/auth/local-accounts",
        escape(&plugin.id)
    ))?;
    let token = row["sessionToken"].as_str().unwrap_or("");
    if row["supported"] != true
        || row["protocolAvailable"] != true
        || token.trim().is_empty()
        || token.len() > 8192
    {
        return Err("本机授权不可用，请选择其他方式");
    }
    let mut ids = Vec::new();
    let mut options = Vec::new();
    for account in array(&row["accounts"]).take(32) {
        let Some(id) = account["uin"].as_str().filter(|v| valid_id(v)) else {
            continue;
        };
        if ids.contains(&id) {
            continue;
        }
        let name = plain(&string(&account["nickname"]), 36);
        let suffix = id
            .chars()
            .rev()
            .take(4)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect::<String>();
        options.push(Method::Account(
            ids.len(),
            format!("{name}  ·  尾号 {suffix}"),
        ));
        ids.push(id);
    }
    if ids.is_empty() || !task.active() {
        return Err("未找到可授权的本机账号");
    }
    let index = choose(&options)?;
    let id = ids.get(index).ok_or("请选择可用账号")?;
    post(
        task,
        plugin,
        "local-quick",
        Body::Local {
            uin: id,
            session_token: token,
        },
    )
}
// 保存打开时的插件身份和渠道，切换时不能让重排后的索引指向另一个平台。
pub struct SignIn {
    pub plugin: Plugin,
    pub method: Option<usize>,
    pub error: Option<&'static str>,
    pub scanned: bool,
}

impl SignIn {
    fn new(plugin: Plugin) -> Self {
        Self {
            plugin,
            method: None,
            error: None,
            scanned: false,
        }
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
        self.cancel_login();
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
        self.cancel_login();
        let Some(i) = index else {
            self.sign_in = Some(SignIn::new(plugin));
            self.status.clear();
            return;
        };
        let method = plugin.methods[i].clone();
        if matches!(method, Method::Qr(..)) {
            let mut view = SignIn::new(plugin.clone());
            view.method = Some(i);
            self.sign_in = Some(view);
        }
        self.status = "正在准备登录…".into();
        let dir = self.root.join("login");
        if !self.submit(Group::Login, move |task| {
            let result = authorize(task, &dir, &plugin, &method, light);
            task.deliver(move |o| {
                o.qr = None;
                o.qr_file = None;
                o.qr_refresh = None;
                match result {
                    Ok(()) => {
                        o.sign_in = None;
                        o.suspend(&plugin.id);
                        o.mutated("登录成功");
                    }
                    Err(e) => {
                        if let Some(view) = &mut o.sign_in {
                            view.error = Some(e);
                        }
                        o.status = e.into();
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
mod tests {
    use super::*;
    use serde_json::json;
    fn plugin() -> Plugin {
        Plugin {
            id: "alpha".into(),
            package: "test-pack".into(),
            enabled: true,
            ..Default::default()
        }
    }
    fn summary(auth: Value) -> Value {
        json!({"platforms":[{"source":{"id":"alpha","pluginId":"test-pack"},"auth":auth}]})
    }
    #[test]
    fn methods_are_strictly_declared_and_channeled() {
        let mut p = plugin();
        let state = summary(json!({
            "loggedIn":false,"supported":true,"qr":true,
            "qrChannels":[{"id":"one","label":"应用扫码"},{"id":"one","name":"重复"},{"id":"two","name":"网页扫码"},{"id":"../bad"}],
            "localQuick":true, "password":true, "sms":true, "cookie":true, "webLoginAuthorizeUrl":"https://login.example.test/"
        }));
        assert!(account(&mut p, &state));
        assert_eq!(
            p.auth_hint(),
            "网页授权 / 扫码 · 应用扫码 / 扫码 · 网页扫码 / 本机快捷登录 / 短信验证 / 账号密码 / 手动凭据"
        );
        assert!(p.can_login);
        assert!(p
            .methods
            .contains(&Method::Qr("two".into(), "网页扫码".into())));
        let local_only = summary(json!({"loggedIn":false,"supported":true,"localQuick":true}));
        assert!(account(&mut p, &local_only));
        assert!(p.can_login && p.methods == [Method::Local]);
        let unsupported = summary(json!({"loggedIn":false,"supported":true,"localQuick":false,
            "webLoginAuthorizeUrl":"http://example.test", "qr":true,"qrChannels":[{"id":".."}]}));
        assert!(account(&mut p, &unsupported));
        assert!(!p.can_login);
        assert!(p.methods.is_empty());
        let mut duplicate = state.clone();
        duplicate["platforms"]
            .as_array_mut()
            .unwrap()
            .push(state["platforms"][0].clone());
        assert!(!account(&mut p, &duplicate));
        assert!(!p.can_login);
    }

    #[test]
    fn public_profile_reset_on_logout_and_no_secret_fields_reflected() {
        let mut p = plugin();
        let state = summary(json!({
            "loggedIn":true,"supported":true,"profile":{"id":"17","nickname":"试听\n用户","avatar":"http://images.example.test/avatar"},
            "membership":{"label":"已订阅"},"description":"模拟资料","updatedAt":17,
            "iconUrl":"file:///C:/demo.png","credentials":{"test":"fixture"},"password":true
        }));
        assert!(account(&mut p, &state));
        assert_eq!(p.nickname, "试听用户");
        assert_eq!(p.avatar, "https://images.example.test/avatar");
        assert_eq!(p.membership, "已订阅");
        assert!(p.icon.is_empty());
        assert_eq!(
            icon(&json!("/api/plugins/test-pack/icon"), "test-pack"),
            "/api/plugins/test-pack/icon"
        );
        assert!(icon(&json!("/api/plugins/other/icon"), "test-pack").is_empty());
        assert_eq!(p.auth_hint(), "账号密码");
        let mut o = Online::default();
        o.plugins.push(p);
        o.invalidate("alpha");
        let p = &o.plugins[0];
        assert!(
            !p.logged_in && p.nickname.is_empty() && p.avatar.is_empty() && p.membership.is_empty()
        );
        assert!(p.owner.is_empty() && p.epoch.is_empty());
    }

    #[test]
    fn disabled_methods_cannot_submit_and_sms_sender_excludes_code() {
        let mut p = plugin();
        let input = Input {
            method: Method::Sms,
            send_sms: true,
            account: "13800000000".into(),
            secret: "not-sent".into(),
            country: "86".into(),
        };
        assert!(request(&p, &input).is_err());
        assert!(account(
            &mut p,
            &summary(json!({"loggedIn":false,"supported":true,"sms":true}))
        ));
        let (path, body) = request(&p, &input).unwrap();
        assert_eq!(path, "sms/send");
        assert_eq!(
            serde_json::to_value(body).unwrap(),
            json!({"phone":"13800000000","countryCode":"86"})
        );
    }
}
