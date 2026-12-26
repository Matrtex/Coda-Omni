// 通过 Windows 已知文件夹和 Shell COM 接口管理本安装目录的快捷方式。
use crate::{
    paths::{absolute, local, same, APP, UNINSTALL},
    transaction::Batch,
};
use anyhow::{ensure, Result};
use std::{
    path::{Path, PathBuf},
    ptr,
};
use windows::{
    core::{Interface, GUID, HSTRING, PWSTR},
    Win32::{
        Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HANDLE},
        System::{
            Com::{
                CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, IPersistFile,
                CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, STGM_READ, STGM_SHARE_DENY_NONE,
            },
            Threading::CreateMutexW,
        },
        UI::Shell::{
            FOLDERID_Desktop, FOLDERID_LocalAppData, FOLDERID_Programs, IShellLinkW,
            SHGetKnownFolderPath, ShellLink, KF_FLAG_DEFAULT, SLGP_RAWPATH,
        },
    },
};

pub struct Exclusive(HANDLE);
impl Exclusive {
    pub fn acquire() -> Result<Self> {
        unsafe {
            let handle = Self(CreateMutexW(
                None,
                false,
                &HSTRING::from(if cfg!(feature = "native-lab") {
                    r"Local\CodaNativeLab.Setup"
                } else {
                    r"Local\CodaOmni.Setup"
                }),
            )?);
            ensure!(
                GetLastError() != ERROR_ALREADY_EXISTS,
                "另一个安装或卸载任务正在运行。"
            );
            Ok(handle)
        }
    }
}

impl Drop for Exclusive {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

pub struct Apartment;

impl Apartment {
    pub fn init() -> Result<Self> {
        unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        }
        Ok(Self)
    }
}

impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe {
            CoUninitialize();
        }
    }
}

pub unsafe fn take_path(raw: PWSTR) -> Result<PathBuf> {
    unsafe {
        let name = raw.to_string();
        CoTaskMemFree(Some(raw.0.cast()));
        local(Path::new(&name?))
    }
}

unsafe fn take_absolute(raw: PWSTR) -> Result<PathBuf> {
    unsafe {
        let name = raw.to_string();
        CoTaskMemFree(Some(raw.0.cast()));
        absolute(Path::new(&name?))
    }
}

fn folder(id: &GUID) -> Result<PathBuf> {
    unsafe { take_path(SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None)?) }
}

// 快捷方式所在的系统文件夹可被重定向（包括盘符根目录或 UNC 共享），
// 不套用安装目录的 local() 限制，但仍要求是绝对路径。
fn shortcut_folder(id: &GUID) -> Result<PathBuf> {
    unsafe { take_absolute(SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None)?) }
}

pub fn default_dir() -> Result<PathBuf> {
    Ok(folder(&FOLDERID_LocalAppData)?
        .join("Programs")
        .join(crate::PRODUCT))
}

#[derive(Clone, Copy)]
pub struct Links {
    pub menu: bool,
    pub desktop: bool,
}

fn belongs_to(path: &Path, target: &Path, args: &str) -> Result<bool> {
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        let file: IPersistFile = link.cast()?;
        file.Load(
            &HSTRING::from(path.as_os_str()),
            STGM_READ | STGM_SHARE_DENY_NONE,
        )?;
        let mut buf = vec![0; 32768];
        link.GetPath(&mut buf, ptr::null_mut(), SLGP_RAWPATH.0 as u32)?;
        let actual = String::from_utf16(buf.split(|b| *b == 0).next().unwrap())?;
        buf.fill(0);
        link.GetArguments(&mut buf)?;
        let params = String::from_utf16(buf.split(|b| *b == 0).next().unwrap())?;
        Ok(same(Path::new(&actual), target) && params.eq_ignore_ascii_case(args))
    }
}

fn change(
    batch: &mut Batch,
    dir: &Path,
    folder: &Path,
    name: &str,
    exe: &str,
    wanted: Option<bool>,
) -> Result<()> {
    let path = folder.join(name);
    let target = dir.join(exe);
    let args = if exe == UNINSTALL { "/UNINSTALL" } else { "" };
    if let Some(existing) = batch.dirs.existing(&path)? {
        // 不解析或执行快捷方式；仅当原始目标和参数都指向本安装时允许移除。
        if wanted.is_some() || !belongs_to(&path, &target, args).unwrap_or(false) {
            return Ok(());
        }
        drop(existing);
        let temp = batch.workspace(folder, ".coda-link-")?;
        batch.backup(&path, &temp.join(name), false)?;
        return Ok(());
    }
    if wanted != Some(true) {
        return Ok(());
    }
    let temp = batch.workspace(folder, ".coda-link-")?;
    let staged = temp.join(name);
    // 先独占创建暂存文件，永不直接覆盖桌面上的同名项目。
    drop(batch.create(&staged)?);
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        link.SetPath(&HSTRING::from(target.as_os_str()))?;
        link.SetWorkingDirectory(&HSTRING::from(dir.as_os_str()))?;
        link.SetArguments(&HSTRING::from(args))?;
        let file: IPersistFile = link.cast()?;
        file.Save(&HSTRING::from(staged.as_os_str()), true)?;
    }
    batch.relocate(&staged, &path)
}

pub fn update(batch: &mut Batch, dir: &Path, links: Option<Links>) -> Result<()> {
    let menu = links.map(|v| v.menu);
    let desktop = links.map(|v| v.desktop);
    if menu != Some(false) {
        let programs = shortcut_folder(&FOLDERID_Programs)?;
        let menu_dir = programs.join(crate::PRODUCT);
        let app_link = format!("{}.lnk", crate::PRODUCT);
        let remove_link = format!("卸载 {}.lnk", crate::PRODUCT);
        change(batch, dir, &menu_dir, &app_link, APP, menu)?;
        change(batch, dir, &menu_dir, &remove_link, UNINSTALL, menu)?;
        if menu.is_none() {
            batch.prune_parents(&menu_dir.join(app_link), &programs);
        }
    }
    if desktop != Some(false) {
        change(
            batch,
            dir,
            &shortcut_folder(&FOLDERID_Desktop)?,
            &format!("{}.lnk", crate::PRODUCT),
            APP,
            desktop,
        )?;
    }
    Ok(())
}
