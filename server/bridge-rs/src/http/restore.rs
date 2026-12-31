// 启动恢复所有来源，更新或重新启用单包时只恢复该包，避免重置其他插件的运行会话。
use super::BridgeState;
use crate::domain::auth_store::RestoreOutcome::{Confirmed, Restored, Suspended};
use serde_json::Value;

pub(super) fn rejected(value: &Value) -> bool {
    value == false || value["ok"] == false || value["loggedIn"] == false
}

// 只认可本次凭据请求返回的身份或有效会员信息，缓存和登录回调里的昵称不能作证。
pub(super) fn confirmed(profile: Option<&Value>, membership: Option<&Value>) -> bool {
    profile.is_some_and(|p| {
        !rejected(p)
            && (p["loggedIn"] == true
                || ["userId", "id", "nickname"].iter().any(|k| {
                    let value = &p[*k];
                    value.as_u64().is_some_and(|id| id > 0)
                        || value
                            .as_str()
                            .is_some_and(|s| !matches!(s.trim(), "" | "0"))
                }))
    }) || membership.is_some_and(|m| !rejected(m) && (m["isVip"] == true || m["loggedIn"] == true))
}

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
        if !st.plugin_manager.saved_session_allowed(&id, &saved) {
            continue;
        }
        let player = rt
            .profile
            .is_some_and(|p| p["playback"]["webPlayer"].is_object());
        // 播放器声明不等于实现了会话恢复。旧插件可仅使用独立登录方法。
        if saved.web_binding.is_none()
            && player
            && st.plugin_manager.inspect_auth(&id).await["hasRestoreSession"] != true
        {
            continue;
        }
        if !scope.current() {
            continue;
        }
        if let Some((package, site)) = &saved.web_binding {
            let inspect = st.plugin_manager.inspect_auth(&id).await;
            if package != &rt.plugin_id
                || super::web_grant::origin(&inspect).as_ref() != Some(site)
                || !scope.current()
                || !matches!(
                    st.plugin_manager
                        .invoke_saved_auth(&id, "validate", &scope)
                        .await,
                    Ok(serde_json::Value::Bool(true))
                )
            {
                st.auth_store.record_restore(&id, &scope, Suspended);
                continue;
            }
            if !scope.current() {
                continue;
            }
        }
        let result = st
            .plugin_manager
            .invoke_saved_auth(&id, "restoreSession", &scope)
            .await;
        let strict = saved.web_binding.is_some() || player;
        let restored = match result {
            // 普通插件可能未实现恢复或暂时超时，保留原状态。网页授权仍须通过恢复。
            Err(_) if !strict => continue,
            Err(_) => Suspended,
            Ok(value) if !rejected(&value) => Restored,
            Ok(_) if strict => Suspended,
            Ok(_) => {
                if !scope.current() {
                    continue;
                }
                let profile = st
                    .plugin_manager
                    .invoke_restore_probe(&id, "getProfile", &scope)
                    .await
                    .ok()
                    .filter(|v| !v.is_null());
                let membership = st
                    .plugin_manager
                    .invoke_restore_probe(&id, "getMembership", &scope)
                    .await
                    .ok()
                    .filter(|v| !v.is_null());
                if confirmed(profile.as_ref(), membership.as_ref()) {
                    Confirmed {
                        profile,
                        membership,
                    }
                } else {
                    Suspended
                }
            }
        };
        // 仅暂停本进程的会话，保留凭据供下次重试，并用原作用域防止覆盖新登录。
        st.auth_store.record_restore(&id, &scope, restored);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn restore_requires_live_evidence_after_explicit_refusal() {
        for value in [json!(false), json!({"ok":false}), json!({"loggedIn":false})] {
            assert!(rejected(&value));
        }
        for value in [Value::Null, json!(true), json!({"ok":true})] {
            assert!(!rejected(&value));
        }
        assert!(!confirmed(None, None));
        assert!(!confirmed(
            Some(&json!({"id":"0","nickname":" "})),
            Some(&json!({"isVip":false}))
        ));
        assert!(!confirmed(
            Some(&json!({"loggedIn":false,"userId":"old"})),
            None
        ));
        assert!(confirmed(Some(&json!({"userId":"current"})), None));
        assert!(confirmed(None, Some(&json!({"isVip":true}))));
    }
}
