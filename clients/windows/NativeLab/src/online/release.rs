// 正式通道更新由用户触发，只执行与版本、发行清单、路径和文件摘要完全一致的安装器。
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

#[derive(Default)]
pub struct Release {
    pub busy: bool,
    pub message: String,
    pub notes: String,
    offer: Option<Offer>,
    pub exit: bool,
}

#[derive(Clone)]
struct Offer {
    version: String,
    url: String,
    name: String,
    sha: String,
    size: u64,
}

const BAD: &str = "更新包与发行清单不一致，请重新检查更新";
const FAILED: &str = "无法验证或启动安装器，当前版本仍可使用";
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

fn digest(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

impl Offer {
    fn full_for(&self, delta: &Self) -> bool {
        delta.name.ends_with(".codadelta")
            && self.name.ends_with("-Full-Setup.exe")
            && self.version == delta.version
    }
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
        let prefix = format!("Coda-Omni-{latest}-Windows-x64-");
        let suffix = name.strip_prefix(&prefix).ok_or(BAD)?;
        let delta = suffix
            .strip_prefix("from-")
            .and_then(|s| s.strip_suffix(".codadelta"))
            .is_some_and(digest);
        let url = format!("{ORIGIN}/v{latest}/{name}");
        if data["hasUpdate"] != true
            || (suffix != "Full-Setup.exe" && !delta)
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
        let path = dir.join(&self.name).with_extension("exe");
        if status["assetName"] != self.name
            || status["version"] != self.version
            || status["state"] != "ready"
            || status["sha256"] != self.sha
            || status["filePath"].as_str().map(Path::new) != Some(&path)
            || status["downloadedBytes"] != self.size
        {
            return Err(BAD);
        }
        for target in [dir, path.as_path()] {
            if fs::symlink_metadata(target)
                .map_err(|_| FAILED)?
                .file_attributes()
                & 0x400
                != 0
            {
                return Err(FAILED);
            }
        }
        // 在校验至创建进程期间禁止替换、删除或写入下载文件。
        let mut file = File::options()
            .read(true)
            .share_mode(1)
            .open(&path)
            .map_err(|_| FAILED)?;
        if file.metadata().map_err(|_| FAILED)?.len() != self.size {
            return Err(BAD);
        }
        let mut hash = Sha256::new();
        let mut buf = [0; 65536];
        loop {
            let n = file.read(&mut buf).map_err(|_| FAILED)?;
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
            return Err(BAD);
        }
        Ok((file, path))
    }
}

fn install(task: &super::engine::Task, package: &Offer, dir: &Path) -> Result<Release> {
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
        let exe = std::env::current_exe().map_err(|_| FAILED)?;
        let folder = exe.parent().ok_or(FAILED)?;
        if !task.active() || !folder.join("coda-manifest.json").is_file() {
            return Err(FAILED);
        }
        let mut arg = std::ffi::OsString::from("/DIR=");
        arg.push(folder);
        std::process::Command::new(path)
            .arg("/SILENT")
            .arg("/RESTART")
            .arg(arg)
            .spawn()
            .map_err(|_| FAILED)?;
        return Ok(Release {
            exit: true,
            message: "校验通过，正在重启…".into(),
            ..Default::default()
        });
    }
    Err("下载超时，请重新检查更新")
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
}

impl Online {
    pub fn update_desktop(&mut self, refresh: bool) {
        if self.release.busy {
            return;
        }
        if LAB && !refresh {
            self.release.message = "测试通道不会安装正式版更新".into();
            return;
        }
        let offer = if refresh {
            None
        } else {
            self.release.offer.take()
        };
        self.release.busy = true;
        self.release.message = if refresh {
            "正在刷新插件…"
        } else if offer.is_some() {
            "正在下载更新…"
        } else {
            "正在检查新版本…"
        }
        .into();
        let dir = self.root.join(BRIDGE_DATA).join("updates");
        let launched = self.submit(Group::Update, move |task| {
            let process = || -> Result<Release> {
                if refresh {
                    let result = task.http.post("/api/update/hot-refresh", &json!({}))?;
                    if result["ok"] != true {
                        return Err("插件刷新失败");
                    }
                    return Ok(Release {
                        message: "已刷新本机插件与配置".into(),
                        ..Default::default()
                    });
                }
                let Some(package) = offer else {
                    let data = task.http.get(&format!(
                        "/api/update/check?platform=windows&currentVersion={VERSION}&delta=true"
                    ))?;
                    let mut ready = Release {
                        offer: Offer::parse(&data, VERSION)?,
                        ..Default::default()
                    };
                    ready.message = match &ready.offer {
                        Some(p) => format!(
                            "发现 v{}，下载大小 {:.2} MB",
                            p.version,
                            p.size as f64 / 1e6
                        ),
                        None => format!("当前已是最新版本 v{VERSION}"),
                    };
                    if ready.offer.is_some() {
                        ready.notes = data["releaseNotes"]
                            .as_str()
                            .unwrap_or("")
                            .lines()
                            .map(|line| line.trim().trim_start_matches(['-', ' ']))
                            .find(|s| !s.is_empty() && !s.starts_with('#'))
                            .unwrap_or("")
                            .replace("**", "")
                            .chars()
                            .take(180)
                            .collect();
                    }
                    return Ok(ready);
                };
                let attempt = |package: &Offer| install(task, package, &dir);
                let original = attempt(&package);
                if original.is_ok() || !task.active() || !package.name.ends_with(".codadelta") {
                    return original;
                }
                let data = task.http.get(&format!(
                    "/api/update/check?platform=windows&currentVersion={VERSION}&delta=false"
                ))?;
                let full = Offer::parse(&data, VERSION)?.ok_or(BAD)?;
                if !full.full_for(&package) {
                    return Err(BAD);
                }
                task.deliver(|o| {
                    o.release.message = "增量更新未完成，正在下载同版本完整安装包…".into()
                })?;
                attempt(&full)
            };
            let result = process();
            task.deliver(move |o| {
                if refresh && result.is_ok() {
                    o.sync_plugins();
                }
                o.release = result.unwrap_or_else(|message| Release {
                    message: message.into(),
                    ..Default::default()
                });
            })
        });
        if !launched {
            self.release = Release {
                message: "插件服务尚未就绪，请稍后重试".into(),
                ..Default::default()
            };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn candidate(suffix: &str) -> Value {
        let name = format!("Coda-Omni-1.2.4-Windows-x64-{suffix}");
        json!({"ok":true,"hasUpdate":true,"currentVersion":"1.2.3","latestVersion":"1.2.4",
            "assetName":name,"assetSize":3,"assetUrl":format!("{ORIGIN}/v1.2.4/{name}"),
            "assetSha256":"ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"})
    }
    #[test]
    fn fallback_is_same_release_full_only() {
        let delta = Offer::parse(
            &candidate(&format!("from-{}.codadelta", "d".repeat(64))),
            "1.2.3",
        )
        .unwrap()
        .unwrap();
        let mut full = Offer::parse(&candidate("Full-Setup.exe"), "1.2.3")
            .unwrap()
            .unwrap();
        assert!(full.full_for(&delta));
        assert!(!delta.full_for(&delta));
        full.version = "1.2.5".into();
        assert!(!full.full_for(&delta));
    }
    #[test]
    fn offline_does_not_claim_up_to_date() {
        let mut result =
            json!({"ok":true,"currentVersion":"1.2.3","latestVersion":"1.2.3","status":"offline"});
        assert!(Offer::parse(&result, "1.2.3").is_err());
        result["status"] = json!("up_to_date");
        assert!(Offer::parse(&result, "1.2.3").unwrap().is_none());
    }
    #[test]
    fn rejects_wrong_version_path_digest_or_project() {
        for suffix in [
            "Full-Setup.exe",
            &format!("from-{}.codadelta", "d".repeat(64)),
        ] {
            let data = candidate(suffix);
            assert!(Offer::parse(&data, "1.2.3").unwrap().is_some());
            for key in [
                "assetUrl",
                "assetName",
                "currentVersion",
                "latestVersion",
                "assetSha256",
            ] {
                let mut bad = data.clone();
                bad[key] = json!("../other.exe");
                assert!(Offer::parse(&bad, "1.2.3").is_err());
            }
        }
        assert!(Offer::parse(&candidate("from-1.codadelta"), "1.2.3").is_err());
    }
    #[test]
    fn verifies_download_before_handoff_and_blocks_replacement() {
        for suffix in [
            "Full-Setup.exe",
            &format!("from-{}.codadelta", "a".repeat(64)),
        ] {
            let offer = Offer::parse(&candidate(suffix), "1.2.3").unwrap().unwrap();
            let dir = std::env::temp_dir().join(format!("coda-update-{}", std::process::id()));
            fs::create_dir(&dir).unwrap();
            let path = dir.join(&offer.name).with_extension("exe");
            fs::write(&path, b"abc").unwrap();
            let mut status = json!({"assetName":offer.name,"state":"ready","version":offer.version,"sha256":offer.sha,"filePath":path,"downloadedBytes":3});
            let guard = offer.verified(&dir, &status).unwrap();
            assert!(fs::write(&path, b"xyz").is_err());
            drop(guard);
            status["filePath"] = json!(dir.join("unrelated.exe"));
            assert!(offer.verified(&dir, &status).is_err());
            status["filePath"] = json!(path);
            fs::write(&path, b"xyz").unwrap();
            assert!(offer.verified(&dir, &status).is_err());
            fs::remove_file(path).unwrap();
            fs::remove_dir(dir).unwrap();
        }
    }
}
