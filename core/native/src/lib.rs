// 原生共享核心入口，音频输出可按目标平台裁剪。

#[cfg(feature = "playback")]
pub mod audio;
#[cfg(feature = "playback")]
mod backend;
pub mod failure;
pub mod ffi;
pub mod fragment_clock;
#[cfg(feature = "playback")]
mod input;
#[cfg(feature = "playback")]
pub mod segments;
pub mod lyrics;
pub mod timeline;
#[cfg(feature = "playback")]
mod playback;
#[cfg(all(test, feature = "playback"))]
mod recovery_tests;
#[cfg(feature = "playback")]
mod rt;
#[cfg(all(test, feature = "playback"))]
mod tests;
#[cfg(test)]
mod timeline_tests;
