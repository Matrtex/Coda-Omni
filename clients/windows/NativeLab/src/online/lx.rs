// LX 脚本的导入、注册确认与生命周期管理，URL 仅随本次请求交给本机 Bridge。
use super::{
    array,
    catalog::read_plugin,
    engine::{Group, Task},
    string,
    transport::escape,
    valid_id, Online, Plugin, Result,
};
use serde_json::{json, Value};
use std::path::PathBuf;

pub(super) fn record(row: &Value) -> Option<Plugin> {
    let id = string(&row["id"]);
    if !valid_id(&id) {
        return None;
    }
    let platforms: Vec<_> = array(&row["supportedPlatforms"])
        .map(string)
        .filter(|v| valid_id(v))
        .collect();
    let enabled = row["enabled"] == true;
    let description = if !enabled {
        "已停用".into()
    } else if row["lastError"].is_string() || platforms.is_empty() {
        "初始化失败，请检查脚本并重新导入".into()
    } else {
        format!("已启用 · {}", platforms.join(" / "))
    };
    Some(Plugin {
        id,
        name: string(&row["name"]),
        version: string(&row["version"]),
        description,
        order: 10_000,
        lx: true,
        installed: true,
        enabled,
        ..Default::default()
    })
}

fn registered(root: &Value) -> Result<()> {
    let row = &root["source"];
    if row["lastError"].is_string()
        || row["enabled"] != true
        || !valid_id(&string(&row["id"]))
        || !array(&row["supportedPlatforms"]).any(|v| valid_id(&string(v)))
    {
        return Err("LX 注册失败，请检查 inited 与 musicUrl 能力");
    }
    Ok(())
}

pub(super) fn message(body: &[u8]) -> &'static str {
    let value: Value = serde_json::from_slice(body).unwrap_or_default();
    let error = value["error"].as_str().unwrap_or("");
    for (key, hint) in [
        ("注册表", "LX 注册表不可读，请检查 lx-registry.json"),
        ("语法", "LX 脚本语法错误，请检查文件是否完整"),
        (
            "初始化超时",
            "LX 初始化超时，请检查 inited、request 或脚本循环",
        ),
        (
            "初始化",
            "LX 初始化失败，请检查 inited、request 与 musicUrl 声明",
        ),
        ("2 MB", "请选择非空且不超过 2 MB 的 UTF-8 JS 脚本"),
        ("下载", "LX 下载失败，请检查网络和 HTTPS 脚本直链"),
        ("公网", "请输入有效的公网 HTTPS 脚本地址"),
        ("保存", "LX 保存失败，请检查磁盘空间与写入权限"),
        ("丢失", "LX 脚本文件丢失，请重新导入"),
        ("最多同时", "最多同时启用 8 个 LX 脚本"),
        ("最多安装", "最多安装 32 个 LX 脚本"),
        ("已注销", "LX 已注销，脚本文件删除失败"),
    ] {
        if error.contains(key) {
            return hint;
        }
    }
    "LX 操作失败，请检查脚本或刷新列表"
}

impl Online {
    fn lx_action(
        &mut self,
        pending: &str,
        action: impl FnOnce(&Task) -> Result<&'static str> + Send + 'static,
    ) -> bool {
        self.lx_status = pending.into();
        let queued = self.submit(Group::Mutation, move |task| {
            let result = action(task);
            task.deliver(move |o| {
                o.lx_status = result.unwrap_or_else(|e| e).into();
                if result.is_ok() || o.lx_status.contains("已注销") {
                    o.sync_plugins();
                }
            })
        });
        if !queued {
            self.lx_status = "插件服务未就绪，请稍后重试".into();
        }
        queued
    }

    pub fn import_lx_url(&mut self, url: &str) {
        if !url.starts_with("https://") || url.len() > 2048 || url.contains(char::is_whitespace) {
            self.lx_status = "请输入有效的公网 HTTPS 脚本地址".into();
            return;
        }
        let url = url.to_owned();
        self.lx_action("正在下载并验证 LX 脚本…", move |task| {
            registered(&task.http.post("/api/lx-sources", &json!({"url":url}))?)?;
            Ok("LX 音源已注册并启用")
        });
    }

    pub(super) fn import_lx_file(&mut self, path: PathBuf) -> bool {
        self.lx_action("正在验证 LX 脚本…", move |task| {
            let code = String::from_utf8(read_plugin(&path, 2 << 20)?)
                .map_err(|_| "LX 脚本必须为 UTF-8")?;
            let filename = path
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("custom.js");
            registered(
                &task
                    .http
                    .post("/api/lx-sources", &json!({"code":code,"filename":filename}))?,
            )?;
            Ok("LX 音源已注册并启用")
        })
    }

    pub(super) fn change_lx(&mut self, id: String, enabled: Option<bool>) {
        self.lx_action("正在更新 LX 音源…", move |task| {
            let path = format!("/api/lx-sources/{}", escape(&id));
            if let Some(on) = enabled {
                let root = task.http.json("PATCH", &path, &json!({"enabled":on}))?;
                if root["source"]["id"] != id || root["source"]["enabled"] != on {
                    return Err("LX 状态更新失败");
                }
                if on {
                    registered(&root)?;
                }
                Ok(if on {
                    "LX 音源已启用"
                } else {
                    "LX 音源已停用"
                })
            } else {
                if task.http.send("DELETE", &path, &[])?["ok"] != true {
                    return Err("LX 删除失败");
                }
                Ok("LX 音源已删除")
            }
        });
    }
}
