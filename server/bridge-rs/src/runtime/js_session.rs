// 随沙盒任务携带宿主会话代次，避免排队中的旧评论越过撤权回执。
use super::*;
use crate::domain::{auth_store::AuthSessionStore, session_scope::Scope};

pub(crate) struct SessionCall {
    store: Arc<AuthSessionStore>,
    scope: Scope,
    processed: oneshot::Receiver<()>,
}

impl SessionCall {
    pub(crate) fn new(store: Arc<AuthSessionStore>, scope: &Scope) -> (Self, oneshot::Sender<()>) {
        let (done, processed) = oneshot::channel();
        (
            Self {
                store,
                scope: scope.clone(),
                processed,
            },
            done,
        )
    }

    // 宿主处理完撤权回执后才允许下一条命令开始。调用方取消也会释放发送端。
    pub(super) async fn wait_processed(self) {
        let _ = self.processed.await;
    }
}

pub(super) fn allowed(source: &str, method: &str, session: Option<&SessionCall>) -> bool {
    match session {
        Some(call) => call.store.confirmed_at(source, &call.scope),
        None => method != "postComment",
    }
}

impl PluginActorHandle {
    pub(crate) async fn invoke_capability_with_cookies(
        &self,
        source_id: &str,
        capability: &str,
        method: &str,
        args: &[Value],
        cookies: CookieCallScope,
    ) -> Result<Value, String> {
        self.invoke_with_session(source_id, capability, method, args, cookies, None)
            .await
    }

    pub(crate) async fn invoke_with_session(
        &self,
        source_id: &str,
        capability: &str,
        method: &str,
        args: &[Value],
        cookies: CookieCallScope,
        session: Option<SessionCall>,
    ) -> Result<Value, String> {
        let args_json = serde_json::to_string(args).map_err(|e| e.to_string())?;
        let (reply_tx, reply_rx) = oneshot::channel();
        let tx = if is_high_priority_read(capability, method) {
            &self.high_tx
        } else {
            &self.normal_tx
        };
        tx.send(ActorCommand::InvokeCoda {
            source_id: source_id.to_string(),
            capability: capability.to_string(),
            method: method.to_string(),
            args_json,
            cookies,
            session,
            reply: reply_tx,
        })
        .await
        .map_err(|_| "插件沙盒 Actor 已关闭".to_string())?;

        let call_timeout_secs = if capability == "playback.audio@1" && method == "getAudioSource" {
            60
        } else {
            DEFAULT_CALL_TIMEOUT_SECS
        };
        tokio::time::timeout(Duration::from_secs(call_timeout_secs), reply_rx)
            .await
            .map_err(|_| format!("调用 {source_id}.{capability}.{method} 超时"))?
            .map_err(|_| "插件沙盒未返回结果".to_string())?
    }
}
