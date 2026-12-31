// 桥接核心数据模型：兼容 Coda (.codaplugin)、QPlayer (.qplug) 与洛雪 (globalThis.lx) 三生态协议。
use serde::{Deserialize, Serialize};
use serde_json::Value;
pub const BRIDGE_VERSION: &str = "0.1.22";

pub const QUALITY_ORDER: &[&str] = &[
    "standard", "higher", "exhigh", "lossless", "hires", "jyeffect", "sky", "jymaster",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PluginFormat {
    Coda,
    Qplug,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PluginEnableMode {
    Enabled,
    MatchOnly,
    Disabled,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RegisteredSourceInfo {
    pub id: String,
    pub name: String,
    pub short_name: String,
    pub capabilities: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub palette: Option<[String; 4]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub glyph: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub brand_color: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default)]
    pub order: i32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub profile: Option<Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ActiveSourceSummary {
    pub id: String,
    pub plugin_id: String,
    pub name: String,
    pub short_name: String,
    pub mode: PluginEnableMode,
    pub capabilities: Vec<String>,
    #[serde(default)]
    pub can_post_comment: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub palette: Option<[String; 4]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub glyph: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub brand_color: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default)]
    pub order: i32,
    #[serde(default)]
    pub overseas: bool,
    pub format: PluginFormat,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub profile: Option<Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstalledPluginRecord {
    pub id: String,
    pub manifest: Value,
    pub format: PluginFormat,
    pub mode: PluginEnableMode,
    pub installed_at: i64,
    pub sha256: String,
    pub directory: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub is_dev_folder: Option<bool>,
    pub active: bool,
    pub registered_sources: Vec<RegisteredSourceInfo>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_error: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub has_native_addon: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub native_addon_approved: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub native_addon_error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CustomLxSourceRecord {
    pub id: String,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub author: Option<String>,
    pub enabled: bool,
    pub supported_platforms: Vec<String>,
    pub installed_at: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginLogEntry {
    pub timestamp: i64,
    pub plugin_id: String,
    pub level: String,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NativeAddonApproval {
    pub plugin_id: String,
    pub package_sha256: String,
    pub native_binary_sha256: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PluginInstallProvenance {
    Catalog,
    Url,
    LocalZip,
    DevFolder,
    LegacyMigrated,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginMetadataEntry {
    pub id: String,
    pub format: PluginFormat,
    pub mode: PluginEnableMode,
    pub installed_at: i64,
    pub sha256: String,
    pub directory: String,
    #[serde(default)]
    pub is_dev_folder: bool,
    #[serde(default)]
    pub native_addon_approved: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub native_addon_approval: Option<NativeAddonApproval>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub native_addon_revoked: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub install_provenance: Option<PluginInstallProvenance>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub native_publisher: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum RecoveryStage {
    PendingBackupRestore,
    DirectoryRestoredPendingRegistry,
}

fn default_recovery_stage() -> RecoveryStage {
    RecoveryStage::PendingBackupRestore
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PendingRecoveryEntry {
    pub plugin_id: String,
    pub backup_dir: String,
    pub target_dir: String,
    pub previous_entry: PluginMetadataEntry,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub previous_sources: Option<super::UninstallCleanup>,
    pub reason: String,
    #[serde(default = "default_recovery_stage")]
    pub stage: RecoveryStage,
}
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PluginMetadataFile {
    #[serde(default)]
    pub plugins: Vec<PluginMetadataEntry>,
    #[serde(default)]
    pub repos: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty", rename = "pendingRecoveries")]
    pub pending_recoveries: Vec<PendingRecoveryEntry>,
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty", rename = "pendingUninstalls")]
    pub pending_uninstalls: std::collections::BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty", rename = "uninstallCleanup")]
    pub uninstall_cleanup: std::collections::BTreeMap<String, super::UninstallCleanup>,
    #[serde(default, skip_serializing_if = "Vec::is_empty", rename = "retiredSources")]
    pub retired_sources: Vec<super::UninstallCleanup>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NativeAddonDecl {
    pub path: String,
    pub sha256: String,
}

/// 标准化解析后的插件清单元信息（统一兼容 Coda format 1 与 QPlayer ABI v1）。
#[derive(Debug, Clone)]
pub struct ParsedManifest {
    pub format: PluginFormat,
    pub id: String,
    pub name: String,
    pub version: String,
    pub description: String,
    pub brand_color: Option<String>,
    pub overseas: bool,
    pub order: i32,
    pub main_entry: String,
    pub permissions: Vec<String>,
    pub hosts: Vec<String>,
    pub secrets: Option<Vec<String>>,
    pub locales: Option<String>,
    pub native_addons: std::collections::HashMap<String, NativeAddonDecl>,
    pub raw_manifest: Value,
    pub normalized_manifest: Value,
    pub declared_sources: Vec<DeclaredSource>,
}

#[derive(Debug, Clone)]
pub struct DeclaredSource {
    pub id: String,
    pub name: String,
    pub short_name: String,
    pub palette: Option<[String; 4]>,
    pub glyph: Option<String>,
    pub icon_path: Option<String>,
    pub profile: Option<Value>,
}

pub fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

pub fn resolve_localized_text(val: Option<&Value>) -> String {
    match val {
        Some(Value::String(s)) => s.trim().to_string(),
        Some(Value::Object(map)) => {
            for key in ["zh-Hans", "zh", "zh-CN", "en"] {
                if let Some(Value::String(s)) = map.get(key) {
                    if !s.trim().is_empty() {
                        return s.trim().to_string();
                    }
                }
            }
            map.values()
                .find_map(|v| v.as_str().map(|s| s.trim().to_string()))
                .unwrap_or_default()
        }
        _ => String::new(),
    }
}

pub fn extract_artist_text(song: &Value) -> String {
    let raw = song
        .get("artists")
        .or_else(|| song.get("artist"))
        .or_else(|| song.get("artistText"));
    match raw {
        Some(Value::String(s)) if !s.trim().is_empty() => s.trim().to_string(),
        Some(Value::Array(arr)) => {
            let names: Vec<String> = arr
                .iter()
                .filter_map(|item| {
                    item.as_str()
                        .map(|s| s.to_string())
                        .or_else(|| item.get("name").and_then(|n| n.as_str()).map(|s| s.to_string()))
                })
                .filter(|s| !s.trim().is_empty())
                .collect();
            if names.is_empty() {
                "未知歌手".to_string()
            } else {
                names.join(" / ")
            }
        }
        _ => "未知歌手".to_string(),
    }
}

fn validate_safe_rel_path(rel: &str) -> Result<String, String> {
    let clean = rel.trim().replace('\\', "/");
    if clean.is_empty()
        || clean.starts_with('/')
        || clean.contains("..")
        || clean.contains(':')
    {
        return Err(format!("非法相对路径: {rel}"));
    }
    Ok(clean)
}

fn validate_plugin_id(id: &str) -> Result<String, String> {
    let trimmed = id.trim();
    if trimmed.is_empty()
        || trimmed.len() > 64
        || !trimmed
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_' || c == '.')
    {
        return Err(format!("非法插件 id（仅允许小写字母、数字、-、_、.）: {id}"));
    }
    Ok(trimmed.to_string())
}

/// 校验并解析 plugin.json（自动识别 .codaplugin 格式 1 与 .qplug ABI v1）。
pub fn parse_and_validate_manifest(raw: Value) -> Result<ParsedManifest, String> {
    let obj = raw
        .as_object()
        .ok_or_else(|| "plugin.json 必须是 JSON 对象".to_string())?;

    let is_coda = obj.get("coda").and_then(|v| v.as_i64()) == Some(1);
    let is_qplug = obj.get("schemaVersion").and_then(|v| v.as_i64()) == Some(1)
        || obj.get("apiVersion").is_some();

    if !is_coda && !is_qplug {
        return Err("不支持的插件清单格式：需要 coda=1 (.codaplugin) 或 schemaVersion=1 (.qplug)".to_string());
    }

    let id = validate_plugin_id(
        obj.get("id")
            .and_then(|v| v.as_str())
            .ok_or_else(|| "plugin.json 缺少有效的 id 字段".to_string())?,
    )?;
    let version = obj
        .get("version")
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "1.0.0".to_string());

    if is_coda {
        let name = {
            let n = resolve_localized_text(obj.get("name"));
            if n.is_empty() { id.clone() } else { n }
        };
        let main_entry = validate_safe_rel_path(
            obj.get("main")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "plugin.json 缺少 main 入口文件".to_string())?,
        )?;
        if !main_entry.ends_with(".js") {
            return Err("plugin.json 的 main 必须为 .js 文件".to_string());
        }
        let sources_arr = obj
            .get("sources")
            .and_then(|v| v.as_array())
            .filter(|a| !a.is_empty())
            .ok_or_else(|| "plugin.json 必须声明至少一个 sources 条目".to_string())?;

        let mut declared_sources = Vec::new();
        for s in sources_arr {
            let sid = s
                .get("id")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "sources 条目缺少 id".to_string())?
                .to_string();
            let sname = {
                let n = resolve_localized_text(s.get("name"));
                if n.is_empty() { sid.clone() } else { n }
            };
            let short_name = {
                let n = resolve_localized_text(s.get("shortName"));
                if n.is_empty() { sname.clone() } else { n }
            };
            let palette = s
                .get("mark")
                .and_then(|m| m.get("palette"))
                .and_then(|p| p.as_array())
                .and_then(|a| {
                    if a.len() == 4 {
                        Some([
                            a[0].as_str()?.to_string(),
                            a[1].as_str()?.to_string(),
                            a[2].as_str()?.to_string(),
                            a[3].as_str()?.to_string(),
                        ])
                    } else {
                        None
                    }
                });
            let glyph = s
                .get("mark")
                .and_then(|m| m.get("glyph"))
                .and_then(|g| g.as_str())
                .map(|s| s.to_string());
            let icon_path = s
                .get("mark")
                .and_then(|m| m.get("image"))
                .and_then(|g| g.as_str())
                .and_then(|rel| validate_safe_rel_path(rel).ok());
            let profile = s.get("profile").filter(|v| v.is_object()).cloned();
            declared_sources.push(DeclaredSource {
                id: sid,
                name: sname,
                short_name,
                palette,
                glyph,
                icon_path,
                profile,
            });
        }

        let description = resolve_localized_text(obj.get("description"));
        let brand_color = obj
            .get("brandColor")
            .and_then(|v| v.as_str())
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .or_else(|| {
                declared_sources
                    .first()
                    .and_then(|d| d.palette.as_ref().map(|p| p[0].clone()))
            });
        let overseas = obj
            .get("overseas")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        let order = obj
            .get("order")
            .and_then(|v| v.as_i64())
            .map(|n| n as i32)
            .unwrap_or(100);

        let permissions = obj
            .get("permissions")
            .and_then(|v| v.as_array())
            .map(|a| a.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect())
            .unwrap_or_default();
        let hosts = obj
            .get("hosts")
            .and_then(|v| v.as_array())
            .map(|a| a.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect())
            .unwrap_or_default();
        let secrets = obj
            .get("secrets")
            .and_then(|v| v.as_array())
            .map(|a| a.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect());
        let locales = obj
            .get("locales")
            .and_then(|v| v.as_str())
            .map(validate_safe_rel_path)
            .transpose()?;
        let mut native_addons = std::collections::HashMap::new();
        if let Some(na_map) = obj.get("nativeAddons").and_then(|v| v.as_object()) {
            for (target, spec) in na_map {
                let target_clean = target.trim();
                if target_clean.is_empty()
                    || target_clean.len() > 64
                    || !target_clean
                        .chars()
                        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
                {
                    return Err(format!("nativeAddons 包含非法目标架构键: {target}"));
                }
                let path = validate_safe_rel_path(
                    spec.get("path")
                        .and_then(|v| v.as_str())
                        .ok_or_else(|| format!("nativeAddons.{target_clean} 缺少 path"))?,
                )?;
                let sha = spec
                    .get("sha256")
                    .and_then(|v| v.as_str())
                    .map(|s| s.trim().to_ascii_lowercase())
                    .filter(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()))
                    .ok_or_else(|| format!("nativeAddons.{target_clean} 缺少有效 64 位十六进制 sha256"))?;
                native_addons.insert(target_clean.to_string(), NativeAddonDecl { path, sha256: sha });
            }
        }

        return Ok(ParsedManifest {
            format: PluginFormat::Coda,
            id,
            name,
            version,
            description,
            brand_color,
            overseas,
            order,
            main_entry,
            permissions,
            hosts,
            secrets,
            locales,
            native_addons,
            normalized_manifest: raw.clone(),
            raw_manifest: raw,
            declared_sources,
        });
    }

    // QPlayer .qplug ABI v1.0 清单解析并投影为统一前端展示结构
    let name = {
        let n = resolve_localized_text(obj.get("name"));
        if n.is_empty() { id.clone() } else { n }
    };
    let entry_raw = obj
        .get("entry")
        .or_else(|| obj.get("main"))
        .and_then(|v| v.as_str())
        .unwrap_or("main.js");
    let main_entry = validate_safe_rel_path(entry_raw)?;
    if !main_entry.ends_with(".js") {
        return Err(".qplug 入口必须为 .js 文件".to_string());
    }

    let permissions: Vec<String> = obj
        .get("permissions")
        .and_then(|v| v.as_array())
        .map(|a| a.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect())
        .unwrap_or_default();
    let hosts: Vec<String> = obj
        .get("networkDomains")
        .or_else(|| obj.get("hosts"))
        .and_then(|v| v.as_array())
        .map(|a| a.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect())
        .unwrap_or_default();

    let author = obj
        .get("publisher")
        .and_then(|p| p.get("name").and_then(|n| n.as_str()).or_else(|| p.as_str()))
        .or_else(|| obj.get("author").and_then(|a| a.as_str()))
        .unwrap_or("QPlayer Plugin")
        .to_string();
    let description = obj
        .get("description")
        .and_then(|v| v.as_str())
        .unwrap_or("QPlayer .qplug 兼容音源插件")
        .to_string();

    let declared_sources = vec![DeclaredSource {
        id: id.clone(),
        name: name.clone(),
        short_name: name.clone(),
        palette: None,
        glyph: None,
        icon_path: None,
        profile: None,
    }];

    let normalized_manifest = serde_json::json!({
        "coda": 1,
        "format": "qplug",
        "id": id,
        "name": name,
        "version": version,
        "author": author,
        "description": description,
        "main": main_entry,
        "permissions": permissions,
        "hosts": hosts,
        "sources": [{
            "id": id,
            "name": name,
            "shortName": name,
        }]
    });

    Ok(ParsedManifest {
        format: PluginFormat::Qplug,
        id,
        name,
        version,
        description,
        brand_color: None,
        overseas: false,
        order: 200,
        main_entry,
        permissions,
        hosts,
        secrets: None,
        locales: None,
        native_addons: std::collections::HashMap::new(),
        raw_manifest: raw,
        normalized_manifest,
        declared_sources,
    })
}
