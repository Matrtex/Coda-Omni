// 桥接领域层入口：导出跨模块共享模型与平台账号会话持久化存储。

pub mod auth_store;
pub mod models;
pub(crate) mod session_scope;

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct UninstallCleanup {
    pub sources: std::collections::BTreeSet<String>,
    pub backups: Vec<String>,
    // 未列入 shared_owners 的来源独占，旧格式日志没有共享者证明，按独占处理。
    #[serde(default, rename = "sharedOwners")]
    pub shared_owners: std::collections::BTreeMap<String, Vec<SessionOwner>>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionOwner {
    pub plugin_id: String,
    pub sha256: String,
    pub installed_at: i64,
    pub publisher: Option<String>,
}

impl From<&models::PluginMetadataEntry> for SessionOwner {
    fn from(entry: &models::PluginMetadataEntry) -> Self {
        Self {
            plugin_id: entry.id.clone(),
            sha256: entry.sha256.clone(),
            installed_at: entry.installed_at,
            publisher: entry.native_publisher.clone(),
        }
    }
}
