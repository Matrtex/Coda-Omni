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
    let version = package["version"].as_str().unwrap();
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
            "#define APP_VERSION \"{version}\"\n#define APP_NUMBERS {},0\n",
            numbers.join(",")
        ),
    )
    .unwrap();
    embed_resource::compile("setup.rc", embed_resource::ParamsIncludeDirs([out]))
        .manifest_required()
        .unwrap();
}
