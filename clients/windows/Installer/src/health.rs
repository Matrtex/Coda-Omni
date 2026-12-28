// 诊断现有 HKCU 安装记录与磁盘目录状态，区分全新、残留空目录、旧版迁移、健康与需修复。
use crate::{
    engine::{existing_waiting, Files},
    manifest::{hash, Manifest},
    paths::{local, same, APP, MANIFEST, UNINSTALL},
    registration::{Digests, Entry},
    transaction::{is_locked, Batch},
};
use anyhow::{ensure, Result};
use std::{
    fs,
    path::{Path, PathBuf},
    time::Instant,
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RepairReason {
    MissingManifest,
    MissingUninstaller,
    ManifestMismatch,
    IncompleteRegistration,
    MissingLegacyFiles,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum InstallHealth {
    /// 无 HKCU 记录，执行全新安装。
    Fresh,
    /// HKCU 有残留记录但安装目录不存在、为空或仅含非本产品文件，切换为重新安装并允许重选位置。
    StaleRegistration,
    /// 旧版无清单安装（v0.1.0–v0.1.8），执行旧版迁移。
    Legacy,
    /// 登记摘要、磁盘清单、卸载器与核心程序一致，执行常规更新/重装。
    Healthy,
    /// 安装目录非空但存在清单缺失、卸载器缺失、摘要失配或登记残缺，切换为修复/重装。
    NeedsRepair(RepairReason),
}

pub(crate) struct Inspection {
    pub health: InstallHealth,
    pub owned: Files,
}

/// 诊断现有 HKCU 安装记录与磁盘目录的健康状态，区分残留记录、旧版迁移、健康安装与需修复状态。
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
    let dir = &entry.path;
    if !batch.dirs.pin(dir, false)? || fs::read_dir(dir)?.next().is_none() {
        return Ok(Inspection {
            health: InstallHealth::StaleRegistration,
            owned: Files::new(),
        });
    }
    let has_product_files = [APP, "coda-bridge.exe", UNINSTALL, MANIFEST]
        .iter()
        .any(|name| match batch.dirs.existing(&dir.join(name)) {
            Ok(Some(_)) => true,
            Err(error) if is_locked(&error) => true,
            _ => false,
        });
    if !has_product_files {
        // 原登记目录仅含第三方无关文件、无任何本产品文件，按失效残留记录处理并防止覆盖第三方目录。
        return Ok(Inspection {
            health: InstallHealth::StaleRegistration,
            owned: Files::new(),
        });
    }
    let open = |batch: &mut Batch, path: &Path| -> Result<Option<fs::File>> {
        match until {
            Some(deadline) => existing_waiting(batch, path, deadline),
            None => match batch.dirs.existing(path) {
                Ok(file) => Ok(file),
                Err(error) if is_locked(&error) => Ok(None),
                Err(error) => Err(error),
            },
        }
    };
    match &entry.digests {
        Digests::Legacy => {
            let has_app = batch.dirs.existing(&dir.join(APP)).is_ok_and(|f| f.is_some());
            let has_uninst = batch
                .dirs
                .existing(&dir.join(UNINSTALL))
                .is_ok_and(|f| f.is_some());
            let has_manifest = batch
                .dirs
                .existing(&dir.join(MANIFEST))
                .is_ok_and(|f| f.is_some());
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
            let Some(manifest_file) = open(batch, &dir.join(MANIFEST))? else {
                return Ok(Inspection {
                    health: InstallHealth::NeedsRepair(RepairReason::MissingManifest),
                    owned: Files::new(),
                });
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
            let mut files = old.files;
            files.insert(MANIFEST.into(), actual);
            files.insert(UNINSTALL.into(), stub.clone());
            match batch.dirs.existing(&dir.join(UNINSTALL)) {
                Ok(None) => {
                    return Ok(Inspection {
                        health: InstallHealth::NeedsRepair(RepairReason::MissingUninstaller),
                        owned: files,
                    });
                }
                Ok(Some(file)) if hash(&file)? != *stub => {
                    return Ok(Inspection {
                        health: InstallHealth::NeedsRepair(RepairReason::ManifestMismatch),
                        owned: files,
                    });
                }
                Ok(Some(_)) => {}
                Err(error) if until.is_none() && is_locked(&error) => {}
                Err(error) => return Err(error),
            }
            for core in [APP, "coda-bridge.exe"] {
                let Some(expected) = files.get(core) else {
                    continue;
                };
                match batch.dirs.existing(&dir.join(core)) {
                    Ok(Some(file)) if hash(&file)? != *expected => {
                        return Ok(Inspection {
                            health: InstallHealth::NeedsRepair(RepairReason::ManifestMismatch),
                            owned: files,
                        });
                    }
                    Ok(None) => {
                        return Ok(Inspection {
                            health: InstallHealth::NeedsRepair(RepairReason::ManifestMismatch),
                            owned: files,
                        });
                    }
                    Ok(Some(_)) => {}
                    Err(error) if until.is_none() && is_locked(&error) => {}
                    Err(error) => return Err(error),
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
    let Some(root) = path.ancestors().last() else {
        return false;
    };
    fs::metadata(root).is_ok_and(|meta| meta.is_dir())
}

/// 根据安装健康状态确定目标路径：仅在有效/非空原安装存在时锁定原目录，残留空记录允许重选位置。
pub(crate) fn resolve_target(
    requested: Option<PathBuf>,
    current: Option<&Entry>,
    health: InstallHealth,
    default_dir: impl FnOnce() -> Result<PathBuf>,
) -> Result<PathBuf> {
    if let Some(raw) = requested {
        let target = local(&raw)?;
        if let Some(entry) = current {
            if health != InstallHealth::StaleRegistration {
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
            let reusable = drive_available(&entry.path)
                && match fs::read_dir(&entry.path) {
                    Ok(mut entries) => entries.next().is_none(),
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => true,
                    Err(_) => false,
                };
            if reusable {
                Ok(entry.path.clone())
            } else {
                default_dir()
            }
        }
        Some(entry) => Ok(entry.path.clone()),
        None => default_dir(),
    }
}
