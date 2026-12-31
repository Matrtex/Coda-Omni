// 插件原生扩展隔离工作目录与 publishLocalFile 零拷贝发布通道：严禁路径逃逸与符号链接，受全局配额与 TTL 统一约束。

use super::{
    normalize_mime, sanitize_ext, FinishedBlob, MediaBlobStore, ReadyBlob, CODA_BLOB_SCHEME,
    READY_TTL,
};
use crate::domain::models::now_ms;
use crate::runtime::owned_dir::{plain_tree, OwnedDir};
#[path = "legacy_native.rs"]
mod legacy;
use std::fs;
use std::path::PathBuf;
use std::time::{Duration, Instant};

const MIN_PUBLISH_TTL: Duration = Duration::from_secs(60);
const MAX_PUBLISH_TTL: Duration = Duration::from_secs(60 * 60);

fn validate_relative_filename(raw: &str) -> Result<&str, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.len() > 200
        || trimmed.starts_with('.')
        || trimmed.contains('/')
        || trimmed.contains('\\')
        || trimmed.contains("..")
        || trimmed.contains(':')
        || trimmed.contains('\0')
    {
        return Err("无效的本地音频相对文件名".to_string());
    }
    Ok(trimmed)
}

/// 创建受限私有目录（Unix 0o700，并禁止目录为符号链接），供原生扩展工作文件与 IPC 响应复用。
fn ensure_private_dir(dir: &std::path::Path) -> Result<(), String> {
    if let Ok(meta) = fs::symlink_metadata(dir) {
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            if (meta.file_attributes() & 0x0400) != 0 {
                return Err("私有隔离目录为非法重解析点".to_string());
            }
        }
        if meta.file_type().is_symlink() || !meta.is_dir() {
            return Err("私有隔离目录类型无效或为符号链接".to_string());
        }
    } else {
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            fs::DirBuilder::new()
                .recursive(true)
                .mode(0o700)
                .create(dir)
                .map_err(|e| format!("创建受限私有目录失败: {e}"))?;
        }
        #[cfg(not(unix))]
        {
            fs::create_dir_all(dir).map_err(|e| format!("创建受限私有目录失败: {e}"))?;
        }
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(dir, fs::Permissions::from_mode(0o700));
    }
    Ok(())
}

impl MediaBlobStore {
    /// 获取或创建桥接进程私有的大响应 IPC 隔离目录（禁止使用全局共享临时目录），响应文件由调用方按请求回收。
    pub fn native_ipc_dir(&self) -> Result<PathBuf, String> {
        let dir = self.root_dir.join("native-ipc");
        ensure_private_dir(&dir)?;
        Ok(dir)
    }

    /// 获取或创建桥接进程私有的已校验原生动态库副本隔离目录，消除校验到加载间的 TOCTOU 窗口。
    pub fn native_staged_dir(&self) -> Result<PathBuf, String> {
        let dir = self.root_dir.join("native-staged");
        ensure_private_dir(&dir)?;
        Ok(dir)
    }

    /// 旧接口仍按插件复用目录；卸载只释放本实例取得的租约，等最后一个调用退出。
    pub(crate) fn native_work_dir(&self, plugin_id: &str) -> Result<std::sync::Arc<OwnedDir>, String> {
        let root = self.root_dir.join("native-work");
        ensure_private_dir(&root)?;
        let mut dirs = self.work.lock().map_err(|_| "工作区锁异常")?;
        if let Some(dir) = dirs.get(plugin_id) {
            if dir.path.canonicalize().ok().as_ref() != Some(&dir.path) {
                return Err("工作区路径已变更".into());
            }
            return Ok(dir.clone());
        }
        let dir = std::sync::Arc::new(OwnedDir::new(&root)?);
        dirs.insert(plugin_id.into(), dir.clone());
        Ok(dir)
    }

    /// 零拷贝将插件工作目录内的音频文件纳入受控 MediaBlobStore，返回 `coda-blob://` 与过期时间戳。
    pub fn publish_local_file(
        &self,
        plugin_id: &str,
        relative_path: &str,
        mime_type: Option<&str>,
        ttl_ms: Option<u64>,
    ) -> Result<(FinishedBlob, i64), String> {
        let rel = validate_relative_filename(relative_path)?;
        let lease = self.native_work_dir(plugin_id)?;
        let work_dir = &lease.path;
        let canon_work =
            fs::canonicalize(&work_dir).map_err(|_| "原生扩展工作目录不存在".to_string())?;
        let candidate = work_dir.join(rel);
        let sym_meta = fs::symlink_metadata(&candidate)
            .map_err(|_| "待发布的本地音频文件不存在".to_string())?;
        if sym_meta.file_type().is_symlink() || !sym_meta.is_file() {
            return Err("仅允许发布工作目录内的普通音频文件".to_string());
        }
        let size = sym_meta.len();
        if size == 0 {
            let _ = fs::remove_file(&candidate);
            return Err("待发布的本地音频文件为空".to_string());
        }
        if size > self.max_single_bytes {
            let _ = fs::remove_file(&candidate);
            return Err(format!("音频文件超过上限 ({} 字节)", self.max_single_bytes));
        }
        let canon_src =
            fs::canonicalize(&candidate).map_err(|e| format!("解析本地音频路径失败: {e}"))?;
        if !canon_src.starts_with(&canon_work) {
            return Err("本地音频文件路径越界被拦截".to_string());
        }

        let ext_hint = PathBuf::from(rel)
            .extension()
            .and_then(|e| e.to_str())
            .map(str::to_owned);
        let safe_ext = sanitize_ext(ext_hint.as_deref(), mime_type);
        let norm_mime = normalize_mime(mime_type, safe_ext);
        let ttl = ttl_ms
            .map(Duration::from_millis)
            .unwrap_or(READY_TTL)
            .clamp(MIN_PUBLISH_TTL, MAX_PUBLISH_TTL);

        let now = Instant::now();
        let mut inner = self.inner.lock().map_err(|_| "音频 Blob 锁异常".to_string())?;
        Self::ensure_quota_locked(
            &mut inner,
            size,
            self.max_total_bytes,
            self.staging_ttl,
            now,
        )?;
        let id = uuid::Uuid::new_v4().simple().to_string();
        let dest_path = self.root_dir.join(format!("{id}.{safe_ext}"));
        if fs::rename(&canon_src, &dest_path).is_err() {
            fs::copy(&canon_src, &dest_path).map_err(|e| format!("发布本地音频文件失败: {e}"))?;
            let _ = fs::remove_file(&canon_src);
        }
        inner.ready.insert(
            id.clone(),
            ReadyBlob {
                owner_plugin_id: plugin_id.to_string(),
                path: dest_path,
                mime_type: norm_mime.clone(),
                size,
                last_accessed: now,
                expires_at: now + ttl,
            },
        );
        Self::gc_locked(&mut inner, now, self.max_total_bytes, self.staging_ttl);
        let expires_at_ms = now_ms().saturating_add(ttl.as_millis() as i64);
        Ok((
            FinishedBlob {
                id: id.clone(),
                url: format!("{CODA_BLOB_SCHEME}{id}"),
                mime_type: norm_mime,
                size,
            },
            expires_at_ms,
        ))
    }

    pub(super) fn purge_native_work_dir(&self, plugin_id: &str) {
        if let Ok(mut map) = self.work.lock() { map.remove(plugin_id); }
    }
}

pub(super) fn prepare_root(root: &std::path::Path) -> Result<(), String> {
    let ancestors: Vec<_> = root.ancestors().skip(1).filter(|p| !p.as_os_str().is_empty()).collect();
    for dir in ancestors.into_iter().rev() {
        match dir.symlink_metadata() {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => break,
            Ok(_) if plain_tree(dir) => (),
            _ => return Err("媒体目录上级路径无效".into()),
        }
    }
    ensure_private_dir(root)?;
    for name in ["streams", "native-work", "native-staged", "native-ipc"] {
        let dir = root.join(name);
        ensure_private_dir(&dir)?;
        OwnedDir::sweep(&dir)?;
    }
    Ok(())
}

impl MediaBlobStore {
    pub(crate) fn sweep_legacy(&self, approvals: &std::collections::HashMap<String, crate::domain::models::NativeAddonApproval>) {
        if let Some(cutoff) = legacy::cutoff() {
            legacy::sweep(&self.root_dir, approvals, cutoff);
        }
    }

    pub(crate) fn stream_root(&self) -> Result<PathBuf, String> {
        let dir = self.root_dir.join("streams");
        ensure_private_dir(&self.root_dir)?;
        ensure_private_dir(&dir)?;
        dir.canonicalize().map_err(|e| e.to_string())
    }
}
