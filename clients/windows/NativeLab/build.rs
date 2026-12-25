// 用 Windows SDK 的 FXC 将 Windows 客户端的着色器预编译成字节码。
mod build_glass;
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

// 沿用项目唯一的图标路径表，构建时只提取路径数据，运行时直接使用 Direct2D。
fn glyphs(out: &std::path::Path) {
    let src = "../CodaOmni.Windows/Services/Platform/CodaIconFactory.cs";
    println!("cargo:rerun-if-changed={src}");
    let cs = fs::read_to_string(src).expect("图标工厂缺失");
    let mut table = String::from("pub const ICONS:&[(&str,&str)]=&[");
    let mut count = 0;
    for entry in cs.split("\n        [\"").skip(1) {
        let Some((name, entry)) = entry.split_once("\"] = new(") else {
            continue;
        };
        let paths = entry
            .split("),")
            .next()
            .unwrap()
            .split('"')
            .filter(|part| part.starts_with("M "))
            .collect::<Vec<_>>()
            .join(" ");
        assert!(!paths.is_empty(), "图标路径为空 {name}");
        table.push_str(&format!("({name:?},{paths:?}),"));
        count += 1;
    }
    assert!(count >= 48, "图标表未完整解析");
    table.push_str("];");
    fs::write(out.join("icons.rs"), table).unwrap();
}

fn main() {
    println!("cargo:rerun-if-changed=app.rc");
    println!("cargo:rerun-if-changed=app.manifest");
    println!("cargo:rerun-if-changed=../CodaOmni.Windows/Assets/app.ico");
    println!("cargo:rerun-if-changed=../../../package.json");
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let package: serde_json::Value =
        serde_json::from_str(include_str!("../../../package.json")).unwrap();
    let (product, file, version) = if cfg!(feature = "native-lab") {
        (
            "Coda-Omni NativeLab",
            "CodaNativeLab.exe",
            env!("CARGO_PKG_VERSION"),
        )
    } else {
        (
            "Coda-Omni",
            "CodaOmni.exe",
            package["version"].as_str().unwrap(),
        )
    };
    let parts: Vec<_> = version
        .split('.')
        .map(|s| s.parse::<u16>().unwrap().to_string())
        .collect();
    assert_eq!(parts.len(), 3);
    println!("cargo:rustc-env=APP_VERSION={version}");
    println!("cargo:rustc-env=APP_PRODUCT={product}");
    fs::write(
        out.join("version.h"),
        format!("#define APP_PRODUCT \"{product}\"\n#define APP_FILE \"{file}\"\n#define APP_VERSION \"{version}\"\n#define APP_NUMBERS {},0\n", parts.join(",")),
    ).unwrap();
    embed_resource::compile("app.rc", embed_resource::ParamsIncludeDirs([out.clone()]))
        .manifest_required()
        .unwrap();
    for key in ["FXC", "WindowsSdkDir", "WindowsSdkVerBinPath"] {
        println!("cargo:rerun-if-env-changed={key}");
    }
    let fxc = compiler();
    glyphs(&out);
    build_glass::generate(&out);
    // 只替换采样入口，几何折射、色散、护字与按压高光直接编译正式版着色器主体。
    let original = "../CodaOmni.Windows/Assets/Shaders/LightLiquidGlassEffect.fx";
    println!("cargo:rerun-if-changed={original}");
    let hlsl = fs::read_to_string(original).expect("找不到液态玻璃共享着色器");
    let (_, body) = hlsl
        .split_once("float4 main(float2 uv : TEXCOORD0) : COLOR0")
        .expect("液态玻璃共享着色器入口已改动，请同步适配");
    let lens = format!(
        "float4 refractLens(float2 uv)\n{}",
        body.replace("tex2D(Input, ", "frosted(")
    );
    fs::write(out.join("lens.hlsli"), lens).expect("写入液态玻璃着色器失败");
    let source = "src/gpu/effects.hlsl";
    println!("cargo:rerun-if-changed={source}");
    for (entry, profile) in [
        ("screen", "vs_4_0"),
        ("prepare", "ps_4_0"),
        ("horizontal", "ps_4_0"),
        ("vertical", "ps_4_0"),
        ("glass", "ps_4_0"),
        ("glass_blend", "ps_4_0"),
        ("chrome", "ps_4_0"),
        ("wave", "ps_4_0"),
    ] {
        let status = Command::new(&fxc)
            .args(["/nologo", "/O3", "/WX", "/T", profile, "/E", entry, "/Fo"])
            .arg(out.join(format!("{entry}.cso")))
            .arg("/I")
            .arg(&out)
            .arg(source)
            .status()
            .expect("未能调用 FXC");
        assert!(status.success(), "{entry} 着色器编译失败");
    }
}
