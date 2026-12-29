// 独立子进程原生动态库执行器（兼容 4 符号 coda_addon v1 与 3 符号 coda_plugin v1）：支持常驻复用与大响应临时文件回传。

use serde::Deserialize;
use serde_json::{json, Value};
use std::ffi::{c_char, CStr, CString};
use std::fs;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::path::PathBuf;

pub const WORKER_ARG: &str = "--native-addon-worker";
pub const WORKER_RESIDENT_ARG: &str = "--resident";
pub const WORKER_RESULT_PREFIX: &str = "CODA_NATIVE_RESULT_V1:";
pub const SUPPORTED_ABI_VERSION: u32 = 1;
const MAX_STDIN_BYTES: u64 = 16 * 1024 * 1024;
const INLINE_STDOUT_THRESHOLD: usize = 256 * 1024;

#[repr(C)]
struct PluginBuffer {
    data: *mut u8,
    len: usize,
    capacity: usize,
}

type AbiVersionFn = unsafe extern "C" fn() -> u32;
type InfoFn = unsafe extern "C" fn() -> *mut c_char;
type InvokeFn = unsafe extern "C" fn(*const c_char, *const c_char) -> *mut c_char;
type FreeFn = unsafe extern "C" fn(*mut c_char);
type PluginAbiVersionFn = unsafe extern "C" fn() -> u32;
type PluginCallFn =
    unsafe extern "C" fn(*const c_char, *const c_char, *const c_char, *mut PluginBuffer) -> i32;
type PluginBufferFreeFn = unsafe extern "C" fn(*mut PluginBuffer);

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct WorkerRequest {
    #[serde(default)]
    id: Option<u64>,
    #[serde(default)]
    addon_path: String,
    action: String,
    method: Option<String>,
    req_json: Option<String>,
    work_dir: Option<String>,
    response_path: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ResidentInit {
    addon_path: String,
}

#[cfg(windows)]
mod dynlib {
    use std::ffi::{c_char, c_void, CStr, OsStr};
    use std::os::windows::ffi::OsStrExt;
    use std::path::Path;

    type HModule = *mut c_void;
    type FarProc = *const c_void;

    #[link(name = "kernel32")]
    extern "system" {
        fn LoadLibraryExW(
            lp_lib_file_name: *const u16,
            h_file: *mut c_void,
            dw_flags: u32,
        ) -> HModule;
        fn GetProcAddress(h_module: HModule, lp_proc_name: *const c_char) -> FarProc;
        fn FreeLibrary(h_lib_module: HModule) -> i32;
        fn GetLastError() -> u32;
    }

    // 仅从动态库所在目录与 System32 解析依赖，杜绝当前目录与外部 PATH DLL 劫持。
    const LOAD_FLAGS: u32 = 0x0000_0100 | 0x0000_0800;

    pub struct NativeLibrary {
        handle: HModule,
    }

    impl NativeLibrary {
        pub fn open(path: &Path) -> Result<Self, String> {
            let wide: Vec<u16> = OsStr::new(path)
                .encode_wide()
                .chain(std::iter::once(0))
                .collect();
            let handle =
                unsafe { LoadLibraryExW(wide.as_ptr(), std::ptr::null_mut(), LOAD_FLAGS) };
            if handle.is_null() {
                let err = unsafe { GetLastError() };
                return Err(format!("加载原生动态库失败 (Win32 error {err})"));
            }
            Ok(Self { handle })
        }

        pub unsafe fn symbol(&self, name: &CStr) -> Result<FarProc, String> {
            let proc = GetProcAddress(self.handle, name.as_ptr());
            if proc.is_null() {
                let err = GetLastError();
                return Err(format!(
                    "动态库缺少导出符号 {} (Win32 error {err})",
                    name.to_string_lossy()
                ));
            }
            Ok(proc)
        }
    }

    impl Drop for NativeLibrary {
        fn drop(&mut self) {
            if !self.handle.is_null() {
                unsafe {
                    let _ = FreeLibrary(self.handle);
                }
            }
        }
    }
}

#[cfg(unix)]
mod dynlib {
    use std::ffi::{c_char, c_int, c_void, CStr, CString};
    use std::os::unix::ffi::OsStrExt;
    use std::path::Path;

    #[cfg(target_os = "linux")]
    const RTLD_FLAGS: c_int = 0x00002; // RTLD_NOW | RTLD_LOCAL
    #[cfg(not(target_os = "linux"))]
    const RTLD_FLAGS: c_int = 0x00006; // RTLD_NOW (0x2) | RTLD_LOCAL (0x4)

    #[cfg_attr(target_os = "linux", link(name = "dl"))]
    extern "C" {
        fn dlopen(filename: *const c_char, flags: c_int) -> *mut c_void;
        fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *const c_void;
        fn dlclose(handle: *mut c_void) -> c_int;
        fn dlerror() -> *const c_char;
    }

    pub struct NativeLibrary {
        handle: *mut c_void,
    }

    impl NativeLibrary {
        pub fn open(path: &Path) -> Result<Self, String> {
            let c_path = CString::new(path.as_os_str().as_bytes())
                .map_err(|_| "原生动态库路径包含非法空字节".to_string())?;
            let handle = unsafe { dlopen(c_path.as_ptr(), RTLD_FLAGS) };
            if handle.is_null() {
                let detail = unsafe {
                    let p = dlerror();
                    if p.is_null() {
                        "unknown dlopen error".to_string()
                    } else {
                        CStr::from_ptr(p).to_string_lossy().into_owned()
                    }
                };
                return Err(format!("加载原生动态库失败: {detail}"));
            }
            Ok(Self { handle })
        }

        pub unsafe fn symbol(&self, name: &CStr) -> Result<*const c_void, String> {
            let proc = dlsym(self.handle, name.as_ptr());
            if proc.is_null() {
                return Err(format!("动态库缺少导出符号 {}", name.to_string_lossy()));
            }
            Ok(proc)
        }
    }

    impl Drop for NativeLibrary {
        fn drop(&mut self) {
            if !self.handle.is_null() {
                unsafe {
                    let _ = dlclose(self.handle);
                }
            }
        }
    }
}

struct OwnedCString {
    ptr: *mut c_char,
    free_fn: FreeFn,
}

impl OwnedCString {
    fn to_string_lossy(&self) -> String {
        unsafe { CStr::from_ptr(self.ptr).to_string_lossy().into_owned() }
    }
}

impl Drop for OwnedCString {
    fn drop(&mut self) {
        if !self.ptr.is_null() {
            unsafe { (self.free_fn)(self.ptr) };
        }
    }
}

fn read_owned_c_str(ptr: *mut c_char, free_fn: FreeFn) -> Result<String, (&'static str, String)> {
    if ptr.is_null() {
        return Err(("native-null-result", "原生扩展返回空指针".to_string()));
    }
    let guard = OwnedCString { ptr, free_fn };
    Ok(guard.to_string_lossy())
}

fn normalize_load_path(raw: &str) -> PathBuf {
    #[cfg(windows)]
    {
        if let Some(stripped) = raw.strip_prefix(r"\\?\") {
            if !stripped.starts_with("UNC\\") {
                return PathBuf::from(stripped);
            }
        }
    }
    PathBuf::from(raw)
}

struct AddonV1Symbols {
    abi_version: u32,
    info_fn: InfoFn,
    invoke_fn: InvokeFn,
    free_fn: FreeFn,
}

struct PluginCallV1Symbols {
    abi_version: u32,
    call_fn: PluginCallFn,
    free_fn: PluginBufferFreeFn,
}

struct LoadedAddon {
    _lib: dynlib::NativeLibrary,
    addon: Option<AddonV1Symbols>,
    plugin_call: Option<PluginCallV1Symbols>,
}

impl LoadedAddon {
    fn open(raw_path: &str) -> Result<Self, (&'static str, String)> {
        let path = normalize_load_path(raw_path);
        let lib = dynlib::NativeLibrary::open(&path)
            .map_err(|msg| ("native-load-failed", msg))?;

        let mut first_symbol_err: Option<String> = None;
        let addon = unsafe {
            let s_abi = lib.symbol(CStr::from_bytes_with_nul_unchecked(b"coda_addon_abi_version\0"));
            let s_info = lib.symbol(CStr::from_bytes_with_nul_unchecked(b"coda_addon_info\0"));
            let s_invoke = lib.symbol(CStr::from_bytes_with_nul_unchecked(b"coda_addon_invoke\0"));
            let s_free = lib.symbol(CStr::from_bytes_with_nul_unchecked(b"coda_addon_free\0"));
            match (s_abi, s_info, s_invoke, s_free) {
                (Ok(p_abi), Ok(p_info), Ok(p_inv), Ok(p_free)) => {
                    let abi_fn = std::mem::transmute::<*const std::ffi::c_void, AbiVersionFn>(p_abi);
                    let abi_version = abi_fn();
                    if abi_version != SUPPORTED_ABI_VERSION {
                        return Err((
                            "native-abi-mismatch",
                            format!("原生扩展 ABI 版本不受支持：期望 {SUPPORTED_ABI_VERSION}，实际 {abi_version}"),
                        ));
                    }
                    Some(AddonV1Symbols {
                        abi_version,
                        info_fn: std::mem::transmute::<*const std::ffi::c_void, InfoFn>(p_info),
                        invoke_fn: std::mem::transmute::<*const std::ffi::c_void, InvokeFn>(p_inv),
                        free_fn: std::mem::transmute::<*const std::ffi::c_void, FreeFn>(p_free),
                    })
                }
                (r1, r2, r3, r4) => {
                    first_symbol_err = r1.err().or_else(|| r2.err()).or_else(|| r3.err()).or_else(|| r4.err());
                    None
                }
            }
        };

        let plugin_call = unsafe {
            let s_abi = lib.symbol(CStr::from_bytes_with_nul_unchecked(b"coda_plugin_abi_version\0"));
            let s_call = lib.symbol(CStr::from_bytes_with_nul_unchecked(b"coda_plugin_call\0"));
            let s_free = lib.symbol(CStr::from_bytes_with_nul_unchecked(b"coda_plugin_buffer_free\0"));
            match (s_abi, s_call, s_free) {
                (Ok(p_abi), Ok(p_call), Ok(p_free)) => {
                    let abi_fn = std::mem::transmute::<*const std::ffi::c_void, PluginAbiVersionFn>(p_abi);
                    let abi_version = abi_fn();
                    if abi_version == SUPPORTED_ABI_VERSION {
                        Some(PluginCallV1Symbols {
                            abi_version,
                            call_fn: std::mem::transmute::<*const std::ffi::c_void, PluginCallFn>(p_call),
                            free_fn: std::mem::transmute::<*const std::ffi::c_void, PluginBufferFreeFn>(p_free),
                        })
                    } else {
                        None
                    }
                }
                _ => None,
            }
        };

        if addon.is_none() && plugin_call.is_none() {
            return Err((
                "native-symbol-missing",
                first_symbol_err.unwrap_or_else(|| "动态库未导出受支持的原生扩展符号".to_string()),
            ));
        }

        Ok(Self { _lib: lib, addon, plugin_call })
    }

    fn call_plugin_abi(
        &self,
        op: &str,
        req_json: &str,
        work_dir: Option<&str>,
    ) -> Result<(i32, Value), (&'static str, String)> {
        let syms = self
            .plugin_call
            .as_ref()
            .ok_or(("native-symbol-missing", "动态库未导出 coda_plugin_call".to_string()))?;
        let c_op = CString::new(op).map_err(|_| ("invalid-arg", "方法名包含非法空字节".to_string()))?;
        let c_req =
            CString::new(req_json).map_err(|_| ("invalid-arg", "请求 JSON 包含非法空字节".to_string()))?;
        let c_work = match work_dir.filter(|s| !s.trim().is_empty()) {
            Some(dir) => Some(
                CString::new(dir).map_err(|_| ("invalid-arg", "工作目录包含非法空字节".to_string()))?,
            ),
            None => None,
        };
        let mut buf = PluginBuffer {
            data: std::ptr::null_mut(),
            len: 0,
            capacity: 0,
        };
        let rc = unsafe {
            (syms.call_fn)(
                c_op.as_ptr(),
                c_req.as_ptr(),
                c_work.as_ref().map_or(std::ptr::null(), |s| s.as_ptr()),
                &mut buf,
            )
        };
        let raw_bytes = if !buf.data.is_null() && buf.len > 0 {
            let slice = unsafe { std::slice::from_raw_parts(buf.data, buf.len) };
            let copied = slice.to_vec();
            unsafe { (syms.free_fn)(&mut buf) };
            copied
        } else {
            if !buf.data.is_null() {
                unsafe { (syms.free_fn)(&mut buf) };
            }
            return Err(("native-null-result", "原生扩展返回空缓冲区".to_string()));
        };
        let parsed: Value = serde_json::from_slice(&raw_bytes)
            .map_err(|e| ("invalid-addon-response", format!("原生扩展返回非法 JSON: {e}")))?;
        Ok((rc, parsed))
    }

    fn call_addon_invoke(&self, method: &str, req_json: &str) -> Value {
        let Some(syms) = &self.addon else {
            return json!({ "error": { "code": "native-symbol-missing", "message": "动态库未导出 coda_addon_invoke" } });
        };
        let Ok(c_method) = CString::new(method) else {
            return json!({ "error": { "code": "invalid-arg", "message": "方法名包含非法空字节" } });
        };
        let Ok(c_req) = CString::new(req_json) else {
            return json!({ "error": { "code": "invalid-arg", "message": "请求 JSON 包含非法空字节" } });
        };
        let raw = match read_owned_c_str(
            unsafe { (syms.invoke_fn)(c_method.as_ptr(), c_req.as_ptr()) },
            syms.free_fn,
        ) {
            Ok(s) => s,
            Err((code, msg)) => return json!({ "error": { "code": code, "message": msg } }),
        };
        let parsed: Value = match serde_json::from_str(&raw) {
            Ok(v) => v,
            Err(e) => {
                return json!({
                    "error": {
                        "code": "invalid-addon-response",
                        "message": format!("原生扩展返回非法 JSON: {e}")
                    }
                });
            }
        };
        if let Some(obj) = parsed.as_object() {
            if let Some(ok_val) = obj.get("ok") {
                return json!({ "ok": ok_val });
            }
            if let Some(err_val) = obj.get("error") {
                return json!({ "error": err_val });
            }
        }
        json!({
            "error": {
                "code": "invalid-addon-response",
                "message": "原生扩展返回 JSON 必须包含 ok 或 error 字段"
            }
        })
    }

    fn execute(&self, req: &WorkerRequest) -> Value {
        match req.action.as_str() {
            "info" => {
                if let Some(syms) = &self.addon {
                    let raw = match read_owned_c_str(unsafe { (syms.info_fn)() }, syms.free_fn) {
                        Ok(s) => s,
                        Err((code, msg)) => return json!({ "error": { "code": code, "message": msg } }),
                    };
                    let parsed: Value = serde_json::from_str(&raw).unwrap_or_else(|_| json!({}));
                    return json!({ "ok": { "abiVersion": syms.abi_version, "info": parsed } });
                }
                if let Some(syms) = &self.plugin_call {
                    return match self.call_plugin_abi("info", "{}", None) {
                        Ok((_, parsed)) => json!({ "ok": { "abiVersion": syms.abi_version, "info": parsed } }),
                        Err((code, msg)) => json!({ "error": { "code": code, "message": msg } }),
                    };
                }
                json!({ "error": { "code": "native-symbol-missing", "message": "动态库缺少 info 符号" } })
            }
            "invoke" => {
                let method = req.method.as_deref().unwrap_or("");
                let req_json = req.req_json.as_deref().unwrap_or("{}");
                self.call_addon_invoke(method, req_json)
            }
            "plugin_call" => {
                let method = req.method.as_deref().unwrap_or("");
                let req_json = req.req_json.as_deref().unwrap_or("{}");
                if self.plugin_call.is_some() {
                    match self.call_plugin_abi(method, req_json, req.work_dir.as_deref()) {
                        Ok((rc, parsed)) => {
                            let unsupported = rc != 0
                                && parsed.get("code").and_then(Value::as_str) == Some("unsupported_op");
                            if unsupported && self.addon.is_some() {
                                return self.call_addon_invoke(method, req_json);
                            }
                            return json!({ "ok": parsed });
                        }
                        Err((code, msg)) => return json!({ "error": { "code": code, "message": msg } }),
                    }
                }
                self.call_addon_invoke(method, req_json)
            }
            other => json!({
                "error": {
                    "code": "unsupported",
                    "message": format!("未知 worker 操作: {other}")
                }
            }),
        }
    }
}

fn emit_result(val: &Value) {
    let mut out = io::stdout().lock();
    let _ = writeln!(out, "\n{WORKER_RESULT_PREFIX}{val}");
    let _ = out.flush();
}

fn write_response_file_exclusive(path: &str, data: &[u8]) -> Result<(), String> {
    let target = std::path::Path::new(path);
    let Some(parent) = target.parent() else {
        return Err("响应文件路径缺少父目录".to_string());
    };
    let parent_meta = fs::symlink_metadata(parent)
        .map_err(|e| format!("响应文件父目录不可访问: {e}"))?;
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0400;
        if (parent_meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT) != 0 {
            return Err("响应文件父目录为非法重解析点".to_string());
        }
    }
    if parent_meta.file_type().is_symlink() || !parent_meta.is_dir() {
        return Err("响应文件父目录为非法路径或符号链接".to_string());
    }
    let mut opts = fs::OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let mut file = opts
        .open(target)
        .map_err(|e| format!("无法独占创建响应临时文件: {e}"))?;
    if let Err(e) = file.write_all(data).and_then(|_| file.flush()) {
        drop(file);
        let _ = fs::remove_file(target);
        return Err(format!("写入响应临时文件失败: {e}"));
    }
    Ok(())
}

fn emit_resident_reply(id: u64, mut resp: Value, response_path: Option<&str>) {
    if let Some(obj) = resp.as_object_mut() {
        obj.insert("id".to_string(), Value::from(id));
    }
    let serialized = serde_json::to_string(&resp)
        .unwrap_or_else(|_| format!(r#"{{"id":{id},"error":{{"code":"worker-io","message":"序列化响应失败"}}}}"#));
    if serialized.len() > INLINE_STDOUT_THRESHOLD {
        if let Some(path) = response_path.filter(|s| !s.trim().is_empty()) {
            match write_response_file_exclusive(path, serialized.as_bytes()) {
                Ok(()) => {
                    emit_result(&json!({ "id": id, "responseFile": true }));
                    return;
                }
                Err(msg) => {
                    emit_result(&json!({ "id": id, "error": { "code": "worker-io", "message": msg } }));
                    return;
                }
            }
        }
    }
    let mut out = io::stdout().lock();
    let _ = writeln!(out, "\n{WORKER_RESULT_PREFIX}{serialized}");
    let _ = out.flush();
}

fn run_resident_worker() -> i32 {
    let stdin = io::stdin();
    let mut reader = BufReader::new(stdin.lock());
    let mut init_line = String::new();
    match reader.by_ref().take(MAX_STDIN_BYTES).read_line(&mut init_line) {
        Ok(0) => return 0,
        Ok(_) => {}
        Err(e) => {
            emit_result(&json!({ "ready": false, "error": { "code": "worker-io", "message": format!("读取初始化消息失败: {e}") } }));
            return 1;
        }
    }
    let init: ResidentInit = match serde_json::from_str(init_line.trim()) {
        Ok(v) => v,
        Err(e) => {
            emit_result(&json!({ "ready": false, "error": { "code": "worker-protocol", "message": format!("解析初始化消息失败: {e}") } }));
            return 1;
        }
    };
    let loaded = match LoadedAddon::open(&init.addon_path) {
        Ok(l) => l,
        Err((code, msg)) => {
            emit_result(&json!({ "ready": false, "error": { "code": code, "message": msg } }));
            return 1;
        }
    };
    emit_result(&json!({
        "ready": true,
        "hasPluginCall": loaded.plugin_call.is_some(),
        "hasAddonInvoke": loaded.addon.is_some(),
    }));

    loop {
        let mut line = String::new();
        match reader.by_ref().take(MAX_STDIN_BYTES).read_line(&mut line) {
            Ok(0) => break,
            Ok(_) => {}
            Err(_) => break,
        }
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let req: WorkerRequest = match serde_json::from_str(trimmed) {
            Ok(r) => r,
            Err(e) => {
                emit_result(&json!({
                    "id": 0,
                    "error": { "code": "worker-protocol", "message": format!("解析常驻请求失败: {e}") }
                }));
                continue;
            }
        };
        if req.action == "shutdown" {
            break;
        }
        let req_id = req.id.unwrap_or(0);
        let resp = loaded.execute(&req);
        emit_resident_reply(req_id, resp, req.response_path.as_deref());
    }
    0
}

/// 隔离原生扩展 worker 子进程主入口（支持一次性单请求与 `--resident` 常驻复用两种模式）。
pub fn run_worker_from_stdio() -> i32 {
    if std::env::args().nth(2).as_deref() == Some(WORKER_RESIDENT_ARG) {
        return run_resident_worker();
    }
    let mut raw = Vec::new();
    if let Err(e) = io::stdin().take(MAX_STDIN_BYTES).read_to_end(&mut raw) {
        emit_result(&json!({
            "error": { "code": "worker-io", "message": format!("读取 worker 请求失败: {e}") }
        }));
        return 1;
    }
    let req: WorkerRequest = match serde_json::from_slice(&raw) {
        Ok(r) => r,
        Err(e) => {
            emit_result(&json!({
                "error": { "code": "worker-protocol", "message": format!("解析 worker 请求失败: {e}") }
            }));
            return 1;
        }
    };
    let resp = match LoadedAddon::open(&req.addon_path) {
        Ok(loaded) => loaded.execute(&req),
        Err((code, msg)) => json!({ "error": { "code": code, "message": msg } }),
    };
    emit_result(&resp);
    0
}
