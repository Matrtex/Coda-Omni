// 平台账号凭据持久化存储与轻量无外部图像库 QR 二维码 PNG/SVG 生成器。

use super::session_scope::{Scope, SessionScopes};
use crate::domain::models::now_ms;
use base64::{engine::general_purpose::STANDARD as B64_STD, Engine};
use flate2::write::ZlibEncoder;
use flate2::Compression;
use qrcode::{Color, QrCode};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::RwLock;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedAuthSession {
    pub credentials: HashMap<String, String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub profile: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub membership: Option<Value>,
    pub updated_at: i64,
    // 仅为显式网页授权记录所属插件和授权原点，不保存带参数的页面地址。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) web_binding: Option<(String, String)>,
    // 插件更新后可能拒绝旧会话，只暂停本进程的授权，不覆盖磁盘记录。
    #[serde(skip)]
    restore_failed: bool,
    // 标记本进程周期内已尝试补全一次缺失头像的资料，避免无头像平台每次刷新反复联网重查。
    #[serde(skip)]
    pub(crate) profile_checked: bool,
}

pub struct AuthSessionStore {
    file_path: PathBuf,
    sessions: RwLock<HashMap<String, SavedAuthSession>>,
    scopes: SessionScopes,
    persist_lock: std::sync::Mutex<()>,
}

impl AuthSessionStore {
    pub fn new(data_dir: &Path) -> Self {
        let file_path = data_dir.join("auth-sessions.json");
        let sessions: HashMap<String, SavedAuthSession> = fs::read_to_string(&file_path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        Self {
            file_path,
            sessions: RwLock::new(sessions),
            scopes: SessionScopes::default(),
            persist_lock: std::sync::Mutex::default(),
        }
    }

    pub(crate) fn scope(&self, source_id: &str) -> Scope {
        self.scopes.snapshot(source_id)
    }

    pub(crate) fn invalidate(&self, source_id: &str) {
        self.scopes.revoke(source_id);
    }

    fn persist(&self) {
        let _guard = self.persist_lock.lock().unwrap_or_else(|e| e.into_inner());
        if let Ok(map) = self.sessions.read() {
            if let Ok(text) = serde_json::to_string_pretty(&*map) {
                let _ = fs::write(&self.file_path, text);
            }
        }
    }

    pub fn get(&self, source_id: &str) -> Option<SavedAuthSession> {
        self.for_restore(source_id).filter(|s| !s.restore_failed)
    }

    pub(crate) fn for_restore(&self, source_id: &str) -> Option<SavedAuthSession> {
        self.sessions.read().ok()?.get(source_id).cloned()
    }

    pub(crate) fn record_restore(&self, source_id: &str, scope: &Scope, restored: bool) {
        if let Ok(mut map) = self.sessions.write() {
            if let Some(entry) = map.get_mut(source_id) {
                let failed = !restored;
                if scope.current() && entry.restore_failed != failed {
                    self.invalidate(source_id);
                    entry.restore_failed = failed;
                }
            }
        }
    }

    pub fn list_ids(&self) -> Vec<String> {
        self.sessions
            .read()
            .map(|m| m.keys().cloned().collect())
            .unwrap_or_default()
    }

    pub fn save(
        &self,
        source_id: &str,
        credentials: HashMap<String, String>,
        profile: Option<Value>,
        membership: Option<Value>,
    ) {
        self.save_bound(source_id, credentials, profile, membership, None);
    }

    pub(crate) fn save_bound(
        &self,
        source_id: &str,
        credentials: HashMap<String, String>,
        profile: Option<Value>,
        membership: Option<Value>,
        grant: Option<(&Scope, (String, String))>,
    ) -> bool {
        if let Ok(mut map) = self.sessions.write() {
            if grant.as_ref().is_some_and(|(scope, _)| !scope.current()) {
                return false;
            }
            self.invalidate(source_id);
            map.insert(
                source_id.to_string(),
                SavedAuthSession {
                    credentials,
                    profile,
                    membership,
                    updated_at: now_ms(),
                    web_binding: grant.map(|(_, binding)| binding),
                    restore_failed: false,
                    profile_checked: false,
                },
            );
        } else {
            return false;
        }
        self.persist();
        true
    }

    pub fn update_profile(
        &self,
        source_id: &str,
        profile: Option<Value>,
        membership: Option<Value>,
    ) {
        self.update_current_profile(source_id, &self.scope(source_id), profile, membership);
    }

    pub(crate) fn update_current_profile(
        &self,
        source_id: &str,
        scope: &Scope,
        profile: Option<Value>,
        membership: Option<Value>,
    ) {
        let mut changed = false;
        if let Ok(mut map) = self.sessions.write() {
            if !scope.current() {
                return;
            }
            if let Some(entry) = map.get_mut(source_id) {
                entry.profile_checked = true;
                if let Some(next_profile) = profile {
                    if entry.profile.as_ref() != Some(&next_profile) {
                        entry.profile = Some(next_profile);
                        changed = true;
                    }
                }
                if let Some(next_membership) = membership {
                    if entry.membership.as_ref() != Some(&next_membership) {
                        entry.membership = Some(next_membership);
                        changed = true;
                    }
                }
                // 资料/会员补全属于同一会话纪元，严禁覆写 updated_at 误触客户端强停当前播放流。
            }
        }
        if changed {
            self.persist();
        }
    }

    /// 标记指定会话已完成一次缺失头像的资料补全探测，避免无头像平台在后续状态刷新时反复联网重查。
    pub(crate) fn mark_profile_checked(&self, source_id: &str, scope: &Scope) {
        if let Ok(mut map) = self.sessions.write() {
            if !scope.current() {
                return;
            }
            if let Some(entry) = map.get_mut(source_id) {
                entry.profile_checked = true;
            }
        }
    }

    pub fn remove(&self, source_id: &str) {
        self.remove_many([source_id.to_owned()]);
    }

    pub(crate) fn remove_many(&self, ids: impl IntoIterator<Item = String>) {
        if let Ok(mut map) = self.sessions.write() {
            for id in ids {
                self.invalidate(&id);
                map.remove(&id);
            }
        }
        self.persist();
    }
}

fn crc32_ieee(data: &[u8]) -> u32 {
    let mut crc: u32 = 0xffff_ffff;
    for &b in data {
        crc ^= b as u32;
        for _ in 0..8 {
            if (crc & 1) != 0 {
                crc = (crc >> 1) ^ 0xedb8_8320;
            } else {
                crc >>= 1;
            }
        }
    }
    !crc
}

fn write_png_chunk(out: &mut Vec<u8>, chunk_type: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    out.extend_from_slice(chunk_type);
    out.extend_from_slice(data);
    let mut crc_input = Vec::with_capacity(4 + data.len());
    crc_input.extend_from_slice(chunk_type);
    crc_input.extend_from_slice(data);
    out.extend_from_slice(&crc32_ieee(&crc_input).to_be_bytes());
}

/// 将任意二维码文本直接编码为高清白底黑码 PNG（纯 Base64，零第三方图像依赖）。
pub fn render_qr_png_base64(content: &str) -> Option<String> {
    let code = QrCode::new(content.as_bytes()).ok()?;
    let width = code.width();
    let quiet = 4usize;
    let scale = (240 / (width + quiet * 2)).max(4);
    let img_size = (width + quiet * 2) * scale;

    let mut raw_scanlines = Vec::with_capacity(img_size * (1 + img_size));
    for py in 0..img_size {
        raw_scanlines.push(0u8); // PNG filter type 0 (None)
        let my = py / scale;
        for px in 0..img_size {
            let mx = px / scale;
            let dark = mx >= quiet
                && my >= quiet
                && mx < width + quiet
                && my < width + quiet
                && code[(mx - quiet, my - quiet)] == Color::Dark;
            raw_scanlines.push(if dark { 0x14u8 } else { 0xffu8 });
        }
    }

    let mut zlib = ZlibEncoder::new(Vec::new(), Compression::fast());
    zlib.write_all(&raw_scanlines).ok()?;
    let compressed = zlib.finish().ok()?;

    let mut png = Vec::new();
    png.extend_from_slice(&[137, 80, 78, 71, 13, 10, 26, 10]);

    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&(img_size as u32).to_be_bytes());
    ihdr.extend_from_slice(&(img_size as u32).to_be_bytes());
    ihdr.push(8); // bit depth
    ihdr.push(0); // color type 0: grayscale
    ihdr.push(0); // compression
    ihdr.push(0); // filter
    ihdr.push(0); // interlace
    write_png_chunk(&mut png, b"IHDR", &ihdr);
    write_png_chunk(&mut png, b"IDAT", &compressed);
    write_png_chunk(&mut png, b"IEND", &[]);

    Some(B64_STD.encode(png))
}

/// 生成矢量二维码 SVG 字符串（供 Web 与高分屏直接渲染）。
pub fn render_qr_svg(content: &str) -> Option<String> {
    let code = QrCode::new(content.as_bytes()).ok()?;
    let width = code.width();
    let quiet = 4usize;
    let total = width + quiet * 2;
    let mut path = String::new();
    for y in 0..width {
        for x in 0..width {
            if code[(x, y)] == Color::Dark {
                path.push_str(&format!("M{},{}h1v1h-1z", x + quiet, y + quiet));
            }
        }
    }
    Some(format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {total} {total}\" shape-rendering=\"crispEdges\"><rect width=\"{total}\" height=\"{total}\" fill=\"#ffffff\"/><path d=\"{path}\" fill=\"#14151a\"/></svg>"
    ))
}
