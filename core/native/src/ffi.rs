// C 接口的字符串仅在调用期间借用，音频句柄由宿主独占并在释放时通知解码线程停止。

#[cfg(feature = "playback")]
use crate::audio::{Player, Snapshot};
use std::panic::catch_unwind;

#[no_mangle]
pub extern "C" fn coda_native_abi() -> u32 {
    1
}

type EmitLine = extern "C" fn(u64, u64, *const u8, usize) -> i32;

/// # Safety
/// 宿主保证输入区可读，回调只在本次同步调用期间读取文本且不能抛出异常。
#[no_mangle]
pub unsafe extern "C" fn coda_parse_lrc(
    data: *const u8,
    len: usize,
    emit: Option<EmitLine>,
) -> i32 {
    let Some(emit) = emit else { return 0 };
    if data.is_null() || len > 4 * 1024 * 1024 {
        return 0;
    }
    catch_unwind(|| {
        let Ok(raw) = std::str::from_utf8(unsafe { std::slice::from_raw_parts(data, len) }) else {
            return 0;
        };
        let mut size = 0;
        for line in crate::lyrics::parse_lrc(raw) {
            size += line.text.len();
            if size > 16 * 1024 * 1024
                || emit(
                    line.start_ms,
                    line.end_ms,
                    line.text.as_ptr(),
                    line.text.len(),
                ) == 0
            {
                return 0;
            }
        }
        1
    })
    .unwrap_or(0)
}

/// # Safety
/// 输入必须指向至少 len 字节的有效内存。成功时返回的句柄由宿主唯一持有。
#[cfg(feature = "playback")]
#[no_mangle]
pub unsafe extern "C" fn coda_audio_open(data: *const u8, len: usize, volume: f32) -> *mut Player {
    if data.is_null() || len == 0 || len > 128 * 1024 {
        return std::ptr::null_mut();
    }
    catch_unwind(|| {
        let source = std::str::from_utf8(unsafe { std::slice::from_raw_parts(data, len) }).ok()?;
        Player::open(source, volume).map(|p| Box::into_raw(Box::new(p)))
    })
    .ok()
    .flatten()
    .unwrap_or(std::ptr::null_mut())
}

#[cfg(feature = "playback")]
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FailureSnapshot {
    pub has_failure: u32,
    pub stage: u32,
    pub reason: u32,
    pub has_segment: u32,
    pub segment: u64,
    pub has_frame_delta: u32,
    pub frame_delta: i64,
}

#[cfg(feature = "playback")]
#[no_mangle]
pub extern "C" fn coda_audio_status(player: &Player) -> Snapshot {
    player.snapshot()
}

#[cfg(feature = "playback")]
#[no_mangle]
pub extern "C" fn coda_audio_failure(player: &Player) -> FailureSnapshot {
    let Some(f) = player.failure() else {
        return FailureSnapshot::default();
    };
    FailureSnapshot {
        has_failure: 1,
        stage: f.stage as u32,
        reason: f.reason as u32,
        has_segment: u32::from(f.segment.is_some()),
        segment: f.segment.unwrap_or(0) as u64,
        has_frame_delta: u32::from(f.frame_delta.is_some()),
        frame_delta: f.frame_delta.unwrap_or(0),
    }
}

#[cfg(feature = "playback")]
#[no_mangle]
pub extern "C" fn coda_audio_volume(player: &Player, volume: f32) {
    player.set_volume(volume);
}

#[cfg(feature = "playback")]
#[no_mangle]
pub extern "C" fn coda_audio_pause(player: &Player, paused: i32) {
    player.set_paused(paused != 0);
}

#[cfg(feature = "playback")]
#[no_mangle]
pub extern "C" fn coda_audio_seek(player: &Player, ms: u64) {
    player.seek(ms);
}

/// # Safety
/// 只允许传入由 coda_audio_open 创建且没有其他调用正在使用的句柄，恰好释放一次。
#[cfg(feature = "playback")]
#[no_mangle]
pub unsafe extern "C" fn coda_audio_close(player: *mut Player) {
    if !player.is_null() {
        drop(unsafe { Box::from_raw(player) });
    }
}
