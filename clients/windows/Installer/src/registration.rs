// 读取旧安装信息，并以当前用户注册表事务提交卸载项和清单摘要。
use crate::{
    manifest::valid_digest,
    paths::{local, APP, UNINSTALL},
};
use anyhow::{bail, ensure, Context, Result};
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

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Digests {
    /// v0.1.0–v0.1.8 旧版记录（未写入清单与卸载器摘要）。
    Legacy,
    /// 完整登记的清单与卸载器摘要。
    Verified { manifest: String, stub: String },
    /// 摘要或元数据字段残缺/类型异常，安装时切换为修复重装，卸载时拒绝误删。
    Incomplete,
    /// InstallLocation 缺失、类型异常或路径畸形，安装时按失效残留处理并允许重选目录。
    InvalidLocation,
}

#[derive(Clone, Debug)]
pub struct Entry {
    pub path: PathBuf,
    pub version: String,
    pub digests: Digests,
}

impl Entry {
    pub fn verified_digests(&self) -> Option<(&str, &str)> {
        match &self.digests {
            Digests::Verified { manifest, stub } => Some((manifest.as_str(), stub.as_str())),
            _ => None,
        }
    }
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) enum Field {
    Missing,
    InvalidType,
    Value(String),
}

impl Field {
    fn as_str(&self) -> Option<&str> {
        match self {
            Self::Value(s) => Some(s.as_str()),
            _ => None,
        }
    }

    fn is_foreign(&self, expected: &str) -> bool {
        matches!(self, Self::Value(s) if !s.trim().is_empty() && s != expected)
    }
}

#[derive(Clone, Debug)]
pub(crate) struct RawRegistration {
    pub display_name: Field,
    pub publisher: Field,
    pub install_location: Field,
    pub uninstall_string: Field,
    pub manifest_sha: Field,
    pub uninstaller_sha: Field,
    pub display_version: Field,
}

fn read_field(key: &Key, name: &str) -> Result<Field> {
    match key.get_string(name) {
        Ok(s) => Ok(Field::Value(s)),
        Err(e) if e.code() == HRESULT::from_win32(ERROR_FILE_NOT_FOUND.0) => Ok(Field::Missing),
        Err(e)
            if matches!(
                e.code().0 as u32,
                0x8007065E | 0x8007065D | 0x8007000D | 0x80070057 | 0x80070459
            ) =>
        {
            Ok(Field::InvalidType)
        }
        Err(e) => Err(e.into()),
    }
}

fn read_raw(key: &Key) -> Result<RawRegistration> {
    Ok(RawRegistration {
        display_name: read_field(key, "DisplayName")?,
        publisher: read_field(key, "Publisher")?,
        install_location: read_field(key, "InstallLocation")?,
        uninstall_string: read_field(key, "UninstallString")?,
        manifest_sha: read_field(key, "ManifestSHA256")?,
        uninstaller_sha: read_field(key, "UninstallerSHA256")?,
        display_version: read_field(key, "DisplayVersion")?,
    })
}

pub(crate) fn parse_entry(raw: &RawRegistration, strict: bool) -> Result<Option<Entry>> {
    if raw.display_name.is_foreign(crate::PRODUCT) || raw.publisher.is_foreign(PUBLISHER) {
        bail!("现有卸载项与 {} 不匹配，未作更改。", crate::PRODUCT);
    }
    let meta_ok = raw.display_name.as_str() == Some(crate::PRODUCT)
        && raw.publisher.as_str() == Some(PUBLISHER);
    if strict {
        ensure!(meta_ok, "现有卸载项与 {} 不匹配，未作更改。", crate::PRODUCT);
    }
    let version = raw.display_version.as_str().unwrap_or_default().to_owned();
    let parsed_path = match &raw.install_location {
        Field::Value(raw_path) if !raw_path.trim().is_empty() => {
            local(Path::new(raw_path)).ok()
        }
        _ => None,
    };
    let Some(path) = parsed_path else {
        if strict {
            match &raw.install_location {
                Field::Missing => return Ok(None),
                Field::Value(s) if s.trim().is_empty() => return Ok(None),
                Field::InvalidType => bail!("现有卸载项安装路径字段类型异常，未作更改。"),
                Field::Value(raw_path) => {
                    local(Path::new(raw_path))?;
                    unreachable!()
                }
            }
        }
        return Ok(Some(Entry {
            path: PathBuf::new(),
            version,
            digests: Digests::InvalidLocation,
        }));
    };
    let cmd = format!("\"{}\" /UNINSTALL", path.join(UNINSTALL).display());
    let uninstall_ok = raw
        .uninstall_string
        .as_str()
        .is_some_and(|s| s.eq_ignore_ascii_case(&cmd));
    if strict {
        ensure!(
            uninstall_ok,
            "现有卸载项与 {} 不匹配，未作更改。",
            crate::PRODUCT
        );
    }
    let digests = if !meta_ok || !uninstall_ok {
        Digests::Incomplete
    } else {
        match (&raw.manifest_sha, &raw.uninstaller_sha) {
            (Field::Missing, Field::Missing) if !cfg!(feature = "native-lab") => Digests::Legacy,
            (Field::Value(manifest), Field::Value(stub))
                if valid_digest(manifest) && valid_digest(stub) =>
            {
                Digests::Verified {
                    manifest: manifest.clone(),
                    stub: stub.clone(),
                }
            }
            _ => Digests::Incomplete,
        }
    };
    Ok(Some(Entry {
        path,
        version,
        digests,
    }))
}

fn load_installed(strict: bool) -> Result<Option<Entry>> {
    let key = match CURRENT_USER.open(KEY) {
        Ok(key) => key,
        Err(e) if e.code() == HRESULT::from_win32(ERROR_FILE_NOT_FOUND.0) => return Ok(None),
        Err(e) => return Err(e.into()),
    };
    let raw = read_raw(&key)?;
    parse_entry(&raw, strict)
}

/// 严格读取当前安装记录（用于卸载与安装后自检，任何异常均 fail-closed）。
pub fn installed_strict() -> Result<Option<Entry>> {
    load_installed(true)
}

/// 面向安装入口读取当前安装记录：字段缺失、类型错误或路径畸形自动降级为修复/失效残留，避免阻塞安装。
pub fn installed_for_install() -> Result<Option<Entry>> {
    load_installed(false)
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
