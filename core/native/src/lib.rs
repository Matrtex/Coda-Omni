// 原生共享核心入口，音频输出可按目标平台裁剪。

#[cfg(feature = "playback")]
pub mod audio;
pub mod ffi;
#[cfg(feature = "playback")]
mod input;
pub mod lyrics;
#[cfg(all(test, feature = "playback"))]
mod tests;
