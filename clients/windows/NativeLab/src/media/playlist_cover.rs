// 歌单自选封面（coverImage）编解码与安全校验：WIC 解码、1:1 裁剪缩放（<=512px）、重编码去元数据与 128 KiB / 4 MiB 限制。

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::fs;
use std::path::Path;
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::StructuredStorage::CreateStreamOnHGlobal;
use windows::Win32::System::Com::*;

pub const PLAYLIST_COVER_MAX_DIMENSION: u32 = 512;
pub const PLAYLIST_COVER_MAX_BYTES: usize = 128 * 1024;
pub const PLAYLIST_COVER_TOTAL_MAX_BYTES: usize = 4 * 1024 * 1024;
const MAX_INPUT_IMAGE_BYTES: usize = 16 * 1024 * 1024;
const MAX_INPUT_PIXELS: u64 = 16 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaylistCoverImage {
    pub mime_type: String,
    pub width: u32,
    pub height: u32,
    pub data_base64: String,
}

const B64_ENC: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

pub fn encode_base64(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = *chunk.get(1).unwrap_or(&0) as u32;
        let b2 = *chunk.get(2).unwrap_or(&0) as u32;
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(B64_ENC[((n >> 18) & 0x3f) as usize] as char);
        out.push(B64_ENC[((n >> 12) & 0x3f) as usize] as char);
        out.push(if chunk.len() > 1 { B64_ENC[((n >> 6) & 0x3f) as usize] as char } else { '=' });
        out.push(if chunk.len() > 2 { B64_ENC[(n & 0x3f) as usize] as char } else { '=' });
    }
    out
}

fn b64_val(b: u8) -> Option<u32> {
    match b {
        b'A'..=b'Z' => Some((b - b'A') as u32),
        b'a'..=b'z' => Some((b - b'a' + 26) as u32),
        b'0'..=b'9' => Some((b - b'0' + 52) as u32),
        b'+' => Some(62),
        b'/' => Some(63),
        _ => None,
    }
}

pub fn decode_base64_strict(raw: &str) -> Result<Vec<u8>, String> {
    let bytes = raw.as_bytes();
    if bytes.is_empty() || bytes.len() % 4 != 0 {
        return Err("歌单封面 dataBase64 编码非法".into());
    }
    let pad = if raw.ends_with("==") {
        2
    } else if raw.ends_with('=') {
        1
    } else {
        0
    };
    let est = (bytes.len() / 4) * 3 - pad;
    if est == 0 || est > PLAYLIST_COVER_MAX_BYTES {
        return Err("单张歌单封面体积超出限制（最大 128 KiB）".into());
    }
    let mut out = Vec::with_capacity(est);
    let last = bytes.len() / 4 - 1;
    for (idx, chunk) in bytes.chunks_exact(4).enumerate() {
        let a = b64_val(chunk[0]).ok_or_else(|| "歌单封面 Base64 含非法字符".to_owned())?;
        let b = b64_val(chunk[1]).ok_or_else(|| "歌单封面 Base64 含非法字符".to_owned())?;
        if chunk[2] == b'=' {
            if idx != last || chunk[3] != b'=' {
                return Err("歌单封面 Base64 填充非法".into());
            }
            out.push(((a << 2) | (b >> 4)) as u8);
            continue;
        }
        let c = b64_val(chunk[2]).ok_or_else(|| "歌单封面 Base64 含非法字符".to_owned())?;
        if chunk[3] == b'=' {
            if idx != last {
                return Err("歌单封面 Base64 填充非法".into());
            }
            out.push(((a << 2) | (b >> 4)) as u8);
            out.push((((b & 0xf) << 4) | (c >> 2)) as u8);
            continue;
        }
        let d = b64_val(chunk[3]).ok_or_else(|| "歌单封面 Base64 含非法字符".to_owned())?;
        out.push(((a << 2) | (b >> 4)) as u8);
        out.push((((b & 0xf) << 4) | (c >> 2)) as u8);
        out.push((((c & 0x3) << 6) | d) as u8);
    }
    Ok(out)
}

pub fn probe_image_dimensions(bytes: &[u8], mime_type: &str) -> Option<(u32, u32)> {
    match mime_type {
        "image/png" => {
            if bytes.len() < 24 || &bytes[0..8] != b"\x89PNG\r\n\x1a\n" || &bytes[12..16] != b"IHDR" {
                return None;
            }
            let w = u32::from_be_bytes(bytes[16..20].try_into().ok()?);
            let h = u32::from_be_bytes(bytes[20..24].try_into().ok()?);
            (w > 0 && h > 0).then_some((w, h))
        }
        "image/jpeg" => {
            if bytes.len() < 4 || bytes[0] != 0xff || bytes[1] != 0xd8 {
                return None;
            }
            let mut i = 2usize;
            while i + 3 < bytes.len() {
                if bytes[i] != 0xff {
                    return None;
                }
                while i < bytes.len() && bytes[i] == 0xff {
                    i += 1;
                }
                if i >= bytes.len() {
                    return None;
                }
                let marker = bytes[i];
                i += 1;
                if marker == 0xd9 || marker == 0xda {
                    break;
                }
                if marker == 0x01 || (0xd0..=0xd7).contains(&marker) {
                    continue;
                }
                if i + 2 > bytes.len() {
                    return None;
                }
                let seg_len = u16::from_be_bytes([bytes[i], bytes[i + 1]]) as usize;
                if seg_len < 2 || i + seg_len > bytes.len() {
                    return None;
                }
                if matches!(marker, 0xc0..=0xc3 | 0xc5..=0xc7 | 0xc9..=0xcb | 0xcd..=0xcf) {
                    if seg_len < 7 {
                        return None;
                    }
                    let h = u16::from_be_bytes([bytes[i + 3], bytes[i + 4]]) as u32;
                    let w = u16::from_be_bytes([bytes[i + 5], bytes[i + 6]]) as u32;
                    return (w > 0 && h > 0).then_some((w, h));
                }
                i += seg_len;
            }
            None
        }
        "image/webp" => {
            if bytes.len() < 30 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WEBP" {
                return None;
            }
            match &bytes[12..16] {
                b"VP8X" if bytes.len() >= 30 => {
                    let w = (bytes[24] as u32 | ((bytes[25] as u32) << 8) | ((bytes[26] as u32) << 16)) + 1;
                    let h = (bytes[27] as u32 | ((bytes[28] as u32) << 8) | ((bytes[29] as u32) << 16)) + 1;
                    Some((w, h))
                }
                b"VP8 " if bytes.len() >= 30 && bytes[23..26] == [0x9d, 0x01, 0x2a] => {
                    let w = u16::from_le_bytes([bytes[26], bytes[27]]) as u32 & 0x3fff;
                    let h = u16::from_le_bytes([bytes[28], bytes[29]]) as u32 & 0x3fff;
                    (w > 0 && h > 0).then_some((w, h))
                }
                b"VP8L" if bytes.len() >= 25 && bytes[20] == 0x2f => {
                    let (b0, b1, b2, b3) = (bytes[21] as u32, bytes[22] as u32, bytes[23] as u32, bytes[24] as u32);
                    let w = 1 + (((b1 & 0x3f) << 8) | b0);
                    let h = 1 + (((b3 & 0x0f) << 10) | (b2 << 2) | ((b1 & 0xc0) >> 6));
                    Some((w, h))
                }
                _ => None,
            }
        }
        _ => None,
    }
}

fn verify_no_privacy_metadata(bytes: &[u8], mime: &str) -> Result<(), String> {
    match mime {
        "image/png" => super::playlist_cover_png::verify_clean_png_strict(bytes),
        "image/jpeg" => {
            if bytes.len() < 32 || bytes[0] != 0xff || bytes[1] != 0xd8 {
                return Err("JPEG 封面头部非法".into());
            }
            let (mut i, mut seen_eoi) = (2usize, false);
            while i < bytes.len() {
                if bytes[i] != 0xff { return Err("JPEG 标记对齐损坏".into()); }
                while i < bytes.len() && bytes[i] == 0xff { i += 1; }
                if i >= bytes.len() { return Err("JPEG 标记截断".into()); }
                let marker = bytes[i];
                i += 1;
                if marker == 0xd9 { seen_eoi = true; break; }
                if marker == 0x01 || (0xd0..=0xd7).contains(&marker) { continue; }
                if i + 2 > bytes.len() { return Err("JPEG 段长度截断".into()); }
                let seg_len = u16::from_be_bytes([bytes[i], bytes[i + 1]]) as usize;
                if seg_len < 2 || i + seg_len > bytes.len() { return Err("JPEG 段内容截断".into()); }
                if matches!(marker, 0xe1 | 0xec | 0xed | 0xfe) {
                    return Err("歌单封面包含禁止保留的 JPEG 隐私元数据段（EXIF/XMP/IPTC/COM）".into());
                }
                if (0xe2..=0xef).contains(&marker) {
                    let lower = String::from_utf8_lossy(&bytes[i + 2..(i + seg_len).min(i + 66)]).to_ascii_lowercase();
                    if lower.contains("exif") || lower.contains("xap") || lower.contains("gps") || lower.contains("photoshop") {
                        return Err("歌单封面包含禁止保留的 JPEG 元数据".into());
                    }
                }
                if marker == 0xda {
                    i += seg_len;
                    while i < bytes.len() {
                        if bytes[i] != 0xff { i += 1; continue; }
                        while i < bytes.len() && bytes[i] == 0xff { i += 1; }
                        if i >= bytes.len() { return Err("JPEG 熵流意外截断".into()); }
                        let next = bytes[i];
                        i += 1;
                        if next == 0x00 || (0xd0..=0xd7).contains(&next) { continue; }
                        if next == 0xd9 { seen_eoi = true; break; }
                        i -= 2;
                        break;
                    }
                    if seen_eoi { break; }
                    continue;
                }
                i += seg_len;
            }
            if !seen_eoi || i != bytes.len() {
                return Err("JPEG 封面截断、缺少 EOI 或存在尾随数据".into());
            }
            Ok(())
        }
        "image/webp" => {
            if bytes.len() < 30 { return Err("WebP 封面过短".into()); }
            let riff_size = u32::from_le_bytes(bytes[4..8].try_into().unwrap()) as usize;
            if riff_size + 8 != bytes.len() { return Err("WebP RIFF 容器长度不匹配".into()); }
            let mut off = 12usize;
            while off + 8 <= bytes.len() {
                let fourcc = &bytes[off..off + 4];
                let sz = u32::from_le_bytes(bytes[off + 4..off + 8].try_into().unwrap()) as usize;
                let end = off + 8 + sz + (sz & 1);
                if off + 8 + sz > bytes.len() || end > bytes.len() { return Err("WebP 数据块截断".into()); }
                if matches!(fourcc, b"EXIF" | b"XMP " | b"ICCP") {
                    return Err("歌单封面包含禁止保留的 WebP 元数据块".into());
                }
                off = end;
            }
            if off != bytes.len() { return Err("WebP 容器损坏".into()); }
            Ok(())
        }
        _ => Err("不支持的歌单封面类型".into()),
    }
}

fn verify_full_decode_wic(bytes: &[u8], mime: &str, expected_w: u32, expected_h: u32) -> Result<(), String> {
    let _com = ComScope::enter();
    unsafe {
        let factory: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)
            .map_err(|_| "无法初始化图像解码器".to_owned())?;
        let stream = factory.CreateStream().map_err(|_| "创建解码流失败".to_owned())?;
        stream.InitializeFromMemory(bytes).map_err(|_| "读取封面字节失败".to_owned())?;
        let decoder = factory
            .CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnDemand)
            .map_err(|_| "歌单封面图片已损坏，无法解码".to_owned())?;
        let fmt = decoder.GetContainerFormat().map_err(|_| "读取封面容器格式失败".to_owned())?;
        let fmt_ok = match mime {
            "image/png" => fmt == GUID_ContainerFormatPng,
            "image/jpeg" => fmt == GUID_ContainerFormatJpeg,
            "image/webp" => true,
            _ => false,
        };
        if !fmt_ok {
            return Err("歌单封面实际解码格式与声明的 mimeType 不符".into());
        }
        let frame = decoder.GetFrame(0).map_err(|_| "歌单封面图像帧损坏".to_owned())?;
        let (mut w, mut h) = (0u32, 0u32);
        frame.GetSize(&mut w, &mut h).map_err(|_| "读取封面像素尺寸失败".to_owned())?;
        if w != expected_w || h != expected_h || w == 0 || h == 0 || w > PLAYLIST_COVER_MAX_DIMENSION || h > PLAYLIST_COVER_MAX_DIMENSION {
            return Err("歌单封面实际解码尺寸与声明不符或超出上限".into());
        }
        let converter = factory.CreateFormatConverter().map_err(|_| "初始化像素转换器失败".to_owned())?;
        converter
            .Initialize(&frame, &GUID_WICPixelFormat32bppPBGRA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom)
            .map_err(|_| "歌单封面像素转换失败".to_owned())?;
        let stride = w * 4;
        let mut pixels = vec![0u8; (stride * h) as usize];
        converter
            .CopyPixels(std::ptr::null(), stride, &mut pixels)
            .map_err(|_| "歌单封面图像体损坏或被截断，完整解码失败".to_owned())?;
        Ok(())
    }
}

pub fn validate_cover_struct(cover: &PlaylistCoverImage) -> Result<usize, String> {
    let mime = cover.mime_type.trim().to_ascii_lowercase();
    if !matches!(mime.as_str(), "image/jpeg" | "image/png" | "image/webp") {
        return Err(format!("不支持的歌单封面类型: {}", cover.mime_type));
    }
    if cover.width == 0
        || cover.height == 0
        || cover.width > PLAYLIST_COVER_MAX_DIMENSION
        || cover.height > PLAYLIST_COVER_MAX_DIMENSION
    {
        return Err("歌单封面尺寸超出 1–512 像素限制".into());
    }
    let bytes = decode_base64_strict(&cover.data_base64)?;
    let Some((pw, ph)) = probe_image_dimensions(&bytes, &mime) else {
        return Err("歌单封面图片数据损坏或与声明的 mimeType 不符".into());
    };
    if pw != cover.width || ph != cover.height {
        return Err(format!(
            "歌单封面声明尺寸 ({}x{}) 与实际尺寸 ({}x{}) 不符",
            cover.width, cover.height, pw, ph
        ));
    }
    verify_no_privacy_metadata(&bytes, &mime)?;
    verify_full_decode_wic(&bytes, &mime, cover.width, cover.height)?;
    Ok(bytes.len())
}

pub fn validate_cover_value(raw: &Value) -> Result<(PlaylistCoverImage, usize), String> {
    let Value::Object(map) = raw else {
        return Err("歌单 coverImage 必须为对象".into());
    };
    let mut norm = serde_json::Map::new();
    for (k, v) in map {
        let mut chars = k.chars();
        if let Some(first) = chars.next() {
            let camel: String = first.to_lowercase().chain(chars).collect();
            norm.entry(camel).or_insert_with(|| v.clone());
        }
    }
    for key in norm.keys() {
        if !matches!(key.as_str(), "mimeType" | "width" | "height" | "dataBase64") {
            return Err(format!("歌单 coverImage 包含非法额外字段: {key}"));
        }
    }
    let mime_type = norm
        .get("mimeType")
        .and_then(Value::as_str)
        .ok_or_else(|| "歌单封面缺少 mimeType".to_owned())?
        .trim()
        .to_ascii_lowercase();
    let width = norm
        .get("width")
        .and_then(Value::as_u64)
        .and_then(|v| u32::try_from(v).ok())
        .ok_or_else(|| "歌单封面 width 必须为整数".to_owned())?;
    let height = norm
        .get("height")
        .and_then(Value::as_u64)
        .and_then(|v| u32::try_from(v).ok())
        .ok_or_else(|| "歌单封面 height 必须为整数".to_owned())?;
    let data_base64 = norm
        .get("dataBase64")
        .and_then(Value::as_str)
        .ok_or_else(|| "歌单封面缺少 dataBase64".to_owned())?
        .to_owned();
    let cover = PlaylistCoverImage {
        mime_type,
        width,
        height,
        data_base64,
    };
    let len = validate_cover_struct(&cover)?;
    Ok((cover, len))
}

struct ComScope(bool);
impl ComScope {
    fn enter() -> Self {
        let hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        Self(hr.is_ok())
    }
}
impl Drop for ComScope {
    fn drop(&mut self) {
        if self.0 {
            unsafe { CoUninitialize() };
        }
    }
}

fn encode_bgr_to_jpeg(
    factory: &IWICImagingFactory,
    side: u32,
    bgr: &[u8],
) -> Result<Vec<u8>, String> {
    let _ = factory;
    unsafe {
        let stream = CreateStreamOnHGlobal(Default::default(), true)
            .map_err(|_| "创建封面编码流失败".to_owned())?;
        let encoder: IWICBitmapEncoder =
            CoCreateInstance(&CLSID_WICJpegEncoder, None, CLSCTX_INPROC_SERVER)
                .map_err(|_| "初始化 JPEG 编码器失败".to_owned())?;
        encoder
            .Initialize(&stream, WICBitmapEncoderNoCache)
            .map_err(|_| "初始化编码输出流失败".to_owned())?;
        let mut frame: Option<IWICBitmapFrameEncode> = None;
        encoder
            .CreateNewFrame(&mut frame, std::ptr::null_mut())
            .map_err(|_| "创建封面编码帧失败".to_owned())?;
        let frame = frame.ok_or_else(|| "无法获取封面编码帧".to_owned())?;
        frame
            .Initialize(None)
            .map_err(|_| "初始化编码帧失败".to_owned())?;
        frame
            .SetSize(side, side)
            .map_err(|_| "设置封面尺寸失败".to_owned())?;
        let mut fmt = GUID_WICPixelFormat24bppBGR;
        frame
            .SetPixelFormat(&mut fmt)
            .map_err(|_| "设置封面像素格式失败".to_owned())?;
        let stride = side * 3;
        frame
            .WritePixels(side, stride, bgr)
            .map_err(|_| "写入封面像素失败".to_owned())?;
        frame.Commit().map_err(|_| "提交封面帧失败".to_owned())?;
        encoder.Commit().map_err(|_| "提交封面编码失败".to_owned())?;

        let mut stat = STATSTG::default();
        stream
            .Stat(&mut stat, STATFLAG_NONAME)
            .map_err(|_| "读取编码体积失败".to_owned())?;
        let len = usize::try_from(stat.cbSize).map_err(|_| "编码体积溢出".to_owned())?;
        stream
            .Seek(0, STREAM_SEEK_SET, None)
            .map_err(|_| "重置编码流失败".to_owned())?;
        let mut out = vec![0u8; len];
        let mut read = 0u32;
        stream
            .Read(out.as_mut_ptr().cast(), len as u32, Some(&mut read))
            .ok()
            .map_err(|_| "读取编码字节失败".to_owned())?;
        out.truncate(read as usize);
        Ok(out)
    }
}

/// 解码本地图片字节，1:1 居中裁剪缩放（<=512px）并重编码为无元数据 JPEG（<=128 KiB）。
pub fn process_local_cover_bytes(bytes: &[u8]) -> Result<PlaylistCoverImage, String> {
    if bytes.is_empty() {
        return Err("所选图片文件为空".into());
    }
    if bytes.len() > MAX_INPUT_IMAGE_BYTES {
        return Err("所选图片文件超过 16 MiB 上限".into());
    }
    let _com = ComScope::enter();
    unsafe {
        let factory: IWICImagingFactory =
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)
                .map_err(|_| "无法初始化系统图像解码组件".to_owned())?;
        let stream = factory
            .CreateStream()
            .map_err(|_| "创建图片读取流失败".to_owned())?;
        stream
            .InitializeFromMemory(bytes)
            .map_err(|_| "读取图片字节失败".to_owned())?;
        let decoder = factory
            .CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnDemand)
            .map_err(|_| "图片格式不受支持或文件已损坏".to_owned())?;
        let frame = decoder
            .GetFrame(0)
            .map_err(|_| "读取图片图像帧失败".to_owned())?;
        let (mut w, mut h) = (0u32, 0u32);
        frame
            .GetSize(&mut w, &mut h)
            .map_err(|_| "获取图片尺寸失败".to_owned())?;
        let crop_side = w.min(h);
        if crop_side == 0 || w.max(h) > 8192 || (w as u64) * (h as u64) > MAX_INPUT_PIXELS {
            return Err("图片尺寸无效或超出安全解码上限".into());
        }
        let clipper = factory
            .CreateBitmapClipper()
            .map_err(|_| "创建方形裁剪器失败".to_owned())?;
        clipper
            .Initialize(
                &frame,
                &WICRect {
                    X: ((w - crop_side) / 2) as i32,
                    Y: ((h - crop_side) / 2) as i32,
                    Width: crop_side as i32,
                    Height: crop_side as i32,
                },
            )
            .map_err(|_| "执行 1:1 裁剪失败".to_owned())?;
        let converter = factory
            .CreateFormatConverter()
            .map_err(|_| "创建像素格式转换器失败".to_owned())?;
        converter
            .Initialize(
                &clipper,
                &GUID_WICPixelFormat24bppBGR,
                WICBitmapDitherTypeNone,
                None,
                0.0,
                WICBitmapPaletteTypeCustom,
            )
            .map_err(|_| "转换图片像素格式失败".to_owned())?;

        let mut candidate_sides = Vec::new();
        for limit in [PLAYLIST_COVER_MAX_DIMENSION, 384, 256, 192, 128] {
            let s = crop_side.min(limit);
            if s > 0 && !candidate_sides.contains(&s) {
                candidate_sides.push(s);
            }
        }
        for side in candidate_sides {
            let scaler = factory
                .CreateBitmapScaler()
                .map_err(|_| "创建图像缩放器失败".to_owned())?;
            scaler
                .Initialize(&converter, side, side, WICBitmapInterpolationModeFant)
                .map_err(|_| "缩放封面失败".to_owned())?;
            let stride = side * 3;
            let mut bgr = vec![0u8; (stride * side) as usize];
            scaler
                .CopyPixels(std::ptr::null(), stride, &mut bgr)
                .map_err(|_| "提取封面像素失败".to_owned())?;
            let encoded = encode_bgr_to_jpeg(&factory, side, &bgr)?;
            if encoded.len() <= PLAYLIST_COVER_MAX_BYTES {
                let cover = PlaylistCoverImage {
                    mime_type: "image/jpeg".into(),
                    width: side,
                    height: side,
                    data_base64: encode_base64(&encoded),
                };
                validate_cover_struct(&cover)?;
                return Ok(cover);
            }
        }
        Err("封面压缩后仍超过 128 KiB 限制，请换用更简洁的图片".into())
    }
}

pub fn process_local_cover_file(path: &Path) -> Result<PlaylistCoverImage, String> {
    let meta = fs::metadata(path).map_err(|_| "无法读取所选图片文件".to_owned())?;
    if !meta.is_file() {
        return Err("所选路径不是有效图片文件".into());
    }
    if meta.len() as usize > MAX_INPUT_IMAGE_BYTES {
        return Err("所选图片文件超过 16 MiB 上限".into());
    }
    let bytes = fs::read(path).map_err(|_| "读取图片文件失败".to_owned())?;
    process_local_cover_bytes(&bytes)
}

pub(crate) fn decode_cover_pixels(cover: &PlaylistCoverImage) -> Option<crate::covers::Pixels> {
    let bytes = decode_base64_strict(&cover.data_base64).ok()?;
    let _com = ComScope::enter();
    let factory: IWICImagingFactory =
        unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER) }.ok()?;
    crate::covers::decode(&factory, &bytes)
}
