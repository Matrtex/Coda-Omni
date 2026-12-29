// 跨平台原生动态库安全加载器：隔离依赖搜索目录（禁 CWD/PATH 劫持）并自动释放句柄。

#[cfg(windows)]
mod imp {
    use std::ffi::{c_char, c_void, CStr, OsStr};
    use std::os::windows::ffi::OsStrExt;
    use std::path::Path;

    type HModule = *mut c_void;
    type FarProc = *const c_void;
    type DllDirCookie = *mut c_void;

    #[link(name = "kernel32")]
    extern "system" {
        fn LoadLibraryExW(
            lp_lib_file_name: *const u16,
            h_file: *mut c_void,
            dw_flags: u32,
        ) -> HModule;
        fn AddDllDirectory(new_directory: *const u16) -> DllDirCookie;
        fn RemoveDllDirectory(cookie: DllDirCookie) -> i32;
        fn GetProcAddress(h_module: HModule, lp_proc_name: *const c_char) -> FarProc;
        fn FreeLibrary(h_lib_module: HModule) -> i32;
        fn GetLastError() -> u32;
    }

    // 仅从动态库自身目录、受控插件依赖目录与 System32 解析依赖，杜绝当前目录与外部 PATH DLL 劫持。
    const LOAD_FLAGS_BASE: u32 = 0x0000_0100 | 0x0000_0800;
    const LOAD_FLAGS_WITH_USER_DIRS: u32 = 0x0000_0100 | 0x0000_0400 | 0x0000_0800;

    fn to_wide_nul(path: &Path) -> Vec<u16> {
        OsStr::new(path)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect()
    }

    pub struct NativeLibrary {
        handle: HModule,
        dep_cookie: DllDirCookie,
    }

    impl NativeLibrary {
        pub fn open(path: &Path, dep_dir: Option<&Path>) -> Result<Self, String> {
            let mut dep_cookie: DllDirCookie = std::ptr::null_mut();
            let flags = if let Some(dir) = dep_dir {
                let wide_dir = to_wide_nul(dir);
                dep_cookie = unsafe { AddDllDirectory(wide_dir.as_ptr()) };
                if !dep_cookie.is_null() {
                    LOAD_FLAGS_WITH_USER_DIRS
                } else {
                    LOAD_FLAGS_BASE
                }
            } else {
                LOAD_FLAGS_BASE
            };

            let wide = to_wide_nul(path);
            let handle =
                unsafe { LoadLibraryExW(wide.as_ptr(), std::ptr::null_mut(), flags) };
            if handle.is_null() {
                let err = unsafe { GetLastError() };
                if !dep_cookie.is_null() {
                    unsafe {
                        let _ = RemoveDllDirectory(dep_cookie);
                    }
                }
                return Err(format!("加载原生动态库失败 (Win32 error {err})"));
            }
            Ok(Self { handle, dep_cookie })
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
            if !self.dep_cookie.is_null() {
                unsafe {
                    let _ = RemoveDllDirectory(self.dep_cookie);
                }
            }
        }
    }
}

#[cfg(unix)]
mod imp {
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
        pub fn open(path: &Path, _dep_dir: Option<&Path>) -> Result<Self, String> {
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

pub use imp::NativeLibrary;
