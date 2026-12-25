// 读取旧安装信息，并以当前用户注册表事务提交卸载项和清单摘要。
use crate::paths::{local, APP, UNINSTALL};
use anyhow::{ensure, Context, Result};
use std::path::{Path, PathBuf};
use windows::{
    core::{HRESULT, HSTRING},
    Win32::{
        Foundation::{ERROR_FILE_NOT_FOUND, HANDLE},
        System::Registry::{RegDeleteKeyTransactedW, HKEY_CURRENT_USER},
    },
};
use windows_registry::{Key, Transaction, CURRENT_USER};

const KEY: &str = concat!(
    r"Software\Microsoft\Windows\CurrentVersion\Uninstall\",
    env!("SETUP_PRODUCT")
);
const PUBLISHER: &str = "Coda-Omni Contributors (Noncommercial)";

pub struct Entry {
    pub path: PathBuf,
    pub version: String,
    pub digests: Option<(String, String)>,
}

fn value(key: &Key, name: &str) -> Result<Option<String>> {
    match key.get_string(name) {
        Ok(s) => Ok(Some(s)),
        Err(e) if e.code() == HRESULT::from_win32(ERROR_FILE_NOT_FOUND.0) => Ok(None),
        Err(e) => Err(e.into()),
    }
}

pub fn installed() -> Result<Option<Entry>> {
    let key = match CURRENT_USER.open(KEY) {
        Ok(key) => key,
        Err(e) if e.code() == HRESULT::from_win32(ERROR_FILE_NOT_FOUND.0) => return Ok(None),
        Err(e) => return Err(e.into()),
    };
    let path = local(Path::new(&key.get_string("InstallLocation")?))?;
    let cmd = format!("\"{}\" /UNINSTALL", path.join(UNINSTALL).display());
    ensure!(
        key.get_string("DisplayName")? == crate::PRODUCT
            && key.get_string("Publisher")? == PUBLISHER
            && key
                .get_string("UninstallString")?
                .eq_ignore_ascii_case(&cmd),
        "现有卸载项与 {} 不匹配，未作更改。",
        crate::PRODUCT
    );
    let digests = match (
        value(&key, "ManifestSHA256")?,
        value(&key, "UninstallerSHA256")?,
    ) {
        (None, None) if !cfg!(feature = "native-lab") => None,
        (Some(manifest), Some(stub)) => Some((manifest, stub)),
        _ => anyhow::bail!("安装记录不完整，未作更改。"),
    };
    Ok(Some(Entry {
        path,
        version: key.get_string("DisplayVersion")?,
        digests,
    }))
}

pub fn register(dir: &Path, version: &str, size: u64, manifest: &str, stub: &str) -> Result<()> {
    let transaction = Transaction::new()?;
    let key = CURRENT_USER
        .options()
        .transaction(&transaction)
        .read()
        .write()
        .create()
        .open(KEY)?;
    let cmd = format!("\"{}\" /UNINSTALL", dir.join(UNINSTALL).display());
    key.set_string("DisplayName", crate::PRODUCT)?;
    key.set_string("DisplayVersion", version)?;
    key.set_string("Publisher", PUBLISHER)?;
    key.set_string("InstallLocation", dir.to_str().context("安装目录无效")?)?;
    key.set_string("DisplayIcon", format!("\"{}\",0", dir.join(APP).display()))?;
    key.set_string("UninstallString", &cmd)?;
    key.set_string("QuietUninstallString", format!("{cmd} /SILENT"))?;
    key.set_string("ManifestSHA256", manifest)?;
    key.set_string("UninstallerSHA256", stub)?;
    key.set_u32("EstimatedSize", size.div_ceil(1024) as u32)?;
    key.set_u32("NoModify", 1)?;
    key.set_u32("NoRepair", 1)?;
    drop(key);
    transaction.commit()?;
    Ok(())
}

pub fn remove() -> Result<()> {
    let transaction = Transaction::new()?;
    unsafe {
        RegDeleteKeyTransactedW(
            HKEY_CURRENT_USER,
            &HSTRING::from(KEY),
            0,
            None,
            HANDLE(transaction.as_raw()),
            None,
        )
        .ok()?;
    }
    transaction.commit()?;
    Ok(())
}
