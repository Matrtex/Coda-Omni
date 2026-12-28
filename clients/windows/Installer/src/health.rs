// 诊断现有 HKCU 安装记录与磁盘目录状态，区分全新、残留空目录、旧版迁移、健康、需修复与需重选位置。
use crate::{
    engine::{existing_waiting, Files},
    manifest::{hash, Manifest},
    paths::{local, path_hazard, same, PathHazard, APP, MANIFEST, UNINSTALL},
    registration::{Digests, Entry},
    transaction::{is_locked, Batch},
};
use anyhow::{ensure, Result};
use std::{
    fs,
    io::ErrorKind,
    os::windows::fs::MetadataExt,
    path::{Path, PathBuf},
    time::Instant,
};
use windows::Win32::Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT;

const REQUIRED_CORE: [&str; 2] = [APP, "coda-bridge.exe"];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RepairReason {
    MissingManifest,
    MissingUninstaller,
    ManifestMismatch,
    IncompleteRegistration,
    MissingLegacyFiles,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LocationIssue {
    ReparsePoint,
    NotDirectory,
    PermissionDenied,
    SameNameDirectory,
}

impl From<PathHazard> for LocationIssue {
    fn from(hazard: PathHazard) -> Self {
        match hazard {
            PathHazard::ReparsePoint => Self::ReparsePoint,
            PathHazard::NotDirectory => Self::NotDirectory,
            PathHazard::PermissionDenied => Self::PermissionDenied,
            PathHazard::SameNameDirectory => Self::SameNameDirectory,
        }
    }
}

pub fn location_prompt(issue: LocationIssue) -> &'static str {
    match issue {
        LocationIssue::ReparsePoint => {
            "原安装路径包含符号链接或联接点（安全限制禁止写入），请重新选择安装目录。"
        }
        LocationIssue::NotDirectory => "原安装路径被普通文件占用，请重新选择安装目录。",
        LocationIssue::PermissionDenied => "原安装目录或关键文件权限不足，请重新选择安装目录。",
        LocationIssue::SameNameDirectory => {
            "原安装目录包含与程序或清单同名的子目录，请重新选择安装目录。"
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum InstallHealth {
    /// 无 HKCU 记录，执行全新安装。
    Fresh,
    /// HKCU 有残留记录但安装目录不存在、为空、路径畸形或仅含非本产品文件，切换为重新安装并允许重选位置。
    StaleRegistration,
    /// 旧版无清单安装（v0.1.0–v0.1.8），执行旧版迁移。
    Legacy,
    /// 登记摘要、磁盘清单、卸载器与全部已登记文件一致，执行常规更新/重装。
    Healthy,
    /// 安装目录非空但存在清单缺失、卸载器缺失、清单/文件校验失配或登记残缺，切换为修复/重装。
    NeedsRepair(RepairReason),
    /// 原安装目录命中重解析点、普通文件占位、权限不足或同名目录等异常，保持安全边界并允许重选安装目录。
    RelocateRequired(LocationIssue),
}

pub(crate) struct Inspection {
    pub health: InstallHealth,
    pub owned: Files,
}

enum Probe {
    Present(fs::File),
    Missing,
    Locked,
    Hazard(LocationIssue),
}

fn probe_file(batch: &mut Batch, path: &Path, until: Option<Instant>) -> Result<Probe> {
    let result = match until {
        Some(deadline) => existing_waiting(batch, path, deadline),
        None => batch.dirs.existing(path),
    };
    match result {
        Ok(Some(file)) => Ok(Probe::Present(file)),
        Ok(None) => Ok(Probe::Missing),
        Err(error) => {
            if let Some(hazard) = path_hazard(&error) {
                return Ok(Probe::Hazard(hazard.into()));
            }
            if until.is_none() && is_locked(&error) {
                return Ok(Probe::Locked);
            }
            Err(error)
        }
    }
}

fn relocate(issue: LocationIssue) -> Inspection {
    Inspection {
        health: InstallHealth::RelocateRequired(issue),
        owned: Files::new(),
    }
}

/// 诊断现有 HKCU 安装记录与磁盘目录的健康状态，区分残留记录、旧版迁移、健康安装、需修复与需重选位置。
pub(crate) fn inspect(
    batch: &mut Batch,
    current: Option<&Entry>,
    until: Option<Instant>,
) -> Result<Inspection> {
    let Some(entry) = current else {
        return Ok(Inspection {
            health: InstallHealth::Fresh,
            owned: Files::new(),
        });
    };
    if entry.digests == Digests::InvalidLocation || entry.path.as_os_str().is_empty() {
        return Ok(Inspection {
            health: InstallHealth::StaleRegistration,
            owned: Files::new(),
        });
    }
    let dir = &entry.path;
    match batch.dirs.pin(dir, false) {
        Ok(false) => {
            return Ok(Inspection {
                health: InstallHealth::StaleRegistration,
                owned: Files::new(),
            });
        }
        Ok(true) => {}
        Err(error) => {
            if let Some(hazard) = path_hazard(&error) {
                return Ok(relocate(hazard.into()));
            }
            return Err(error);
        }
    }
    match fs::read_dir(dir) {
        Ok(mut entries) => {
            if entries.next().is_none() {
                return Ok(Inspection {
                    health: InstallHealth::StaleRegistration,
                    owned: Files::new(),
                });
            }
        }
        Err(error) if error.kind() == ErrorKind::PermissionDenied => {
            return Ok(relocate(LocationIssue::PermissionDenied));
        }
        Err(error) => return Err(error.into()),
    }
    let mut has_product_files = false;
    for name in [APP, "coda-bridge.exe", UNINSTALL, MANIFEST] {
        match probe_file(batch, &dir.join(name), None)? {
            Probe::Present(_) | Probe::Locked => has_product_files = true,
            Probe::Missing => {}
            Probe::Hazard(issue) => return Ok(relocate(issue)),
        }
    }
    if !has_product_files {
        // 原登记目录仅含第三方无关文件、无任何本产品文件，按失效残留记录处理并防止覆盖第三方目录。
        return Ok(Inspection {
            health: InstallHealth::StaleRegistration,
            owned: Files::new(),
        });
    }
    match &entry.digests {
        Digests::InvalidLocation => Ok(Inspection {
            health: InstallHealth::StaleRegistration,
            owned: Files::new(),
        }),
        Digests::Legacy => {
            let mut flags = [false; 3];
            for (slot, name) in flags.iter_mut().zip([APP, UNINSTALL, MANIFEST]) {
                match probe_file(batch, &dir.join(name), None)? {
                    Probe::Present(_) | Probe::Locked => *slot = true,
                    Probe::Missing => {}
                    Probe::Hazard(issue) => return Ok(relocate(issue)),
                }
            }
            let [has_app, has_uninst, has_manifest] = flags;
            let health = if has_manifest {
                InstallHealth::NeedsRepair(RepairReason::ManifestMismatch)
            } else if has_app && has_uninst {
                InstallHealth::Legacy
            } else {
                InstallHealth::NeedsRepair(RepairReason::MissingLegacyFiles)
            };
            Ok(Inspection {
                health,
                owned: Files::new(),
            })
        }
        Digests::Incomplete => Ok(Inspection {
            health: InstallHealth::NeedsRepair(RepairReason::IncompleteRegistration),
            owned: Files::new(),
        }),
        Digests::Verified { manifest, stub } => {
            let manifest_file = match probe_file(batch, &dir.join(MANIFEST), until)? {
                Probe::Present(file) => file,
                Probe::Missing | Probe::Locked => {
                    return Ok(Inspection {
                        health: InstallHealth::NeedsRepair(RepairReason::MissingManifest),
                        owned: Files::new(),
                    });
                }
                Probe::Hazard(issue) => return Ok(relocate(issue)),
            };
            let Ok((old, actual)) = Manifest::installed(manifest_file, manifest, stub) else {
                return Ok(Inspection {
                    health: InstallHealth::NeedsRepair(RepairReason::ManifestMismatch),
                    owned: Files::new(),
                });
            };
            if old.version != entry.version {
                return Ok(Inspection {
                    health: InstallHealth::NeedsRepair(RepairReason::ManifestMismatch),
                    owned: Files::new(),
                });
            }
            let registered = old.files;
            let mut files = registered.clone();
            files.insert(MANIFEST.into(), actual);
            files.insert(UNINSTALL.into(), stub.clone());
            // 强制校验必需核心文件均已在清单中登记，避免残缺清单误判 Healthy。
            let has_required_core = REQUIRED_CORE.iter().all(|core| {
                registered
                    .keys()
                    .any(|name| name.eq_ignore_ascii_case(core))
            });
            if !has_required_core {
                return Ok(Inspection {
                    health: InstallHealth::NeedsRepair(RepairReason::ManifestMismatch),
                    owned: files,
                });
            }
            match probe_file(batch, &dir.join(UNINSTALL), until)? {
                Probe::Missing => {
                    return Ok(Inspection {
                        health: InstallHealth::NeedsRepair(RepairReason::MissingUninstaller),
                        owned: files,
                    });
                }
                Probe::Present(file) if hash(&file)? != *stub => {
                    return Ok(Inspection {
                        health: InstallHealth::NeedsRepair(RepairReason::ManifestMismatch),
                        owned: files,
                    });
                }
                Probe::Present(_) | Probe::Locked => {}
                Probe::Hazard(issue) => return Ok(relocate(issue)),
            }
            // 校验 manifest.files 全部已登记文件，防止任意非核心文件缺失或篡改在 Strict 模式下阻塞更新。
            for (name, expected) in &registered {
                match probe_file(batch, &dir.join(name), until)? {
                    Probe::Present(file) if hash(&file)? != *expected => {
                        return Ok(Inspection {
                            health: InstallHealth::NeedsRepair(RepairReason::ManifestMismatch),
                            owned: files,
                        });
                    }
                    Probe::Missing => {
                        return Ok(Inspection {
                            health: InstallHealth::NeedsRepair(RepairReason::ManifestMismatch),
                            owned: files,
                        });
                    }
                    Probe::Present(_) | Probe::Locked => {}
                    Probe::Hazard(issue) => return Ok(relocate(issue)),
                }
            }
            Ok(Inspection {
                health: InstallHealth::Healthy,
                owned: files,
            })
        }
    }
}

pub fn diagnose(current: Option<&Entry>) -> Result<InstallHealth> {
    let mut batch = Batch::default();
    Ok(inspect(&mut batch, current, None)?.health)
}

pub(crate) fn drive_available(path: &Path) -> bool {
    if path.as_os_str().is_empty() {
        return false;
    }
    let Some(root) = path.ancestors().last() else {
        return false;
    };
    fs::metadata(root).is_ok_and(|meta| meta.is_dir())
}

fn stale_dir_reusable(path: &Path) -> bool {
    if !drive_available(path) {
        return false;
    }
    match fs::symlink_metadata(path) {
        Err(e) if e.kind() == ErrorKind::NotFound => true,
        Ok(meta)
            if meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT.0 == 0 && meta.is_dir() =>
        {
            fs::read_dir(path).is_ok_and(|mut entries| entries.next().is_none())
        }
        _ => false,
    }
}

pub(crate) fn allows_relocation(health: InstallHealth) -> bool {
    matches!(
        health,
        InstallHealth::Fresh | InstallHealth::StaleRegistration | InstallHealth::RelocateRequired(_)
    )
}

/// 根据安装健康状态确定目标路径：仅在有效/非空原安装存在时锁定原目录，残留空记录或异常路径允许重选位置。
pub(crate) fn resolve_target(
    requested: Option<PathBuf>,
    current: Option<&Entry>,
    health: InstallHealth,
    default_dir: impl FnOnce() -> Result<PathBuf>,
) -> Result<PathBuf> {
    if let Some(raw) = requested {
        let target = local(&raw)?;
        if let Some(entry) = current {
            if !allows_relocation(health) {
                ensure!(
                    same(&entry.path, &target),
                    "已安装在 {}，请使用原安装位置。",
                    entry.path.display()
                );
                return Ok(entry.path.clone());
            }
        }
        return Ok(target);
    }
    match current {
        Some(entry) if health == InstallHealth::StaleRegistration => {
            if stale_dir_reusable(&entry.path) {
                Ok(entry.path.clone())
            } else {
                default_dir()
            }
        }
        Some(_) if matches!(health, InstallHealth::RelocateRequired(_)) => default_dir(),
        Some(entry) => Ok(entry.path.clone()),
        None => default_dir(),
    }
}
