// 仅操作独立 Bridge 的网络配置，草稿可先测后存，不向界面传递代理认证信息。
use super::{challenge, engine::Group, string, Online, Result};
use serde_json::{json, Value};

const API: &str = "/api/network/proxy";
const INVALID: &str = "请输入不带账号密码的代理地址和端口，例如 http://127.0.0.1:7890";

#[derive(Clone, PartialEq, Eq)]
struct Endpoint {
    protocol: String,
    host: String,
    port: u16,
}

impl Endpoint {
    fn parse(raw: &str) -> Result<Self> {
        let raw = raw.trim();
        let (scheme, authority) = raw.split_once("://").unwrap_or(("http", raw));
        let protocol = match scheme.to_ascii_lowercase().as_str() {
            "http" => "http",
            "https" => "https",
            "socks5" | "socks5h" => "socks5",
            _ => return Err(INVALID),
        };
        let authority = authority.strip_suffix('/').unwrap_or(authority);
        if authority.contains(['/', '?', '#'])
            || challenge::origin(&format!("https://{authority}")).is_none()
        {
            return Err(INVALID);
        }
        let (host, port) = authority.rsplit_once(':').ok_or(INVALID)?;
        if !port.bytes().all(|b| b.is_ascii_digit()) {
            return Err(INVALID);
        }
        Ok(Self {
            protocol: protocol.into(),
            host: host.to_ascii_lowercase(),
            port: port.parse().map_err(|_| INVALID)?,
        })
    }

    fn from_config(cfg: &Value) -> Result<Self> {
        let protocol = cfg["protocol"].as_str().ok_or(INVALID)?;
        let host = cfg["host"].as_str().ok_or(INVALID)?;
        let port = cfg["port"].as_u64().ok_or(INVALID)?;
        Self::parse(&format!("{protocol}://{host}:{port}"))
    }

    fn address(&self) -> String {
        format!("{}://{}:{}", self.protocol, self.host, self.port)
    }
}

#[derive(Clone)]
struct Config {
    mode: &'static str,
    global: bool,
    endpoint: Endpoint,
}

impl Config {
    fn read(data: &Value) -> Result<Self> {
        let cfg = &data["config"];
        let mode = match cfg["mode"].as_str() {
            Some("system") => "system",
            Some("direct") => "direct",
            Some("custom") => "custom",
            _ => return Err("无法识别代理模式"),
        };
        Ok(Self {
            mode,
            global: cfg["scope"] == "global",
            endpoint: Endpoint::from_config(cfg)?,
        })
    }

    // 只在后台构造请求，绝不把旧地址凭据转发给新地址。
    fn payload(&self, current: &Value) -> Value {
        let cfg = &current["config"];
        let same = Endpoint::from_config(cfg).as_ref() == Ok(&self.endpoint);
        let existing = |key: &str| {
            if same {
                cfg[key].as_str().unwrap_or_default()
            } else {
                ""
            }
        };
        json!({
            "mode": self.mode, "scope": if self.global { "global" } else { "overseas" },
            "protocol": self.endpoint.protocol, "host": self.endpoint.host,
            "port": self.endpoint.port, "username": existing("username"), "password": existing("password"),
        })
    }
}

#[derive(Default)]
pub struct ConfigState {
    draft: Option<Config>,
    pub busy: bool,
    pub dirty: bool,
    // 与临时测试提示分开保存，避免测试完成后将已生效的代理误报为直连。
    pub effective: Option<String>,
    pub message: String,
    pub probes: Vec<(String, bool)>,
}

impl ConfigState {
    pub fn mode(&self) -> &str {
        self.draft.as_ref().map_or("", |cfg| cfg.mode)
    }

    pub fn global(&self) -> bool {
        self.draft.as_ref().is_some_and(|cfg| cfg.global)
    }

    pub fn address(&self) -> String {
        self.draft
            .as_ref()
            .map_or_else(String::new, |cfg| cfg.endpoint.address())
    }

    pub fn change(&mut self, mode: Option<&'static str>, global: Option<bool>) {
        if self.busy {
            return;
        }
        if let Some(cfg) = self.draft.as_mut() {
            if mode.is_none_or(|next| next == cfg.mode)
                && global.is_none_or(|next| next == cfg.global)
            {
                return;
            }
            if let Some(mode) = mode {
                cfg.mode = mode;
            }
            if let Some(global) = global {
                cfg.global = global;
            }
            self.modified();
        }
    }

    fn modified(&mut self) {
        self.probes.clear();
        self.dirty = true;
        self.message = "草稿尚未应用，测试连接不会保存配置".into();
    }

    fn finish(&mut self, result: Result<Reply>) {
        self.busy = false;
        match result {
            Err(msg) => self.message = msg.into(),
            Ok(Reply::Config(cfg, effective)) => {
                self.effective = effective;
                self.draft = Some(cfg);
                self.dirty = false;
                self.probes.clear();
                self.message = if self.effective.is_some() {
                    "目前已启用代理"
                } else {
                    "目前使用直连"
                }
                .into();
            }
            Ok(Reply::Tests(rows)) => {
                self.probes = rows;
                self.message = if self.dirty {
                    "测试完成，草稿尚未应用"
                } else {
                    "测试完成"
                }
                .into();
            }
        }
    }
}

enum Reply {
    Config(Config, Option<String>),
    Tests(Vec<(String, bool)>),
}

fn effective_proxy(data: &Value) -> Option<String> {
    // 仅展示通过端点校验的地址。带有认证信息或额外路径时只显示启用状态。
    (data["active"] == true).then(|| {
        data["effectiveProxy"]
            .as_str()
            .and_then(|raw| Endpoint::parse(raw).ok())
            .map_or_else(|| "已启用".into(), |ep| ep.address())
    })
}

fn probes(data: &Value) -> Result<Reply> {
    let checks = data["checks"]
        .as_array()
        .or_else(|| data["probes"].as_array())
        .filter(|rows| !rows.is_empty())
        .ok_or("没有收到检测结果")?;
    let rows = checks
        .iter()
        .take(8)
        .map(|v| {
            let ok = v["ok"] == true;
            let name = string(&v["name"]).replace("国内直连通道", "国内通道");
            let path = if v["viaProxy"] == true {
                "代理"
            } else {
                "直连"
            };
            let status = v["status"].as_u64().unwrap_or(0);
            let detail = if ok {
                v["latencyMs"]
                    .as_u64()
                    .map(|ms| format!("{ms} ms"))
                    .unwrap_or_else(|| "正常".into())
            } else if status > 0 {
                format!("HTTP {status}")
            } else if v["detail"] == "连接超时" {
                "连接超时".into()
            } else {
                "无法连接".into()
            };
            (format!("{name}    {path}    {detail}"), ok)
        })
        .collect();
    Ok(Reply::Tests(rows))
}

#[derive(Copy, Clone, PartialEq)]
enum Work {
    Load,
    Save,
    Test,
}

impl Online {
    pub fn set_proxy_url(&mut self, text: &str) {
        if self.proxy.busy {
            return;
        }
        if let Some(cfg) = self.proxy.draft.as_mut() {
            match Endpoint::parse(text) {
                Ok(endpoint) => {
                    cfg.endpoint = endpoint;
                    cfg.mode = "custom";
                    self.proxy.modified();
                }
                Err(e) => self.proxy.message = e.into(),
            }
        }
    }

    pub fn load_proxy(&mut self) {
        if !self.proxy.dirty {
            self.proxy_request(Work::Load);
        }
    }

    pub fn reset_proxy(&mut self) {
        self.proxy_request(Work::Load);
    }

    pub fn apply_proxy(&mut self, test: bool) {
        self.proxy_request(if test { Work::Test } else { Work::Save });
    }

    fn proxy_request(&mut self, work: Work) {
        if self.proxy.busy {
            return;
        }
        let draft = self.proxy.draft.clone();
        if work != Work::Load && draft.is_none() {
            return;
        }
        if !self.ready {
            self.proxy.message = "插件服务尚未就绪，可稍后刷新".into();
            return;
        }
        self.proxy.busy = true;
        self.proxy.probes.clear();
        self.proxy.message = match work {
            Work::Load => "正在读取配置…",
            Work::Save => "正在应用配置…",
            Work::Test => "正在测试连接…",
        }
        .into();
        if !self.submit(Group::Mutation, move |task| {
            let result = (|| -> Result<Reply> {
                let mut current = task.http.get(API)?;
                if work != Work::Load {
                    let payload = draft.ok_or("请先读取配置")?.payload(&current);
                    if work == Work::Test {
                        return probes(&task.http.post("/api/network/proxy/test", &payload)?);
                    }
                    current = task.http.json("PUT", API, &payload)?;
                    if current["ok"] != true {
                        return Err("配置没有保存，请检查地址并重试");
                    }
                }
                Ok(Reply::Config(
                    Config::read(&current)?,
                    effective_proxy(&current),
                ))
            })();
            task.deliver(move |o| o.proxy.finish(result))
        }) {
            self.proxy.finish(Err("服务繁忙，请稍后重试"));
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> Value {
        json!({"config":{
            "mode":"custom", "scope":"overseas", "protocol":"socks5", "host":"[::1]",
            "port":1080, "username":"fixture", "password":"dummy"
        }})
    }

    #[test]
    fn active_proxy_survives_probe_and_hides_credentials() {
        let mut cfg = Config::read(&fixture()).unwrap();
        cfg.mode = "system";
        let mut state = ConfigState::default();
        let mut data = json!({"active":true,"effectiveProxy":"http://127.0.0.1:1080"});
        state.finish(Ok(Reply::Config(cfg, effective_proxy(&data))));
        state.change(Some("system"), None);
        assert!(!state.dirty);
        state.finish(Ok(Reply::Tests(vec![("正常".into(), true)])));
        assert_eq!(state.effective.as_deref(), Some("http://127.0.0.1:1080"));
        state.finish(Err("连接超时"));
        assert_eq!(state.effective.as_deref(), Some("http://127.0.0.1:1080"));
        data["effectiveProxy"] = json!("http://user:***@localhost:1080");
        assert_eq!(effective_proxy(&data).as_deref(), Some("已启用"));
        data["active"] = json!(false);
        assert_eq!(effective_proxy(&data), None);
    }

    #[test]
    fn proxy_address_requires_host_port_without_credentials() {
        for input in [
            "",
            "localhost",
            "http://localhost:0",
            "localhost:65536",
            "file://a:1",
            "http://a:b@host:8080",
            "127.0.0.1:80/test",
            "localhost:80?q",
            "localhost:1#2",
            "[::1]",
            "127.0.0.1:80:90",
            "[::1]:+2",
        ] {
            assert!(Endpoint::parse(input).is_err(), "{input}");
        }
        for (input, expected) in [
            (" 127.0.0.1:7890 ", "http://127.0.0.1:7890"),
            ("HTTPS://EXAMPLE.test:443/", "https://example.test:443"),
            ("socks5h://[::1]:1080", "socks5://[::1]:1080"),
        ] {
            assert_eq!(Endpoint::parse(input).unwrap().address(), expected);
        }
    }

    #[test]
    fn proxy_credentials_never_follow_a_changed_destination() {
        let original = fixture();
        let mut cfg = Config::read(&original).unwrap();
        assert_eq!(cfg.endpoint.address(), "socks5://[::1]:1080");
        assert_eq!(cfg.payload(&original), original["config"]);
        cfg.global = true;
        cfg.endpoint = Endpoint::parse("https://[::1]:1080").unwrap();
        let payload = cfg.payload(&original);
        assert_eq!(payload["scope"], "global");
        assert_eq!(payload["username"], "");
        assert_eq!(payload["password"], "");
    }

    #[test]
    fn proxy_draft_survives_save_failure_and_ignores_invalid_input() {
        let mut host = Online::default();
        host.proxy.finish(Ok(Reply::Config(
            Config::read(&fixture()).unwrap(),
            Some("socks5://[::1]:1080".into()),
        )));
        host.set_proxy_url("http://user:secret@example.test:80");
        assert!(!host.proxy.dirty);
        assert!(!host.proxy.message.contains("secret"));
        assert_eq!(host.proxy.address(), "socks5://[::1]:1080");
        host.set_proxy_url("127.0.0.1:7890");
        host.proxy.change(None, Some(true));
        host.proxy.busy = true;
        host.proxy.change(Some("direct"), None);
        host.proxy.finish(Err("失败"));
        assert!(!host.proxy.busy && host.proxy.dirty && host.proxy.global());
        assert_eq!(host.proxy.mode(), "custom");
        assert_eq!(host.proxy.address(), "http://127.0.0.1:7890");
    }

    #[test]
    fn proxy_tests_report_individual_failures_without_reflecting_raw_errors() {
        for key in ["checks", "probes"] {
            let reply = json!({"ok":false, (key):[
                {"name":"外部通道","ok":false,"status":403,"viaProxy":true,"detail":"dummy"},
                {"name":"国内直连通道","ok":true,"latencyMs":7,"viaProxy":true}
            ]});
            let Reply::Tests(rows) = probes(&reply).unwrap() else {
                panic!()
            };
            assert_eq!(rows[0], ("外部通道    代理    HTTP 403".into(), false));
            assert_eq!(rows[1], ("国内通道    代理    7 ms".into(), true));
        }
    }
}
