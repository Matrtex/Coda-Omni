// 插件自带原生动态库隔离调度器：权限与授权三元组校验、常驻子进程复用、取消即刻强杀及 coda.media 音频通道直写对接。

#[path = "native_addon_resident.rs"]
mod pool;
#[path = "native_addon_verify.rs"]
mod verify;

pub use pool::{shutdown_plugin_worker, shutdown_plugin_worker_checked};
pub(crate) use pool::{confirm_exits, release_stream};

use crate::runtime::host_ops::SandboxState;
use crate::runtime::js_runtime::CallCancel;
use crate::runtime::native_addon_pool::enter_native_worker;
use pool::call_resident_worker;
use verify::{clean_display_path, get_cached_info, put_cached_info, verify_addon_file_cached};
use serde_json::{json, Map, Value};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

const DEFAULT_INVOKE_TIMEOUT_MS: u64 = 30_000;
const MIN_INVOKE_TIMEOUT_MS: u64 = 1_000;
// 保持 60s 安全上限，防止外部原生进程长阻塞僵死 worker；登录交互统一走宿主非阻塞两步 2FA 流程。
const MAX_INVOKE_TIMEOUT_MS: u64 = 60_000;
const INFO_TIMEOUT_MS: u64 = 10_000;

/// 返回当前运行平台可匹配的原生扩展目标键列表（按优先级排序，零商业厂商专有命名）。
pub fn current_target_candidates() -> &'static [&'static str] {
    #[cfg(all(target_os = "windows", target_arch = "x86_64"))]
    {
        &["x86_64-pc-windows-msvc", "x86_64-pc-windows-gnu", "windows-x86_64", "win32-x64"]
    }
    #[cfg(all(target_os = "windows", target_arch = "aarch64"))]
    {
        &["aarch64-pc-windows-msvc", "windows-aarch64", "win32-arm64"]
    }
    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    {
        &["x86_64-unknown-linux-gnu", "linux-x86_64", "linux-x64"]
    }
    #[cfg(all(target_os = "linux", target_arch = "aarch64"))]
    {
        &["aarch64-unknown-linux-gnu", "linux-aarch64", "linux-arm64"]
    }
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    {
        &["macos-aarch64", "darwin-arm64"]
    }
    #[cfg(all(target_os = "macos", target_arch = "x86_64"))]
    {
        &["macos-x86_64", "darwin-x64"]
    }
    #[cfg(not(any(
        all(target_os = "windows", target_arch = "x86_64"),
        all(target_os = "windows", target_arch = "aarch64"),
        all(target_os = "linux", target_arch = "x86_64"),
        all(target_os = "linux", target_arch = "aarch64"),
        all(target_os = "macos", target_arch = "aarch64"),
        all(target_os = "macos", target_arch = "x86_64"),
    )))]
    {
        &[]
    }
}

fn find_declared_target_in<'a>(
    native_addons: &'a std::collections::HashMap<String, crate::domain::models::NativeAddonDecl>,
) -> Option<(&'static str, &'a crate::domain::models::NativeAddonDecl)> {
    for &key in current_target_candidates() {
        if let Some(decl) = native_addons.get(key) {
            return Some((key, decl));
        }
    }
    None
}

/// 按确定性相对路径顺序实算磁盘插件目录完整包内容（含 plugin.json、脚本与原生二进制）的 SHA-256；遇符号链接即 fail-closed。
pub fn compute_disk_package_sha256(plugin_dir: &Path) -> Result<String, String> {
    use sha2::{Digest, Sha256};

    let canon_root =
        fs::canonicalize(plugin_dir).map_err(|e| format!("插件目录不可访问: {e}"))?;
    let mut files: Vec<(String, PathBuf)> = Vec::new();
    let mut stack: Vec<(String, PathBuf)> = vec![(String::new(), canon_root.clone())];
    while let Some((prefix, cur_dir)) = stack.pop() {
        let entries = fs::read_dir(&cur_dir).map_err(|e| format!("遍历插件目录失败: {e}"))?;
        for entry in entries {
            let entry = entry.map_err(|e| format!("读取插件目录项失败: {e}"))?;
            let path = entry.path();
            let meta = fs::symlink_metadata(&path)
                .map_err(|e| format!("读取插件文件元数据失败: {e}"))?;
            if meta.file_type().is_symlink() {
                return Err(format!("插件目录包含禁止的符号链接: {}", path.display()));
            }
            let name = entry.file_name().to_string_lossy().into_owned();
            let rel = if prefix.is_empty() {
                name
            } else {
                format!("{prefix}/{name}")
            };
            if meta.is_dir() {
                stack.push((rel, path));
            } else if meta.is_file() {
                let canon_file = fs::canonicalize(&path)
                    .map_err(|e| format!("解析插件文件路径失败: {e}"))?;
                if !canon_file.starts_with(&canon_root) {
                    return Err(format!("插件文件路径越界: {rel}"));
                }
                files.push((rel, canon_file));
            }
        }
    }
    files.sort_by(|a, b| a.0.cmp(&b.0));
    let mut hasher = Sha256::new();
    for (rel, path) in files {
        let bytes = fs::read(&path).map_err(|e| format!("读取插件文件失败 ({rel}): {e}"))?;
        hasher.update(rel.as_bytes());
        hasher.update([0u8]);
        hasher.update((bytes.len() as u64).to_le_bytes());
        hasher.update(&bytes);
        hasher.update([0xffu8]);
    }
    Ok(hex::encode(hasher.finalize()))
}

/// 判断插件是否声明了 native-addon 权限且包含当前系统架构的原生扩展模块。
pub fn has_declared_target(
    permissions: &[String],
    native_addons: &std::collections::HashMap<String, crate::domain::models::NativeAddonDecl>,
) -> bool {
    permissions.iter().any(|p| p == "native-addon") && find_declared_target_in(native_addons).is_some()
}

/// 实算并校验当前平台原生动态库二进制的 SHA-256，供安装、重启加载与授权绑定原子核验使用（不走缓存）。
pub fn compute_verified_addon_sha256(
    plugin_dir: &Path,
    permissions: &[String],
    native_addons: &std::collections::HashMap<String, crate::domain::models::NativeAddonDecl>,
) -> Result<Option<String>, String> {
    if !permissions.iter().any(|p| p == "native-addon") {
        return Ok(None);
    }
    let Some((_, decl)) = find_declared_target_in(native_addons) else {
        return Ok(None);
    };
    verify_addon_file_cached("", plugin_dir, decl, false)
        .map(|(_, sha)| Some(sha))
        .map_err(|(_, msg)| msg)
}

fn resolve_private_sub_dir(state: &SandboxState, name: &str) -> Result<PathBuf, (&'static str, String)> {
    if let Some(store) = state.media_blobs.as_ref() {
        return match name {
            "native-staged" => store.native_staged_dir().map_err(|e| ("media", e)),
            _ => store.native_ipc_dir().map_err(|e| ("media", e)),
        };
    }
    let dir = state
        .storage_file
        .parent()
        .unwrap_or(&state.directory)
        .join(name);
    if let Ok(meta) = fs::symlink_metadata(&dir) {
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            if (meta.file_attributes() & 0x0400) != 0 {
                return Err(("permission-denied", "私有隔离目录为非法重解析点".to_string()));
            }
        }
        if meta.file_type().is_symlink() || !meta.is_dir() {
            return Err(("permission-denied", "私有隔离目录类型无效或为符号链接".to_string()));
        }
    } else {
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            fs::DirBuilder::new()
                .recursive(true)
                .mode(0o700)
                .create(&dir)
                .map_err(|e| ("io-error", format!("创建私有隔离目录失败: {e}")))?;
        }
        #[cfg(not(unix))]
        {
            fs::create_dir_all(&dir)
                .map_err(|e| ("io-error", format!("创建私有隔离目录失败: {e}")))?;
        }
    }
    crate::runtime::owned_dir::OwnedDir::sweep(&dir).map_err(|e| ("io-error", e))?;
    Ok(dir)
}

fn resolve_private_ipc_dir(state: &SandboxState) -> Result<PathBuf, (&'static str, String)> {
    resolve_private_sub_dir(state, "native-ipc")
}

fn resolve_private_staged_dir(state: &SandboxState) -> Result<PathBuf, (&'static str, String)> {
    resolve_private_sub_dir(state, "native-staged")
}

/// 严格校验权限声明、目录边界、禁止符号链接逃逸、实时/缓存 SHA-256 摘要及三元组授权绑定。
pub(super) fn resolve_and_verify_addon(
    state: &SandboxState,
    allow_cache: bool,
) -> Result<(String, PathBuf, String), (&'static str, String)> {
    if !state.permissions.contains("native-addon") {
        return Err(("permission-denied", "插件未声明 native-addon 权限".to_string()));
    }
    let Some((target_key, decl)) = find_declared_target_in(&state.native_addons) else {
        return Err(("native-unsupported", "当前系统架构未声明匹配的原生扩展模块".to_string()));
    };
    if !state.is_native_addon_approved_for(&decl.sha256) {
        return Err((
            "native-not-approved",
            "插件原生扩展完整性校验未通过或未就绪，请重新安装插件".to_string(),
        ));
    }
    let (canon_addon, actual_sha) =
        verify_addon_file_cached(&state.plugin_id, &state.directory, decl, allow_cache)?;
    if !state.is_native_addon_approved_for(&actual_sha) {
        return Err((
            "native-not-approved",
            "插件原生扩展摘要校验不匹配，请重新安装插件".to_string(),
        ));
    }
    Ok((target_key.to_string(), canon_addon, actual_sha))
}

fn validate_method_name(method: &str) -> Result<&str, (&'static str, String)> {
    let trimmed = method.trim();
    if trimmed.is_empty()
        || trimmed.len() > 128
        || !trimmed
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.' | ':'))
    {
        return Err(("invalid-arg", format!("非法原生扩展方法名: {method}")));
    }
    Ok(trimmed)
}

/// 在隔离进程核验真实三符号能力，旧四符号模块仍可通过原来的 invoke 调用。
pub(super) async fn handle_native_is_available(
    state: Arc<SandboxState>, args: Value, cancel: Option<Arc<CallCancel>>,
) -> Result<Value, (&'static str, String)> {
    let ok = handle_native_call(state, args, cancel, None, true).await;
    Ok(Value::Bool(matches!(ok, Ok(Value::Bool(true)))))
}

/// 查询当前插件可用且已授权的原生扩展信息；未声明、未授权或当前架构无二进制时返回 null。
pub(super) async fn handle_native_info(
    state: Arc<SandboxState>,
    cancel: Option<Arc<CallCancel>>,
) -> Result<Value, (&'static str, String)> {
    handle_native_info_inner(state, cancel, false).await
}

async fn handle_native_info_inner(
    state: Arc<SandboxState>,
    cancel: Option<Arc<CallCancel>>,
    force_rehash: bool,
) -> Result<Value, (&'static str, String)> {
    let Some((_, decl)) = find_declared_target_in(&state.native_addons) else {
        return Ok(Value::Null);
    };
    if !state.permissions.contains("native-addon")
        || !state.is_native_addon_approved_for(&decl.sha256)
    {
        return Ok(Value::Null);
    }
    let (target_key, addon_path, actual_sha) = resolve_and_verify_addon(&state, !force_rehash)?;
    if !force_rehash {
        if let Some(cached) = get_cached_info(&addon_path, &actual_sha) {
            return Ok(cached);
        }
    }
    let ipc_dir = resolve_private_ipc_dir(&state)?;
    let staged_dir = resolve_private_staged_dir(&state)?;
    let permit = enter_native_worker(&state.plugin_id)?;
    let plugin_id = state.plugin_id.clone();
    let addon_for_worker = addon_path.clone();
    let sha_for_worker = actual_sha.clone();
    let state_check = state.clone();
    let raw = tokio::task::spawn_blocking(move || {
        let check = || state_check.is_native_addon_approved_for(&sha_for_worker);
        call_resident_worker(
            permit,
            &plugin_id,
            &addon_for_worker,
            &sha_for_worker,
            "info",
            None,
            None,
            None,
            &ipc_dir,
            &staged_dir,
            INFO_TIMEOUT_MS,
            force_rehash,
            cancel.as_deref(),
            &check,
        )
    })
    .await
    .map_err(|e| ("internal", format!("原生扩展任务调度失败: {e}")))??;

    let abi_version = raw.get("abiVersion").and_then(Value::as_u64).unwrap_or(1);
    let mut out = raw
        .get("info")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    out.insert("abiVersion".to_string(), Value::from(abi_version));
    out.insert("target".to_string(), Value::String(target_key));
    out.insert("authorized".to_string(), Value::Bool(true));
    let val = Value::Object(out);
    put_cached_info(&addon_path, &actual_sha, val.clone());
    Ok(val)
}

/// 在常驻隔离子进程中通过 3 符号 `coda_plugin_call`（附带受控工作目录直写音频）调用原生扩展，兼容回退 4 符号接口。
pub(super) async fn handle_native_call(
    state: Arc<SandboxState>,
    args: Value,
    cancel: Option<Arc<CallCancel>>,
    workspace: Option<Arc<super::segments::Workspace>>,
    probe: bool,
) -> Result<Value, (&'static str, String)> {
    let (_target_key, addon_path, actual_sha) = resolve_and_verify_addon(&state, true)?;
    super::segments::module_id(&args)?;
    let method = if probe { "info" } else {
        validate_method_name(args["method"].as_str().unwrap_or(""))?
    }.to_owned();
    let timeout_ms = args
        .get("timeoutMs")
        .and_then(Value::as_u64)
        .unwrap_or(DEFAULT_INVOKE_TIMEOUT_MS)
        .clamp(MIN_INVOKE_TIMEOUT_MS, MAX_INVOKE_TIMEOUT_MS);

    let mut req_obj: Map<String, Value> = match args.get("params") {
        Some(Value::Object(map)) => map.clone(),
        Some(Value::Null) | None => Map::new(),
        Some(other) => {
            let mut m = Map::new();
            m.insert("input".to_string(), other.clone());
            m
        }
    };
    req_obj.remove("inputPath");
    req_obj.remove("outputPath");
    req_obj.remove("workDir");
    req_obj.remove("work_dir");

    let legacy = if workspace.is_none() {
        state.media_blobs.as_ref().map(|store| store.native_work_dir(&state.plugin_id))
            .transpose().map_err(|e| ("media", e))?
    } else { None };
    let ipc_dir = resolve_private_ipc_dir(&state)?;
    let staged_dir = resolve_private_staged_dir(&state)?;
    let req_json = serde_json::to_string(&Value::Object(req_obj))
        .map_err(|e| ("invalid-arg", format!("序列化调用参数失败: {e}")))?;

    let permit = enter_native_worker(&state.plugin_id)?;
    let plugin_id = state.plugin_id.clone();
    let state_check = state.clone();
    tokio::task::spawn_blocking(move || {
        let work_dir = workspace.as_ref().map(|w| &w.path).or_else(|| legacy.as_ref().map(|w| &w.path));
        let check = || state_check.is_native_addon_approved_for(&actual_sha);
        call_resident_worker(
            permit,
            &plugin_id,
            &addon_path,
            &actual_sha,
            if probe { "probe_call" } else { "plugin_call" },
            Some(&method),
            Some(&req_json),
            work_dir.map(PathBuf::as_path),
            &ipc_dir,
            &staged_dir,
            timeout_ms,
            false,
            if probe { None } else { cancel.as_deref() },
            &check,
        )
    })
    .await
    .map_err(|e| ("internal", format!("原生扩展任务调度失败: {e}")))?
}

/// 在常驻隔离子进程中调用插件自带原生动态库方法；当 `to_blob = true` 时自动分配宿主临时文件并对接 coda.media 通道。
pub(super) async fn handle_native_invoke(
    state: Arc<SandboxState>,
    args: Value,
    to_blob: bool,
    cancel: Option<Arc<CallCancel>>,
) -> Result<Value, (&'static str, String)> {
    let (_target_key, addon_path, actual_sha) = resolve_and_verify_addon(&state, true)?;
    let method = validate_method_name(args.get("method").and_then(Value::as_str).unwrap_or(""))?
        .to_string();
    let timeout_ms = args
        .get("timeoutMs")
        .and_then(Value::as_u64)
        .unwrap_or(DEFAULT_INVOKE_TIMEOUT_MS)
        .clamp(MIN_INVOKE_TIMEOUT_MS, MAX_INVOKE_TIMEOUT_MS);

    let mut req_obj: Map<String, Value> = match args.get("params") {
        Some(Value::Object(map)) => map.clone(),
        Some(Value::Null) | None => Map::new(),
        Some(other) => {
            let mut m = Map::new();
            m.insert("input".to_string(), other.clone());
            m
        }
    };
    // 宿主独占 inputPath / outputPath 控制权，严禁插件 JS 自行注入任意磁盘路径。
    req_obj.remove("inputPath");
    req_obj.remove("outputPath");

    if let Some(input_blob_url) = args
        .get("inputBlobUrl")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let store = state
            .media_blobs
            .as_ref()
            .ok_or(("unsupported", "当前沙盒未启用本地音频通道".to_string()))?;
        let (in_path, _) = store
            .resolve_for_plugin(&state.plugin_id, input_blob_url)
            .ok_or(("media", "输入音频 Blob 不存在、已过期或不属于当前插件".to_string()))?;
        req_obj.insert(
            "inputPath".to_string(),
            Value::String(clean_display_path(&in_path)),
        );
    }

    let staging_handle = if to_blob {
        let store = state
            .media_blobs
            .as_ref()
            .ok_or(("unsupported", "当前沙盒未启用本地音频通道".to_string()))?;
        let mime = args.get("mimeType").and_then(Value::as_str);
        let ext = args.get("ext").and_then(Value::as_str);
        let (handle, out_path) = store
            .create_staging_path(&state.plugin_id, mime, ext)
            .map_err(|e| ("media", e))?;
        req_obj.insert(
            "outputPath".to_string(),
            Value::String(clean_display_path(&out_path)),
        );
        Some(handle)
    } else {
        None
    };

    let ipc_dir = resolve_private_ipc_dir(&state)?;
    let staged_dir = resolve_private_staged_dir(&state)?;
    let req_json = serde_json::to_string(&Value::Object(req_obj))
        .map_err(|e| ("invalid-arg", format!("序列化调用参数失败: {e}")))?;

    let permit = enter_native_worker(&state.plugin_id)?;
    let plugin_id = state.plugin_id.clone();
    let state_check = state.clone();
    let worker_res = tokio::task::spawn_blocking(move || {
        let check = || state_check.is_native_addon_approved_for(&actual_sha);
        call_resident_worker(
            permit,
            &plugin_id,
            &addon_path,
            &actual_sha,
            "invoke",
            Some(&method),
            Some(&req_json),
            None,
            &ipc_dir,
            &staged_dir,
            timeout_ms,
            false,
            cancel.as_deref(),
            &check,
        )
    })
    .await
    .map_err(|e| ("internal", format!("原生扩展任务调度失败: {e}")))?;

    let addon_val = match worker_res {
        Ok(v) => v,
        Err(err) => {
            if let (Some(handle), Some(store)) = (staging_handle.as_deref(), state.media_blobs.as_ref()) {
                store.discard(&state.plugin_id, handle);
            }
            return Err(err);
        }
    };

    if let Some(handle) = staging_handle {
        let store = state
            .media_blobs
            .as_ref()
            .ok_or(("unsupported", "当前沙盒未启用本地音频通道".to_string()))?;
        let mime_override = addon_val.get("mimeType").and_then(Value::as_str);
        let done = match store.finish_external(&state.plugin_id, &handle, mime_override) {
            Ok(d) => d,
            Err(e) => {
                store.discard(&state.plugin_id, &handle);
                return Err(("media", e));
            }
        };
        return Ok(json!({
            "url": done.url,
            "mimeType": done.mime_type,
            "size": done.size,
            "result": addon_val,
        }));
    }

    Ok(addon_val)
}

/// 异步后台预热已授权插件的常驻原生扩展子进程与 info 缓存，降低首播冷启动延迟（未授权插件直接跳过）。
pub fn spawn_prewarm_if_approved(state: Arc<SandboxState>) {
    let Some((_, decl)) = find_declared_target_in(&state.native_addons) else {
        return;
    };
    if !state.permissions.contains("native-addon")
        || !state.is_native_addon_approved_for(&decl.sha256)
    {
        return;
    }
    tokio::spawn(async move {
        let _ = handle_native_info_inner(state, None, true).await;
    });
}
