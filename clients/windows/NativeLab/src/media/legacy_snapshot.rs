// 升级时稳定读取旧库，带 WAL 的数据库只在独立副本中回放已提交事务。
use super::library::regular;
use std::{
    fs::{self, File},
    io::{self, ErrorKind},
    os::windows::fs::OpenOptionsExt,
    path::{Path, PathBuf},
};

pub(super) struct Snapshot {
    pub path: PathBuf,
    work: Option<PathBuf>,
    _hold: File,
}

fn acquire(path: &Path) -> io::Result<File> {
    const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
    let file = File::options()
        .read(true)
        .share_mode(1)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)?;
    if !regular(path).is_some_and(|m| m.is_file()) {
        return Err(ErrorKind::InvalidInput.into());
    }
    Ok(file)
}

impl Snapshot {
    pub fn immutable(&self) -> bool {
        self.work.is_none()
    }

    pub fn open(db: &Path) -> io::Result<Self> {
        let file = acquire(db)?;
        let mut s = Self {
            path: db.to_owned(),
            work: None,
            _hold: file,
        };
        let mut wal = match acquire(&db.with_extension("sqlite3-wal")) {
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(s),
            result => result?,
        };
        if wal.metadata()?.len() == 0 {
            return Ok(s);
        }
        let nonce = windows::core::GUID::new().map_err(|_| ErrorKind::Other)?;
        let dir = std::env::temp_dir().join(format!("Coda-Library-{nonce:?}"));
        fs::create_dir(&dir)?;
        s.path = dir.join("library.sqlite3");
        s.work = Some(dir);
        io::copy(&mut s._hold, &mut File::create_new(&s.path)?)?;
        io::copy(
            &mut wal,
            &mut File::create_new(s.path.with_extension("sqlite3-wal"))?,
        )?;
        Ok(s)
    }
}

impl Drop for Snapshot {
    fn drop(&mut self) {
        if let Some(dir) = self.work.take() {
            for ext in ["sqlite3", "sqlite3-wal", "sqlite3-shm", "sqlite3-journal"] {
                let _ = fs::remove_file(self.path.with_extension(ext));
            }
            let _ = fs::remove_dir(dir);
        }
    }
}
