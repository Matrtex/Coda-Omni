// 插件清单先本机后账号，远程目录仅由用户进入插件中心时加载。
use super::{
    array, engine::Group, plugin_web_auth_window as auth, priority::DEFAULT_PLUGIN_ORDER, string,
    transport::escape, valid_id, Online, Plugin, Result,
};
use serde_json::{json, Value};
use std::{
    fs,
    hash::{DefaultHasher, Hash, Hasher},
    io::Read,
    os::windows::fs::MetadataExt,
    path::PathBuf,
};

fn catalog_icon(item: &Value, repo: &Value) -> Option<String> {
    // Bridge 已按每个目录的来源解析相对路径。仅接受显式图片地址，绝不回退到安装包。
    let url = item["iconUrl"].as_str()?;
    auth::origin(url)?;
    let path = url.split('?').next()?;
    let (_, file) = path.strip_prefix("https://")?.split_once('/')?;
    let (_, ext) = file.rsplit_once('.')?;
    if !matches!(
        ext.to_ascii_lowercase().as_str(),
        "png" | "jpg" | "jpeg" | "webp"
    ) || ["url", "downloadUrl", "fallbackUrl"].iter().any(|&field| {
        item[field]
            .as_str()
            .and_then(|s| s.split(['?', '#']).next())
            == Some(path)
    }) {
        return None;
    }

    // URL 片段只参与客户端和 Bridge 的图片缓存键，不改写上游签名查询串。
    let mut key = DefaultHasher::new();
    repo.as_str().hash(&mut key);
    for field in ["catalogUrl", "id", "version", "sha256"] {
        item[field].as_str().hash(&mut key);
    }
    let target = format!("{url}#catalog-{:016x}", key.finish());
    let route = format!("/api/proxy/image?url={}", escape(&target));
    (route.len() <= 8192).then_some(route)
}

pub(super) fn read_plugin(path: &std::path::Path, max: u64) -> Result<Vec<u8>> {
    use std::path::{Component,Prefix};
    if !path.is_absolute() || !matches!(path.components().next(),Some(Component::Prefix(p)) if matches!(p.kind(),Prefix::Disk(_)|Prefix::VerbatimDisk(_))) {
        return Err("请选择本机磁盘上的插件文件");
    }
    let meta = path.symlink_metadata().map_err(|_| "无法读取插件信息")?;
    if !meta.is_file()
        || meta.file_attributes() & 0x400 != 0
        || !(1..=max).contains(&meta.len())
    {
        return Err(if max == 2 << 20 { "请选择非空且不超过 2 MB 的本地 JS 脚本" } else { "插件包必须是 16 MB 以内的本地文件" });
    }
    let file = fs::File::open(path).map_err(|_| "无法读取插件包")?;
    let mut data = Vec::new();
    file.take(max + 1)
        .read_to_end(&mut data)
        .map_err(|_| "读取插件失败")?;
    if data.len() as u64 > max {
        return Err("插件包过大");
    }
    Ok(data)
}

impl Online {
    pub(super) fn sync_plugins(&mut self) {
        self.cancel(Group::Sources);
        self.submit(Group::Sources, |task| {
            let plugins = task.http.get("/api/plugins")?;
            let lx = task.http.get("/api/lx-sources")?;
            let base = installed(&plugins, &lx)?;
            let lx_unreadable = lx["registryError"].is_string();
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
                if lx_unreadable { o.lx_status = "LX 注册表不可读，请检查 lx-registry.json".into(); }
                o.replace_plugins(base);
                o.sync_diag_plugins();
                o.sync_catalog_state();
                o.load_home();
                if !accounts { o.probe_likes_total(); }
            })?;
            if accounts && task.active() {
                let summary = task.http.get("/api/auth/summary")?;
                task.deliver(move |o| {
                    o.replace_accounts(&summary);
                    o.load_library();
                    o.probe_likes_total();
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
            if !keep_input {
                if root["repoUrl"].is_string() {
                    self.hub = string(&root["repoUrl"]);
                }
                self.status = super::updates::hub_failure_message(root, false);
            }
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
                    icon: catalog_icon(v, &root["repoUrl"]).unwrap_or_default(),
                    order: super::results::parse_order(&v["order"], DEFAULT_PLUGIN_ORDER),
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
        self.apply_force_update_status(&root["pluginUpdateStatus"]);
        self.sync_catalog_state();
        if !stale && super::results::sync_catalog_orders(&mut self.plugins, &self.catalog) {
            self.apply_source_order();
            self.search_cache.clear_aggregate();
        }
        if !keep_input {
            self.status = if stale { "正在显示上次缓存的目录" } else { "插件目录已更新" }.into();
        }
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
        if path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("js")) {
            return self.import_lx_file(path);
        }
        self.status = "正在验证本地插件…".into();
        self.submit(Group::Mutation, move |task| {
            let data = read_plugin(&path, 16 << 20)?;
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
        if p.lx {
            self.change_lx(p.id.clone(), Some(!p.enabled));
            return;
        }
        let path = format!("/api/plugins/{}/mode", escape(&p.package));
        let body = json!({"mode":if p.enabled {"disabled"} else {"enabled"}});
        self.submit(Group::Mutation, move |task| {
            task.http.json("PATCH", &path, &body)?;
            task.deliver(|o| o.mutated("插件状态已更新"))
        });
    }

    pub fn set_native_addon_approved(&mut self, index: usize, approved: bool) {
        let Some(p) = self.plugins.get(index).filter(|p| !p.lx && p.has_native_addon) else { return };
        let path = format!("/api/plugins/{}/native-addon", escape(&p.package));
        let body = json!({ "approved": approved });
        self.submit(Group::Mutation, move |task| {
            let root = task.http.json("PATCH", &path, &body)?;
            if !root["plugin"]["id"].is_string() { return Err("插件服务未确认原生扩展授权状态"); }
            let msg = if approved { "已启用原生扩展模块授权" } else { "已停用原生扩展模块授权" };
            task.deliver(move |o| o.mutated(msg))
        });
    }

    pub fn uninstall(&mut self, index: usize) {
        self.cancel_login();
        let Some(p) = self.plugins.get(index) else {
            return;
        };
        if p.lx {
            self.change_lx(p.id.clone(), None);
            return;
        }
        let path = format!("/api/plugins/{}", escape(&p.package));
        let package = p.package.clone();
        self.submit(Group::Mutation, move |task| {
            let root = task.http.send("DELETE", &path, &[])?;
            if root["ok"] != true {
                return Err("未能卸载插件");
            }
            task.deliver(move |o| {
                o.remove_package(&package);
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

pub(super) fn installed(plugins: &Value, lx: &Value) -> Result<Vec<Plugin>> {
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
        let fallback = if row["format"] == "qplug" { 200 } else { DEFAULT_PLUGIN_ORDER };
        let order = super::results::parse_order(&manifest["order"], fallback);
        let has_native_addon = row["hasNativeAddon"] == true;
        let native_addon_approved = has_native_addon && row["nativeAddonApproved"] == true;
        let native_addon_error = if has_native_addon { string(&row["nativeAddonError"]) } else { String::new() };
        let base = Plugin {
            name, id: package.clone(), package, version: string(&manifest["version"]),
            order, enabled: row["mode"] != "disabled", installed: true,
            has_native_addon, native_addon_approved, native_addon_error, ..Default::default()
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
            let profile = source.get("profile").filter(|v| v.is_object()).or_else(|| {
                array(&manifest["sources"])
                    .find(|v| v["id"] == id)?
                    .get("profile")
            });
            if let Some(profile) = profile {
                p.levels = super::quality::parse_catalog(profile).options;
                p.fixed_quality = profile["supportsQualitySwitch"] == false;
            }
            p.player_origin = super::web_player::declared_origin(manifest, &id);
            p.id = id;
            p.order = super::results::parse_order(&source["order"], order);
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
    items.extend(array(&lx["sources"]).filter_map(super::lx::record));
    super::sort_plugins_by_priority(&mut items, "", &[]);
    Ok(items)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_icon_keeps_signed_url_and_tracks_revisions() {
        let mut online = Online::default();
        let mut root = json!({
            "repoUrl": "https://repo.example.test/catalog.json",
            "availablePlatforms": [{
                "id": "sample", "version": "1.0", "url": "https://repo.example.test/a.codaplugin",
                "iconUrl": "https://cdn.example.test/a.PNG?sig=x%2Fy&size=48"
            }]
        });
        assert!(online.apply_hub(&root, false));
        let entry = &online.catalog[0];
        assert!(!entry.installed && entry.avatar.is_empty() && online.plugins.is_empty());
        let icon = entry.icon.clone();
        assert!(icon.starts_with(
            "/api/proxy/image?url=https%3A%2F%2Fcdn.example.test%2Fa.PNG%3Fsig%3Dx%252Fy%26size%3D48%23catalog-"
        ));
        root["stale"] = json!(true);
        assert!(online.apply_hub(&root, true));
        assert_eq!(online.catalog[0].icon, icon);
        assert!(!online.apply_hub(&json!({"error":"offline"}), false));
        assert_eq!(online.catalog[0].icon, icon);
        root["repoUrl"] = json!("https://other.example.test/catalog.json");
        root["stale"] = json!(false);
        assert!(online.apply_hub(&root, false));
        assert_ne!(online.catalog[0].icon, icon);
        for (field, value) in [
            ("version", "1.1"),
            ("sha256", "new-digest"),
            ("catalogUrl", "https://other.example.test/catalog.json"),
            ("iconUrl", "https://other.example.test/b.webp"),
        ] {
            let old = online.catalog[0].icon.clone();
            root["availablePlatforms"][0][field] = json!(value);
            assert!(online.apply_hub(&root, true));
            assert_ne!(online.catalog[0].icon, old);
            assert!(!online.catalog[0].icon.is_empty());
        }
        assert!(online.apply_hub(&json!({"availablePlatforms":[]}), false));
        assert!(online.catalog.is_empty());
    }

    #[test]
    fn catalog_icon_never_falls_back_to_a_package_or_local_route() {
        let mut item = json!({"url": "https://example.test/path.png?download"});
        assert!(catalog_icon(&item, &Value::Null).is_none());
        for icon in [
            "",
            "icons/a.png",
            "/api/plugins/pack/icon",
            "/api/proxy/image?url=https://example.test/a.png",
            "file:///C:/a.png",
            "http://example.test/a.png",
            "https://user@example.test/a.png",
            "https://example.test/a.png#other",
            "https://example.test/a.codaplugin?filename=a.png",
            "https://example.test/a.zip",
            "https://example.test/a.svg",
            "https://example.test/path.png",
        ] {
            item["iconUrl"] = json!(icon);
            assert!(catalog_icon(&item, &Value::Null).is_none(), "{icon}");
        }
    }

    #[test]
    #[ignore = "需要配套 Bridge 和指定的 HTTPS 测试目录，仅加载目录及其公开图片"]
    fn catalog_icons_decode_without_installation() {
        use crate::online::{
            challenge,
            tests::{drain, TempDir},
        };
        use std::time::{Duration, Instant};
        let Some(repo) = std::env::var("TEST_LAB_ICON_CATALOG")
            .ok()
            .filter(|url| !url.trim().is_empty())
        else {
            eprintln!("未指定 TEST_LAB_ICON_CATALOG，跳过联网验证");
            return;
        };
        let exe = PathBuf::from(std::env::var_os("TEST_LAB_BRIDGE").expect("需要配套 Bridge"));
        assert!(challenge::origin(&repo).is_some());
        let temp = TempDir(
            std::env::temp_dir().join(format!("Coda-Icons-{}", challenge::nonce().unwrap())),
        );
        fs::create_dir(&temp.0).unwrap();
        let mut online = Online::default();
        online.launch(exe, temp.0.clone());
        drain(&mut online);
        assert!(
            online.ready && online.plugins.is_empty(),
            "{}",
            online.status
        );
        online.configure(&repo);
        drain(&mut online);
        assert!(!online.catalog.is_empty(), "{}", online.status);
        let mut covers = crate::covers::Covers::default();
        let mut decoded = 0;
        for index in 0..online.catalog.len() {
            let icon = online.catalog[index].icon.clone();
            assert!(!icon.is_empty(), "目录第 {index} 项缺少可用图标");
            assert!(online.cover(&icon).is_none());
            drain(&mut online);
            let path = online.cover(&icon).expect("图标代理读取失败");
            assert_eq!(online.cover(&icon).as_ref(), Some(&path));
            let id = index | (1usize << (usize::BITS - 1));
            covers.request(id, &path);
            let start = Instant::now();
            loop {
                if let Some((key, result)) = covers.poll() {
                    assert_eq!(key, id);
                    assert!(result.pixels.width > 0 && result.pixels.height > 0);
                    decoded += 1;
                    break;
                }
                assert!(!covers.missing(id) && start.elapsed() < Duration::from_secs(5));
                std::thread::sleep(Duration::from_millis(5));
            }
        }
        online.sync_plugins();
        drain(&mut online);
        assert!(!online.accepted && online.plugins.is_empty());
        assert!(online
            .catalog
            .iter()
            .all(|p| !p.installed && p.avatar.is_empty()));
        if std::env::var_os("CODA_QA_FRAMES").is_some() {
            crate::online::tests::platform_ui::capture_catalog(online).unwrap();
        }
        eprintln!("目录中 {decoded} 项图标均经过 Bridge 下载与 WIC 解码，未安装插件");
    }
}
