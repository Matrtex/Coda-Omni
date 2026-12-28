// 原生 Windows 安装程序入口。
#![windows_subsystem = "windows"]
mod engine;
mod health;
mod manifest;
mod paths;
mod payload;
mod registration;
mod shell;
mod shutdown;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_audit;
#[cfg(test)]
mod tests_migration;
#[cfg(test)]
mod tests_repair;
#[cfg(test)]
mod tests_running;
mod transaction;
mod wizard;
use anyhow::{bail, ensure, Context, Result};
use engine::Request;
use std::{env, io::Write, path::PathBuf, process::ExitCode};

// 产品身份在编译时固定，命令行和安装载荷均不能切换发行通道。
const PRODUCT: &str = env!("SETUP_PRODUCT");

#[derive(Default)]
struct Options {
    silent: bool,
    uninstall: bool,
    restart: bool,
    dir: Option<PathBuf>,
    verify: Option<PathBuf>,
    base: Option<PathBuf>,
}

fn parse(args: &[String]) -> Result<Options> {
    let mut options = Options::default();
    for arg in args {
        let (key, val) = arg
            .split_once('=')
            .map_or((arg.as_str(), None), |(k, v)| (k, Some(v)));
        let dest = match (key.to_ascii_uppercase().as_str(), val) {
            ("/UNINSTALL", None) => {
                options.uninstall = true;
                continue;
            }
            ("/SILENT" | "/VERYSILENT" | "/S", None) => {
                options.silent = true;
                continue;
            }
            ("/RESTART", None) => {
                options.restart = true;
                continue;
            }
            ("/DIR", Some(_)) => &mut options.dir,
            ("/VERIFY", Some(_)) => &mut options.verify,
            ("/BASE", Some(_)) => &mut options.base,
            _ => bail!("无法识别的参数：{key}"),
        };
        let value = val.unwrap_or_default();
        ensure!(dest.is_none() && !value.is_empty(), "参数重复或为空：{key}");
        *dest = Some(PathBuf::from(value));
    }
    ensure!(
        options.verify.is_some() || options.base.is_none(),
        "/BASE 仅用于 /VERIFY"
    );
    ensure!(
        options.verify.is_none()
            || (!options.uninstall && !options.restart && options.dir.is_none()),
        "/VERIFY 不能与安装或卸载参数混用"
    );
    ensure!(
        !options.uninstall || !options.restart,
        "卸载不能与重启同时使用"
    );
    Ok(options)
}

fn run(options: Options) -> Result<ExitCode> {
    let exe = env::current_exe()?;
    if let Some(target) = options.verify {
        payload::verify(&exe, &target, options.base.as_deref())?;
        return Ok(ExitCode::SUCCESS);
    }
    let is_stub = exe
        .file_name()
        .is_some_and(|name| name.eq_ignore_ascii_case(paths::UNINSTALL));
    let uninstall = options.uninstall || is_stub;
    if !uninstall {
        payload::Payload::open(&exe)?;
    }
    let _apartment = shell::Apartment::init()?;
    let current = if uninstall {
        registration::installed_strict()?
    } else {
        registration::installed_for_install()?
    };
    let health = health::diagnose(current.as_ref())?;
    let target = if uninstall {
        match options.dir {
            Some(dir) => dir,
            None if is_stub => exe.parent().context("无法定位卸载程序")?.to_owned(),
            None => match &current {
                Some(entry) => entry.path.clone(),
                None => shell::default_dir()?,
            },
        }
    } else {
        health::resolve_target(options.dir, current.as_ref(), health, shell::default_dir)?
    };
    let fresh_like = health::allows_relocation(health);
    let request = Request {
        target,
        interactive: !options.silent,
        uninstall,
        restart: options.restart || (!options.silent && !uninstall),
        links: shell::Links {
            menu: true,
            desktop: !options.silent && fresh_like,
        },
    };
    if options.silent {
        engine::execute(request, &|_, _| {})?;
        return Ok(ExitCode::SUCCESS);
    }
    if wizard::show(request, current.as_ref(), health)? {
        Ok(ExitCode::SUCCESS)
    } else {
        Ok(ExitCode::from(3))
    }
}

fn main() -> ExitCode {
    let args: Vec<_> = env::args_os().skip(1).collect();
    let verify = args.iter().any(|s| {
        s.to_string_lossy()
            .to_ascii_uppercase()
            .starts_with("/VERIFY")
    });
    let ci = env::var_os("CI").is_some() || env::var_os("GITHUB_ACTIONS").is_some();
    let args = args
        .into_iter()
        .map(|s| s.into_string().ok().context("命令行参数不是有效的 Unicode"))
        .collect::<Result<Vec<_>>>();
    let options = match args.and_then(|args| parse(&args)) {
        Ok(opts) => opts,
        Err(error) => {
            eprintln!("{error:#}");
            return ExitCode::from(2);
        }
    };
    let silent = options.silent;
    if ci && !verify && !silent {
        eprintln!("自动化环境请使用 /VERIFY 或 /SILENT。");
        return ExitCode::from(2);
    }
    match run(options) {
        Ok(exit) => exit,
        Err(error) => {
            eprintln!("{PRODUCT}: {error:#}");
            if !verify {
                if silent || ci {
                    if let Ok(mut file) = tempfile::Builder::new()
                        .prefix("CodaOmniSetup-")
                        .suffix(".log")
                        .tempfile()
                    {
                        let _ = writeln!(file, "{error:#}");
                        let _ = file.keep();
                    }
                } else {
                    wizard::alert(&format!("{error:#}"));
                }
            }
            ExitCode::FAILURE
        }
    }
}
