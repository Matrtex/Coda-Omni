// 插件原生扩展隔离工作目录与 publishLocalFile 零拷贝发布通道：严禁路径逃逸与符号链接，受全局配额与 TTL 统一约束。

use super::{
    normalize_mime, sanitize_ext, FinishedBlob, MediaBlobStore, ReadyBlob, CODA_BLOB_SCHEME,
    READY_TTL,
};
use crate::domain::models::now_ms;
use crate::runtime::zip_util::sha256_hex;
use std::fs;
use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime};

const MIN_PUBLISH_TTL: Duration = Duration::from_secs(60);
const MAX_PUBLISH_TTL: Duration = Duration::from_secs(60 * 60);

fn plugin_work_dir_path(root_dir: &std::path::Path, plugin_id: &str) -> PathBuf {
    root_dir
        .join("native-work")
        .join(sha256_hex(plugin_id.as_bytes()))
}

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

fn sweep_stale_work_files(dir: &std::path::Path, max_age: Duration) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let now = SystemTime::now();
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.file_type().is_symlink() {
            let _ = fs::remove_file(&path);
            continue;
        }
        if !meta.is_file() {
            continue;
        }
        if meta
            .modified()
            .ok()
            .and_then(|m| now.duration_since(m).ok())
            .is_some_and(|age| age >= max_age)
        {
            let _ = fs::remove_file(&path);
        }
    }
}

impl MediaBlobStore {
    /// 获取或创建当前插件专属的原生扩展隔离工作目录，并顺带清理超龄未发布临时文件。
    pub fn native_work_dir(&self, plugin_id: &str) -> Result<PathBuf, String> {
        let dir = plugin_work_dir_path(&self.root_dir, plugin_id);
        fs::create_dir_all(&dir).map_err(|e| format!("创建原生扩展工作目录失败: {e}"))?;
        sweep_stale_work_files(&dir, self.staging_ttl);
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
        let work_dir = plugin_work_dir_path(&self.root_dir, plugin_id);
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
        let dir = plugin_work_dir_path(&self.root_dir, plugin_id);
        if dir.exists() {
            let _ = fs::remove_dir_all(&dir);
        }
    }
}
