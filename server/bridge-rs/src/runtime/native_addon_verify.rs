// 原生扩展二进制完整性与元信息缓存：目录边界校验、防符号链接逃逸、稳定元数据免重复 SHA-256 读盘及 info 缓存。

use crate::domain::models::NativeAddonDecl;
use crate::runtime::zip_util::sha256_hex;
use serde_json::Value;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, SystemTime};

const MAX_ADDON_FILE_BYTES: u64 = 32 * 1024 * 1024;
const MTIME_STABLE_GRACE: Duration = Duration::from_secs(2);

#[derive(Clone)]
struct VerifiedEntry {
    plugin_id: String,
    len: u64,
    modified: Option<SystemTime>,
    sha256: String,
    cached_info: Option<Value>,
}

fn cache() -> &'static Mutex<HashMap<PathBuf, VerifiedEntry>> {
    static CACHE: OnceLock<Mutex<HashMap<PathBuf, VerifiedEntry>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn expected_addon_ext() -> &'static str {
    #[cfg(windows)]
    {
        ".dll"
    }
    #[cfg(target_os = "macos")]
    {
        ".dylib"
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        ".so"
    }
}

pub(super) fn clean_display_path(path: &Path) -> String {
    let raw = path.to_string_lossy();
    #[cfg(windows)]
    {
        if let Some(stripped) = raw.strip_prefix(r"\\?\") {
            if !stripped.starts_with("UNC\\") {
                return stripped.to_string();
            }
        }
    }
    raw.into_owned()
}

/// 严格校验目录边界、禁止符号链接、体积与实时 SHA-256；当文件元数据稳定且未改动时命中缓存避免重复全量读盘。
pub(super) fn verify_addon_file_cached(
    plugin_id: &str,
    plugin_dir: &Path,
    decl: &NativeAddonDecl,
    allow_cache: bool,
) -> Result<(PathBuf, String), (&'static str, String)> {
    let rel = decl.path.trim().replace('\\', "/");
    if rel.is_empty()
        || rel.starts_with('/')
        || rel.contains("..")
        || rel.contains(':')
        || rel.contains('\0')
    {
        return Err(("permission-denied", format!("非法原生扩展路径: {}", decl.path)));
    }
    if !rel.to_ascii_lowercase().ends_with(expected_addon_ext()) {
        return Err((
            "permission-denied",
            format!("原生扩展文件后缀与当前系统不匹配（需要 {}）", expected_addon_ext()),
        ));
    }
    let canon_root = fs::canonicalize(plugin_dir)
        .map_err(|e| ("io-error", format!("插件目录不可访问: {e}")))?;
    let candidate = plugin_dir.join(&rel);
    let sym_meta = fs::symlink_metadata(&candidate)
        .map_err(|_| ("not-found", format!("原生扩展文件不存在: {rel}")))?;
    if sym_meta.file_type().is_symlink() {
        return Err(("permission-denied", format!("禁止加载符号链接原生扩展: {rel}")));
    }
    if !sym_meta.is_file() {
        return Err(("permission-denied", format!("原生扩展目标不是普通文件: {rel}")));
    }
    let file_len = sym_meta.len();
    if file_len == 0 || file_len > MAX_ADDON_FILE_BYTES {
        return Err(("integrity-error", "原生扩展体积为空或超过 32 MiB 安全上限".to_string()));
    }
    let canon_addon = fs::canonicalize(&candidate)
        .map_err(|e| ("io-error", format!("解析原生扩展路径失败: {e}")))?;
    if !canon_addon.starts_with(&canon_root) {
        return Err(("permission-denied", format!("原生扩展路径越界被拦截: {rel}")));
    }

    let modified = sym_meta.modified().ok();
    let mtime_stable = modified.is_some_and(|m| {
        SystemTime::now()
            .duration_since(m)
            .is_ok_and(|age| age >= MTIME_STABLE_GRACE)
    });
    if allow_cache && mtime_stable {
        if let Ok(guard) = cache().lock() {
            if let Some(entry) = guard.get(&canon_addon) {
                if entry.len == file_len
                    && entry.modified == modified
                    && entry.sha256.eq_ignore_ascii_case(&decl.sha256)
                {
                    return Ok((canon_addon, entry.sha256.clone()));
                }
            }
        }
    }

    let bytes =
        fs::read(&canon_addon).map_err(|e| ("io-error", format!("读取原生扩展失败: {e}")))?;
    let actual_sha = sha256_hex(&bytes);
    if !actual_sha.eq_ignore_ascii_case(&decl.sha256) {
        clear_path_cache(&canon_addon);
        super::pool::kill_worker_by_path(&canon_addon);
        return Err((
            "integrity-error",
            format!("原生扩展 SHA-256 校验失败：期望 {}，实际 {actual_sha}", decl.sha256),
        ));
    }

    if let Ok(mut guard) = cache().lock() {
        let prev_info = guard
            .get(&canon_addon)
            .filter(|e| e.sha256.eq_ignore_ascii_case(&actual_sha))
            .and_then(|e| e.cached_info.clone());
        guard.insert(
            canon_addon.clone(),
            VerifiedEntry {
                plugin_id: plugin_id.to_string(),
                len: file_len,
                modified,
                sha256: actual_sha.clone(),
                cached_info: prev_info,
            },
        );
    }
    Ok((canon_addon, actual_sha))
}

pub(super) fn get_cached_info(canon_addon: &Path, expected_sha: &str) -> Option<Value> {
    cache()
        .lock()
        .ok()?
        .get(canon_addon)
        .filter(|e| e.sha256.eq_ignore_ascii_case(expected_sha))
        .and_then(|e| e.cached_info.clone())
}

pub(super) fn put_cached_info(canon_addon: &Path, sha: &str, info: Value) {
    if let Ok(mut guard) = cache().lock() {
        if let Some(entry) = guard.get_mut(canon_addon) {
            if entry.sha256.eq_ignore_ascii_case(sha) {
                entry.cached_info = Some(info);
            }
        }
    }
}

pub(super) fn clear_path_cache(canon_addon: &Path) {
    if let Ok(mut guard) = cache().lock() {
        guard.remove(canon_addon);
    }
}

pub(super) fn clear_plugin_cache(plugin_id: &str) {
    if let Ok(mut guard) = cache().lock() {
        guard.retain(|_, v| v.plugin_id != plugin_id);
    }
}
