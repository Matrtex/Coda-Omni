// 平台账号凭据持久化存储与轻量无外部图像库 QR 二维码 PNG/SVG 生成器。

use super::session_scope::{Scope, SessionScopes};
use super::{SessionOwner, UninstallCleanup};
use crate::domain::models::now_ms;
use crate::runtime::cookie_jar::{CookieDelta, PendingCookieCommit};
use base64::{engine::general_purpose::STANDARD as B64_STD, Engine};
use flate2::write::ZlibEncoder;
use flate2::Compression;
use qrcode::{Color, QrCode};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeSet, HashMap};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::RwLock;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedAuthSession {
    pub credentials: HashMap<String, String>,
    // 新登录只交还给接收该次授权的插件。旧记录仍按原有共享规则恢复。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) plugin_id: Option<String>,
    // 卸载后保留的共享会话只可交给原安装实例，不能随来源 ID 转移。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) owners: Option<Vec<SessionOwner>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub profile: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub membership: Option<Value>,
    pub updated_at: i64,
    // 仅为显式网页授权记录所属插件和授权原点，不保存带参数的页面地址。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) web_binding: Option<(String, String)>,
    // 与主会话同次原子落盘的待重放宿主 Cookie 差异，确保 Cookie 文件更新失败后重启仍一致。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) pending_cookies: Option<PendingCookieCommit>,
    // 插件更新后可能拒绝旧会话，只暂停本进程的授权，不覆盖磁盘记录。
    #[serde(skip)]
    restore_failed: bool,
    // 分别标记本进程周期内资料与会员接口已完成一次成功探测，避免单侧失败误封重试或空资料反复联网。
    #[serde(skip)]
    pub(crate) profile_checked: bool,
    #[serde(skip)]
    pub(crate) membership_checked: bool,
}

pub(crate) enum RestoreOutcome {
    Suspended,
    Restored,
    Confirmed { profile: Option<Value>, membership: Option<Value> },
}

pub struct AuthSessionStore {
    file_path: PathBuf,
    sessions: RwLock<HashMap<String, SavedAuthSession>>,
    scopes: SessionScopes,
    persist_lock: std::sync::Mutex<bool>,
    next_cookie_seq: AtomicU64,
}

impl AuthSessionStore {
    pub fn new(data_dir: &Path) -> Self {
        let file_path = data_dir.join("auth-sessions.json");
        let loaded = Self::read_sessions(&file_path);
        let failed = loaded.is_err();
        let sessions = loaded.unwrap_or_default();
        let max_seq = sessions
            .values()
            .filter_map(|s| s.pending_cookies.as_ref().map(|p| p.seq))
            .max()
            .unwrap_or(0);
        Self {
            file_path,
            sessions: RwLock::new(sessions),
            scopes: SessionScopes::default(),
            persist_lock: std::sync::Mutex::new(failed),
            next_cookie_seq: AtomicU64::new(max_seq + 1),
        }
    }

    pub(crate) fn pending_cookies_for_plugin(&self, plugin_id: &str) -> Vec<PendingCookieCommit> {
        let mut out: Vec<PendingCookieCommit> = self
            .sessions
            .read()
            .map(|map| {
                map.values()
                    .filter_map(|s| s.pending_cookies.as_ref())
                    .filter(|p| p.plugin_id == plugin_id && !p.delta.is_empty())
                    .cloned()
                    .collect()
            })
            .unwrap_or_default();
        out.sort_by_key(|p| p.seq);
        out
    }

    pub(crate) fn clear_pending_cookies_up_to(&self, plugin_id: &str, max_seq: u64) {
        if max_seq == 0 {
            return;
        }
        let Ok(unreadable) = self.persist_lock.lock() else { return };
        if *unreadable {
            return;
        }
        let Ok(mut map) = self.sessions.write() else { return };
        let mut next = map.clone();
        let mut changed = false;
        for session in next.values_mut() {
            if session
                .pending_cookies
                .as_ref()
                .is_some_and(|p| p.plugin_id == plugin_id && p.seq <= max_seq)
            {
                session.pending_cookies = None;
                changed = true;
            }
        }
        if changed && Self::write_atomic(&self.file_path, &next).is_ok() {
            *map = next;
        }
    }

    pub(crate) fn scope(&self, source_id: &str) -> Scope {
        self.scopes.snapshot(source_id)
    }

    pub(crate) fn invalidate(&self, source_id: &str) {
        self.scopes.revoke(source_id);
    }

    fn read_logouts(path: &Path) -> Result<BTreeSet<String>, String> {
        match fs::read(path.with_file_name("auth-pending-logouts.json")) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(BTreeSet::new()),
            Err(e) => Err(format!("读取退出记录失败: {e}")),
            Ok(bytes) => {
                serde_json::from_slice(&bytes).map_err(|e| format!("解析退出记录失败: {e}"))
            }
        }
    }

    fn read_sessions(path: &Path) -> Result<HashMap<String, SavedAuthSession>, String> {
        Self::read_filtered(path, &Self::read_logouts(path)?)
    }

    fn read_filtered(
        path: &Path,
        pending: &BTreeSet<String>,
    ) -> Result<HashMap<String, SavedAuthSession>, String> {
        let mut map: HashMap<String, SavedAuthSession> = match fs::read(path) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => HashMap::new(),
            Err(e) => return Err(format!("读取会话失败: {e}")),
            Ok(bytes) => {
                serde_json::from_slice(&bytes).map_err(|e| format!("解析会话失败: {e}"))?
            }
        };
        map.retain(|id, _| !pending.contains(id));
        Ok(map)
    }

    fn write_atomic(path: &Path, data: &impl Serialize) -> std::io::Result<()> {
        let tmp = path.with_extension(format!("{}.tmp", uuid::Uuid::new_v4()));
        let result = (|| {
            let mut file = fs::File::create_new(&tmp)?;
            serde_json::to_writer_pretty(&mut file, data)?;
            file.sync_all()?;
            drop(file);
            fs::rename(&tmp, path)
        })();
        if result.is_err() {
            let _ = fs::remove_file(&tmp);
        }
        result
    }

    // 仅在完整会话表已原子落盘后，才可回收退出记录。残留记录只会阻止恢复。
    fn write_sessions(&self, map: &HashMap<String, SavedAuthSession>) -> std::io::Result<()> {
        Self::write_atomic(&self.file_path, map)?;
        match fs::remove_file(self.file_path.with_file_name("auth-pending-logouts.json")) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        }
    }

    fn persist(&self) {
        let unreadable = self.persist_lock.lock().unwrap_or_else(|e| e.into_inner());
        if !*unreadable {
            if let Ok(map) = self.sessions.read() {
                let _ = self.write_sessions(&map);
            }
        }
    }

    pub(crate) fn remove_uninstalled(&self, plan: &UninstallCleanup) -> Result<(), String> {
        let mut unreadable = self.persist_lock.lock().map_err(|_| "会话存储锁失败")?;
        let mut map = self.sessions.write().map_err(|_| "会话锁失败")?;
        let disk = Self::read_sessions(&self.file_path);
        if let Ok(previous) = &disk {
            if *unreadable {
                for (id, session) in previous {
                    map.entry(id.clone()).or_insert_with(|| session.clone());
                }
            }
        }
        // 即便落盘失败也先隔离内存中的旧凭据。多次卸载只能取共享者交集。
        for id in &plan.sources {
            self.invalidate(id);
            if let Some(session) = map.get_mut(id) {
                let mut owners = plan.shared_owners.get(id).cloned().unwrap_or_default();
                if let Some(bound) = &session.owners {
                    owners.retain(|owner| bound.contains(owner));
                }
                if let Some(plugin) = &session.plugin_id {
                    owners.retain(|owner| &owner.plugin_id == plugin);
                }
                if owners.is_empty() {
                    map.remove(id);
                } else {
                    session.owners = Some(owners);
                }
            }
        }
        disk.inspect_err(|_| *unreadable = true)?;
        self.write_sessions(&map)
            .map_err(|e| format!("卸载会话删除未落盘: {e}"))?;
        *unreadable = false;
        Ok(())
    }

    pub fn get(&self, source_id: &str) -> Option<SavedAuthSession> {
        self.for_restore(source_id).filter(|s| !s.restore_failed)
    }

    // 沙盒只核对确认态和代次，无需克隆账号凭据与资料。
    pub(crate) fn confirmed_at(&self, source_id: &str, scope: &Scope) -> bool {
        self.sessions.read().is_ok_and(|sessions| {
            sessions.get(source_id).is_some_and(|entry| !entry.restore_failed) && scope.current()
        })
    }

    pub(crate) fn for_restore(&self, source_id: &str) -> Option<SavedAuthSession> {
        self.sessions.read().ok()?.get(source_id).cloned()
    }

    pub(crate) fn record_restore(&self, source_id: &str, scope: &Scope, result: RestoreOutcome) -> bool {
        let mut changed = false;
        let mut updated = false;
        if let Ok(mut map) = self.sessions.write() {
            let Some(entry) = map.get_mut(source_id) else { return false };
            if !scope.current() {
                return false;
            }
            let failed = matches!(result, RestoreOutcome::Suspended);
            if let RestoreOutcome::Confirmed { profile, membership } = result {
                // 重新核实的身份不能沿用旧会员权限，资料和权益必须来自同一次确认。
                if entry.profile != profile || entry.membership != membership {
                    entry.profile = profile;
                    entry.membership = membership;
                    entry.updated_at = now_ms();
                    changed = true;
                }
            }
            if changed || entry.restore_failed != failed {
                self.invalidate(source_id);
                entry.restore_failed = failed;
                updated = true;
            }
        }
        if changed {
            self.persist();
        }
        updated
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
    ) -> bool {
        self.save_checked(source_id, credentials, profile, membership, None, None, || true, |_| true)
            .is_ok()
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn save_checked(
        &self,
        source_id: &str,
        credentials: HashMap<String, String>,
        profile: Option<Value>,
        membership: Option<Value>,
        binding: Option<(&str, Option<String>)>,
        cookie_delta: Option<CookieDelta>,
        current: impl FnOnce() -> bool,
        on_commit: impl FnOnce(u64) -> bool,
    ) -> Result<(), &'static str> {
        const RETRY: &str = "会话保存失败，请检查存储后重试登录";
        let mut unreadable = self.persist_lock.lock().map_err(|_| RETRY)?;
        let mut map = self.sessions.write().map_err(|_| RETRY)?;
        if !current() {
            return Err("账号或插件已变更，请重试登录");
        }
        // 主表恢复后以磁盘为准。失败期间禁止资料刷新用不完整的内存表覆盖磁盘。
        *unreadable = true;
        let pending = Self::read_logouts(&self.file_path).map_err(|_| RETRY)?;
        let mut next = Self::read_filtered(&self.file_path, &pending).map_err(|_| RETRY)?;
        for (id, session) in &mut next {
            if let Some(live) = map.get(id).filter(|live| {
                live.updated_at == session.updated_at
                    && live.credentials == session.credentials
                    && live.plugin_id == session.plugin_id
                    && live.owners == session.owners
                    && live.web_binding == session.web_binding
                    && live.pending_cookies == session.pending_cookies
            }) {
                *session = live.clone();
            }
        }
        // 先将退出记录折入旧主表再回收日志。任何一步中断都不会发布尚未确认的新凭据。
        if !pending.is_empty() {
            self.write_sessions(&next).map_err(|_| RETRY)?;
        }
        let disk_max = next
            .values()
            .filter_map(|s| s.pending_cookies.as_ref().map(|p| p.seq))
            .max()
            .unwrap_or(0);
        let plugin_id = binding.as_ref().map(|(id, _)| (*id).to_string());
        let prev_pending = next
            .get(source_id)
            .and_then(|s| s.pending_cookies.as_ref())
            .filter(|p| plugin_id.as_deref() == Some(p.plugin_id.as_str()))
            .map(|p| p.delta.clone());
        let merged_delta = match (prev_pending, cookie_delta.filter(|d| !d.is_empty())) {
            (Some(prev), Some(curr)) => Some(prev.compose(&curr)),
            (Some(prev), None) => Some(prev),
            (None, Some(curr)) => Some(curr),
            (None, None) => None,
        };
        let commit_seq = if merged_delta.is_some() {
            let seq = self.next_cookie_seq.load(Ordering::Acquire).max(disk_max + 1);
            self.next_cookie_seq.store(seq + 1, Ordering::Release);
            seq
        } else {
            0
        };
        let pending_cookies = merged_delta.and_then(|delta| {
            plugin_id.clone().map(|pid| PendingCookieCommit {
                plugin_id: pid,
                seq: commit_seq,
                delta,
            })
        });
        next.insert(
            source_id.to_string(),
            SavedAuthSession {
                credentials,
                plugin_id: plugin_id.clone(),
                owners: None,
                profile,
                membership,
                updated_at: now_ms(),
                web_binding: binding
                    .and_then(|(id, site)| site.map(|origin| (id.to_owned(), origin))),
                pending_cookies,
                restore_failed: false,
                profile_checked: false,
                membership_checked: false,
            },
        );
        Self::write_atomic(&self.file_path, &next).map_err(|_| RETRY)?;
        self.invalidate(source_id);
        let flushed = on_commit(commit_seq);
        if flushed && commit_seq > 0 {
            if let Some(ref pid) = plugin_id {
                let mut cleaned = next.clone();
                let mut cleared = false;
                for session in cleaned.values_mut() {
                    if session
                        .pending_cookies
                        .as_ref()
                        .is_some_and(|p| p.plugin_id == *pid && p.seq <= commit_seq)
                    {
                        session.pending_cookies = None;
                        cleared = true;
                    }
                }
                if cleared && Self::write_atomic(&self.file_path, &cleaned).is_ok() {
                    next = cleaned;
                }
            }
        }
        *map = next;
        *unreadable = false;
        Ok(())
    }

    pub fn update_profile(
        &self,
        source_id: &str,
        profile: Option<Value>,
        membership: Option<Value>,
    ) {
        self.update_current_profile(
            source_id,
            &self.scope(source_id),
            profile,
            membership,
            true,
            true,
        );
    }

    pub(crate) fn update_current_profile(
        &self,
        source_id: &str,
        scope: &Scope,
        profile: Option<Value>,
        membership: Option<Value>,
        profile_ok: bool,
        membership_ok: bool,
    ) {
        let mut changed = false;
        if let Ok(mut map) = self.sessions.write() {
            if !scope.current() {
                return;
            }
            if let Some(entry) = map.get_mut(source_id) {
                if profile_ok {
                    entry.profile_checked = true;
                }
                if membership_ok {
                    entry.membership_checked = true;
                }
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

    pub fn remove(&self, source_id: &str) -> Result<(), String> {
        self.remove_current(source_id, None).map(|_| ())
    }

    // 撤权与退出复用同一持久化路径，在写锁内核实代次，禁止迟到的回执删除新账号。
    pub(crate) fn remove_current(&self, source_id: &str, scope: Option<&Scope>) -> Result<bool, String> {
        let mut unreadable = self.persist_lock.lock().map_err(|_| "会话存储锁失败")?;
        let mut map = self.sessions.write().map_err(|_| "会话锁失败")?;
        if scope.is_some_and(|s| !s.current() || !map.contains_key(source_id)) {
            return Ok(false);
        }
        self.invalidate(source_id);
        map.remove(source_id);
        if !*unreadable
            && Self::read_sessions(&self.file_path).is_ok()
            && self.write_sessions(&map).is_ok()
        {
            return Ok(true);
        }
        // 主表不可用时独立持久化退出意图。冷启动和卸载重试均先过滤这些账号。
        *unreadable = true;
        let mut pending = Self::read_logouts(&self.file_path)?;
        pending.insert(source_id.to_owned());
        Self::write_atomic(
            &self.file_path.with_file_name("auth-pending-logouts.json"),
            &pending,
        )
        .map(|_| true)
        .map_err(|e| format!("退出账号未能持久化，请修复存储后重试: {e}"))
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
