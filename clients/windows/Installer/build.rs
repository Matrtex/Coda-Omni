// 从工作区版本生成安装器文件属性，并编译原生向导、图标和清单。
use std::{env, fs, path::PathBuf};

fn main() {
    static_vcruntime::metabuild();
    for path in [
        "../../../package.json",
        "../CodaOmni.Windows/Assets/app.ico",
        "setup.manifest",
        "setup.rc",
    ] {
        println!("cargo:rerun-if-changed={path}");
    }
    let package: serde_json::Value =
        serde_json::from_str(include_str!("../../../package.json")).unwrap();
    let lab = cfg!(feature = "native-lab");
    let product = if lab {
        "Coda-Omni NativeLab"
    } else {
        "Coda-Omni"
    };
    let setup = if lab {
        "CodaNativeLabSetup.exe"
    } else {
        "CodaOmniSetup.exe"
    };
    let native_manifest;
    let version = if lab {
        println!("cargo:rerun-if-changed=../NativeLab/Cargo.toml");
        native_manifest = fs::read_to_string("../NativeLab/Cargo.toml").unwrap();
        native_manifest
            .lines()
            .find_map(|line| line.strip_prefix("version = "))
            .unwrap()
            .trim_matches('"')
    } else {
        package["version"].as_str().unwrap()
    };
    println!("cargo:rustc-env=SETUP_PRODUCT={product}");
    let numbers = version
        .split('.')
        .map(|part| part.parse::<u16>().unwrap().to_string())
        .collect::<Vec<_>>();
    assert_eq!(numbers.len(), 3);
    println!("cargo:rustc-env=SETUP_VERSION={version}");
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    fs::write(
        out.join("version.h"),
        format!(
            "#define APP_VERSION \"{version}\"\n#define APP_NUMBERS {},0\n#define APP_PRODUCT \"{product}\"\n#define SETUP_FILE \"{setup}\"\n\
             #define SETUP_TITLE \"{product}  ·  离线安装\"\n\
             #define SETUP_EXIT \"请先退出正在运行的 {product}。\"\n\
             #define SETUP_START \"完成后启动 {product}(&L)\"\n\
             #define SETUP_DESC \"{product} 离线安装与维护\"\n",
            numbers.join(",")
        ),
    )
    .unwrap();
    let manifest = include_str!("setup.manifest");
    let identity = if lab {
        manifest.replace("CodaOmni.Setup", "CodaNativeLab.Setup")
    } else {
        manifest.to_owned()
    };
    fs::write(out.join("product.manifest"), identity).unwrap();
    embed_resource::compile("setup.rc", embed_resource::ParamsIncludeDirs([out]))
        .manifest_required()
        .unwrap();
}
