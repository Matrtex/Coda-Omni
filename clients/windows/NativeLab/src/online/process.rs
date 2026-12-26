// 通过进程创建属性原子加入作业对象，子进程只继承显式许可的标准流句柄。
use std::{
    collections::BTreeMap,
    ffi::{OsStr, OsString},
    fs::OpenOptions,
    io::{pipe, PipeReader},
    mem::size_of,
    os::windows::{
        ffi::OsStrExt,
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
    },
    path::Path,
};
use windows::{
    core::{Result, PCWSTR, PWSTR},
    Win32::{
        Foundation::{DuplicateHandle, DUPLICATE_SAME_ACCESS, HANDLE, WAIT_TIMEOUT},
        System::Threading::*,
    },
};

fn raw(handle: &impl AsRawHandle) -> HANDLE {
    HANDLE(handle.as_raw_handle())
}
fn inheritable(handle: &impl AsRawHandle) -> Result<OwnedHandle> {
    unsafe {
        let this = GetCurrentProcess();
        let mut copy = HANDLE::default();
        DuplicateHandle(
            this,
            raw(handle),
            this,
            &mut copy,
            0,
            true,
            DUPLICATE_SAME_ACCESS,
        )?;
        Ok(OwnedHandle::from_raw_handle(copy.0))
    }
}

struct Attributes {
    ptr: LPPROC_THREAD_ATTRIBUTE_LIST,
    _storage: Vec<usize>,
}

impl Attributes {
    fn new() -> Result<Self> {
        unsafe {
            let mut size = 0usize;
            let _ = InitializeProcThreadAttributeList(None, 2, None, &mut size);
            if size == 0 {
                return Err(windows::core::Error::from_thread());
            }
            let mut storage = vec![0usize; size.div_ceil(size_of::<usize>())];
            let ptr = LPPROC_THREAD_ATTRIBUTE_LIST(storage.as_mut_ptr().cast());
            InitializeProcThreadAttributeList(Some(ptr), 2, None, &mut size)?;
            Ok(Self {
                ptr,
                _storage: storage,
            })
        }
    }
    // 属性值由调用方保留至 CreateProcessW 完成。
    unsafe fn set(&mut self, id: u32, handles: &[HANDLE]) -> Result<()> {
        UpdateProcThreadAttribute(
            self.ptr,
            0,
            id as usize,
            Some(handles.as_ptr().cast()),
            std::mem::size_of_val(handles),
            None,
            None,
        )
    }
}
impl Drop for Attributes {
    fn drop(&mut self) {
        unsafe { DeleteProcThreadAttributeList(self.ptr) }
    }
}

fn wide(s: &OsStr) -> Vec<u16> {
    s.encode_wide().chain([0]).collect()
}
fn environment(data: &Path, session: &str) -> Vec<u16> {
    let mut values: BTreeMap<&str, OsString> = BTreeMap::new();
    for key in [
        "SYSTEMROOT",
        "WINDIR",
        "TEMP",
        "TMP",
        "USERPROFILE",
        "LOCALAPPDATA",
        "APPDATA",
        "PROGRAMDATA",
    ] {
        if let Some(value) = std::env::var_os(key) {
            values.insert(key, value);
        }
    }
    if !crate::product::LAB {
        for key in [
            "HTTP_PROXY",
            "HTTPS_PROXY",
            "ALL_PROXY",
            "NO_PROXY",
            "CODA_BOOTSTRAP_REPO_URL",
        ] {
            if let Some(value) = std::env::var_os(key) {
                values.insert(key, value);
            }
        }
    }
    values.insert("CODA_BRIDGE_HOST", "127.0.0.1".into());
    values.insert("CODA_BRIDGE_PORT", "0".into());
    values.insert("CODA_DATA_DIR", data.as_os_str().into());
    values.insert("CODA_BRIDGE_READY_SIGNAL", "1".into());
    values.insert("CODA_DESKTOP_SESSION", session.into());
    let mut block = Vec::new();
    for (key, value) in values {
        block.extend(key.encode_utf16());
        block.push(b'=' as u16);
        block.extend(wide(&value));
    }
    block.push(0);
    block
}

pub struct Child(OwnedHandle);
impl Child {
    pub fn active(&self) -> bool {
        unsafe { WaitForSingleObject(raw(&self.0), 0) == WAIT_TIMEOUT }
    }
    pub fn kill(&self) -> Result<()> {
        unsafe { TerminateProcess(raw(&self.0), 1) }
    }
    #[cfg(test)]
    pub fn wait(&self) -> Result<()> {
        if unsafe { WaitForSingleObject(raw(&self.0), 5000) }
            == windows::Win32::Foundation::WAIT_OBJECT_0
        {
            Ok(())
        } else {
            Err(windows::core::Error::from_thread())
        }
    }
    #[cfg(test)]
    pub fn assigned(&self, job: &OwnedHandle) -> bool {
        let mut value = windows::core::BOOL::default();
        unsafe {
            windows::Win32::System::JobObjects::IsProcessInJob(
                raw(&self.0),
                Some(raw(job)),
                &mut value,
            )
            .is_ok()
                && value.as_bool()
        }
    }
}

pub fn launch(
    exe: &Path,
    data: &Path,
    session: &str,
    job: &OwnedHandle,
) -> Result<(Child, PipeReader)> {
    let (reader, writer) = pipe()?;
    let null = OpenOptions::new().read(true).write(true).open("NUL")?;
    let output = inheritable(&writer)?;
    let sink = inheritable(&null)?;
    let jobs = [raw(job)];
    let streams = [raw(&output), raw(&sink)];
    let mut attrs = Attributes::new()?;
    let app = wide(exe.as_os_str());
    let mut line = vec![34u16];
    line.extend(exe.as_os_str().encode_wide());
    line.extend([34, 0]);
    let dir = wide(data.as_os_str());
    let env = environment(data, session);
    unsafe {
        attrs.set(PROC_THREAD_ATTRIBUTE_JOB_LIST, &jobs)?;
        attrs.set(PROC_THREAD_ATTRIBUTE_HANDLE_LIST, &streams)?;
        let info = STARTUPINFOEXW {
            StartupInfo: STARTUPINFOW {
                cb: size_of::<STARTUPINFOEXW>() as u32,
                dwFlags: STARTF_USESTDHANDLES,
                hStdInput: streams[1],
                hStdOutput: streams[0],
                hStdError: streams[1],
                ..Default::default()
            },
            lpAttributeList: attrs.ptr,
        };
        let mut process = PROCESS_INFORMATION::default();
        CreateProcessW(
            PCWSTR(app.as_ptr()),
            Some(PWSTR(line.as_mut_ptr())),
            None,
            None,
            true,
            CREATE_NO_WINDOW | CREATE_UNICODE_ENVIRONMENT | EXTENDED_STARTUPINFO_PRESENT,
            Some(env.as_ptr().cast()),
            PCWSTR(dir.as_ptr()),
            &info.StartupInfo,
            &mut process,
        )?;
        drop(OwnedHandle::from_raw_handle(process.hThread.0));
        Ok((
            Child(OwnedHandle::from_raw_handle(process.hProcess.0)),
            reader,
        ))
    }
}
