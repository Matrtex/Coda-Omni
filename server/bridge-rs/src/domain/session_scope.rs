// 按来源撤销账号相关的缓存、票据与未完成的查询，代次只在本进程内有效。
use std::collections::HashMap;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc, Mutex, Weak,
};

#[derive(Default)]
pub(crate) struct SessionScopes(Mutex<HashMap<String, Weak<AtomicBool>>>);

#[derive(Clone, Default)]
pub(crate) struct Scope(Vec<Arc<AtomicBool>>);

impl Scope {
    pub fn current(&self) -> bool {
        self.0.iter().all(|live| live.load(Ordering::Acquire))
    }

    pub fn include(&mut self, other: &Self) {
        self.0.extend(other.0.iter().cloned());
    }
}

impl SessionScopes {
    pub fn snapshot(&self, source: &str) -> Scope {
        let mut map = self.0.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(lease) = map.get(source).and_then(Weak::upgrade) {
            return Scope(vec![lease]);
        }
        // 不为任意输入的失效来源永久保留状态。最后一个缓存/票据或查询释放后即可回收。
        if map.len() >= 256 {
            map.retain(|_, v| v.strong_count() > 0);
        }
        let live = Arc::new(AtomicBool::new(true));
        map.insert(source.to_owned(), Arc::downgrade(&live));
        Scope(vec![live])
    }

    pub fn revoke(&self, source: &str) {
        let mut map = self.0.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(lease) = map.remove(source).and_then(|v| v.upgrade()) {
            lease.store(false, Ordering::Release);
        }
    }
}
