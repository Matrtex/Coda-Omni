// 旧版未持有租约，只迁移上次开机前的私有文件，逐项核对安装记录、文件布局和占用状态。
use super::plain_tree;
use crate::{domain::models::NativeAddonApproval, runtime::zip_util::sha256_hex};
use std::{
    collections::HashMap,
    fs::{self, File},
    io::Read,
    path::Path,
    time::{Duration, SystemTime},
};

pub(super) fn cutoff() -> Option<SystemTime> {
    #[cfg(windows)]
    let uptime = {
        use windows_sys::Win32::System::SystemInformation::GetTickCount64;
        // 无参数，返回自系统启动以来的毫秒数。
        Duration::from_millis(unsafe { GetTickCount64() })
    };
    #[cfg(not(windows))]
    let uptime = Duration::try_from_secs_f64(
        fs::read_to_string("/proc/uptime")
            .ok()?
            .split_whitespace()
            .next()?
            .parse()
            .ok()?,
    )
    .ok()?;
    SystemTime::now()
        .checked_sub((uptime + Duration::from_secs(300)).max(Duration::from_secs(86400)))
}

fn stale(path: &Path, dir: bool, before: SystemTime) -> Option<()> {
    if !plain_tree(path.parent()?) {
        return None;
    }
    let meta = path.symlink_metadata().ok()?;
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if meta.file_attributes() & 0x400 != 0 {
            return None;
        }
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if !dir && meta.nlink() != 1 {
            return None;
        }
    }
    if (if dir { !meta.is_dir() } else { !meta.is_file() })
        || meta.modified().ok()? >= before
        || path.canonicalize().ok()? != path
    {
        return None;
    }
    Some(())
}

fn lock(path: &Path, before: SystemTime) -> Option<File> {
    stale(path, false, before)?;
    let file = crate::runtime::owned_dir::open_plain(path, true, true)?;
    file.try_lock().ok()?;
    stale(path, false, before)?;
    Some(file)
}

fn uuid_name(raw: &str) -> bool {
    raw.len() == 32
        && raw
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        && raw.as_bytes()[12] == b'4'
        && matches!(raw.as_bytes()[16], b'8' | b'9' | b'a' | b'b')
}

fn flat(
    path: &Path,
    ipc: bool,
    approvals: &HashMap<String, NativeAddonApproval>,
    before: SystemTime,
) -> Option<()> {
    let stem = path.file_stem()?.to_str()?;
    let ext = path.extension()?.to_str()?;
    let nonce = if ipc && ext == "json" {
        stem.strip_prefix("resp-")?
    } else if !ipc && matches!(ext, "dll" | "so" | "dylib") {
        stem.strip_prefix("addon-")?
    } else {
        return None;
    };
    if !uuid_name(nonce) {
        return None;
    }
    let file = lock(path, before)?;
    let len = file.metadata().ok()?.len();
    let limit = if ipc { 16 } else { 32 } * 1024 * 1024;
    if len == 0 || len > limit || (ipc && len <= 256 * 1024) {
        return None;
    }
    let mut bytes = Vec::new();
    (&file).take(limit + 1).read_to_end(&mut bytes).ok()?;
    if bytes.len() as u64 != len {
        return None;
    }
    if ipc {
        let value: serde_json::Value = serde_json::from_slice(&bytes).ok()?;
        value.get("id")?.as_u64()?;
        if value.get("ok").is_some() == value.get("error").is_some() {
            return None;
        }
    } else {
        let sha = sha256_hex(&bytes);
        if !approvals
            .values()
            .any(|a| a.native_binary_sha256.eq_ignore_ascii_case(&sha))
        {
            return None;
        }
    }
    stale(path, false, before)?;
    fs::remove_file(path).ok()
}

fn work(dir: &Path, before: SystemTime) -> Option<()> {
    stale(dir, true, before)?;
    let mut files = Vec::new();
    let mut folders = Vec::new();
    for entry in fs::read_dir(dir).ok()? {
        let sub = entry.ok()?.path();
        let id = sub.file_name()?.to_str()?;
        if !(1..=96).contains(&id.len())
            || !id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
        {
            return None;
        }
        stale(&sub, true, before)?;
        let mut init = false;
        for part in fs::read_dir(&sub).ok()? {
            let path = part.ok()?.path();
            let name = path.file_name()?.to_str()?;
            if name == "init.mp4" {
                init = true;
            } else {
                let index = name
                    .strip_prefix("seg_")?
                    .strip_suffix(".m4s")?
                    .parse::<usize>()
                    .ok()?;
                if index >= 4096 || format!("seg_{index}.m4s") != name {
                    return None;
                }
            }
            if files.len() >= 4097 {
                return None;
            }
            let file = lock(&path, before)?;
            files.push((path, file));
        }
        if !init {
            return None;
        }
        folders.push(sub);
    }
    stale(dir, true, before)?;
    // 不递归删除。检查后即使增加其他内容，也只会让最后的空目录删除失败。
    for (path, _file) in files {
        stale(&path, false, before)?;
        fs::remove_file(&path).ok()?;
    }
    for sub in folders {
        if plain_tree(&sub) {
            fs::remove_dir(sub).ok()?;
        }
    }
    if plain_tree(dir) {
        fs::remove_dir(dir).ok()?;
    }
    Some(())
}

pub(super) fn sweep(
    root: &Path,
    approvals: &HashMap<String, NativeAddonApproval>,
    before: SystemTime,
) {
    if !plain_tree(root) {
        return;
    }
    let Ok(root) = root.canonicalize() else {
        return;
    };
    for (name, ipc) in [("native-ipc", true), ("native-staged", false)] {
        let dir = root.join(name);
        if !plain_tree(&dir) {
            continue;
        }
        if let Ok(entries) = fs::read_dir(&dir) {
            for entry in entries.flatten() {
                let _ = flat(&entry.path(), ipc, approvals, before);
            }
        }
    }
    let parent = root.join("native-work");
    if plain_tree(&parent) {
        for id in approvals.keys() {
            let _ = work(&parent.join(sha256_hex(id.as_bytes())), before);
        }
    }
}

#[cfg(test)]
#[path = "legacy_native_tests.rs"]
mod tests;
