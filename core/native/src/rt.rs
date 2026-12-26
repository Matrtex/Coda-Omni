// Windows 实时音频回调线程优先级提升（MMCSS Pro Audio），退出时仅在原线程撤销。

#[cfg(target_os = "windows")]
mod imp {
    use std::ffi::c_void;
    use std::sync::OnceLock;
    use std::thread::{self, ThreadId};

    const LOAD_LIBRARY_SEARCH_SYSTEM32: u32 = 0x0000_0800;
    const THREAD_PRIORITY_ABOVE_NORMAL: i32 = 1;
    const THREAD_PRIORITY_HIGHEST: i32 = 2;

    const AVRT_DLL: &[u16] = &[
        b'a' as u16,
        b'v' as u16,
        b'r' as u16,
        b't' as u16,
        b'.' as u16,
        b'd' as u16,
        b'l' as u16,
        b'l' as u16,
        0,
    ];
    const TASK_PRO_AUDIO: &[u16] = &[
        b'P' as u16,
        b'r' as u16,
        b'o' as u16,
        b' ' as u16,
        b'A' as u16,
        b'u' as u16,
        b'd' as u16,
        b'i' as u16,
        b'o' as u16,
        0,
    ];

    type AvSetFn = unsafe extern "system" fn(*const u16, *mut u32) -> isize;
    type AvRevertFn = unsafe extern "system" fn(isize) -> i32;

    #[link(name = "kernel32")]
    extern "system" {
        fn LoadLibraryExW(lib_file_name: *const u16, file: isize, flags: u32) -> isize;
        fn GetProcAddress(module: isize, proc_name: *const u8) -> *const c_void;
        fn GetCurrentThread() -> isize;
        fn SetThreadPriority(thread: isize, priority: i32) -> i32;
    }

    struct AvrtApi {
        set: AvSetFn,
        revert: AvRevertFn,
    }

    // 函数指针指向进程内常驻系统 DLL 导出的入口地址，可安全跨线程只读共享。
    unsafe impl Send for AvrtApi {}
    unsafe impl Sync for AvrtApi {}

    static AVRT: OnceLock<Option<AvrtApi>> = OnceLock::new();

    fn avrt_api() -> Option<&'static AvrtApi> {
        AVRT.get_or_init(|| unsafe {
            // 仅从 System32 加载，避免 DLL 搜索路径劫持，且不额外引入依赖 crate。
            let module = LoadLibraryExW(AVRT_DLL.as_ptr(), 0, LOAD_LIBRARY_SEARCH_SYSTEM32);
            if module == 0 {
                return None;
            }
            let set = GetProcAddress(module, c"AvSetMmThreadCharacteristicsW".as_ptr().cast());
            let revert = GetProcAddress(module, c"AvRevertMmThreadCharacteristics".as_ptr().cast());
            if set.is_null() || revert.is_null() {
                return None;
            }
            Some(AvrtApi {
                set: std::mem::transmute::<*const c_void, AvSetFn>(set),
                revert: std::mem::transmute::<*const c_void, AvRevertFn>(revert),
            })
        })
        .as_ref()
    }

    pub(crate) fn prefetch_rt_api() {
        let _ = avrt_api();
    }

    /// 提升后台解码控制线程优先级，防止 UI/D3D11/WIC 突发渲染抢占音频解码导致短暂卡顿。
    pub(crate) fn promote_decode_thread() {
        unsafe {
            let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);
        }
    }

    /// 提升后台音频预读线程优先级，避免网络分段拉取被密集 UI 任务饿死。
    pub(crate) fn promote_prefetch_thread() {
        unsafe {
            let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_ABOVE_NORMAL);
        }
    }

    pub(crate) struct RtPriorityGuard {
        attempted: bool,
        handle: isize,
        owner: Option<ThreadId>,
    }

    impl RtPriorityGuard {
        pub(crate) const fn new() -> Self {
            Self {
                attempted: false,
                handle: 0,
                owner: None,
            }
        }

        pub(crate) fn promote_once(&mut self) {
            if self.attempted {
                return;
            }
            self.attempted = true;
            if let Some(api) = avrt_api() {
                let mut task_index = 0u32;
                let handle = unsafe { (api.set)(TASK_PRO_AUDIO.as_ptr(), &mut task_index) };
                if handle != 0 {
                    self.handle = handle;
                    self.owner = Some(thread::current().id());
                    return;
                }
            }
            // MMCSS 不可用或受限时退回到最高常规优先级，避免使用 TIME_CRITICAL 饿死系统线程。
            unsafe {
                let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);
            }
        }

        #[cfg(test)]
        pub(crate) fn attempted(&self) -> bool {
            self.attempted
        }

        #[cfg(test)]
        pub(crate) fn has_mmcss_handle(&self) -> bool {
            self.handle != 0
        }
    }

    impl Drop for RtPriorityGuard {
        fn drop(&mut self) {
            if self.handle != 0 && self.owner == Some(thread::current().id()) {
                if let Some(api) = AVRT.get().and_then(|v| v.as_ref()) {
                    unsafe {
                        let _ = (api.revert)(self.handle);
                    }
                }
            }
        }
    }
}

#[cfg(not(target_os = "windows"))]
mod imp {
    pub(crate) fn prefetch_rt_api() {}
    pub(crate) fn promote_decode_thread() {}
    pub(crate) fn promote_prefetch_thread() {}

    pub(crate) struct RtPriorityGuard;

    impl RtPriorityGuard {
        pub(crate) const fn new() -> Self {
            Self
        }

        pub(crate) fn promote_once(&mut self) {}
    }
}

pub(crate) use imp::{
    prefetch_rt_api, promote_decode_thread, promote_prefetch_thread, RtPriorityGuard,
};
