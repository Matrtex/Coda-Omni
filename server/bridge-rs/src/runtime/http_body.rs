// 插件网络响应按实际字节计费，最后一个读取句柄释放后归还沙盒和进程配额。

use bytes::{Bytes, BytesMut};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, LazyLock};

const SANDBOX_BYTES: usize = 16 * 1024 * 1024;
const GLOBAL_BYTES: usize = 64 * 1024 * 1024;
static GLOBAL: LazyLock<Arc<Counter>> = LazyLock::new(|| Counter::new(GLOBAL_BYTES));

struct Counter {
    used: AtomicUsize,
    limit: usize,
}

impl Counter {
    fn new(limit: usize) -> Arc<Self> {
        Arc::new(Self {
            used: AtomicUsize::new(0),
            limit,
        })
    }

    fn reserve(&self, amount: usize) -> bool {
        let mut used = self.used.load(Ordering::Relaxed);
        loop {
            if amount > self.limit - used {
                return false;
            }
            match self
                .used
                .compare_exchange_weak(used, used + amount, Ordering::Relaxed, Ordering::Relaxed)
            {
                Ok(_) => return true,
                Err(current) => used = current,
            }
        }
    }

    fn release(&self, amount: usize) {
        self.used.fetch_sub(amount, Ordering::Relaxed);
    }
}

#[derive(Clone)]
pub(crate) struct BodyBudget {
    sandbox: Arc<Counter>,
    global: Arc<Counter>,
}

impl Default for BodyBudget {
    fn default() -> Self {
        Self {
            sandbox: Counter::new(SANDBOX_BYTES),
            global: GLOBAL.clone(),
        }
    }
}

pub(crate) struct HttpBody {
    pub bytes: Bytes,
    budget: BodyBudget,
    reserved: usize,
}

impl HttpBody {
    fn new(budget: BodyBudget) -> Self {
        Self {
            bytes: Bytes::new(),
            budget,
            reserved: 0,
        }
    }

    fn charge(&mut self, amount: usize) -> Result<(), (&'static str, String)> {
        if !self.budget.sandbox.reserve(amount) {
            return Err(("response-too-large", "插件响应超过沙盒内存配额".into()));
        }
        if !self.budget.global.reserve(amount) {
            self.budget.sandbox.release(amount);
            return Err(("response-too-large", "插件响应超过全局内存配额".into()));
        }
        self.reserved += amount;
        Ok(())
    }
}

impl Drop for HttpBody {
    fn drop(&mut self) {
        self.budget.sandbox.release(self.reserved);
        self.budget.global.release(self.reserved);
    }
}

impl BodyBudget {
    pub async fn read(&self, mut res: reqwest::Response) -> Result<HttpBody, (&'static str, String)> {
        let mut body = HttpBody::new(self.clone());
        let mut chunks = BytesMut::new();
        // 对分块传输和解压后的真实长度逐块核算，单块响应直接复用 reqwest 的内存。
        while let Some(chunk) = res.chunk().await.map_err(|e| ("network", e.to_string()))? {
            if chunk.is_empty() {
                continue;
            }
            body.charge(chunk.len())?;
            if body.bytes.is_empty() && chunks.is_empty() {
                body.bytes = chunk;
                continue;
            }
            if !body.bytes.is_empty() {
                chunks.extend_from_slice(&body.bytes);
                body.bytes = Bytes::new();
            }
            chunks.extend_from_slice(&chunk);
        }
        if !chunks.is_empty() {
            body.bytes = chunks.freeze();
        }
        Ok(body)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn partial_reads_and_shared_handles_release_both_budgets() {
        let global = Counter::new(10);
        let budget = BodyBudget {
            sandbox: Counter::new(8),
            global: global.clone(),
        };
        let mut first = HttpBody::new(budget.clone());
        first.charge(6).unwrap();
        assert!(first.charge(3).is_err());
        let held = Arc::new(first);
        let reader = held.clone();
        drop(held);
        let other = BodyBudget {
            sandbox: Counter::new(8),
            global: global.clone(),
        };
        let mut second = HttpBody::new(other.clone());
        assert!(second.charge(5).is_err());
        assert_eq!(other.sandbox.used.load(Ordering::Relaxed), 0);
        second.charge(4).unwrap();
        assert_eq!(global.used.load(Ordering::Relaxed), 10);
        drop(reader);
        assert_eq!(budget.sandbox.used.load(Ordering::Relaxed), 0);
        drop(second);
        assert_eq!(global.used.load(Ordering::Relaxed), 0);
    }
}
