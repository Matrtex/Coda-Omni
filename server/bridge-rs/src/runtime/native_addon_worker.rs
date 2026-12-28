// 独立子进程原生动态库执行器（coda_plugin_addon_v1 C ABI）：无特权隔离加载插件自带动态库并通过 stdin/stdout 帧协议返回结果。

use serde::Deserialize;
use serde_json::{json, Value};
use std::ffi::{c_char, CStr, CString};
use std::io::{self, Read, Write};
use std::path::PathBuf;

pub const WORKER_ARG: &str = "--native-addon-worker";
pub const WORKER_RESULT_PREFIX: &str = "CODA_NATIVE_RESULT_V1:";
pub const SUPPORTED_ABI_VERSION: u32 = 1;
const MAX_STDIN_BYTES: u64 = 16 * 1024 * 1024;

type AbiVersionFn = unsafe extern "C" fn() -> u32;
type InfoFn = unsafe extern "C" fn() -> *mut c_char;
type InvokeFn = unsafe extern "C" fn(*const c_char, *const c_char) -> *mut c_char;
type FreeFn = unsafe extern "C" fn(*mut c_char);

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct WorkerRequest {
    addon_path: String,
    action: String,
    method: Option<String>,
    req_json: Option<String>,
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

fn execute_request(req: WorkerRequest) -> Value {
    let path = normalize_load_path(&req.addon_path);
    let lib = match dynlib::NativeLibrary::open(&path) {
        Ok(l) => l,
        Err(msg) => return json!({ "error": { "code": "native-load-failed", "message": msg } }),
    };

    let (abi_fn, info_fn, invoke_fn, free_fn): (AbiVersionFn, InfoFn, InvokeFn, FreeFn) = unsafe {
        let s_abi = match lib.symbol(CStr::from_bytes_with_nul_unchecked(b"coda_addon_abi_version\0")) {
            Ok(p) => std::mem::transmute::<*const std::ffi::c_void, AbiVersionFn>(p),
            Err(m) => return json!({ "error": { "code": "native-symbol-missing", "message": m } }),
        };
        let s_info = match lib.symbol(CStr::from_bytes_with_nul_unchecked(b"coda_addon_info\0")) {
            Ok(p) => std::mem::transmute::<*const std::ffi::c_void, InfoFn>(p),
            Err(m) => return json!({ "error": { "code": "native-symbol-missing", "message": m } }),
        };
        let s_invoke = match lib.symbol(CStr::from_bytes_with_nul_unchecked(b"coda_addon_invoke\0")) {
            Ok(p) => std::mem::transmute::<*const std::ffi::c_void, InvokeFn>(p),
            Err(m) => return json!({ "error": { "code": "native-symbol-missing", "message": m } }),
        };
        let s_free = match lib.symbol(CStr::from_bytes_with_nul_unchecked(b"coda_addon_free\0")) {
            Ok(p) => std::mem::transmute::<*const std::ffi::c_void, FreeFn>(p),
            Err(m) => return json!({ "error": { "code": "native-symbol-missing", "message": m } }),
        };
        (s_abi, s_info, s_invoke, s_free)
    };

    let abi_version = unsafe { abi_fn() };
    if abi_version != SUPPORTED_ABI_VERSION {
        return json!({
            "error": {
                "code": "native-abi-mismatch",
                "message": format!("原生扩展 ABI 版本不受支持：期望 {SUPPORTED_ABI_VERSION}，实际 {abi_version}")
            }
        });
    }

    match req.action.as_str() {
        "info" => {
            let raw = match read_owned_c_str(unsafe { info_fn() }, free_fn) {
                Ok(s) => s,
                Err((code, msg)) => return json!({ "error": { "code": code, "message": msg } }),
            };
            let parsed: Value = serde_json::from_str(&raw).unwrap_or_else(|_| json!({}));
            json!({ "ok": { "abiVersion": abi_version, "info": parsed } })
        }
        "invoke" => {
            let method = req.method.unwrap_or_default();
            let req_json = req.req_json.unwrap_or_else(|| "{}".to_string());
            let Ok(c_method) = CString::new(method) else {
                return json!({ "error": { "code": "invalid-arg", "message": "方法名包含非法空字节" } });
            };
            let Ok(c_req) = CString::new(req_json) else {
                return json!({ "error": { "code": "invalid-arg", "message": "请求 JSON 包含非法空字节" } });
            };
            let raw = match read_owned_c_str(
                unsafe { invoke_fn(c_method.as_ptr(), c_req.as_ptr()) },
                free_fn,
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
        other => json!({
            "error": {
                "code": "unsupported",
                "message": format!("未知 worker 操作: {other}")
            }
        }),
    }
}

fn emit_result(val: &Value) {
    let mut out = io::stdout().lock();
    let _ = writeln!(out, "\n{WORKER_RESULT_PREFIX}{val}");
    let _ = out.flush();
}

/// 隔离原生扩展 worker 子进程主入口（由主程序在 `--native-addon-worker` 模式下直接进入）。
pub fn run_worker_from_stdio() -> i32 {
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
    let resp = execute_request(req);
    emit_result(&resp);
    0
}
