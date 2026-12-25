// 扫码图片只保留到本次授权结束，过期或用户关闭后撤销会话并丢弃晚到结果。
use super::{
    challenge::nonce,
    engine::{Group, Task},
    string,
    transport::escape,
    Online, Plugin, Result,
};
use serde_json::json;
use std::{
    fs::{self, OpenOptions},
    io::Write,
    os::windows::fs::OpenOptionsExt,
    path::Path,
    sync::atomic::{AtomicUsize, Ordering},
    time::{Duration, Instant},
};
use windows::Win32::Security::Cryptography::{
    CryptStringToBinaryA, CRYPT_STRING, CRYPT_STRING_BASE64, CRYPT_STRING_STRICT,
};

static IMAGE_ID: AtomicUsize = AtomicUsize::new(1);

impl Online {
    pub fn cancel_login(&mut self) {
        self.cancel(Group::Login);
        if self.qr.take().is_some() {
            self.status = "已取消登录".into();
        }
        self.qr_file = None;
    }
}

fn png(encoded: &str) -> Result<Vec<u8>> {
    let err = "无法读取登录二维码";
    if encoded.is_empty() || encoded.len() > 1024 * 1024 || !encoded.is_ascii() {
        return Err(err);
    }
    let mut buffer = vec![0u8; encoded.len()];
    let mut size = buffer.len() as u32;
    unsafe {
        CryptStringToBinaryA(
            encoded.as_bytes(),
            CRYPT_STRING(CRYPT_STRING_BASE64.0 | CRYPT_STRING_STRICT.0),
            Some(buffer.as_mut_ptr()),
            &mut size,
            None,
            None,
        )
        .map_err(|_| err)?;
    }
    buffer.truncate(size as usize);
    if !buffer.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Err(err);
    }
    Ok(buffer)
}

pub(super) fn login(task: &Task, dir: &Path, plugin: &Plugin, channel: &str) -> Result<()> {
    let base = format!("/api/sources/{}/auth/qr", escape(&plugin.id));
    let payload = if channel.is_empty() {
        json!({})
    } else {
        json!({"channel":channel})
    };
    let row = task.http.post(&format!("{base}/create"), &payload)?;
    let key = string(&row["key"]);
    if key.is_empty() || key.len() > 8192 {
        return Err("扫码会话无效");
    }
    let payload = json!({"key":key});
    let execute = || -> Result<()> {
        let bytes = png(&string(&row["imageBase64"]))?;
        let err = "不能创建私有登录图片";
        fs::create_dir_all(dir).map_err(|_| err)?;
        let path = dir.join(format!("{}.png", nonce()?));
        let mut image = OpenOptions::new()
            .create_new(true)
            .write(true)
            .custom_flags(0x04000000)
            .open(&path)
            .map_err(|_| err)?;
        image.write_all(&bytes).map_err(|_| err)?;
        let id = IMAGE_ID.fetch_add(1, Ordering::Relaxed);
        task.deliver(move |o| {
            o.qr_file = Some(image);
            o.qr = Some((id, path));
            o.status = "请使用平台应用扫码并确认".into();
        })?;
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(180) {
            for _ in 0..15 {
                std::thread::sleep(Duration::from_millis(100));
                if !task.active() {
                    return Err("已取消登录");
                }
            }
            let poll = task.http.post(&format!("{base}/poll"), &payload)?;
            match poll["status"].as_str() {
                Some("confirmed" | "success") => return Ok(()),
                Some("waiting" | "pending") => (),
                Some("scanned" | "confirming") => {
                    task.deliver(|o| o.status = "请在平台应用中确认登录".into())?
                }
                Some("expired") => break,
                _ => return Err("二维码失效或已取消授权"),
            }
        }
        Err("登录二维码已过期")
    };
    let result = execute();
    if result.is_err() && task.http.alive() {
        let _ = task.http.post(&format!("{base}/cancel"), &payload);
    }
    result
}
