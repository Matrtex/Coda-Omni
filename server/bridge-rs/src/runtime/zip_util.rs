// 插件压缩包安全解压器：校验 ZIP 文件数量/体积上限、阻断路径穿越并计算包体 SHA-256 摘要。

use sha2::{Digest, Sha256};
use std::fs;
use std::io::{Cursor, Read};
use std::path::Path;
use zip::ZipArchive;

const MAX_FILES: usize = 512;
const MAX_SINGLE_FILE_BYTES: u64 = 16 * 1024 * 1024;
const MAX_TOTAL_BYTES: u64 = 64 * 1024 * 1024;

pub struct ZipEntry {
    pub name: String,
    pub data: Vec<u8>,
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hex::encode(hasher.finalize())
}

/// 解压 .codaplugin / .qplug / .zip 字节流到内存条目列表，严防 Zip Slip 与解压炸弹。
pub fn extract_zip_entries(zip_bytes: &[u8]) -> Result<Vec<ZipEntry>, String> {
    let reader = Cursor::new(zip_bytes);
    let mut archive =
        ZipArchive::new(reader).map_err(|e| format!("无效的 ZIP 插件包: {e}"))?;

    if archive.len() > MAX_FILES {
        return Err(format!("插件包文件数量超限（最大 {MAX_FILES} 个）"));
    }

    let mut entries = Vec::with_capacity(archive.len());
    let mut total_size: u64 = 0;

    for i in 0..archive.len() {
        let file = archive
            .by_index(i)
            .map_err(|e| format!("读取压缩包条目失败: {e}"))?;

        let entry_name = file
            .name()
            .map_err(|e| format!("压缩包条目文件名无效: {e}"))?;
        if file.is_symlink() {
            return Err(format!("插件包禁止包含符号链接条目: {entry_name}"));
        }
        let raw_name = entry_name.replace('\\', "/");
        if raw_name.ends_with('/') {
            continue;
        }
        if raw_name.starts_with('/')
            || raw_name.contains("..")
            || raw_name.contains(':')
            || raw_name.contains('\0')
        {
            return Err(format!("插件包包含非法路径: {raw_name}"));
        }

        if file.size() > MAX_SINGLE_FILE_BYTES {
            return Err(format!("单文件超过 16MB 限制: {raw_name}"));
        }

        let mut buf = Vec::new();
        file.take(MAX_SINGLE_FILE_BYTES + 1)
            .read_to_end(&mut buf)
            .map_err(|e| format!("解压条目 {raw_name} 失败: {e}"))?;

        if buf.len() as u64 > MAX_SINGLE_FILE_BYTES {
            return Err(format!("解压后单文件超过 16MB 限制: {raw_name}"));
        }
        total_size += buf.len() as u64;
        if total_size > MAX_TOTAL_BYTES {
            return Err("插件包解压总大小超过 64MB 限制".to_string());
        }

        entries.push(ZipEntry {
            name: raw_name,
            data: buf,
        });
    }

    Ok(entries)
}

/// 将条目按前缀安全释放到全新暂存目录（不触碰现有目录，便于前置校验与原子替换）。
pub fn write_entries_to_staging_dir(
    entries: &[ZipEntry],
    prefix: &str,
    staging_dir: &Path,
) -> Result<(), String> {
    if staging_dir.exists() {
        fs::remove_dir_all(staging_dir).map_err(|e| format!("清理暂存插件目录失败: {e}"))?;
    }
    fs::create_dir_all(staging_dir).map_err(|e| format!("创建暂存插件目录失败: {e}"))?;
    let canonical_root = fs::canonicalize(staging_dir)
        .unwrap_or_else(|_| staging_dir.to_path_buf());

    for entry in entries {
        if !prefix.is_empty() && !entry.name.starts_with(prefix) {
            continue;
        }
        let rel = if prefix.is_empty() {
            entry.name.as_str()
        } else {
            &entry.name[prefix.len()..]
        };
        if rel.is_empty() {
            continue;
        }
        if rel.starts_with('/') || rel.contains("..") || rel.contains(':') {
            return Err(format!("非法释放路径: {rel}"));
        }

        let dest = staging_dir.join(rel);
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("创建子目录失败: {e}"))?;
            if let Ok(canon_parent) = fs::canonicalize(parent) {
                if !canon_parent.starts_with(&canonical_root) {
                    return Err(format!("越界写入路径被拦截: {rel}"));
                }
            }
        }
        fs::write(&dest, &entry.data).map_err(|e| format!("写入文件 {rel} 失败: {e}"))?;
    }
    Ok(())
}

fn rename_with_retry(from: &Path, to: &Path) -> std::io::Result<()> {
    let mut last_err = None;
    for attempt in 0..6 {
        match fs::rename(from, to) {
            Ok(()) => return Ok(()),
            Err(e) => {
                last_err = Some(e);
                if attempt < 5 {
                    std::thread::sleep(std::time::Duration::from_millis(45));
                }
            }
        }
    }
    Err(last_err.unwrap_or_else(|| std::io::Error::other("rename failed")))
}

/// 将已校验的暂存目录原子替换到目标目录，并在存在旧目录时保留备份以便异常回滚。
pub fn swap_staging_dir_with_backup(
    staging_dir: &Path,
    target_dir: &Path,
    backup_dir: &Path,
) -> Result<bool, String> {
    if backup_dir.exists() {
        let _ = fs::remove_dir_all(backup_dir);
    }
    let had_backup = if target_dir.exists() {
        rename_with_retry(target_dir, backup_dir).map_err(|e| {
            let _ = fs::remove_dir_all(staging_dir);
            format!("插件目录正被占用，暂无法切换新版本（已保留旧版）: {e}")
        })?;
        true
    } else {
        false
    };
    if let Err(e) = rename_with_retry(staging_dir, target_dir) {
        let mut msg = format!("原子切换新插件目录失败: {e}");
        if had_backup {
            match rename_with_retry(backup_dir, target_dir) {
                Ok(()) => msg.push_str("（已回滚旧版）"),
                Err(rb_err) => msg.push_str(&format!("；恢复备份目录失败（已保留备份目录）: {rb_err}")),
            }
        }
        let _ = fs::remove_dir_all(staging_dir);
        return Err(msg);
    }
    Ok(had_backup)
}

/// 当新版本激活失败时将备份目录回滚至目标目录；任何删除或改名失败均返回 Err 并保留备份目录。
pub fn rollback_backup_dir(target_dir: &Path, backup_dir: &Path) -> Result<(), String> {
    if !backup_dir.exists() {
        return Err("备份目录不存在，无法恢复旧版插件目录".to_string());
    }
    if target_dir.exists() {
        fs::remove_dir_all(target_dir)
            .map_err(|e| format!("删除失败的新版插件目录失败（已保留备份目录）: {e}"))?;
    }
    rename_with_retry(backup_dir, target_dir)
        .map_err(|e| format!("恢复旧版插件备份目录失败（已保留备份目录）: {e}"))?;
    Ok(())
}

/// 将条目按前缀安全释放到指定目标目录（兼容调用入口）。
pub fn write_entries_to_dir(
    entries: &[ZipEntry],
    prefix: &str,
    target_dir: &Path,
) -> Result<(), String> {
    let parent = target_dir.parent().unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(parent).map_err(|e| format!("创建插件根目录失败: {e}"))?;
    let name = target_dir
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("plugin");
    let token = uuid::Uuid::new_v4();
    let staging = parent.join(format!(".staging-{name}-{token}"));
    let backup = parent.join(format!(".backup-{name}-{token}"));
    if let Err(e) = write_entries_to_staging_dir(entries, prefix, &staging) {
        let _ = fs::remove_dir_all(&staging);
        return Err(e);
    }
    let had_backup = swap_staging_dir_with_backup(&staging, target_dir, &backup)?;
    if had_backup {
        let _ = fs::remove_dir_all(&backup);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use zip::write::SimpleFileOptions;
    use zip::{CompressionMethod, ZipWriter};

    #[test]
    fn test_extract_deflate_zip_and_reject_symlink_and_traversal() {
        let mut cursor = Cursor::new(Vec::new());
        {
            let mut zw = ZipWriter::new(&mut cursor);
            let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
            zw.start_file("plugin.json", opts).unwrap();
            zw.write_all(br#"{"id":"demo"}"#).unwrap();
            zw.finish().unwrap();
        }
        let entries = extract_zip_entries(&cursor.into_inner()).expect("合法 ZIP 应成功解压");
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].name, "plugin.json");

        let mut sym_cursor = Cursor::new(Vec::new());
        {
            let mut zw = ZipWriter::new(&mut sym_cursor);
            zw.add_symlink("evil-link", "/etc/passwd", SimpleFileOptions::default())
                .unwrap();
            zw.finish().unwrap();
        }
        let sym_err = extract_zip_entries(&sym_cursor.into_inner())
            .err()
            .expect("应拦截符号链接条目");
        assert!(sym_err.contains("符号链接"));

        let mut trav_cursor = Cursor::new(Vec::new());
        {
            let mut zw = ZipWriter::new(&mut trav_cursor);
            zw.start_file("../escape.js", SimpleFileOptions::default())
                .unwrap();
            zw.write_all(b"boom").unwrap();
            zw.finish().unwrap();
        }
        assert!(extract_zip_entries(&trav_cursor.into_inner()).is_err());
    }
}
