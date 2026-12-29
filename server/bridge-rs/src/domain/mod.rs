// 桥接领域层入口：导出跨模块共享模型与平台账号会话持久化存储。

pub mod auth_store;
pub mod models;
pub(crate) mod session_scope;

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct UninstallCleanup {
    pub sources: std::collections::BTreeSet<String>,
    pub backups: Vec<String>,
}
