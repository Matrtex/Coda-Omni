// 只回收私有根下标记、目录名与独占锁全部匹配的工作区，持锁期间完成检查和删除。
use std::{
    fs::{self, File},
    io::{Read, Seek, Write},
    path::{Path, PathBuf},
};

pub(crate) struct OwnedDir {
    pub path: PathBuf,
    marker: File,
    pub keep: bool,
}

pub(crate) fn plain_tree(path: &Path) -> bool {
    let chain: Vec<_> = path
        .ancestors()
        .filter(|p| !p.as_os_str().is_empty())
        .collect();
    chain.into_iter().rev().all(|p| plain(p, true))
}

fn plain(path: &Path, dir: bool) -> bool {
    let Ok(meta) = path.symlink_metadata() else {
        return false;
    };
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if meta.file_attributes() & 0x400 != 0 {
            return false;
        }
    }
    if dir {
        meta.is_dir()
    } else {
        meta.is_file() && meta.len() == 32
    }
}

// 只打开末级普通文件，不跟随重新指向别处的链接。
pub(crate) fn open_plain(path: &Path, write: bool, exclusive: bool) -> Option<File> {
    let mut options = File::options();
    options.read(true).write(write);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        let _ = exclusive;
        options.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        use windows_sys::Win32::Storage::FileSystem::{
            FILE_FLAG_OPEN_REPARSE_POINT, FILE_SHARE_DELETE,
        };
        options.custom_flags(FILE_FLAG_OPEN_REPARSE_POINT);
        if exclusive {
            options.share_mode(FILE_SHARE_DELETE);
        }
    }
    let file = options.open(path).ok()?;
    if !file.metadata().ok()?.is_file() {
        return None;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if file.metadata().ok()?.nlink() != 1 {
            return None;
        }
    }
    #[cfg(windows)]
    {
        use std::os::windows::io::AsRawHandle;
        use windows_sys::Win32::Storage::FileSystem::{
            GetFileInformationByHandle, BY_HANDLE_FILE_INFORMATION, FILE_ATTRIBUTE_REPARSE_POINT,
        };
        let mut info = BY_HANDLE_FILE_INFORMATION::default();
        // 句柄随 file 存活，输出结构由当前栈帧独占。
        if unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut info) } == 0
            || info.nNumberOfLinks != 1
            || info.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT != 0
        {
            return None;
        }
    }
    Some(file)
}

impl OwnedDir {
    pub fn new(root: &Path) -> Result<Self, String> {
        if !plain_tree(root) {
            return Err("工作区根目录无效".into());
        }
        let name = uuid::Uuid::new_v4().simple().to_string();
        let path = root.canonicalize().map_err(|e| e.to_string())?.join(&name);
        fs::create_dir(&path).map_err(|e| e.to_string())?;
        let mut marker = File::options()
            .read(true)
            .write(true)
            .create_new(true)
            .open(path.join(".coda-owner"))
            .map_err(|e| e.to_string())?;
        marker.try_lock().map_err(|e| e.to_string())?;
        marker
            .write_all(name.as_bytes())
            .map_err(|e| e.to_string())?;
        Ok(Self {
            path,
            marker,
            keep: false,
        })
    }

    pub fn sweep(root: &Path) -> Result<(), String> {
        if !plain_tree(root) {
            return Err("工作区根目录无效".into());
        }
        let root = root.canonicalize().map_err(|e| e.to_string())?;
        for entry in fs::read_dir(&root).map_err(|e| e.to_string())?.flatten() {
            let path = entry.path();
            let marker = path.join(".coda-owner");
            if !plain(&path, true) || !plain(&marker, false) {
                continue;
            }
            let Some(file) = open_plain(&marker, true, false) else {
                continue;
            };
            if file.try_lock().is_ok() {
                drop(Self {
                    path,
                    marker: file,
                    keep: false,
                });
            }
        }
        Ok(())
    }
}

impl Drop for OwnedDir {
    fn drop(&mut self) {
        let mut name = [0u8; 32];
        let marker = self.path.join(".coda-owner");
        if self.keep
            || !plain_tree(&self.path)
            || !plain(&marker, false)
            || self.path.canonicalize().ok().as_ref() != Some(&self.path)
            || self.marker.rewind().is_err()
            || self.marker.read_exact(&mut name).is_err()
            || !name
                .iter()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(b))
            || self.path.file_name().and_then(|id| id.to_str()) != std::str::from_utf8(&name).ok()
        {
            return;
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            let (Ok(a), Ok(b)) = (self.marker.metadata(), marker.symlink_metadata()) else {
                return;
            };
            if a.dev() != b.dev() || a.ino() != b.ino() || b.nlink() != 1 {
                return;
            }
        }
        let _ = fs::remove_dir_all(&self.path);
    }
}
