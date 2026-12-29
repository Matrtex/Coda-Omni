// 非网页登录绑定请求开始时的账号代次和插件宿主，禁止迟到的响应跨退出或换包提交。
use super::{PluginManager, PluginSlot};
use crate::domain::session_scope::Scope;
use serde_json::Value;
use std::{collections::HashMap, sync::Arc};

pub(crate) struct LoginAttempt<'a> {
    manager: &'a PluginManager,
    source: &'a str,
    slot: Arc<PluginSlot>,
    scope: Scope,
}

impl PluginManager {
    pub(crate) fn begin_login<'a>(&'a self, source: &'a str) -> Option<LoginAttempt<'a>> {
        let scope = self.auth_store.scope(source);
        let rt = self.get_source_runtime(source)?;
        let slot = self.slot(&rt.plugin_id).ok()?;
        Some(LoginAttempt {
            manager: self,
            source,
            slot,
            scope,
        })
    }
}

impl LoginAttempt<'_> {
    pub(crate) async fn invoke(&self, method: &str, args: &[Value]) -> Result<Value, String> {
        if !self.scope.current() {
            return Err("登录请求已失效".into());
        }
        let actor = self
            .slot
            .acquire(self.manager, self.source, "auth@1", method)
            .await?;
        if !self.scope.current() {
            return Err("登录请求已失效".into());
        }
        actor
            .invoke_capability(self.source, "auth@1", method, args)
            .await
    }

    pub(crate) async fn profile(
        &self,
        creds: &HashMap<String, String>,
    ) -> (Option<Value>, Option<Value>) {
        let args = [serde_json::json!(creds)];
        let profile = self
            .invoke("getProfile", &args)
            .await
            .ok()
            .filter(|v| !v.is_null());
        let membership = self
            .invoke("getMembership", &args)
            .await
            .ok()
            .filter(|v| !v.is_null());
        (profile, membership)
    }

    pub(crate) fn commit(
        &self,
        creds: HashMap<String, String>,
        profile: Option<Value>,
        membership: Option<Value>,
    ) -> bool {
        let id = &self.slot.entry.id;
        // 发布顺序与 PluginSlot::publish 相同。锁定来源和宿主映射直到会话写锁内复核完毕。
        let Ok(actors) = self.manager.actors.read() else {
            return false;
        };
        let Ok(sources) = self.manager.sources.read() else {
            return false;
        };
        self.manager
            .auth_store
            .save_checked(self.source, creds, profile, membership, None, || {
                self.scope.current()
                    && actors
                        .get(id)
                        .is_some_and(|live| Arc::ptr_eq(live, &self.slot))
                    && sources
                        .get(self.source)
                        .is_some_and(|rt| &rt.plugin_id == id)
            })
    }
}
