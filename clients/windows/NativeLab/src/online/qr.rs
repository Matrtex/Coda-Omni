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
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        Arc,
    },
    time::{Duration, Instant},
};
use windows::Win32::Security::Cryptography::{
    CryptStringToBinaryA, CRYPT_STRING, CRYPT_STRING_BASE64, CRYPT_STRING_STRICT,
};

static IMAGE_ID: AtomicUsize = AtomicUsize::new(1);

impl Online {
    pub fn cancel_login(&mut self) {
        self.cancel(Group::Login);
        let requested = self.sign_in.take().is_some();
        if self.qr.take().is_some() || requested {
            self.status = "已取消登录".into();
        }
        self.qr_file = None;
        self.qr_refresh = None;
    }
    pub fn preparing_qr(&self) -> bool {
        let Some(v) = self.sign_in.as_ref() else {
            return false;
        };
        let Some(method) = v.method.and_then(|i| v.plugin.methods().get(i)) else {
            return false;
        };
        match method {
            crate::signin::Method::Qr(..) => {
                v.error.is_none() && (self.qr.is_none() || self.refreshing_qr())
            }
            crate::signin::Method::Web | crate::signin::Method::Local => v.busy,
            _ => false,
        }
    }
    pub fn refreshing_qr(&self) -> bool {
        self.qr_refresh
            .as_ref()
            .is_some_and(|r| r.load(Ordering::Acquire))
    }
    pub fn refresh_qr(&mut self, id: usize) {
        if let (Some((current, _)), Some(request)) = (&self.qr, &self.qr_refresh) {
            if *current == id {
                request.store(true, Ordering::Release);
                self.status = "正在刷新二维码…".into();
            }
        }
    }
}

fn detect_qr_image_ext(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("png")
    } else if bytes.starts_with(b"\xff\xd8\xff") {
        Some("jpg")
    } else if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") {
        Some("webp")
    } else {
        None
    }
}

fn decode_qr_image(encoded: &str) -> Result<(Vec<u8>, &'static str)> {
    let err = "无法读取登录二维码";
    let trimmed = encoded.trim();
    if trimmed.is_empty() || trimmed.len() > 2 * 1024 * 1024 || !trimmed.is_ascii() {
        return Err(err);
    }
    let payload = if trimmed
        .as_bytes()
        .get(..11)
        .is_some_and(|p| p.eq_ignore_ascii_case(b"data:image/"))
    {
        trimmed
            .find("base64,")
            .map(|idx| &trimmed[idx + 7..])
            .ok_or(err)?
    } else {
        trimmed
    };
    if payload.is_empty() {
        return Err(err);
    }
    let mut clean = String::with_capacity(payload.len());
    for b in payload.bytes() {
        if b.is_ascii_whitespace() {
            continue;
        }
        match b {
            b'-' => clean.push('+'),
            b'_' => clean.push('/'),
            _ => clean.push(b as char),
        }
    }
    if clean.is_empty() || clean.len() > 1024 * 1024 || clean.len() % 4 == 1 {
        return Err(err);
    }
    while !clean.len().is_multiple_of(4) {
        clean.push('=');
    }
    let mut buffer = vec![0u8; clean.len()];
    let mut size = buffer.len() as u32;
    unsafe {
        CryptStringToBinaryA(
            clean.as_bytes(),
            CRYPT_STRING(CRYPT_STRING_BASE64.0 | CRYPT_STRING_STRICT.0),
            Some(buffer.as_mut_ptr()),
            &mut size,
            None,
            None,
        )
        .map_err(|_| err)?;
    }
    buffer.truncate(size as usize);
    let ext = detect_qr_image_ext(&buffer).ok_or(err)?;
    Ok((buffer, ext))
}

pub(super) fn login(task: &Task, dir: &Path, plugin: &Plugin, channel: &str) -> Result<()> {
    loop {
        if !task.active() {
            return Err("已取消登录");
        }
        if !round(task, dir, plugin, channel)? {
            return Ok(());
        }
        super::access::verify(task, plugin)?;
    }
}

// 先撤销旧码，再在同一登录任务、同一渠道中取新码。
fn round(task: &Task, dir: &Path, plugin: &Plugin, channel: &str) -> Result<bool> {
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
    let execute = || -> Result<bool> {
        let raw_b64 = string(&row["imageBase64"]);
        let image_src = if raw_b64.is_empty() {
            string(&row["imageDataUrl"])
        } else {
            raw_b64
        };
        let (bytes, ext) = decode_qr_image(&image_src)?;
        let err = "不能创建私有登录图片";
        fs::create_dir_all(dir).map_err(|_| err)?;
        let path = dir.join(format!("{}.{ext}", nonce()?));
        let mut image = OpenOptions::new()
            .create_new(true)
            .write(true)
            .custom_flags(0x04000000)
            .open(&path)
            .map_err(|_| err)?;
        image.write_all(&bytes).map_err(|_| err)?;
        let id = IMAGE_ID.fetch_add(1, Ordering::Relaxed);
        let refresh = Arc::new(AtomicBool::new(false));
        let request = refresh.clone();
        task.deliver(move |o| {
            if let Some(v) = &mut o.sign_in {
                v.scanned = false;
            }
            o.qr_refresh = Some(request);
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
                if refresh.load(Ordering::Acquire) {
                    return Ok(true);
                }
            }
            let poll = task.http.post(&format!("{base}/poll"), &payload)?;
            match poll["status"].as_str() {
                Some("confirmed" | "success") => return Ok(false),
                Some("waiting" | "pending") => (),
                Some("scanned" | "confirming") => task.deliver(|o| {
                    if let Some(v) = &mut o.sign_in {
                        v.scanned = true;
                    }
                    o.status = "请在平台应用中确认登录".into();
                })?,
                Some("expired") => break,
                _ => return Err("二维码失效或已取消授权"),
            }
        }
        Err("登录二维码已过期")
    };
    let result = execute();
    if !matches!(result, Ok(false)) && task.http.alive() {
        let _ = task.http.post(&format!("{base}/cancel"), &payload);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decode_qr_image_accepts_png_jpeg_webp_and_data_url_variants() {
        // 1. 标准 PNG
        let (png_bytes, png_ext) =
            decode_qr_image("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk").unwrap();
        assert_eq!(png_ext, "png");
        assert!(png_bytes.starts_with(b"\x89PNG\r\n\x1a\n"));

        // 2. 微信扫码登录返回的 JFIF JPEG（含 data URL 前缀与换行空白）
        let (jpg_bytes, jpg_ext) =
            decode_qr_image("  data:image/jpeg;base64,/9j/4AAQ\r\nSkZJRgABAQ==  ").unwrap();
        assert_eq!(jpg_ext, "jpg");
        assert!(jpg_bytes.starts_with(b"\xff\xd8\xff\xe0\x00\x10JFIF"));

        // 3. WebP + URL-safe Base64 无填充
        let (webp_bytes, webp_ext) = decode_qr_image("UklGRhIAAABXRUJQVlA4").unwrap();
        assert_eq!(webp_ext, "webp");
        assert_eq!(&webp_bytes[..4], b"RIFF");
        assert_eq!(&webp_bytes[8..12], b"WEBP");

        // 4. 空串、非法 Base64、非图片内容与多字节 UTF-8（>=11 字节）必须返回 Err 且绝不 Panic
        for bad in [
            "",
            "not-base64!!!",
            "PGh0bWw+PC9odG1sPg==",
            "data:image/png;utf8,abc",
            "二维码生成失败，请稍后重试",
            "data:图片/png;base64,iVBORw0KGgo=",
            "🔥🎵非法多字节二维码文本",
        ] {
            assert_eq!(decode_qr_image(bad).unwrap_err(), "无法读取登录二维码");
        }
    }
}
