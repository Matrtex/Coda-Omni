// 按应用通道和 Windows 会话串行创建主窗口，避免同时双击打开两个空实例。
use windows::{
    core::{Error, Result, HSTRING},
    Win32::{
        Foundation::*,
        System::Threading::{CreateMutexW, ReleaseMutex, WaitForSingleObject},
    },
};

pub(super) struct Startup(HANDLE);
impl Startup {
    pub fn enter() -> Result<Self> {
        Self::acquire(
            &format!("Local\\{}.WindowStartup", env!("APP_PRODUCT")),
            5000,
        )
    }
    fn acquire(name: &str, timeout: u32) -> Result<Self> {
        unsafe {
            let mutex = CreateMutexW(None, false, &HSTRING::from(name))?;
            match WaitForSingleObject(mutex, timeout) {
                WAIT_OBJECT_0 | WAIT_ABANDONED => Ok(Self(mutex)),
                state => {
                    let error = if state == WAIT_TIMEOUT {
                        Error::new(E_FAIL, "另一个窗口正在启动，请稍后重试")
                    } else {
                        Error::from_thread()
                    };
                    let _ = CloseHandle(mutex);
                    Err(error)
                }
            }
        }
    }
}
impl Drop for Startup {
    fn drop(&mut self) {
        unsafe {
            let _ = ReleaseMutex(self.0);
            let _ = CloseHandle(self.0);
        }
    }
}

#[test]
fn simultaneous_launch_waits_for_window_publication() {
    let name = format!("Local\\CodaTest.{}.WindowStartup", std::process::id());
    let owner = Startup::acquire(&name, 1000).unwrap();
    std::thread::scope(|scope| {
        scope
            .spawn(|| {
                assert!(Startup::acquire(&name, 0).is_err());
                let _other = Startup::acquire(&format!("{name}.isolated"), 0).unwrap();
            })
            .join()
            .unwrap();
        drop(owner);
        scope
            .spawn(|| {
                let _next = Startup::acquire(&name, 0).unwrap();
            })
            .join()
            .unwrap();
    });
}
