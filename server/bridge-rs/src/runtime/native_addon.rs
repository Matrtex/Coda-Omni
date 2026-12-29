// 插件自带原生动态库隔离调度器：执行权限与用户授权校验、目录边界与实时 SHA-256 校验、无特权子进程调用及 coda.media 音频通道直写对接。

use crate::runtime::host_ops::SandboxState;
use crate::runtime::native_addon_pool::{enter_native_worker, NativeWorkerPermit};
use crate::runtime::native_addon_worker::{WORKER_ARG, WORKER_RESULT_PREFIX};
use crate::runtime::zip_util::sha256_hex;
use serde_json::{json, Map, Value};
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::time::{Duration, Instant};

const MAX_ADDON_FILE_BYTES: u64 = 32 * 1024 * 1024;
const MAX_WORKER_STDOUT_BYTES: u64 = 16 * 1024 * 1024;
const MAX_WORKER_STDERR_BYTES: u64 = 64 * 1024;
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

fn clean_display_path(path: &Path) -> String {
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

fn verify_addon_file_and_hash(
    plugin_dir: &Path,
    decl: &crate::domain::models::NativeAddonDecl,
) -> Result<(PathBuf, String), (&'static str, String)> {
    let rel = decl.path.trim().replace('\\', "/");
    if rel.is_empty() || rel.starts_with('/') || rel.contains("..") || rel.contains(':') || rel.contains('\0') {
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
    let bytes = fs::read(&canon_addon)
        .map_err(|e| ("io-error", format!("读取原生扩展失败: {e}")))?;
    let actual_sha = sha256_hex(&bytes);
    if !actual_sha.eq_ignore_ascii_case(&decl.sha256) {
        return Err((
            "integrity-error",
            format!("原生扩展 SHA-256 校验失败：期望 {}，实际 {actual_sha}", decl.sha256),
        ));
    }
    Ok((canon_addon, actual_sha))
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

/// 实算并校验当前平台原生动态库二进制的 SHA-256，供安装、重启加载与授权绑定原子核验使用。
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
    verify_addon_file_and_hash(plugin_dir, decl)
        .map(|(_, sha)| Some(sha))
        .map_err(|(_, msg)| msg)
}

/// 严格校验权限声明、目录边界、禁止符号链接逃逸、实时 SHA-256 摘要及三元组授权绑定。
fn resolve_and_verify_addon(state: &SandboxState) -> Result<(String, PathBuf), (&'static str, String)> {
    if !state.permissions.contains("native-addon") {
        return Err(("permission-denied", "插件未声明 native-addon 权限".to_string()));
    }
    let Some((target_key, decl)) = find_declared_target_in(&state.native_addons) else {
        return Err(("native-unsupported", "当前系统架构未声明匹配的原生扩展模块".to_string()));
    };
    if !state.is_native_addon_approved_for(&decl.sha256) {
        return Err((
            "native-not-approved",
            "插件原生扩展尚未获得用户授权，请先在插件管理中启用授权".to_string(),
        ));
    }
    let (canon_addon, actual_sha) = verify_addon_file_and_hash(&state.directory, decl)?;
    if !state.is_native_addon_approved_for(&actual_sha) {
        return Err((
            "native-not-approved",
            "插件原生扩展摘要与已授权记录不匹配，请重新授权".to_string(),
        ));
    }
    Ok((target_key.to_string(), canon_addon))
}

fn resolve_worker_executable() -> Result<PathBuf, (&'static str, String)> {
    if let Some(override_bin) = std::env::var_os("CODA_NATIVE_WORKER_BIN") {
        let p = PathBuf::from(override_bin);
        if p.is_file() {
            return Ok(p);
        }
    }
    std::env::current_exe().map_err(|e| ("internal", format!("无法定位原生扩展 worker 可执行文件: {e}")))
}

/// 强制终止并确认子进程已回收；若终止或等待失败则返回 Err，绝不吞错提前注销任务计数。
fn reap_child_process(child: &mut std::process::Child) -> Result<(), String> {
    if let Ok(Some(_)) = child.try_wait() {
        return Ok(());
    }
    let kill_res = child.kill();
    match child.wait() {
        Ok(_) => Ok(()),
        Err(wait_err) => match kill_res {
            Err(kill_err) => Err(format!("终止与回收子进程失败（kill: {kill_err}; wait: {wait_err}）")),
            Ok(()) => Err(format!("等待已终止子进程回收失败: {wait_err}")),
        },
    }
}

fn spawn_and_run_worker(
    permit: NativeWorkerPermit,
    addon_path: PathBuf,
    action: String,
    method: Option<String>,
    req_json: Option<String>,
    timeout_ms: u64,
) -> Result<Value, (&'static str, String)> {
    if permit.is_cancelled() {
        return Err(("native-reloading", "插件正在更新或停用，已中止原生扩展调用".to_string()));
    }
    let worker_bin = resolve_worker_executable()?;
    let payload = serde_json::to_vec(&json!({
        "addonPath": clean_display_path(&addon_path),
        "action": action,
        "method": method,
        "reqJson": req_json,
    }))
    .map_err(|e| ("internal", format!("序列化 worker 请求失败: {e}")))?;

    let mut cmd = Command::new(&worker_bin);
    cmd.arg(WORKER_ARG)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .env_clear();

    if let Some(dir) = addon_path.parent() {
        cmd.current_dir(dir);
    }

    // 仅传递系统运行必需的最小环境变量，严禁透传宿主凭据、令牌或代理配置。
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
        for key in ["SystemRoot", "WINDIR", "TEMP", "TMP"] {
            if let Some(val) = std::env::var_os(key) {
                cmd.env(key, val);
            }
        }
    }
    #[cfg(unix)]
    {
        for key in ["LANG", "LC_ALL", "TZ", "TMPDIR"] {
            if let Some(val) = std::env::var_os(key) {
                cmd.env(key, val);
            }
        }
    }

    let mut child = cmd
        .spawn()
        .map_err(|e| ("native-worker-spawn", format!("启动原生扩展隔离进程失败: {e}")))?;

    if let Some(mut stdin) = child.stdin.take() {
        std::thread::spawn(move || {
            let _ = stdin.write_all(&payload);
            let _ = stdin.flush();
        });
    }

    let stdout_handle = child.stdout.take().map(|out| {
        std::thread::spawn(move || {
            let mut buf = Vec::new();
            let _ = out.take(MAX_WORKER_STDOUT_BYTES).read_to_end(&mut buf);
            buf
        })
    });
    let stderr_handle = child.stderr.take().map(|err| {
        std::thread::spawn(move || {
            let mut buf = Vec::new();
            let _ = err.take(MAX_WORKER_STDERR_BYTES).read_to_end(&mut buf);
            buf
        })
    });

    let deadline = Instant::now() + Duration::from_millis(timeout_ms);
    let status = loop {
        match child.try_wait() {
            Ok(Some(st)) => break st,
            Ok(None) => {
                if permit.is_cancelled() {
                    if let Err(reap_err) = reap_child_process(&mut child) {
                        permit.mark_unreaped(reap_err.clone());
                        return Err((
                            "native-worker-unreaped",
                            format!("插件更新取消原生扩展子进程，但未能确认子进程回收: {reap_err}"),
                        ));
                    }
                    return Err(("native-reloading", "插件更新或停用已终止原生扩展子进程".to_string()));
                }
                if Instant::now() >= deadline {
                    if let Err(reap_err) = reap_child_process(&mut child) {
                        permit.mark_unreaped(reap_err.clone());
                        return Err((
                            "native-worker-unreaped",
                            format!("原生扩展执行超时（>{timeout_ms}ms），且未能确认子进程回收: {reap_err}"),
                        ));
                    }
                    return Err((
                        "native-timeout",
                        format!("原生扩展隔离执行超时（>{timeout_ms}ms），已强制终止子进程"),
                    ));
                }
                std::thread::sleep(Duration::from_millis(12));
            }
            Err(e) => {
                if let Err(reap_err) = reap_child_process(&mut child) {
                    permit.mark_unreaped(reap_err.clone());
                    return Err((
                        "native-worker-unreaped",
                        format!("查询原生扩展子进程状态失败({e})，且未能确认子进程回收: {reap_err}"),
                    ));
                }
                return Err(("native-worker-failed", format!("等待原生扩展子进程失败: {e}")));
            }
        }
    };

    let stdout_bytes = stdout_handle
        .and_then(|h| h.join().ok())
        .unwrap_or_default();
    let stderr_bytes = stderr_handle
        .and_then(|h| h.join().ok())
        .unwrap_or_default();
    let stdout_text = String::from_utf8_lossy(&stdout_bytes);
    let result_json = stdout_text
        .lines()
        .rev()
        .find_map(|line| line.strip_prefix(WORKER_RESULT_PREFIX));

    let Some(raw_line) = result_json else {
        let stderr_snip: String = String::from_utf8_lossy(&stderr_bytes)
            .trim()
            .chars()
            .take(240)
            .collect();
        let code_text = status
            .code()
            .map(|c| format!("exit {c}"))
            .unwrap_or_else(|| "terminated by signal".to_string());
        let msg = if stderr_snip.is_empty() {
            format!("原生扩展隔离进程异常退出（{code_text}）")
        } else {
            format!("原生扩展隔离进程异常退出（{code_text}）: {stderr_snip}")
        };
        return Err(("native-worker-failed", msg));
    };

    let envelope: Value = serde_json::from_str(raw_line)
        .map_err(|e| ("invalid-addon-response", format!("解析原生扩展响应失败: {e}")))?;
    if let Some(ok_val) = envelope.get("ok") {
        return Ok(ok_val.clone());
    }
    let err_msg = envelope
        .get("error")
        .and_then(|e| {
            e.get("message")
                .and_then(Value::as_str)
                .or_else(|| e.as_str())
        })
        .unwrap_or("原生扩展调用失败")
        .to_string();
    let err_code = match envelope
        .get("error")
        .and_then(|e| e.get("code"))
        .and_then(Value::as_str)
        .unwrap_or("native-error")
    {
        "native-load-failed" => "native-load-failed",
        "native-symbol-missing" => "native-symbol-missing",
        "native-abi-mismatch" => "native-abi-mismatch",
        "invalid-addon-response" => "invalid-addon-response",
        _ => "native-error",
    };
    Err((err_code, err_msg))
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

/// 查询当前插件可用且已授权的原生扩展信息；未声明、未授权或当前架构无二进制时返回 null。
pub async fn handle_native_info(state: Arc<SandboxState>) -> Result<Value, (&'static str, String)> {
    let Some((_, decl)) = find_declared_target_in(&state.native_addons) else {
        return Ok(Value::Null);
    };
    if !state.permissions.contains("native-addon")
        || !state.is_native_addon_approved_for(&decl.sha256)
    {
        return Ok(Value::Null);
    }
    let (target_key, addon_path) = resolve_and_verify_addon(&state)?;
    let permit = enter_native_worker(&state.plugin_id)?;
    let raw = tokio::task::spawn_blocking(move || {
        spawn_and_run_worker(permit, addon_path, "info".to_string(), None, None, INFO_TIMEOUT_MS)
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
    Ok(Value::Object(out))
}

/// 在隔离子进程中调用插件自带原生动态库方法；当 `to_blob = true` 时自动分配宿主临时文件并对接 coda.media 通道。
pub async fn handle_native_invoke(
    state: Arc<SandboxState>,
    args: Value,
    to_blob: bool,
) -> Result<Value, (&'static str, String)> {
    let (_target_key, addon_path) = resolve_and_verify_addon(&state)?;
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

    let req_json = serde_json::to_string(&Value::Object(req_obj))
        .map_err(|e| ("invalid-arg", format!("序列化调用参数失败: {e}")))?;

    let permit = enter_native_worker(&state.plugin_id)?;
    let worker_res = tokio::task::spawn_blocking(move || {
        spawn_and_run_worker(
            permit,
            addon_path,
            "invoke".to_string(),
            Some(method),
            Some(req_json),
            timeout_ms,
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
