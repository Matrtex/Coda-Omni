// 插件实例级 Cookie 隔离暂存与原子落盘仓库：未提交登录变更仅留在隔离上下文，按实例与会话代次拒绝迟到写入。

use super::cookie_jar::{PluginCookie, PluginCookieJar};
use crate::domain::session_scope::Scope;
use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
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
        Self {
            gate,
            generation,
            retired: Arc::new(AtomicBool::new(false)),
        }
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
    ) -> Result<(), String> {
        let gen = self
            .gate
            .lock()
            .map_err(|_| "Cookie 落盘锁异常".to_string())?;
        if self.retired.load(Ordering::Acquire) || *gen != self.generation || !still_valid() {
            return Ok(());
        }
        let tmp = path.with_extension(format!("{}.tmp", uuid::Uuid::new_v4()));
        let write_res = (|| -> io::Result<()> {
            let mut file = fs::File::create_new(&tmp)?;
            serde_json::to_writer_pretty(&mut file, cookies)?;
            file.sync_all()?;
            drop(file);
            if self.retired.load(Ordering::Acquire) || *gen != self.generation || !still_valid() {
                let _ = fs::remove_file(&tmp);
                return Ok(());
            }
            fs::rename(&tmp, path)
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
}

/// 绑定单次宿主调用的 Cookie 作用域：登录态隔离暂存，普通态受实例与会话代次双重保护。
#[derive(Clone)]
pub(crate) enum CookieCallScope {
    Live(Option<Scope>),
    Staged {
        stage: Arc<CookieStage>,
        scope: Scope,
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

    pub(crate) fn staged(stage: Arc<CookieStage>, scope: Scope) -> Self {
        Self::Staged { stage, scope }
    }
}

/// 插件实例级 Cookie 仓库：隔离未提交登录变更，并按实例代次与会话代次拒绝迟到写入。
pub struct PluginCookieStore {
    cookies_file: PathBuf,
    jar: Mutex<PluginCookieJar>,
    pending: Mutex<HashMap<String, (Scope, Arc<CookieStage>)>>,
    authority: CookieDiskAuthority,
}

impl PluginCookieStore {
    pub fn new(
        cookies_file: PathBuf,
        initial: Vec<PluginCookie>,
        authority: CookieDiskAuthority,
    ) -> Self {
        Self {
            cookies_file,
            jar: Mutex::new(PluginCookieJar::new(initial)),
            pending: Mutex::new(HashMap::new()),
            authority,
        }
    }

    pub(crate) fn retire(&self) {
        self.authority.retire();
        if let Ok(mut pending) = self.pending.lock() {
            for (_, (_, stage)) in pending.drain() {
                stage.close();
            }
        }
    }

    pub(crate) fn begin_stage(
        &self,
        source: &str,
        scope: &Scope,
        reuse_pending: bool,
    ) -> Arc<CookieStage> {
        if let Ok(mut pending) = self.pending.lock() {
            if let Some((prev_scope, prev_stage)) = pending.remove(source) {
                if reuse_pending && prev_scope.current() && !prev_stage.is_closed() {
                    return prev_stage;
                }
                prev_stage.close();
            }
        }
        let snapshot = self.jar.lock().map(|g| g.clone()).unwrap_or_default();
        let stage = Arc::new(CookieStage::new(snapshot));
        if !scope.current() || !self.authority.is_live() {
            stage.close();
        }
        stage
    }

    pub(crate) fn park_challenge(&self, source: &str, scope: Scope, stage: Arc<CookieStage>) {
        if !self.authority.is_live() || !scope.current() || stage.is_closed() {
            stage.close();
            return;
        }
        if let Ok(mut pending) = self.pending.lock() {
            if let Some((_, old)) = pending.insert(source.to_string(), (scope, stage)) {
                old.close();
            }
        } else {
            stage.close();
        }
    }

    pub(crate) fn discard_pending(&self, source: &str) {
        if let Ok(mut pending) = self.pending.lock() {
            if let Some((_, stage)) = pending.remove(source) {
                stage.close();
            }
        }
    }

    pub(crate) fn commit_stage(&self, source: &str, stage: &CookieStage) -> Result<bool, String> {
        if let Ok(mut pending) = self.pending.lock() {
            if let Some((_, old)) = pending.remove(source) {
                if !std::ptr::eq(old.as_ref(), stage) {
                    old.close();
                }
            }
        }
        let mut jar = self.jar.lock().map_err(|_| "Cookie 锁异常".to_string())?;
        let mut inner = stage
            .inner
            .lock()
            .map_err(|_| "Cookie 暂存锁异常".to_string())?;
        if inner.closed || !self.authority.is_live() {
            inner.closed = true;
            return Ok(false);
        }
        inner.closed = true;
        let changed = jar.merge_changes(&inner.base, &inner.staged);
        drop(inner);
        if changed {
            let dump = jar.dump();
            self.authority
                .persist_atomic(&self.cookies_file, &dump, || true)?;
        }
        Ok(changed)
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
            CookieCallScope::Staged { stage, scope } => {
                if !scope.current() {
                    return false;
                }
                let Ok(mut inner) = stage.inner.lock() else {
                    return false;
                };
                if inner.closed || !self.authority.is_live() || !scope.current() {
                    return false;
                }
                f(&mut inner.staged);
                true
            }
            CookieCallScope::Live(scope) => {
                if scope.as_ref().is_some_and(|s| !s.current()) {
                    return false;
                }
                let Ok(mut jar) = self.jar.lock() else {
                    return false;
                };
                if !self.authority.is_live() || scope.as_ref().is_some_and(|s| !s.current()) {
                    return false;
                }
                f(&mut jar);
                let dump = jar.dump();
                let _ = self.authority.persist_atomic(&self.cookies_file, &dump, || {
                    scope.as_ref().is_none_or(Scope::current)
                });
                true
            }
        }
    }

    pub(crate) fn header_for_url(&self, ctx: &CookieCallScope, url: &str) -> String {
        self.read_with(ctx, |jar| jar.header_for_url(url))
            .unwrap_or_default()
    }

    pub(crate) fn list(&self, ctx: &CookieCallScope, domain: Option<&str>) -> Vec<PluginCookie> {
        self.read_with(ctx, |jar| jar.list(domain))
            .unwrap_or_default()
    }

    pub(crate) fn get(
        &self,
        ctx: &CookieCallScope,
        name: &str,
        domain: Option<&str>,
    ) -> Option<PluginCookie> {
        self.read_with(ctx, |jar| jar.get(name, domain)).flatten()
    }

    pub(crate) fn ingest_set_cookie_headers(
        &self,
        ctx: &CookieCallScope,
        url: &str,
        headers: &[String],
    ) -> bool {
        self.mutate_with(ctx, |jar| jar.ingest_set_cookie_headers(url, headers))
    }

    pub(crate) fn set(&self, ctx: &CookieCallScope, cookie: PluginCookie) -> bool {
        self.mutate_with(ctx, |jar| jar.set(cookie))
    }

    pub(crate) fn remove(
        &self,
        ctx: &CookieCallScope,
        name: Option<&str>,
        domain: Option<&str>,
    ) -> bool {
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
        fs::read_to_string(path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    fn cookie(name: &str, value: &str) -> PluginCookie {
        PluginCookie {
            name: name.into(),
            value: value.into(),
            domain: "127.0.0.1".into(),
            path: Some("/".into()),
            expires: None,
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
        let stage = store.begin_stage("first", &first_scope, false);
        let staged_ctx = CookieCallScope::staged(stage.clone(), first_scope.clone());
        assert!(store.ingest_set_cookie_headers(
            &staged_ctx,
            "http://127.0.0.1:8080/set",
            &["sid=B; Path=/".into(), "step1=ok; Path=/".into()],
        ));
        assert_eq!(
            store.get(&staged_ctx, "sid", Some("127.0.0.1")).unwrap().value,
            "B"
        );
        // 未提交前实时罐与磁盘均看不到暂存变更。
        assert_eq!(
            store.get(&CookieCallScope::default(), "sid", Some("127.0.0.1")).unwrap().value,
            "A"
        );
        assert!(!file.exists());

        // 暂停等待二次验证期间，同包其他来源更新自己的 Cookie。
        store.park_challenge("first", first_scope.clone(), stage.clone());
        let second_scope = scopes.snapshot("second");
        let second_ctx = CookieCallScope::live(Some(second_scope));
        assert!(store.set(&second_ctx, cookie("sibling", "S2")));
        assert!(store.set(&second_ctx, cookie("keep", "2")));

        // 恢复挑战并最终提交，保留同包其他来源的更新并合入本次登录变更。
        let resumed = store.begin_stage("first", &first_scope, true);
        assert!(Arc::ptr_eq(&resumed, &stage));
        assert!(store.commit_stage("first", &resumed).unwrap());

        let live = CookieCallScope::default();
        assert_eq!(store.get(&live, "sid", Some("127.0.0.1")).unwrap().value, "B");
        assert_eq!(store.get(&live, "step1", Some("127.0.0.1")).unwrap().value, "ok");
        assert_eq!(store.get(&live, "sibling", Some("127.0.0.1")).unwrap().value, "S2");
        assert_eq!(store.get(&live, "keep", Some("127.0.0.1")).unwrap().value, "2");
        let on_disk = read_disk(&file);
        assert!(on_disk.iter().any(|c| c.name == "sid" && c.value == "B"));
        assert!(on_disk.iter().any(|c| c.name == "sibling" && c.value == "S2"));

        // 提交后的迟到写入必须被拒绝，不能篡改实时罐或磁盘。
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
            file.clone(),
            vec![cookie("sid", "A")],
            CookieDiskAuthority::new(gate.clone(), 1),
        );
        let old_scope = scopes.snapshot("first");
        let old_live_ctx = CookieCallScope::live(Some(old_scope.clone()));
        assert!(old_store.set(&old_live_ctx, cookie("sid", "A1")));
        assert!(read_disk(&file).iter().any(|c| c.name == "sid" && c.value == "A1"));

        // 会话代次失效后，旧调用的迟到写入被拒绝。
        scopes.revoke("first");
        assert!(!old_store.set(&old_live_ctx, cookie("sid", "STALE_SCOPE")));
        assert!(read_disk(&file).iter().any(|c| c.name == "sid" && c.value == "A1"));

        // 实例代次递增并重建新实例后，旧实例无法覆写新实例已落盘的 Cookie。
        *gate.lock().unwrap() = 2;
        let new_store = PluginCookieStore::new(
            file.clone(),
            read_disk(&file),
            CookieDiskAuthority::new(gate.clone(), 2),
        );
        let new_scope = scopes.snapshot("first");
        assert!(new_store.set(&CookieCallScope::live(Some(new_scope)), cookie("sid", "C")));
        assert!(!old_store.set(&CookieCallScope::default(), cookie("sid", "OLD_INSTANCE")));
        assert!(read_disk(&file).iter().any(|c| c.name == "sid" && c.value == "C"));

        // 主动退场的实例同样拒绝一切后续写入。
        new_store.retire();
        assert!(!new_store.set(&CookieCallScope::default(), cookie("sid", "AFTER_RETIRE")));
        assert!(read_disk(&file).iter().any(|c| c.name == "sid" && c.value == "C"));
        let _ = fs::remove_dir_all(&dir);
    }
}
