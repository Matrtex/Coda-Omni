// 用 Windows SDK 的 FXC 将实验客户端的着色器预编译成字节码。
use std::{env, fs, path::PathBuf, process::Command};

fn compiler() -> PathBuf {
    if let Some(path) = env::var_os("FXC") {
        return PathBuf::from(path);
    }
    if let Some(path) = env::var_os("WindowsSdkVerBinPath") {
        let fxc = PathBuf::from(path).join("x64/fxc.exe");
        if fxc.is_file() {
            return fxc;
        }
    }
    let root = env::var_os("WindowsSdkDir")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            let programs = env::var_os("ProgramFiles(x86)").expect("请先安装 Windows SDK");
            PathBuf::from(programs).join("Windows Kits/10")
        });
    fs::read_dir(root.join("bin"))
        .expect("未找到 Windows SDK，可用 FXC 指定编译器路径")
        .flatten()
        .map(|e| e.path().join("x64/fxc.exe"))
        .filter(|p| p.is_file())
        .max()
        .expect("请安装带 fxc.exe 的 Windows SDK 或设置 FXC")
}

fn main() {
    for key in ["FXC", "WindowsSdkDir", "WindowsSdkVerBinPath"] {
        println!("cargo:rerun-if-env-changed={key}");
    }
    let fxc = compiler();
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let source = "src/gpu/effects.hlsl";
    println!("cargo:rerun-if-changed={source}");
    for (entry, profile) in [
        ("screen", "vs_4_0"),
        ("glass", "ps_4_0"),
        ("wave", "ps_4_0"),
    ] {
        let status = Command::new(&fxc)
            .args(["/nologo", "/O3", "/WX", "/T", profile, "/E", entry, "/Fo"])
            .arg(out.join(format!("{entry}.cso")))
            .arg(source)
            .status()
            .expect("未能调用 FXC");
        assert!(status.success(), "{entry} 着色器编译失败");
    }
}
