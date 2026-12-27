// 启动恢复所有来源，更新或重新启用单包时只恢复该包，避免重置其他插件的运行会话。
use super::BridgeState;
use serde_json::json;

pub async fn restore_saved_sessions(st: &BridgeState) {
    restore(st, None).await;
}

pub(crate) async fn restore_package(st: &BridgeState, id: &str) {
    restore(st, Some(id)).await;
}

async fn restore(st: &BridgeState, package: Option<&str>) {
    for id in st.auth_store.list_ids() {
        let scope = st.auth_store.scope(&id);
        let Some(rt) = st.plugin_manager.get_source_runtime(&id) else {
            continue;
        };
        if package.is_some_and(|p| p != rt.plugin_id) {
            continue;
        }
        let Some(saved) = st.auth_store.for_restore(&id) else {
            continue;
        };
        let player = rt
            .profile
            .is_some_and(|p| p["playback"]["webPlayer"].is_object());
        // 播放器声明不等于实现了会话恢复。旧插件可仅使用独立登录方法。
        if saved.web_binding.is_none() && player && st.plugin_manager.inspect_auth(&id).await["hasRestoreSession"] != true {
            continue;
        }
        if !scope.current() {
            continue;
        }
        let creds = serde_json::to_value(&saved.credentials).unwrap_or_else(|_| json!({}));
        if let Some((package, site)) = &saved.web_binding {
            let inspect = st.plugin_manager.inspect_auth(&id).await;
            if package != &rt.plugin_id
                || super::web_grant::origin(&inspect).as_ref() != Some(site)
                || !scope.current()
                || !super::web_grant::valid(st, &id, &creds).await
            {
                st.auth_store.record_restore(&id, &scope, false);
                continue;
            }
            if !scope.current() { continue; }
        }
        let result = st
            .plugin_manager
            .invoke_capability(&id, "auth@1", "restoreSession", &[creds])
            .await;
        let restored = result.is_ok_and(|v| v != false && v["ok"] != false);
        // 旧版恢复成功时也解除本进程内的暂停，兼容回退至未声明播放器的包。
        if saved.web_binding.is_some() || player || restored {
            st.auth_store.record_restore(&id, &scope, restored);
        }
    }
}
