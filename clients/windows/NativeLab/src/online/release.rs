// 正式通道应用版本自动限频检查与用户确认更新：只接受官方完整包，确认后才下载校验并静默重启。
use super::{engine::Group, Online, Result};
use crate::product::{BRIDGE_DATA, LAB, VERSION};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io::Read,
    os::windows::fs::{MetadataExt, OpenOptionsExt},
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

pub(super) const APP_STARTUP_CHECK_DELAY: Duration = Duration::from_secs(4);
pub(super) const APP_CHECK_INTERVAL: Duration = Duration::from_secs(6 * 3600);
pub(super) const APP_RETRY_INTERVAL: Duration = Duration::from_secs(30 * 60);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum InFlight {
    AutoCheck,
    ManualCheck,
    Downloading,
}

#[derive(Default)]
pub struct Release {
    pub busy: bool,
    pub refresh_busy: bool,
    pub message: String,
    pub notes: String,
    offer: Option<Offer>,
    pub exit: bool,
    in_flight: Option<InFlight>,
    manual_requested: bool,
    next_check: Option<Instant>,
    prompted_version: Option<String>,
    pending_prompt: bool,
    notice: Option<String>,
}

#[derive(Clone, Debug)]
struct Offer {
    version: String,
    url: String,
    name: String,
    sha: String,
    size: u64,
}

const BAD: &str = "更新包与发行清单不一致，请重新检查更新";
const FAILED: &str = "无法验证或启动安装器，当前版本仍可使用";
const NO_MANIFEST: &str = "当前安装目录缺少安装清单，请使用官方完整安装包修复重装";
const CHECK: &str = "检查更新失败，请稍后重试";
const ORIGIN: &str = "https://github.com/Matrtex/Coda-Omni/releases/download";

fn version(raw: &str) -> Option<[u16; 3]> {
    let mut parts = raw.split('.');
    let mut result = [0; 3];
    for n in &mut result {
        let part = parts.next()?;
        *n = part.parse().ok()?;
        if part != n.to_string() {
            return None;
        }
    }
    parts.next().is_none().then_some(result)
}

fn check_url(current: &str) -> String {
    format!("/api/update/check?platform=windows&currentVersion={current}")
}

fn digest(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

fn extract_notes(data: &Value) -> String {
    data["releaseNotes"]
        .as_str()
        .unwrap_or("")
        .lines()
        .map(|line| line.trim().trim_start_matches(['-', ' ']))
        .find(|s| !s.is_empty() && !s.starts_with('#'))
        .unwrap_or("")
        .replace("**", "")
        .chars()
        .take(180)
        .collect()
}

impl Offer {
    fn parse(data: &Value, current: &str) -> Result<Option<Self>> {
        if data["ok"] != true || data["currentVersion"] != current {
            return Err(CHECK);
        }
        if data["status"] == "offline" {
            return Err("暂时无法连接更新服务，请检查网络后重试");
        }
        let latest = data["latestVersion"].as_str().ok_or(CHECK)?;
        let newer = version(latest).ok_or(CHECK)? > version(current).ok_or(CHECK)?;
        if !newer {
            return Ok(None);
        }
        let name = data["assetName"].as_str().ok_or(BAD)?;
        let sha = data["assetSha256"].as_str().ok_or(BAD)?;
        let size = data["assetSize"].as_u64().ok_or(BAD)?;
        let expected_name = format!("Coda-Omni-{latest}-Windows-x64-Full-Setup.exe");
        let url = format!("{ORIGIN}/v{latest}/{name}");
        if data["hasUpdate"] != true
            || name != expected_name
            || data["assetUrl"] != url
            || !digest(sha)
            || !(1..=512 * 1024 * 1024).contains(&size)
        {
            return Err(BAD);
        }
        Ok(Some(Self {
            version: latest.into(),
            url,
            name: name.into(),
            sha: sha.to_ascii_lowercase(),
            size,
        }))
    }

    fn verified(&self, dir: &Path, status: &Value) -> Result<(File, PathBuf)> {
        let path = dir.join(&self.name);
        if status["assetName"] != self.name
            || status["version"] != self.version
            || status["state"] != "ready"
            || status["sha256"] != self.sha
            || status["filePath"].as_str().map(Path::new) != Some(&path)
            || status["downloadedBytes"] != self.size
        {
            crate::diag_log::log_warn("update", "verified rejected: status metadata mismatch");
            return Err(BAD);
        }
        for target in [dir, path.as_path()] {
            let meta = fs::symlink_metadata(target).map_err(|e| {
                crate::diag_log::log_warn(
                    "update",
                    &format!("verified metadata failed: os={:?}", e.raw_os_error()),
                );
                FAILED
            })?;
            if meta.file_attributes() & 0x400 != 0 {
                crate::diag_log::log_warn("update", "verified rejected: reparse point detected");
                return Err(FAILED);
            }
        }
        // 在校验至创建进程期间禁止替换、删除或写入下载文件。
        let mut file = File::options()
            .read(true)
            .share_mode(1)
            .open(&path)
            .map_err(|e| {
                crate::diag_log::log_warn(
                    "update",
                    &format!("verified open failed: os={:?}", e.raw_os_error()),
                );
                FAILED
            })?;
        let actual_len = file
            .metadata()
            .map_err(|e| {
                crate::diag_log::log_warn(
                    "update",
                    &format!("verified stat failed: os={:?}", e.raw_os_error()),
                );
                FAILED
            })?
            .len();
        if actual_len != self.size {
            crate::diag_log::log_warn("update", "verified rejected: downloaded file size mismatch");
            return Err(BAD);
        }
        let mut hash = Sha256::new();
        let mut buf = [0; 65536];
        loop {
            let n = file.read(&mut buf).map_err(|e| {
                crate::diag_log::log_warn(
                    "update",
                    &format!("verified read failed: os={:?}", e.raw_os_error()),
                );
                FAILED
            })?;
            if n == 0 {
                break;
            }
            hash.update(&buf[..n]);
        }
        let actual = hash
            .finalize()
            .iter()
            .map(|n| format!("{n:02x}"))
            .collect::<String>();
        if self.sha != actual {
            crate::diag_log::log_warn("update", "verified rejected: downloaded sha256 mismatch");
            return Err(BAD);
        }
        Ok((file, path))
    }
}

fn install(task: &super::engine::Task, package: &Offer, dir: &Path) -> Result<()> {
    let payload = json!({"url":package.url,"assetName":package.name,"version":package.version});
    if task.http.post("/api/update/download", &payload)?["ok"] != true {
        return Err("下载失败，请重新检查更新");
    }
    let start = Instant::now();
    let mut previous = u64::MAX;
    while task.active() && start.elapsed() < Duration::from_secs(320) {
        std::thread::sleep(Duration::from_millis(350));
        let status = task.http.get("/api/update/status")?;
        if status["assetName"] != package.name || status["version"] != package.version {
            return Err(BAD);
        }
        if status["state"] == "downloading" {
            let percent = status["downloadedBytes"]
                .as_u64()
                .unwrap_or(0)
                .min(package.size)
                * 100
                / package.size;
            if percent != previous {
                previous = percent;
                task.deliver(move |o| o.release.message = format!("正在下载更新  {percent}%"))?;
            }
            continue;
        }
        if status["state"] != "ready" {
            return Err("下载中断，请重新检查更新");
        }
        let (_guard, path) = package.verified(dir, &status)?;
        let exe = std::env::current_exe().map_err(|e| {
            crate::diag_log::log_warn(
                "update",
                &format!("install current_exe failed: os={:?}", e.raw_os_error()),
            );
            FAILED
        })?;
        let folder = exe.parent().ok_or_else(|| {
            crate::diag_log::log_warn("update", "install aborted: executable has no parent dir");
            FAILED
        })?;
        if !task.active() {
            crate::diag_log::log_warn("update", "install aborted: update task cancelled");
            return Err(FAILED);
        }
        check_install_manifest(folder)?;
        let mut arg = std::ffi::OsString::from("/DIR=");
        arg.push(folder);
        std::process::Command::new(path)
            .arg("/SILENT")
            .arg("/RESTART")
            .arg(arg)
            .spawn()
            .map_err(|e| {
                crate::diag_log::log_warn(
                    "update",
                    &format!("install spawn failed: os={:?}", e.raw_os_error()),
                );
                FAILED
            })?;
        return Ok(());
    }
    Err("下载超时，请重新检查更新")
}

pub(super) fn check_install_manifest(folder: &Path) -> Result<()> {
    let manifest_path = folder.join("coda-manifest.json");
    match fs::symlink_metadata(&manifest_path) {
        Ok(meta) if meta.file_attributes() & 0x400 == 0 && meta.file_type().is_file() => Ok(()),
        Ok(meta) => {
            let kind = if meta.file_attributes() & 0x400 != 0 {
                "reparse_point"
            } else if meta.is_dir() {
                "directory"
            } else {
                "non_regular_file"
            };
            crate::diag_log::log_warn("update", &format!("install blocked: manifest kind={kind}"));
            Err(FAILED)
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            crate::diag_log::log_warn("update", "install blocked: missing coda-manifest.json");
            Err(NO_MANIFEST)
        }
        Err(e) => {
            let tag = if e.kind() == std::io::ErrorKind::PermissionDenied {
                "permission_denied"
            } else {
                "metadata_error"
            };
            crate::diag_log::log_warn(
                "update",
                &format!("install blocked: manifest {tag} os={:?}", e.raw_os_error()),
            );
            Err(FAILED)
        }
    }
}

impl Release {
    pub fn action(&self) -> &'static str {
        if self.busy {
            "处理中…"
        } else if self.offer.is_some() {
            "更新并重启"
        } else {
            "检查更新"
        }
    }

    pub fn has_offer(&self) -> bool {
        self.offer.is_some()
    }

    pub fn prompt_summary(&self) -> String {
        match &self.offer {
            Some(p) => format!(
                "Coda-Omni v{} 已发布（完整安装包 {:.2} MB）",
                p.version,
                p.size as f64 / 1e6
            ),
            None => "发现新版本，确认后将下载并校验完整安装包".into(),
        }
    }

    pub(super) fn schedule_startup_check(&mut self) {
        if !LAB && self.next_check.is_none() {
            self.next_check = Some(Instant::now() + APP_STARTUP_CHECK_DELAY);
        }
    }

    /// Bridge 断开重连时保留本次会话已提示版本，避免重启网关后重复弹窗。
    pub(super) fn after_disconnect(&mut self) -> Self {
        Self {
            prompted_version: self.prompted_version.take(),
            ..Default::default()
        }
    }

    pub fn take_notice(&mut self) -> Option<String> {
        self.notice.take()
    }

    pub fn take_prompt(&mut self) -> bool {
        if !self.pending_prompt {
            return false;
        }
        let Some(ver) = self.offer.as_ref().map(|o| o.version.clone()) else {
            self.pending_prompt = false;
            return false;
        };
        self.pending_prompt = false;
        if self.prompted_version.as_deref() == Some(ver.as_str()) {
            return false;
        }
        self.prompted_version = Some(ver);
        true
    }

    fn finish_check(&mut self, result: Result<Option<Offer>>, notes: String) {
        let was_manual = self.in_flight == Some(InFlight::ManualCheck) || self.manual_requested;
        self.in_flight = None;
        self.manual_requested = false;
        self.busy = false;
        match result {
            Ok(Some(offer)) => {
                self.next_check = Some(Instant::now() + APP_CHECK_INTERVAL);
                self.message = format!(
                    "发现 v{}，下载大小 {:.2} MB",
                    offer.version,
                    offer.size as f64 / 1e6
                );
                self.notes = notes;
                let already_prompted =
                    self.prompted_version.as_deref() == Some(offer.version.as_str());
                if was_manual {
                    self.prompted_version = Some(offer.version.clone());
                    self.pending_prompt = false;
                } else if !already_prompted {
                    self.pending_prompt = true;
                }
                self.offer = Some(offer);
            }
            Ok(None) => {
                self.next_check = Some(Instant::now() + APP_CHECK_INTERVAL);
                let had_offer = self.offer.take().is_some();
                self.notes.clear();
                self.pending_prompt = false;
                if was_manual {
                    self.message = format!("当前已是最新版本 v{VERSION}");
                } else if had_offer {
                    self.message.clear();
                }
            }
            Err(msg) => {
                self.next_check = Some(Instant::now() + APP_RETRY_INTERVAL);
                if msg == BAD {
                    // 远端标签仍在但有效官方 Full 已撤包/缺摘要时清除过期角标，区别于暂时离线。
                    let had_offer = self.offer.take().is_some();
                    self.notes.clear();
                    self.pending_prompt = false;
                    if !was_manual && had_offer {
                        self.message.clear();
                    }
                }
                if was_manual {
                    self.message = msg.into();
                }
            }
        }
    }

    fn finish_download(&mut self, result: Result<()>, backup: Offer) {
        self.in_flight = None;
        self.manual_requested = false;
        self.busy = false;
        self.pending_prompt = false;
        match result {
            Ok(()) => {
                self.exit = true;
                self.message = "校验通过，正在重启…".into();
                self.notice = Some("校验通过，正在重启…".into());
            }
            Err(msg) => {
                self.next_check = Some(Instant::now() + APP_RETRY_INTERVAL);
                // 校验/清单不匹配时退回「检查更新」重查；网络中断或启动失败则保留更新入口便于直接重试。
                if msg != BAD {
                    self.offer = Some(backup);
                }
                self.message = msg.into();
                self.notice = Some(msg.into());
            }
        }
    }
}

impl Online {
    pub fn take_app_update_prompt(&mut self) -> bool {
        self.release.take_prompt()
    }

    pub fn take_release_notice(&mut self) -> Option<String> {
        self.release.take_notice()
    }

    /// 正式通道（LAB=false）在 Bridge 就绪后按周期异步静默检查应用版本，独立于插件刷新，离线零打扰。
    pub fn check_app_update_if_due(&mut self, visible: bool) -> bool {
        self.check_app_update_if_due_at(visible, Instant::now(), LAB)
    }

    pub(super) fn check_app_update_if_due_at(
        &mut self,
        visible: bool,
        now: Instant,
        lab: bool,
    ) -> bool {
        if lab
            || !visible
            || !self.ready
            || self.release.in_flight.is_some()
            || self.release.exit
        {
            return false;
        }
        let Some(next) = self.release.next_check else {
            return false;
        };
        if now < next {
            return false;
        }
        self.release.in_flight = Some(InFlight::AutoCheck);
        self.release.manual_requested = false;
        self.release.next_check = Some(now + APP_RETRY_INTERVAL);
        let launched = self.submit_app_version_check();
        if !launched {
            self.release.in_flight = None;
        }
        launched
    }

    fn submit_app_version_check(&mut self) -> bool {
        self.submit(Group::Update, move |task| {
            let outcome = match task.http.get(&check_url(VERSION)) {
                Ok(data) => {
                    let notes = extract_notes(&data);
                    (Offer::parse(&data, VERSION), notes)
                }
                Err(_) => (Err("暂时无法连接更新服务，请检查网络后重试"), String::new()),
            };
            task.deliver(move |o| o.release.finish_check(outcome.0, outcome.1))
        })
    }

    fn hot_refresh_plugins(&mut self) {
        if self.release.refresh_busy {
            return;
        }
        self.release.refresh_busy = true;
        let launched = self.submit(Group::Mutation, move |task| {
            let ok = task
                .http
                .post("/api/update/hot-refresh", &json!({}))
                .is_ok_and(|res| res["ok"] == true);
            task.deliver(move |o| {
                o.release.refresh_busy = false;
                if ok {
                    o.sync_plugins();
                    o.release.notice = Some("已刷新本机插件与配置".into());
                } else {
                    o.release.notice = Some("插件刷新失败".into());
                }
            })
        });
        if !launched {
            self.release.refresh_busy = false;
            self.release.notice = Some("插件服务尚未就绪，请稍后重试".into());
        }
    }

    pub fn update_desktop(&mut self, refresh: bool) {
        if refresh {
            self.hot_refresh_plugins();
            return;
        }
        if LAB {
            self.release.message = "测试通道不会安装正式版更新".into();
            return;
        }
        if self.release.exit {
            return;
        }
        // 若后台自动检查正在进行，转为前台回报而不重复并发请求。
        if self.release.in_flight == Some(InFlight::AutoCheck) {
            self.release.manual_requested = true;
            self.release.busy = true;
            self.release.message = "正在检查新版本…".into();
            return;
        }
        if self.release.in_flight.is_some() {
            return;
        }
        let Some(package) = self.release.offer.take() else {
            self.release.in_flight = Some(InFlight::ManualCheck);
            self.release.manual_requested = true;
            self.release.busy = true;
            self.release.message = "正在检查新版本…".into();
            self.release.next_check = Some(Instant::now() + APP_RETRY_INTERVAL);
            if !self.submit_app_version_check() {
                self.release.in_flight = None;
                self.release.manual_requested = false;
                self.release.busy = false;
                self.release.message = "插件服务尚未就绪，请稍后重试".into();
            }
            return;
        };
        let version = package.version.clone();
        self.release.in_flight = Some(InFlight::Downloading);
        self.release.busy = true;
        self.release.pending_prompt = false;
        self.release.message = "正在下载更新…".into();
        self.release.notice = Some(format!("正在下载 v{version} 完整安装包…"));
        let dir = self.root.join(BRIDGE_DATA).join("updates");
        let backup = package.clone();
        let retry_offer = package.clone();
        let launched = self.submit(Group::Update, move |task| {
            let result = install(task, &package, &dir);
            task.deliver(move |o| o.release.finish_download(result, retry_offer))
        });
        if !launched {
            self.release.in_flight = None;
            self.release.busy = false;
            self.release.offer = Some(backup);
            self.release.next_check = Some(Instant::now() + APP_RETRY_INTERVAL);
            self.release.message = "插件服务尚未就绪，请稍后重试".into();
            self.release.notice = Some("插件服务尚未就绪，请稍后重试".into());
        }
    }
}

#[cfg(test)]
#[path = "release_tests.rs"]
mod tests;
