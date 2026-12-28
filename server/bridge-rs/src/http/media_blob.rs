// 插件通用本地临时音频 Blob 存储与 HTTP Range 206 流式分发模块（平台无关，支持分块写入、配额回收与跨插件隔离）。

#[path = "media_blob_stream.rs"]
mod stream_resp;
pub use stream_resp::serve_blob_response;

use std::collections::HashMap;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

pub const CODA_BLOB_SCHEME: &str = "coda-blob://";
pub const MAX_SINGLE_BLOB_BYTES: u64 = 512 * 1024 * 1024;
pub const MAX_TOTAL_BLOB_BYTES: u64 = 1024 * 1024 * 1024;
const EXTERNAL_STAGING_RESERVE_BYTES: u64 = 64 * 1024 * 1024;
const MAX_STAGING_PER_PLUGIN: usize = 16;
const STAGING_TTL: Duration = Duration::from_secs(5 * 60);
const READY_TTL: Duration = Duration::from_secs(30 * 60);

#[derive(Debug, Clone)]
pub struct FinishedBlob {
    pub id: String,
    pub url: String,
    pub mime_type: String,
    pub size: u64,
}

struct StagingBlob {
    owner_plugin_id: String,
    path: PathBuf,
    mime_type: String,
    size: u64,
    reserved: u64,
    updated_at: Instant,
}

struct ReadyBlob {
    owner_plugin_id: String,
    path: PathBuf,
    mime_type: String,
    size: u64,
    last_accessed: Instant,
    expires_at: Instant,
}

#[derive(Default)]
struct BlobStoreInner {
    staging: HashMap<String, StagingBlob>,
    ready: HashMap<String, ReadyBlob>,
}

pub struct MediaBlobStore {
    root_dir: PathBuf,
    max_single_bytes: u64,
    max_total_bytes: u64,
    staging_ttl: Duration,
    inner: Mutex<BlobStoreInner>,
}

fn sanitize_ext(ext: Option<&str>, mime_type: Option<&str>) -> &'static str {
    let raw = ext.unwrap_or("").trim().trim_start_matches('.').to_ascii_lowercase();
    match raw.as_str() {
        "m4a" => "m4a",
        "mp4" => "mp4",
        "mp3" => "mp3",
        "flac" => "flac",
        "ogg" => "ogg",
        "opus" => "opus",
        "wav" => "wav",
        "aac" => "aac",
        _ => match mime_type.unwrap_or("").trim().to_ascii_lowercase().as_str() {
            s if s.contains("mpeg") => "mp3",
            s if s.contains("flac") => "flac",
            s if s.contains("ogg") => "ogg",
            s if s.contains("opus") => "opus",
            s if s.contains("wav") => "wav",
            s if s.contains("aac") => "aac",
            _ => "m4a",
        },
    }
}

fn normalize_mime(mime_type: Option<&str>, ext: &str) -> String {
    let clean = mime_type
        .unwrap_or("")
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    match clean.as_str() {
        "audio/mp4" | "audio/x-m4a" | "audio/m4a" | "audio/x-m4p" => "audio/mp4".to_string(),
        "audio/mpeg" | "audio/mp3" => "audio/mpeg".to_string(),
        "audio/flac" | "audio/x-flac" => "audio/flac".to_string(),
        "audio/ogg" => "audio/ogg".to_string(),
        "audio/opus" => "audio/opus".to_string(),
        "audio/wav" | "audio/x-wav" => "audio/wav".to_string(),
        "audio/aac" => "audio/aac".to_string(),
        _ => match ext {
            "mp3" => "audio/mpeg",
            "flac" => "audio/flac",
            "ogg" => "audio/ogg",
            "opus" => "audio/opus",
            "wav" => "audio/wav",
            "aac" => "audio/aac",
            _ => "audio/mp4",
        }
        .to_string(),
    }
}

fn parse_blob_id(url: &str) -> Option<&str> {
    let id = url.strip_prefix(CODA_BLOB_SCHEME)?.trim();
    if id.len() == 32 && id.bytes().all(|b| b.is_ascii_hexdigit()) {
        Some(id)
    } else {
        None
    }
}

/// 校验单个音频 Blob 字节数是否在有效范围内（非空且不超过 512 MiB 上限）。
pub fn validate_single_blob_size(size: u64) -> Result<(), String> {
    if size == 0 {
        return Err("原生扩展未写入有效音频数据".to_string());
    }
    if size > MAX_SINGLE_BLOB_BYTES {
        return Err(format!(
            "原生扩展输出音频超过上限 ({MAX_SINGLE_BLOB_BYTES} 字节)"
        ));
    }
    Ok(())
}

impl MediaBlobStore {
    pub fn new(data_dir: &Path) -> Result<Self, String> {
        Self::with_limits(
            data_dir,
            MAX_SINGLE_BLOB_BYTES,
            MAX_TOTAL_BLOB_BYTES,
            STAGING_TTL,
        )
    }

    pub fn with_limits(
        data_dir: &Path,
        max_single_bytes: u64,
        max_total_bytes: u64,
        staging_ttl: Duration,
    ) -> Result<Self, String> {
        let root_dir = data_dir.join("media-blobs");
        if root_dir.exists() {
            let _ = fs::remove_dir_all(&root_dir);
        }
        fs::create_dir_all(&root_dir).map_err(|e| format!("初始化音频 Blob 目录失败: {e}"))?;
        Ok(Self {
            root_dir,
            max_single_bytes,
            max_total_bytes,
            staging_ttl,
            inner: Mutex::new(BlobStoreInner::default()),
        })
    }

    fn total_bytes_locked(inner: &BlobStoreInner) -> u64 {
        let ready: u64 = inner.ready.values().map(|b| b.size).sum();
        let staging: u64 = inner
            .staging
            .values()
            .map(|b| b.size.max(b.reserved))
            .sum();
        ready.saturating_add(staging)
    }

    fn gc_locked(inner: &mut BlobStoreInner, now: Instant, max_total: u64, staging_ttl: Duration) {
        inner.staging.retain(|_, b| {
            let alive = now.saturating_duration_since(b.updated_at) < staging_ttl;
            if !alive {
                let _ = fs::remove_file(&b.path);
            }
            alive
        });
        inner.ready.retain(|_, b| {
            let alive = b.expires_at > now && b.path.is_file();
            if !alive {
                let _ = fs::remove_file(&b.path);
            }
            alive
        });
        let mut total = Self::total_bytes_locked(inner);
        while total > max_total {
            let Some(oldest_id) = inner
                .ready
                .iter()
                .min_by_key(|(_, b)| b.last_accessed)
                .map(|(k, _)| k.clone())
            else {
                break;
            };
            if let Some(removed) = inner.ready.remove(&oldest_id) {
                total = total.saturating_sub(removed.size);
                let _ = fs::remove_file(&removed.path);
            }
        }
    }

    /// 全局预留并硬限 `staging + ready <= max_total_bytes`：优先回收过期 staging 与 LRU ready，仍超限时立即拒绝。
    fn ensure_quota_locked(
        inner: &mut BlobStoreInner,
        additional: u64,
        max_total: u64,
        staging_ttl: Duration,
        now: Instant,
    ) -> Result<(), String> {
        Self::gc_locked(inner, now, max_total, staging_ttl);
        let mut total = Self::total_bytes_locked(inner);
        while total.saturating_add(additional) > max_total {
            let Some(oldest_id) = inner
                .ready
                .iter()
                .min_by_key(|(_, b)| b.last_accessed)
                .map(|(k, _)| k.clone())
            else {
                return Err(format!(
                    "音频 Blob 总配额已达上限 ({max_total} 字节)，请稍后重试"
                ));
            };
            if let Some(removed) = inner.ready.remove(&oldest_id) {
                total = total.saturating_sub(removed.size);
                let _ = fs::remove_file(&removed.path);
            }
        }
        Ok(())
    }

    pub fn create(
        &self,
        plugin_id: &str,
        mime_type: Option<&str>,
        ext: Option<&str>,
    ) -> Result<String, String> {
        self.create_staging_with_reserve(plugin_id, mime_type, ext, 1)
            .map(|(id, _)| id)
    }

    /// 分配待写入临时音频 Blob 句柄与宿主隔离路径（供隔离原生扩展直写复用，预留配额并受 1 GiB 全局硬限约束）。
    pub fn create_staging_path(
        &self,
        plugin_id: &str,
        mime_type: Option<&str>,
        ext: Option<&str>,
    ) -> Result<(String, PathBuf), String> {
        let reserve = EXTERNAL_STAGING_RESERVE_BYTES
            .min(self.max_single_bytes)
            .min(self.max_total_bytes)
            .max(1);
        self.create_staging_with_reserve(plugin_id, mime_type, ext, reserve)
    }

    fn create_staging_with_reserve(
        &self,
        plugin_id: &str,
        mime_type: Option<&str>,
        ext: Option<&str>,
        reserve_bytes: u64,
    ) -> Result<(String, PathBuf), String> {
        let now = Instant::now();
        let mut inner = self.inner.lock().map_err(|_| "音频 Blob 锁异常".to_string())?;
        Self::ensure_quota_locked(
            &mut inner,
            reserve_bytes,
            self.max_total_bytes,
            self.staging_ttl,
            now,
        )?;
        let active_for_plugin = inner
            .staging
            .values()
            .filter(|b| b.owner_plugin_id == plugin_id)
            .count();
        if active_for_plugin >= MAX_STAGING_PER_PLUGIN {
            return Err("当前插件未提交的音频 Blob 数量已达上限".to_string());
        }
        let safe_ext = sanitize_ext(ext, mime_type);
        let norm_mime = normalize_mime(mime_type, safe_ext);
        let id = uuid::Uuid::new_v4().simple().to_string();
        let path = self.root_dir.join(format!("{id}.{safe_ext}"));
        fs::File::create(&path).map_err(|e| format!("创建临时音频文件失败: {e}"))?;
        inner.staging.insert(
            id.clone(),
            StagingBlob {
                owner_plugin_id: plugin_id.to_string(),
                path: path.clone(),
                mime_type: norm_mime,
                size: 0,
                reserved: reserve_bytes,
                updated_at: now,
            },
        );
        Ok((id, path))
    }

    pub fn append(&self, plugin_id: &str, handle: &str, chunk: &[u8]) -> Result<u64, String> {
        let now = Instant::now();
        let mut inner = self.inner.lock().map_err(|_| "音频 Blob 锁异常".to_string())?;
        let (next_size, delta, path) = {
            let entry = inner
                .staging
                .get(handle)
                .ok_or_else(|| "音频 Blob 句柄不存在或已提交".to_string())?;
            if entry.owner_plugin_id != plugin_id {
                return Err("无权写入其他插件的音频 Blob".to_string());
            }
            let next_size = entry.size.saturating_add(chunk.len() as u64);
            if next_size > self.max_single_bytes {
                return Err(format!("单个音频 Blob 超过上限 ({} 字节)", self.max_single_bytes));
            }
            let delta = next_size.saturating_sub(entry.size.max(entry.reserved));
            (next_size, delta, entry.path.clone())
        };
        if delta > 0 {
            Self::ensure_quota_locked(
                &mut inner,
                delta,
                self.max_total_bytes,
                self.staging_ttl,
                now,
            )?;
        }
        let entry = inner
            .staging
            .get_mut(handle)
            .ok_or_else(|| "音频 Blob 句柄已过期".to_string())?;
        if !chunk.is_empty() {
            let mut file = OpenOptions::new()
                .append(true)
                .open(&path)
                .map_err(|e| format!("写入音频 Blob 失败: {e}"))?;
            file.write_all(chunk)
                .map_err(|e| format!("写入音频 Blob 失败: {e}"))?;
        }
        entry.size = next_size;
        entry.reserved = entry.reserved.max(next_size);
        entry.updated_at = now;
        Self::gc_locked(&mut inner, now, self.max_total_bytes, self.staging_ttl);
        Ok(next_size)
    }

    pub fn finish(&self, plugin_id: &str, handle: &str) -> Result<FinishedBlob, String> {
        let now = Instant::now();
        let mut inner = self.inner.lock().map_err(|_| "音频 Blob 锁异常".to_string())?;
        let owned = inner
            .staging
            .get(handle)
            .map(|b| b.owner_plugin_id == plugin_id)
            .ok_or_else(|| "音频 Blob 句柄不存在或已提交".to_string())?;
        if !owned {
            return Err("无权提交其他插件的音频 Blob".to_string());
        }
        let staging = inner.staging.remove(handle).unwrap();
        if staging.size == 0 {
            let _ = fs::remove_file(&staging.path);
            return Err("音频 Blob 内容为空".to_string());
        }
        let mime_type = staging.mime_type.clone();
        let size = staging.size;
        inner.ready.insert(
            handle.to_string(),
            ReadyBlob {
                owner_plugin_id: staging.owner_plugin_id,
                path: staging.path,
                mime_type: staging.mime_type,
                size,
                last_accessed: now,
                expires_at: now + READY_TTL,
            },
        );
        Self::gc_locked(&mut inner, now, self.max_total_bytes, self.staging_ttl);
        Ok(FinishedBlob {
            id: handle.to_string(),
            url: format!("{CODA_BLOB_SCHEME}{handle}"),
            mime_type,
            size,
        })
    }

    /// 提交由外部隔离进程直接写入临时路径的音频 Blob，强制校验非空、单文件上限与 1 GiB 全局配额。
    pub fn finish_external(
        &self,
        plugin_id: &str,
        handle: &str,
        mime_override: Option<&str>,
    ) -> Result<FinishedBlob, String> {
        let now = Instant::now();
        let mut inner = self.inner.lock().map_err(|_| "音频 Blob 锁异常".to_string())?;
        let owned = inner
            .staging
            .get(handle)
            .map(|b| b.owner_plugin_id == plugin_id)
            .ok_or_else(|| "音频 Blob 句柄不存在或已提交".to_string())?;
        if !owned {
            return Err("无权提交其他插件的音频 Blob".to_string());
        }
        let staging = inner.staging.remove(handle).unwrap();
        let size = fs::metadata(&staging.path).map(|m| m.len()).unwrap_or(0);
        if size == 0 {
            let _ = fs::remove_file(&staging.path);
            return Err("原生扩展未写入有效音频数据".to_string());
        }
        if size > self.max_single_bytes {
            let _ = fs::remove_file(&staging.path);
            return Err(format!("原生扩展输出音频超过上限 ({} 字节)", self.max_single_bytes));
        }
        if let Err(err) = Self::ensure_quota_locked(
            &mut inner,
            size,
            self.max_total_bytes,
            self.staging_ttl,
            now,
        ) {
            let _ = fs::remove_file(&staging.path);
            return Err(err);
        }
        let ext = staging
            .path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("m4a");
        let mime_type = if let Some(ov) = mime_override.filter(|s| !s.trim().is_empty()) {
            normalize_mime(Some(ov), ext)
        } else {
            staging.mime_type
        };
        inner.ready.insert(
            handle.to_string(),
            ReadyBlob {
                owner_plugin_id: staging.owner_plugin_id,
                path: staging.path,
                mime_type: mime_type.clone(),
                size,
                last_accessed: now,
                expires_at: now + READY_TTL,
            },
        );
        Self::gc_locked(&mut inner, now, self.max_total_bytes, self.staging_ttl);
        Ok(FinishedBlob {
            id: handle.to_string(),
            url: format!("{CODA_BLOB_SCHEME}{handle}"),
            mime_type,
            size,
        })
    }

    pub fn discard(&self, plugin_id: &str, handle: &str) -> bool {
        let Ok(mut inner) = self.inner.lock() else { return false };
        if inner
            .staging
            .get(handle)
            .is_some_and(|b| b.owner_plugin_id == plugin_id)
        {
            if let Some(removed) = inner.staging.remove(handle) {
                let _ = fs::remove_file(&removed.path);
                return true;
            }
        }
        if inner
            .ready
            .get(handle)
            .is_some_and(|b| b.owner_plugin_id == plugin_id)
        {
            if let Some(removed) = inner.ready.remove(handle) {
                let _ = fs::remove_file(&removed.path);
                return true;
            }
        }
        false
    }

    /// 若 URL 属于 `coda-blob://`，校验其是否已提交且归属于当前插件；非该协议返回 None。
    pub fn check_blob_url(&self, plugin_id: &str, url: &str) -> Option<bool> {
        if !url.starts_with(CODA_BLOB_SCHEME) {
            return None;
        }
        Some(self.resolve_for_plugin(plugin_id, url).is_some())
    }

    pub fn resolve_for_plugin(&self, plugin_id: &str, url: &str) -> Option<(PathBuf, String)> {
        let id = parse_blob_id(url)?;
        let now = Instant::now();
        let mut inner = self.inner.lock().ok()?;
        let entry = inner.ready.get_mut(id)?;
        if entry.owner_plugin_id != plugin_id || entry.expires_at <= now || !entry.path.is_file() {
            return None;
        }
        entry.last_accessed = now;
        Some((entry.path.clone(), entry.mime_type.clone()))
    }

    pub fn purge_plugin(&self, plugin_id: &str) {
        let Ok(mut inner) = self.inner.lock() else { return };
        inner.staging.retain(|_, b| {
            let keep = b.owner_plugin_id != plugin_id;
            if !keep {
                let _ = fs::remove_file(&b.path);
            }
            keep
        });
        inner.ready.retain(|_, b| {
            let keep = b.owner_plugin_id != plugin_id;
            if !keep {
                let _ = fs::remove_file(&b.path);
            }
            keep
        });
    }
}

impl Drop for MediaBlobStore {
    fn drop(&mut self) {
        if let Ok(mut inner) = self.inner.lock() {
            for (_, b) in inner.staging.drain() {
                let _ = fs::remove_file(&b.path);
            }
            for (_, b) in inner.ready.drain() {
                let _ = fs::remove_file(&b.path);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lossless_blob_limits_support_512mib_single_and_1gib_total() {
        assert_eq!(MAX_SINGLE_BLOB_BYTES, 512 * 1024 * 1024);
        assert_eq!(MAX_TOTAL_BLOB_BYTES, 1024 * 1024 * 1024);
        assert!(validate_single_blob_size(0).is_err());
        assert!(validate_single_blob_size(68_724_270).is_ok());
        assert!(validate_single_blob_size(250 * 1024 * 1024).is_ok());
        assert!(validate_single_blob_size(MAX_SINGLE_BLOB_BYTES).is_ok());
        assert!(validate_single_blob_size(MAX_SINGLE_BLOB_BYTES + 1).is_err());
    }

    #[test]
    fn concurrent_staging_enforces_total_quota_and_orphan_staging_reclaims_space() {
        let dir = std::env::temp_dir().join(format!(
            "coda-blob-quota-{}",
            uuid::Uuid::new_v4().simple()
        ));
        let store = MediaBlobStore::with_limits(&dir, 64, 100, Duration::from_millis(60)).unwrap();

        // 1. 两个并发 staging 合计达 96B（<= 100B），继续追加 10B 必须被硬限拒绝且不写盘。
        let h1 = store.create("p1", Some("audio/mp4"), Some("m4a")).unwrap();
        let h2 = store.create("p2", Some("audio/mp4"), Some("m4a")).unwrap();
        assert_eq!(store.append("p1", &h1, &[1u8; 48]).unwrap(), 48);
        assert_eq!(store.append("p2", &h2, &[2u8; 48]).unwrap(), 48);
        let over = store.append("p2", &h2, &[3u8; 10]);
        assert!(over.is_err(), "concurrent staging exceeded total quota");

        // 2. 满额后继续占满剩余 4B，新建 staging 必须被全局配额拒绝。
        assert_eq!(store.append("p2", &h2, &[4u8; 4]).unwrap(), 52);
        assert!(store.create("p3", Some("audio/mp4"), Some("m4a")).is_err());

        // 3. 提交 h1 为 ready 后，h2 过期成为孤儿 staging：等待 TTL 过期后自动清理磁盘文件并释放配额。
        let done1 = store.finish("p1", &h1).unwrap();
        let orphan_path = {
            let inner = store.inner.lock().unwrap();
            inner.staging.get(&h2).unwrap().path.clone()
        };
        assert!(orphan_path.is_file());
        std::thread::sleep(Duration::from_millis(80));

        // 触发配额检查后，孤儿 staging 必须被回收（磁盘文件删除），且新外部分配可直接成功（不足时再回收 LRU ready）。
        let (h3, p3) = store.create_staging_path("p3", Some("audio/mp4"), Some("m4a")).unwrap();
        assert!(!orphan_path.is_file(), "orphan staging file should be removed on GC");
        fs::write(&p3, &[9u8; 60]).unwrap();
        let done3 = store.finish_external("p3", &h3, None).unwrap();
        assert_eq!(done3.size, 60);
        // 48 + 60 > 100，旧的 ready (done1) 已被 LRU 回收以维持 <= 100B 总配额。
        assert!(store.resolve_for_plugin("p1", &done1.url).is_none());
        assert!(store.resolve_for_plugin("p3", &done3.url).is_some());

        // 4. 外部直写超过剩余硬限（无 ready 可淘汰）必须拒绝并删除临时文件。
        let h_hold = store.create("p4", Some("audio/mp4"), Some("m4a")).unwrap();
        assert_eq!(store.append("p4", &h_hold, &[5u8; 50]).unwrap(), 50);
        let (h_ext, p_ext) = store
            .create_staging_with_reserve("p5", Some("audio/mp4"), Some("m4a"), 10)
            .unwrap();
        fs::write(&p_ext, &[7u8; 55]).unwrap();
        let ext_err = store.finish_external("p5", &h_ext, None);
        assert!(ext_err.is_err(), "external blob pushing staging+ready > total must fail");
        assert!(!p_ext.exists(), "rejected external blob file must be deleted");

        drop(store);
        let _ = fs::remove_dir_all(&dir);
    }
}
