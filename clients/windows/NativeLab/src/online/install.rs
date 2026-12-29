// 插件包按目录标识跟踪下载及重试状态，多音源包只提交一次。
use super::{array, engine::Group, Online};
use serde_json::json;
impl Online {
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
        if !self.installing.insert(id.clone()) {
            return;
        }
        let hub = self.hub.clone();
        self.updates.catalog_gen = self.updates.catalog_gen.wrapping_add(1);
        self.status = "正在下载并校验插件…".into();
        let package = id.clone();
        if !self.submit(Group::Mutation, move |task| {
            let result = (|| {
                let mut body = json!({"ids":[id],"force":false,"acceptDisclaimer":false});
                if !hub.is_empty() {
                    body["repoUrl"] = json!(hub);
                }
                let root = task.http.post("/api/bootstrap/connect", &body)?;
                if root["ok"] == false
                    || !array(&root["installed"]).any(|v| v == &id)
                    || array(&root["failed"]).any(|v| v["id"] == id)
                {
                    return Err("插件服务未确认安装，请检查目录或版本");
                }
                Ok(root["stale"] == true)
            })();
            task.deliver(move |o| {
                o.installing.remove(&id);
                match result {
                    Ok(stale) => {
                        o.failed_installs.remove(&id);
                        o.mutated(if stale {
                            "插件已安装（本次使用缓存目录）"
                        } else {
                            "插件已安装"
                        });
                    }
                    Err(e) => {
                        o.failed_installs.insert(id);
                        o.status = e.into();
                    }
                }
            })
        }) {
            self.installing.remove(&package);
            self.failed_installs.insert(package);
            self.status = "暂时无法获取，请重试".into();
        }
    }
}
