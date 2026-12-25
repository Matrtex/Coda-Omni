// 插件清单先本机后账号，远程目录仅由用户进入插件中心时加载。
use super::{
    array, engine::Group, plugin_web_auth_window as auth, string, transport::escape, valid_id,
    Online, Plugin, Result,
};
use serde_json::{json, Value};
use std::{fs, io::Read, os::windows::fs::MetadataExt, path::PathBuf};

impl Online {
    pub(super) fn sync_plugins(&mut self) {
        self.cancel(Group::Sources);
        self.submit(Group::Sources, |task| {
            let plugins = task.http.get("/api/plugins")?;
            let lx = task.http.get("/api/lx-sources")?;
            let base = installed(&plugins, &lx)?;
            let accounts = base.iter().any(|p| !p.lx && p.enabled);
            task.deliver(move |o| {
                if !o.selected.is_empty()
                    && !base
                        .iter()
                        .any(|p| p.id == o.selected && p.enabled && !p.lx)
                {
                    o.selected.clear();
                    o.clear_discovery();
                }
                o.replace_plugins(base);
                o.sync_catalog_state();
                o.load_home();
            })?;
            if accounts && task.active() {
                let summary = task.http.get("/api/auth/summary")?;
                task.deliver(move |o| {
                    o.replace_accounts(&summary);
                    o.load_library();
                })?;
            }
            Ok(())
        });
    }

    fn sync_catalog_state(&mut self) {
        let (count, details) = super::updates::reconcile_catalog_updates(
            &mut self.catalog,
            &mut self.plugins,
            self.updates.catalog_stale,
        );
        self.updates.count = count;
        self.updates.details = details;
    }

    pub fn refresh(&mut self) {
        if !self.ready {
            self.retry_catalog = true;
            if !self.root.as_os_str().is_empty() {
                self.start(self.root.clone());
            }
            return;
        }
        self.sync_plugins();
        self.cancel(Group::Hub);
        self.updates.catalog_gen = self.updates.catalog_gen.wrapping_add(1);
        self.updates.next_check = Some(std::time::Instant::now() + super::updates::RETRY_INTERVAL);
        let gen = self.updates.catalog_gen;
        self.submit(Group::Hub, move |task| {
            let root = task.http.get("/api/bootstrap?refresh=1")?;
            task.deliver(move |o| {
                if o.updates.catalog_gen != gen {
                    return;
                }
                if o.apply_hub(&root, false) && !o.updates.catalog_stale {
                    o.updates.next_check =
                        Some(std::time::Instant::now() + super::updates::CHECK_INTERVAL);
                }
            })
        });
    }

    pub(super) fn apply_hub(&mut self, root: &Value, keep_input: bool) -> bool {
        let stale = root["stale"] == true;
        let has_err = root["error"].is_string() && !string(&root["error"]).is_empty();
        if !root["availablePlatforms"].is_array() || (has_err && !stale) {
            self.status = "插件目录暂不可用，已保留已有列表".into();
            return false;
        }
        self.catalog = array(&root["availablePlatforms"])
            .filter_map(|v| {
                let id = string(&v["id"]);
                if !valid_id(&id) || !v["url"].is_string() {
                    return None;
                }
                Some(Plugin {
                    id,
                    name: string(&v["name"]),
                    version: string(&v["version"]),
                    installed_version: string(&v["installedVersion"]),
                    description: string(&v["description"]),
                    installed: v["installed"] == true,
                    enabled: v["enabled"] == true,
                    update: v["updateAvailable"] == true,
                    ..Default::default()
                })
            })
            .collect();
        if !keep_input {
            self.hub = string(&root["repoUrl"]);
        }
        self.accepted = root["disclaimerAccepted"] == true;
        self.updates.catalog_stale = stale;
        self.sync_catalog_state();
        self.status = if stale {
            "正在显示上次缓存的目录"
        } else {
            "插件目录已更新"
        }
        .into();
        true
    }

    pub fn configure(&mut self, hub: &str) {
        let hub = hub.trim().to_string();
        if !hub.is_empty() && auth::origin(&hub).is_none() {
            self.status = "请输入 HTTPS 插件目录地址，留空可恢复社区目录".into();
            return;
        }
        self.cancel(Group::Hub);
        self.updates.catalog_gen = self.updates.catalog_gen.wrapping_add(1);
        self.status = "正在连接插件目录…".into();
        self.submit(Group::Mutation, move |task| {
            let root = task.http.post(
                "/api/bootstrap/config",
                &json!({"repoUrl":hub,"reset":hub.is_empty()}),
            )?;
            task.deliver(move |o| {
                if o.apply_hub(&root, false) && !o.updates.catalog_stale {
                    o.updates.next_check =
                        Some(std::time::Instant::now() + super::updates::CHECK_INTERVAL);
                }
            })
        });
    }

    pub fn accept(&mut self) {
        self.cancel(Group::Hub);
        self.submit(Group::Mutation, |task| {
            let root = task
                .http
                .post("/api/bootstrap/disclaimer", &json!({"accepted":true}))?;
            if root["disclaimerAccepted"] != true {
                return Err("未能保存插件使用确认");
            }
            task.deliver(|o| {
                o.accepted = true;
                o.status = "已确认插件使用说明".into();
            })
        });
    }

    pub fn install(&mut self, index: usize) {
        let Some(plugin) = self.catalog.get(index) else {
            return;
        };
        if !self.accepted {
            self.status = "请先阅读并接受第三方插件使用说明".into();
            return;
        }
        if plugin.installed && !plugin.update {
            self.status = "当前插件已安装".into();
            return;
        }
        let id = plugin.id.clone();
        let hub = self.hub.clone();
        self.updates.catalog_gen = self.updates.catalog_gen.wrapping_add(1);
        self.status = "正在下载并校验插件…".into();
        self.submit(Group::Mutation, move |task| {
            let mut body = json!({
                "ids": [id],
                "force": false,
                "acceptDisclaimer": false
            });
            if !hub.is_empty() {
                body["repoUrl"] = json!(hub);
            }
            let root = task.http.post("/api/bootstrap/connect", &body)?;
            if root["ok"] == false
                || !array(&root["installed"]).any(|v| v == &id)
                || array(&root["failed"]).any(|x| x["id"] == id)
            {
                return Err("插件服务未确认安装，请检查目录或版本");
            }
            let stale = root["stale"] == true;
            task.deliver(move |o| {
                o.mutated(if stale {
                    "插件已安装（本次使用缓存目录）"
                } else {
                    "插件已安装"
                })
            })
        });
    }

    pub fn import(&mut self, path: PathBuf) -> bool {
        if !self.ready {
            return false;
        }
        self.status = "正在验证本地插件…".into();
        self.submit(Group::Mutation, move |task| {
            use std::path::{Component,Prefix};
            if !path.is_absolute() || !matches!(path.components().next(),Some(Component::Prefix(p)) if matches!(p.kind(),Prefix::Disk(_)|Prefix::VerbatimDisk(_))) {
                return Err("请选择本机磁盘上的插件文件");
            }
            let meta = path.symlink_metadata().map_err(|_| "无法读取插件信息")?;
            const MAX: u64 = 16 << 20;
            if !meta.is_file()
                || meta.file_attributes() & 0x400 != 0
                || !(1..=MAX).contains(&meta.len())
            {
                return Err("插件包必须是 16 MB 以内的本地文件");
            }
            let file = fs::File::open(&path).map_err(|_| "无法读取插件包")?;
            let mut data = Vec::new();
            file.take(MAX + 1)
                .read_to_end(&mut data)
                .map_err(|_| "读取插件失败")?;
            if data.len() as u64 > MAX {
                return Err("插件包过大");
            }
            match path
                .extension()
                .and_then(|s| s.to_str())
                .unwrap_or_default()
                .to_ascii_lowercase()
                .as_str()
            {
                "codaplugin" | "qplug" | "zip" => {
                    let root = task.http.send("POST", "/api/plugins/install-zip", &data)?;
                    if !root["plugin"]["id"].is_string() {
                        return Err("插件服务未确认安装");
                    }
                }
                "js" => {
                    let code = String::from_utf8(data).map_err(|_| "脚本必须为 UTF-8")?;
                    let filename = path
                        .file_name()
                        .and_then(|s| s.to_str())
                        .unwrap_or("custom.js");
                    let root = task
                        .http
                        .post("/api/lx-sources", &json!({"code":code,"filename":filename}))?;
                    if !root["source"]["id"].is_string() {
                        return Err("脚本安装失败");
                    }
                }
                _ => return Err("请使用 .codaplugin、.qplug、.zip 或 .js 插件文件"),
            }
            task.deliver(|o| o.mutated("本地插件已安装"))
        })
    }

    pub(super) fn mutated(&mut self, text: &'static str) {
        self.status = text.into();
        self.clear_discovery();
        self.reset_search();
        self.songs.clear();
        self.results.clear();
        self.sync_plugins();
    }

    pub fn toggle(&mut self, index: usize) {
        self.cancel_login();
        let Some(p) = self.plugins.get(index) else {
            return;
        };
        let (path, body) = if p.lx {
            (
                format!("/api/lx-sources/{}", escape(&p.id)),
                json!({"enabled":!p.enabled}),
            )
        } else {
            (
                format!("/api/plugins/{}/mode", escape(&p.package)),
                json!({"mode":if p.enabled {"disabled"} else {"enabled"}}),
            )
        };
        self.submit(Group::Mutation, move |task| {
            task.http.json("PATCH", &path, &body)?;
            task.deliver(|o| o.mutated("插件状态已更新"))
        });
    }

    pub fn uninstall(&mut self, index: usize) {
        self.cancel_login();
        let Some(p) = self.plugins.get(index) else {
            return;
        };
        let path = if p.lx {
            format!("/api/lx-sources/{}", escape(&p.id))
        } else {
            format!("/api/plugins/{}", escape(&p.package))
        };
        let target = (!p.lx).then(|| p.package.clone());
        self.submit(Group::Mutation, move |task| {
            let root = task.http.send("DELETE", &path, &[])?;
            if root["ok"] != true {
                return Err("未能卸载插件");
            }
            task.deliver(move |o| {
                if let Some(package) = target {
                    o.remove_package(&package);
                }
                o.mutated("插件已卸载");
            })
        });
    }

    pub fn logout(&mut self, index: usize) {
        self.cancel_login();
        let Some(p) = self.plugins.get(index).filter(|p| p.logged_in) else {
            return;
        };
        let id = p.id.clone();
        let path = format!("/api/sources/{}/auth/logout", escape(&p.id));
        self.submit(Group::Mutation, move |task| {
            let result = task.http.post(&path, &json!({}))?;
            if !string(&result["error"]).is_empty()
                || result["ok"] != true
                || result["loggedIn"] != false
            {
                return Err("未能确认退出账号，请刷新登录状态");
            }
            task.deliver(move |o| {
                o.invalidate(&id);
                o.mutated("已退出账号");
            })
        });
    }
}

fn installed(plugins: &Value, lx: &Value) -> Result<Vec<Plugin>> {
    if !plugins["plugins"].is_array() || !lx["sources"].is_array() {
        return Err("无法读取插件清单");
    }
    let mut items = Vec::new();
    for row in array(&plugins["plugins"]) {
        let package = string(&row["id"]);
        if !valid_id(&package) {
            continue;
        }
        let manifest = &row["manifest"];
        let mut name = string(&manifest["name"]);
        if name.is_empty() {
            name = string(&manifest["name"]["zh-Hans"]);
        }
        if name.is_empty() {
            name = package.clone();
        }
        let base = Plugin {
            name,
            id: package.clone(),
            package,
            version: string(&manifest["version"]),
            enabled: row["mode"] != "disabled",
            installed: true,
            ..Default::default()
        };
        let mut found = false;
        let registered = &row["registeredSources"];
        let sources = if !base.enabled && array(registered).next().is_none() {
            &manifest["sources"]
        } else {
            registered
        };
        for source in array(sources) {
            let id = string(&source["id"]);
            if !valid_id(&id) {
                continue;
            }
            let mut p = base.clone();
            p.id = id;
            let title = string(&source["name"]);
            if !title.is_empty() {
                p.name = title;
            }
            items.push(p);
            found = true;
        }
        if !found {
            items.push(base);
        }
    }
    for row in array(&lx["sources"]) {
        let id = string(&row["id"]);
        if valid_id(&id) {
            items.push(Plugin {
                id,
                name: string(&row["name"]),
                version: string(&row["version"]),
                lx: true,
                enabled: row["enabled"] == true,
                installed: true,
                ..Default::default()
            });
        }
    }
    items.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(items)
}
