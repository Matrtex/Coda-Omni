// 插件实例级 Cookie 隔离暂存与原子落盘仓库：未提交登录变更仅留在隔离上下文，按实例、会话代次与取消标记拒绝迟到写入。

use super::cookie_jar::{CookieDelta, PendingCookieCommit, PluginCookie, PluginCookieJar};
use crate::domain::session_scope::Scope;
use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

/// 绑定单次插件实例代次的磁盘写入授权，阻止已停机或被替换的旧实例迟到覆写 Cookie 文件。
#[derive(Clone)]
pub struct CookieDiskAuthority {
    gate: Arc<Mutex<u64>>,
    generation: u64,
    retired: Arc<AtomicBool>,
}

impl CookieDiskAuthority {
    pub fn standalone() -> Self {
        Self::new(Arc::new(Mutex::new(1)), 1)
    }

    pub(crate) fn new(gate: Arc<Mutex<u64>>, generation: u64) -> Self {
        Self { gate, generation, retired: Arc::new(AtomicBool::new(false)) }
    }

    pub(crate) fn retire(&self) {
        self.retired.store(true, Ordering::Release);
    }

    pub(crate) fn is_live(&self) -> bool {
        !self.retired.load(Ordering::Acquire)
            && self.gate.lock().is_ok_and(|gen| *gen == self.generation)
    }

    fn persist_atomic(
        &self,
        path: &Path,
        cookies: &[PluginCookie],
        still_valid: impl Fn() -> bool,
    ) -> Result<bool, String> {
        let gen = self.gate.lock().map_err(|_| "Cookie 落盘锁异常".to_string())?;
        if self.retired.load(Ordering::Acquire) || *gen != self.generation || !still_valid() {
            return Ok(false);
        }
        let tmp = path.with_extension(format!("{}.tmp", uuid::Uuid::new_v4()));
        let write_res = (|| -> io::Result<bool> {
            let mut file = fs::File::create_new(&tmp)?;
            serde_json::to_writer_pretty(&mut file, cookies)?;
            file.sync_all()?;
            drop(file);
            if self.retired.load(Ordering::Acquire) || *gen != self.generation || !still_valid() {
                let _ = fs::remove_file(&tmp);
                return Ok(false);
            }
            fs::rename(&tmp, path)?;
            Ok(true)
        })();
        if write_res.is_err() {
            let _ = fs::remove_file(&tmp);
        }
        write_res.map_err(|e| e.to_string())
    }
}

struct CookieStageInner {
    base: PluginCookieJar,
    staged: PluginCookieJar,
    closed: bool,
}

/// 单次登录/校验的隔离 Cookie 暂存上下文；仅在会话主表提交后才合入持久化 Cookie。
pub(crate) struct CookieStage {
    inner: Mutex<CookieStageInner>,
}

impl CookieStage {
    fn new(snapshot: PluginCookieJar) -> Self {
        Self {
            inner: Mutex::new(CookieStageInner {
                base: snapshot.clone(),
                staged: snapshot,
                closed: false,
            }),
        }
    }

    pub(crate) fn close(&self) {
        if let Ok(mut inner) = self.inner.lock() {
            inner.closed = true;
        }
    }

    pub(crate) fn is_closed(&self) -> bool {
        self.inner.lock().map_or(true, |inner| inner.closed)
    }

    pub(crate) fn diff_if_open(&self) -> Option<CookieDelta> {
        let inner = self.inner.lock().ok()?;
        if inner.closed {
            return None;
        }
        let delta = CookieDelta::diff(&inner.base, &inner.staged);
        (!delta.is_empty()).then_some(delta)
    }
}

/// 绑定单次宿主调用的 Cookie 作用域：登录态隔离暂存，普通态受实例与会话代次双重保护。
#[derive(Clone)]
pub(crate) enum CookieCallScope {
    Live(Option<Scope>),
    Staged {
        stage: Arc<CookieStage>,
        scope: Scope,
        cancelled: Option<Arc<AtomicBool>>,
    },
}

impl Default for CookieCallScope {
    fn default() -> Self {
        Self::Live(None)
    }
}

impl CookieCallScope {
    pub(crate) fn live(scope: Option<Scope>) -> Self {
        Self::Live(scope)
    }

    pub(crate) fn staged(
        stage: Arc<CookieStage>,
        scope: Scope,
        cancelled: Option<Arc<AtomicBool>>,
    ) -> Self {
        Self::Staged { stage, scope, cancelled }
    }
}

struct ParkedChallenge {
    scope: Scope,
    qr_key: Option<String>,
    cancelled: Option<Arc<AtomicBool>>,
    stage: Arc<CookieStage>,
}

impl ParkedChallenge {
    fn is_valid(&self, expected_key: Option<&str>) -> bool {
        self.scope.current()
            && !self.stage.is_closed()
            && self.qr_key.as_deref() == expected_key
            && !self.cancelled.as_ref().is_some_and(|c| c.load(Ordering::Acquire))
    }
}

/// 插件实例级 Cookie 仓库：隔离未提交登录变更，支持待提交变更重放并按实例与会话代次拒绝迟到写入。
pub struct PluginCookieStore {
    cookies_file: PathBuf,
    jar: Mutex<PluginCookieJar>,
    pending: Mutex<HashMap<String, ParkedChallenge>>,
    authority: CookieDiskAuthority,
    disk_readable: AtomicBool,
    unflushed_seq: AtomicU64,
    on_flushed: Option<Arc<dyn Fn(u64) + Send + Sync>>,
}

impl PluginCookieStore {
    pub fn new(
        cookies_file: PathBuf,
        initial: Vec<PluginCookie>,
        authority: CookieDiskAuthority,
    ) -> Self {
        Self::new_with_pending(cookies_file, initial, true, Vec::new(), authority, None)
    }

    pub fn new_with_pending(
        cookies_file: PathBuf,
        initial: Vec<PluginCookie>,
        disk_readable: bool,
        pending_commits: Vec<PendingCookieCommit>,
        authority: CookieDiskAuthority,
        on_flushed: Option<Arc<dyn Fn(u64) + Send + Sync>>,
    ) -> Self {
        let mut jar = PluginCookieJar::new(initial);
        let mut max_seq = 0u64;
        for commit in pending_commits {
            jar.apply_delta(&commit.delta);
            max_seq = max_seq.max(commit.seq);
        }
        let mut unflushed = max_seq;
        if max_seq > 0 && disk_readable {
            let dump = jar.dump();
            if matches!(authority.persist_atomic(&cookies_file, &dump, || true), Ok(true)) {
                unflushed = 0;
                if let Some(ref cb) = on_flushed {
                    cb(max_seq);
                }
            }
        }
        Self {
            cookies_file,
            jar: Mutex::new(jar),
            pending: Mutex::new(HashMap::new()),
            authority,
            disk_readable: AtomicBool::new(disk_readable),
            unflushed_seq: AtomicU64::new(unflushed),
            on_flushed,
        }
    }

    pub(crate) fn retire(&self) {
        self.authority.retire();
        if let Ok(mut pending) = self.pending.lock() {
            for (_, entry) in pending.drain() {
                entry.stage.close();
            }
        }
    }

    pub(crate) fn new_throwaway_stage(&self) -> Arc<CookieStage> {
        let snapshot = self.jar.lock().map(|g| g.clone()).unwrap_or_default();
        Arc::new(CookieStage::new(snapshot))
    }

    pub(crate) fn begin_stage(
        &self,
        source: &str,
        scope: &Scope,
        reuse_pending: bool,
        qr_key: Option<&str>,
    ) -> Arc<CookieStage> {
        if let Ok(mut pending) = self.pending.lock() {
            if let Some(prev) = pending.remove(source) {
                if reuse_pending && prev.is_valid(qr_key) {
                    return prev.stage;
                }
                prev.stage.close();
            }
        }
        let snapshot = self.jar.lock().map(|g| g.clone()).unwrap_or_default();
        let stage = Arc::new(CookieStage::new(snapshot));
        if !scope.current() || !self.authority.is_live() {
            stage.close();
        }
        stage
    }

    pub(crate) fn park_challenge(
        &self,
        source: &str,
        scope: Scope,
        qr_key: Option<String>,
        cancelled: Option<Arc<AtomicBool>>,
        stage: Arc<CookieStage>,
    ) {
        let is_cancelled = cancelled.as_ref().is_some_and(|c| c.load(Ordering::Acquire));
        if !self.authority.is_live() || !scope.current() || stage.is_closed() || is_cancelled {
            stage.close();
            return;
        }
        if let Ok(mut pending) = self.pending.lock() {
            let next = ParkedChallenge { scope, qr_key, cancelled, stage };
            if let Some(old) = pending.insert(source.to_string(), next) {
                old.stage.close();
            }
        } else {
            stage.close();
        }
    }

    pub(crate) fn discard_pending(&self, source: &str) {
        if let Ok(mut pending) = self.pending.lock() {
            if let Some(entry) = pending.remove(source) {
                entry.stage.close();
            }
        }
    }

    pub(crate) fn discard_pending_qr(&self, source: &str, qr_key: &str) {
        if let Ok(mut pending) = self.pending.lock() {
            let matched = pending
                .get(source)
                .is_some_and(|entry| entry.qr_key.as_deref() == Some(qr_key));
            if matched {
                if let Some(entry) = pending.remove(source) {
                    entry.stage.close();
                }
            }
        }
    }

    /// 合入已确认登录的 Cookie 暂存变更并尝试原子落盘；返回是否已确认写入磁盘 Cookie 文件。
    pub(crate) fn commit_stage(
        &self,
        source: &str,
        stage: &CookieStage,
        pending_seq: u64,
    ) -> Result<bool, String> {
        if let Ok(mut pending) = self.pending.lock() {
            if let Some(old) = pending.remove(source) {
                if !std::ptr::eq(old.stage.as_ref(), stage) {
                    old.stage.close();
                }
            }
        }
        let mut jar = self.jar.lock().map_err(|_| "Cookie 锁异常".to_string())?;
        let mut inner = stage.inner.lock().map_err(|_| "Cookie 暂存锁异常".to_string())?;
        if inner.closed || !self.authority.is_live() {
            inner.closed = true;
            return Ok(false);
        }
        inner.closed = true;
        let changed = jar.merge_changes(&inner.base, &inner.staged);
        drop(inner);
        let prev_unflushed = self.unflushed_seq.load(Ordering::Acquire);
        let target_seq = prev_unflushed.max(pending_seq);
        if !changed && target_seq == 0 {
            return Ok(true);
        }
        if target_seq > 0 {
            self.unflushed_seq.store(target_seq, Ordering::Release);
        }
        if !self.disk_readable.load(Ordering::Acquire) {
            return Ok(false);
        }
        let dump = jar.dump();
        match self.authority.persist_atomic(&self.cookies_file, &dump, || true) {
            Ok(true) => {
                self.unflushed_seq.store(0, Ordering::Release);
                Ok(true)
            }
            Ok(false) => Ok(false),
            Err(err) => Err(err),
        }
    }

    fn read_with<T>(
        &self,
        ctx: &CookieCallScope,
        f: impl FnOnce(&mut PluginCookieJar) -> T,
    ) -> Option<T> {
        match ctx {
            CookieCallScope::Staged { stage, .. } => {
                let mut inner = stage.inner.lock().ok()?;
                Some(f(&mut inner.staged))
            }
            CookieCallScope::Live(_) => {
                let mut jar = self.jar.lock().ok()?;
                Some(f(&mut jar))
            }
        }
    }

    fn mutate_with(&self, ctx: &CookieCallScope, f: impl FnOnce(&mut PluginCookieJar)) -> bool {
        if !self.authority.is_live() {
            return false;
        }
        match ctx {
            CookieCallScope::Staged { stage, scope, cancelled } => {
                if !scope.current() || cancelled.as_ref().is_some_and(|c| c.load(Ordering::Acquire)) {
                    return false;
                }
                let Ok(mut inner) = stage.inner.lock() else { return false };
                if inner.closed
                    || !self.authority.is_live()
                    || !scope.current()
                    || cancelled.as_ref().is_some_and(|c| c.load(Ordering::Acquire))
                {
                    return false;
                }
                f(&mut inner.staged);
                true
            }
            CookieCallScope::Live(scope) => {
                if scope.as_ref().is_some_and(|s| !s.current()) {
                    return false;
                }
                let mut flushed_seq = 0u64;
                {
                    let Ok(mut jar) = self.jar.lock() else { return false };
                    if !self.authority.is_live() || scope.as_ref().is_some_and(|s| !s.current()) {
                        return false;
                    }
                    f(&mut jar);
                    if self.disk_readable.load(Ordering::Acquire) {
                        let dump = jar.dump();
                        if matches!(
                            self.authority.persist_atomic(&self.cookies_file, &dump, || {
                                scope.as_ref().is_none_or(Scope::current)
                            }),
                            Ok(true)
                        ) {
                            flushed_seq = self.unflushed_seq.swap(0, Ordering::AcqRel);
                        }
                    }
                }
                if flushed_seq > 0 {
                    if let Some(ref cb) = self.on_flushed {
                        cb(flushed_seq);
                    }
                }
                true
            }
        }
    }

    pub(crate) fn header_for_url(&self, ctx: &CookieCallScope, url: &str) -> String {
        self.read_with(ctx, |jar| jar.header_for_url(url)).unwrap_or_default()
    }

    pub(crate) fn list(&self, ctx: &CookieCallScope, domain: Option<&str>) -> Vec<PluginCookie> {
        self.read_with(ctx, |jar| jar.list(domain)).unwrap_or_default()
    }

    pub(crate) fn get(&self, ctx: &CookieCallScope, name: &str, domain: Option<&str>) -> Option<PluginCookie> {
        self.read_with(ctx, |jar| jar.get(name, domain)).flatten()
    }

    pub(crate) fn ingest_set_cookie_headers(&self, ctx: &CookieCallScope, url: &str, headers: &[String]) -> bool {
        self.mutate_with(ctx, |jar| jar.ingest_set_cookie_headers(url, headers))
    }

    pub(crate) fn set(&self, ctx: &CookieCallScope, cookie: PluginCookie) -> bool {
        self.mutate_with(ctx, |jar| jar.set(cookie))
    }

    pub(crate) fn remove(&self, ctx: &CookieCallScope, name: Option<&str>, domain: Option<&str>) -> bool {
        self.mutate_with(ctx, |jar| jar.remove(name, domain))
    }

    pub(crate) fn clear(&self, ctx: &CookieCallScope) -> bool {
        self.mutate_with(ctx, |jar| jar.clear())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::session_scope::SessionScopes;

    fn read_disk(path: &Path) -> Vec<PluginCookie> {
        fs::read_to_string(path).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
    }

    fn cookie(name: &str, value: &str) -> PluginCookie {
        PluginCookie {
            name: name.into(), value: value.into(), domain: "127.0.0.1".into(),
            path: Some("/".into()), expires: None,
        }
    }

    #[test]
    fn staged_cookies_merge_only_on_commit_and_preserve_sibling_updates() {
        let dir = std::env::temp_dir().join(format!("coda-cookie-store-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("pack.json");
        let scopes = SessionScopes::default();
        let gate = Arc::new(Mutex::new(1));
        let store = PluginCookieStore::new(
            file.clone(),
            vec![cookie("sid", "A"), cookie("keep", "1")],
            CookieDiskAuthority::new(gate, 1),
        );

        let first_scope = scopes.snapshot("first");
        let stage = store.begin_stage("first", &first_scope, false, None);
        let staged_ctx = CookieCallScope::staged(stage.clone(), first_scope.clone(), None);
        assert!(store.ingest_set_cookie_headers(
            &staged_ctx, "http://127.0.0.1:8080/set",
            &["sid=B; Path=/".into(), "step1=ok; Path=/".into()],
        ));
        assert_eq!(store.get(&staged_ctx, "sid", Some("127.0.0.1")).unwrap().value, "B");
        assert_eq!(store.get(&CookieCallScope::default(), "sid", Some("127.0.0.1")).unwrap().value, "A");
        assert!(!file.exists());

        store.park_challenge("first", first_scope.clone(), None, None, stage.clone());
        let second_scope = scopes.snapshot("second");
        let second_ctx = CookieCallScope::live(Some(second_scope));
        assert!(store.set(&second_ctx, cookie("sibling", "S2")));
        assert!(store.set(&second_ctx, cookie("keep", "2")));

        let resumed = store.begin_stage("first", &first_scope, true, None);
        assert!(Arc::ptr_eq(&resumed, &stage));
        assert!(store.commit_stage("first", &resumed, 1).unwrap());

        let live = CookieCallScope::default();
        assert_eq!(store.get(&live, "sid", Some("127.0.0.1")).unwrap().value, "B");
        assert_eq!(store.get(&live, "step1", Some("127.0.0.1")).unwrap().value, "ok");
        assert_eq!(store.get(&live, "sibling", Some("127.0.0.1")).unwrap().value, "S2");
        assert_eq!(store.get(&live, "keep", Some("127.0.0.1")).unwrap().value, "2");
        let on_disk = read_disk(&file);
        assert!(on_disk.iter().any(|c| c.name == "sid" && c.value == "B"));
        assert!(on_disk.iter().any(|c| c.name == "sibling" && c.value == "S2"));

        assert!(!store.set(&staged_ctx, cookie("sid", "LATE")));
        assert_eq!(store.get(&live, "sid", Some("127.0.0.1")).unwrap().value, "B");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn retired_instance_and_revoked_scope_reject_late_cookie_writes() {
        let dir = std::env::temp_dir().join(format!("coda-cookie-late-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("pack.json");
        let scopes = SessionScopes::default();
        let gate = Arc::new(Mutex::new(1));

        let old_store = PluginCookieStore::new(
            file.clone(), vec![cookie("sid", "A")], CookieDiskAuthority::new(gate.clone(), 1),
        );
        let old_scope = scopes.snapshot("first");
        let old_live_ctx = CookieCallScope::live(Some(old_scope.clone()));
        assert!(old_store.set(&old_live_ctx, cookie("sid", "A1")));
        assert!(read_disk(&file).iter().any(|c| c.name == "sid" && c.value == "A1"));

        scopes.revoke("first");
        assert!(!old_store.set(&old_live_ctx, cookie("sid", "STALE_SCOPE")));
        assert!(read_disk(&file).iter().any(|c| c.name == "sid" && c.value == "A1"));

        *gate.lock().unwrap() = 2;
        let new_store = PluginCookieStore::new(
            file.clone(), read_disk(&file), CookieDiskAuthority::new(gate.clone(), 2),
        );
        let new_scope = scopes.snapshot("first");
        assert!(new_store.set(&CookieCallScope::live(Some(new_scope)), cookie("sid", "C")));
        assert!(!old_store.set(&CookieCallScope::default(), cookie("sid", "OLD_INSTANCE")));
        assert!(read_disk(&file).iter().any(|c| c.name == "sid" && c.value == "C"));

        new_store.retire();
        assert!(!new_store.set(&CookieCallScope::default(), cookie("sid", "AFTER_RETIRE")));
        assert!(read_disk(&file).iter().any(|c| c.name == "sid" && c.value == "C"));
        let _ = fs::remove_dir_all(&dir);
    }
}
