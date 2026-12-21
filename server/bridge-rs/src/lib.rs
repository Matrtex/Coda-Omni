// Coda-Omni Rust 轻量音源桥接引擎库入口：按领域模型、内置多平台适配器、沙盒运行时与 HTTP 网关导出。

pub mod domain;
pub mod http;
pub mod providers;
pub mod runtime;

// 兼容既有集成测试的路由模块路径别名。
pub use http as routes;
