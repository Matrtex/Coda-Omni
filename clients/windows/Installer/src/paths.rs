// 校验本地路径与包内文件名，持有各级目录句柄以阻止重解析点替换。
use anyhow::{bail, ensure, Context, Result};
use std::{
    collections::HashMap,
    fmt,
    fs::{self, File, OpenOptions},
    io::ErrorKind,
    os::windows::fs::{MetadataExt, OpenOptionsExt},
    path::{Path, PathBuf},
};
use windows::Win32::Storage::FileSystem::{
    FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT,
    FILE_READ_ATTRIBUTES, FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE,
};

pub const APP: &str = if cfg!(feature = "native-lab") {
    "CodaNativeLab.exe"
} else {
    "CodaOmni.exe"
};
pub const MANIFEST: &str = "coda-manifest.json";
pub const UNINSTALL: &str = "Uninstall.exe";

fn valid_part(part: &str) -> bool {
    let stem = part
        .split('.')
        .next()
        .unwrap_or("")
        .trim_end()
        .to_ascii_uppercase();
    let device = matches!(
        stem.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) || ["COM", "LPT"].iter().any(|s| {
        stem.strip_prefix(s).is_some_and(|n| {
            matches!(
                n,
                "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
            )
        })
    });
    !device
        && !part.is_empty()
        && !part.ends_with([' ', '.'])
        && part.encode_utf16().count() <= 255
        && !part.contains(['<', '>', ':', '"', '/', '\\', '|', '?', '*'])
        && !part.chars().any(char::is_control)
}

pub fn relative(name: &str) -> Result<()> {
    // CI 的临时目录可能使用 Windows 短路径，但归档本身不能通过 8.3 别名引用其他文件。
    ensure!(
        name.len() <= 4096
            && name.split('/').all(valid_part)
            && !name
                .as_bytes()
                .windows(2)
                .any(|pair| pair[0] == b'~' && pair[1].is_ascii_digit()),
        "安装包中的路径无效：{name:?}"
    );
    let first = name.split('/').next().unwrap();
    ensure!(
        !first.eq_ignore_ascii_case(UNINSTALL)
            && (!first.eq_ignore_ascii_case(MANIFEST) || name == MANIFEST),
        "安装包使用了保留路径：{name}"
    );
    Ok(())
}

pub fn local(path: &Path) -> Result<PathBuf> {
    let raw = path
        .to_str()
        .context("目录名不是有效的 Unicode")?
        .replace('/', "\\");
    let bytes = raw.as_bytes();
    ensure!(
        bytes.len() > 3 && bytes[0].is_ascii_alphabetic() && &bytes[1..3] == b":\\",
        "请选择本机磁盘上的绝对目录，不能使用磁盘根目录。"
    );
    let clean = raw.trim_end_matches('\\');
    ensure!(
        clean.len() > 3 && clean[3..].split('\\').all(valid_part),
        "目录包含无效名称、设备名或相对路径。"
    );
    Ok(PathBuf::from(clean))
}

// 系统已知文件夹（快捷方式目标）允许被重定向到 UNC 或盘符根目录，只要求是绝对路径。
// 安装目录本身仍必须通过 local() 的严格本机非根目录校验。
pub fn absolute(path: &Path) -> Result<PathBuf> {
    let raw = path.to_str().context("目录名不是有效的 Unicode")?;
    ensure!(
        !raw.is_empty() && path.is_absolute(),
        "系统目录不是绝对路径：{raw:?}"
    );
    Ok(path.to_path_buf())
}

pub fn same(a: &Path, b: &Path) -> bool {
    a.as_os_str()
        .to_string_lossy()
        .replace('/', "\\")
        .to_uppercase()
        == b.as_os_str()
            .to_string_lossy()
            .replace('/', "\\")
            .to_uppercase()
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PathHazard {
    ReparsePoint,
    NotDirectory,
    SameNameDirectory,
    PermissionDenied,
}

#[derive(Debug)]
pub struct PathHazardError {
    pub hazard: PathHazard,
    pub path: PathBuf,
}

impl fmt::Display for PathHazardError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.hazard {
            PathHazard::ReparsePoint => write!(
                f,
                "路径包含符号链接或联接点（重解析点），出于安全限制禁止访问：{}",
                self.path.display()
            ),
            PathHazard::NotDirectory => write!(
                f,
                "目标路径被普通文件占用而非目录：{}",
                self.path.display()
            ),
            PathHazard::SameNameDirectory => write!(
                f,
                "目标文件位置存在同名目录：{}",
                self.path.display()
            ),
            PathHazard::PermissionDenied => write!(
                f,
                "路径权限不足，无法访问：{}",
                self.path.display()
            ),
        }
    }
}

impl std::error::Error for PathHazardError {}

pub fn path_hazard(error: &anyhow::Error) -> Option<PathHazard> {
    error
        .chain()
        .find_map(|cause| cause.downcast_ref::<PathHazardError>().map(|e| e.hazard))
}

fn hazard_err(hazard: PathHazard, path: &Path) -> anyhow::Error {
    PathHazardError {
        hazard,
        path: path.to_path_buf(),
    }
    .into()
}

fn classify_denied(path: &Path, expect_directory: bool) -> PathHazard {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0 => {
            PathHazard::ReparsePoint
        }
        Ok(meta) if !expect_directory && meta.is_dir() => PathHazard::SameNameDirectory,
        Ok(meta) if expect_directory && !meta.is_dir() => PathHazard::NotDirectory,
        _ => PathHazard::PermissionDenied,
    }
}

fn plain(file: &File, path: &Path, directory: bool) -> Result<()> {
    let meta = file.metadata()?;
    if meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0 {
        return Err(hazard_err(PathHazard::ReparsePoint, path));
    }
    if directory && !meta.is_dir() {
        return Err(hazard_err(PathHazard::NotDirectory, path));
    }
    if !directory && !meta.is_file() {
        return Err(hazard_err(PathHazard::SameNameDirectory, path));
    }
    Ok(())
}

#[derive(Default)]
pub struct Directories {
    locks: HashMap<PathBuf, File>,
    created: Vec<PathBuf>,
}

impl Directories {
    pub fn pin(&mut self, path: &Path, create: bool) -> Result<bool> {
        // 使用原始路径逐级打开，避免 canonicalize 预先追踪联接点。
        let mut missing = Vec::new();
        for dir in path.ancestors() {
            if self.locks.contains_key(dir) {
                break;
            }
            missing.push(dir);
        }
        for dir in missing.into_iter().rev() {
            let open = || {
                OpenOptions::new()
                    .access_mode(FILE_READ_ATTRIBUTES.0)
                    .share_mode(FILE_SHARE_READ.0 | FILE_SHARE_WRITE.0)
                    .custom_flags(FILE_FLAG_BACKUP_SEMANTICS.0 | FILE_FLAG_OPEN_REPARSE_POINT.0)
                    .open(dir)
            };
            let handle = match open() {
                Ok(file) => file,
                Err(e)
                    if e.kind() == ErrorKind::NotFound
                        || (!create && matches!(e.raw_os_error(), Some(15 | 21))) =>
                {
                    if !create {
                        return Ok(false);
                    }
                    fs::create_dir(dir).with_context(|| format!("无法创建 {}", dir.display()))?;
                    self.created.push(dir.to_owned());
                    open()?
                }
                Err(e) if e.kind() == ErrorKind::PermissionDenied => {
                    return Err(hazard_err(classify_denied(dir, true), dir));
                }
                Err(e) => bail!("无法打开目录 {}：{e}", dir.display()),
            };
            plain(&handle, dir, true)?;
            self.locks.insert(dir.to_owned(), handle);
        }
        Ok(true)
    }

    pub fn existing(&mut self, path: &Path) -> Result<Option<File>> {
        if !self.pin(path.parent().context("缺少父目录")?, false)? {
            return Ok(None);
        }
        let handle = match OpenOptions::new()
            .read(true)
            .share_mode(FILE_SHARE_READ.0 | FILE_SHARE_DELETE.0)
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT.0)
            .open(path)
        {
            Ok(file) => file,
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
            Err(e) if e.kind() == ErrorKind::PermissionDenied => {
                return Err(hazard_err(classify_denied(path, false), path));
            }
            Err(e) => return Err(e).with_context(|| format!("无法读取 {}", path.display())),
        };
        plain(&handle, path, false)?;
        Ok(Some(handle))
    }

    pub fn required(&mut self, path: &Path) -> Result<File> {
        self.existing(path)?
            .with_context(|| format!("文件不存在：{}", path.display()))
    }

    pub fn release(&mut self, mut empty: Vec<PathBuf>) {
        // 只移除本次创建或已知文件留下的空子目录，逐级释放句柄，父目录最后解锁。
        empty.append(&mut self.created);
        empty.sort_unstable_by_key(|p| std::cmp::Reverse(p.components().count()));
        for path in empty {
            if self.locks.remove(&path).is_some() {
                let _ = fs::remove_dir(path);
            }
        }
        self.locks.clear();
    }
}
