// 原生扩展二进制完整性与系统级文件身份缓存：校验目录边界与防符号链接，并在首次加载/重启/预热强制实算 SHA-256。

use crate::domain::models::NativeAddonDecl;
use crate::runtime::zip_util::sha256_hex;
use serde_json::Value;
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

const MAX_ADDON_FILE_BYTES: u64 = 32 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct FileIdentity {
    volume_or_dev: u64,
    file_index_or_ino: u128,
    size: u64,
    created_stamp: u128,
    modified_stamp: u128,
    change_stamp: u128,
}

#[derive(Clone)]
struct VerifiedEntry {
    plugin_id: String,
    identity: FileIdentity,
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

#[cfg(windows)]
fn read_file_identity(file: &File) -> Result<FileIdentity, (&'static str, String)> {
    use std::ffi::c_void;
    use std::os::windows::io::AsRawHandle;

    #[repr(C)]
    struct FileTime {
        low: u32,
        high: u32,
    }

    #[repr(C)]
    struct ByHandleFileInformation {
        attrs: u32,
        creation_time: FileTime,
        last_access_time: FileTime,
        last_write_time: FileTime,
        volume_serial: u32,
        size_high: u32,
        size_low: u32,
        number_of_links: u32,
        file_index_high: u32,
        file_index_low: u32,
    }

    #[repr(C)]
    struct FileBasicInfo {
        creation_time: i64,
        last_access_time: i64,
        last_write_time: i64,
        change_time: i64,
        file_attributes: u32,
        _pad: u32,
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn GetFileInformationByHandle(
            h_file: *mut c_void,
            lp_file_information: *mut ByHandleFileInformation,
        ) -> i32;
        fn GetFileInformationByHandleEx(
            h_file: *mut c_void,
            file_information_class: i32,
            lp_file_information: *mut c_void,
            dw_buffer_size: u32,
        ) -> i32;
    }

    let mut info = std::mem::MaybeUninit::<ByHandleFileInformation>::zeroed();
    let ok = unsafe { GetFileInformationByHandle(file.as_raw_handle(), info.as_mut_ptr()) };
    if ok == 0 {
        return Err(("integrity-error", "无法确认原生扩展文件身份，已拒绝加载".to_string()));
    }
    let mut basic = std::mem::MaybeUninit::<FileBasicInfo>::zeroed();
    let basic_ok = unsafe {
        GetFileInformationByHandleEx(
            file.as_raw_handle(),
            0, // FileBasicInfo
            basic.as_mut_ptr().cast::<c_void>(),
            std::mem::size_of::<FileBasicInfo>() as u32,
        )
    };
    if basic_ok == 0 {
        return Err(("integrity-error", "无法确认原生扩展文件变更时间戳，已拒绝加载".to_string()));
    }
    let info = unsafe { info.assume_init() };
    let basic = unsafe { basic.assume_init() };
    let size = (u64::from(info.size_high) << 32) | u64::from(info.size_low);
    let file_index = (u128::from(info.file_index_high) << 32) | u128::from(info.file_index_low);
    let created = (u128::from(info.creation_time.high) << 32) | u128::from(info.creation_time.low);
    let modified =
        (u128::from(info.last_write_time.high) << 32) | u128::from(info.last_write_time.low);
    const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0400;
    if ((info.attrs | basic.file_attributes) & FILE_ATTRIBUTE_REPARSE_POINT) != 0 {
        return Err(("permission-denied", "禁止加载符号链接或重解析点原生扩展".to_string()));
    }
    if size == 0 || size > MAX_ADDON_FILE_BYTES || (info.volume_serial == 0 && file_index == 0) {
        return Err(("integrity-error", "原生扩展文件身份或体积无效，已拒绝加载".to_string()));
    }
    Ok(FileIdentity {
        volume_or_dev: u64::from(info.volume_serial),
        file_index_or_ino: file_index,
        size,
        created_stamp: created,
        modified_stamp: modified,
        change_stamp: ((basic.change_time as u64 as u128) << 32) | u128::from(info.attrs),
    })
}

#[cfg(unix)]
fn read_file_identity(file: &File) -> Result<FileIdentity, (&'static str, String)> {
    use std::os::unix::fs::MetadataExt;

    let meta = file
        .metadata()
        .map_err(|_| ("integrity-error", "无法确认原生扩展文件身份，已拒绝加载".to_string()))?;
    let size = meta.len();
    if !meta.is_file() || size == 0 || size > MAX_ADDON_FILE_BYTES || meta.ino() == 0 {
        return Err(("integrity-error", "原生扩展文件身份或体积无效，已拒绝加载".to_string()));
    }
    let mtime = ((meta.mtime() as i128) << 32) as u128 ^ u128::from(meta.mtime_nsec() as u64);
    let ctime = ((meta.ctime() as i128) << 32) as u128 ^ u128::from(meta.ctime_nsec() as u64);
    Ok(FileIdentity {
        volume_or_dev: meta.dev(),
        file_index_or_ino: u128::from(meta.ino()),
        size,
        created_stamp: 0,
        modified_stamp: mtime,
        change_stamp: ctime,
    })
}

fn read_and_hash_open_file(mut file: File) -> Result<String, (&'static str, String)> {
    let mut bytes = Vec::new();
    file.by_ref()
        .take(MAX_ADDON_FILE_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| ("io-error", format!("读取原生扩展失败: {e}")))?;
    if bytes.is_empty() || bytes.len() as u64 > MAX_ADDON_FILE_BYTES {
        return Err(("integrity-error", "原生扩展体积为空或超过 32 MiB 安全上限".to_string()));
    }
    Ok(sha256_hex(&bytes))
}

/// 在真正拉起或重启常驻子进程前对实际待加载文件强行全量校验 SHA-256 与文件身份，严禁跳过。
pub(super) fn verify_exact_path_sha256(
    plugin_id: &str,
    canon_addon: &Path,
    expected_sha256: &str,
) -> Result<FileIdentity, (&'static str, String)> {
    let sym_meta = fs::symlink_metadata(canon_addon)
        .map_err(|_| ("not-found", "原生扩展文件不存在".to_string()))?;
    if sym_meta.file_type().is_symlink() || !sym_meta.is_file() {
        clear_path_cache(canon_addon);
        return Err(("permission-denied", "禁止加载符号链接或非普通文件原生扩展".to_string()));
    }
    let file =
        File::open(canon_addon).map_err(|e| ("io-error", format!("打开原生扩展失败: {e}")))?;
    let identity = read_file_identity(&file)?;
    let actual_sha = read_and_hash_open_file(file)?;
    if !actual_sha.eq_ignore_ascii_case(expected_sha256) {
        clear_path_cache(canon_addon);
        return Err((
            "integrity-error",
            format!("原生扩展 SHA-256 校验失败：期望 {expected_sha256}，实际 {actual_sha}"),
        ));
    }
    store_verified_entry(plugin_id, canon_addon, identity.clone(), actual_sha);
    Ok(identity)
}

fn store_verified_entry(
    plugin_id: &str,
    canon_addon: &Path,
    identity: FileIdentity,
    actual_sha: String,
) {
    if let Ok(mut guard) = cache().lock() {
        let prev_info = guard
            .get(canon_addon)
            .filter(|e| e.sha256.eq_ignore_ascii_case(&actual_sha) && e.identity == identity)
            .and_then(|e| e.cached_info.clone());
        guard.insert(
            canon_addon.to_path_buf(),
            VerifiedEntry {
                plugin_id: plugin_id.to_string(),
                identity,
                sha256: actual_sha,
                cached_info: prev_info,
            },
        );
    }
}

/// 严格校验目录边界、禁止符号链接与系统级文件身份；仅当同摘要常驻子进程已存活且文件身份完全一致时才免重复全量哈希。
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
    if sym_meta.len() == 0 || sym_meta.len() > MAX_ADDON_FILE_BYTES {
        return Err(("integrity-error", "原生扩展体积为空或超过 32 MiB 安全上限".to_string()));
    }
    let canon_addon = fs::canonicalize(&candidate)
        .map_err(|e| ("io-error", format!("解析原生扩展路径失败: {e}")))?;
    if !canon_addon.starts_with(&canon_root) {
        return Err(("permission-denied", format!("原生扩展路径越界被拦截: {rel}")));
    }

    let file =
        File::open(&canon_addon).map_err(|e| ("io-error", format!("打开原生扩展失败: {e}")))?;
    let identity = read_file_identity(&file)?;
    let can_reuse = allow_cache && super::pool::has_live_worker_for(&canon_addon, &decl.sha256);
    if can_reuse {
        if let Ok(guard) = cache().lock() {
            if let Some(entry) = guard.get(&canon_addon) {
                if entry.identity == identity && entry.sha256.eq_ignore_ascii_case(&decl.sha256) {
                    return Ok((canon_addon, entry.sha256.clone()));
                }
            }
        }
    }

    let actual_sha = read_and_hash_open_file(file)?;
    if !actual_sha.eq_ignore_ascii_case(&decl.sha256) {
        clear_path_cache(&canon_addon);
        super::pool::kill_worker_by_path(&canon_addon).map_err(|e| ("native-worker-unreaped", e))?;
        return Err((
            "integrity-error",
            format!("原生扩展 SHA-256 校验失败：期望 {}，实际 {actual_sha}", decl.sha256),
        ));
    }
    store_verified_entry(plugin_id, &canon_addon, identity, actual_sha.clone());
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
