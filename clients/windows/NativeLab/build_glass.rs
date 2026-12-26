// 构建时从原版光学规格和着色器入参读取两套配方，产物只包含数值，无运行时依赖。
use std::{fmt::Write, fs, path::Path};

fn source(name: &str) -> String {
    let path = format!("../CodaOmni.Windows/Services/Platform/{name}.cs");
    println!("cargo:rerun-if-changed={path}");
    fs::read_to_string(&path).unwrap_or_else(|_| panic!("缺少玻璃规格 {path}"))
}

fn after<'a>(text: &'a str, key: &str) -> &'a str {
    text.split_once(key)
        .unwrap_or_else(|| panic!("原版玻璃规格已变更，请核对 {key}"))
        .1
}
fn value<'a>(text: &'a str, key: &str) -> &'a str {
    after(text, &format!("{key} = ")).trim_start()
}

fn argb(text: &str) -> u32 {
    let bytes: Vec<_> = text
        .split_once(')')
        .unwrap()
        .0
        .split(',')
        .map(|s| u8::from_str_radix(s.trim().strip_prefix("0x").unwrap(), 16).unwrap())
        .collect();
    u32::from_be_bytes(bytes.try_into().expect("原版颜色需要四个分量"))
}

fn gradient(text: &str, key: &str, n: usize) -> Vec<(f32, u32)> {
    let expression = value(text, key)
        .split_once("),\n")
        .expect("缺少渐变结束符")
        .0;
    let mut stops = Vec::new();
    for component in expression.split("Color.FromArgb(").skip(1) {
        let color = argb(component);
        let stop = if n == 2 {
            stops.len() as f32
        } else {
            after(component, "),")
                .split(',')
                .next()
                .unwrap()
                .trim()
                .parse::<f32>()
                .unwrap()
        };
        assert!((0.0..=1.0).contains(&stop));
        stops.push((stop, color));
    }
    assert_eq!(stops.len(), n, "{key} 渐变段数发生变化");
    stops
}

pub fn generate(out: &Path) {
    let spec = source("LiquidGlassMaterial").replace("\r\n", "\n");
    let effect = source("LightLiquidGlassEffect");
    let mut generated = String::new();
    for (light, key, prefix) in [(true, "LightSpec", "LIGHT"), (false, "DarkSpec", "DARK")] {
        let fields = after(&spec, &format!(" {key} {{ get; }} = new()"))
            .split_once("};")
            .unwrap()
            .0;
        let scalar = |name: &str| {
            value(fields, name)
                .split_once(',')
                .unwrap()
                .0
                .trim()
                .parse::<f64>()
                .unwrap()
        };
        let constant = |name: &str| {
            let row = value(&effect, name).split_once(';').unwrap().0;
            let (a, b) = after(row, "isLight ? ").split_once(':').unwrap();
            (if light { a } else { b })
                .trim()
                .trim_end_matches(')')
                .parse::<f64>()
                .unwrap()
        };
        let ink = |name: &str| argb(after(value(fields, name), "CreateFrozenSolid("));
        let plate = u8::from_str_radix(
            after(value(fields, "ShadowPlateAlpha"), "0x")
                .split_once(',')
                .unwrap()
                .0,
            16,
        )
        .unwrap();
        writeln!(generated, "pub const {prefix}: Spec = Spec {{").unwrap();
        for (name, field) in [
            ("blur", "BackdropBlurRadius"),
            ("bleed", "BlurBleedPx"),
            ("reference", "ReferenceMinDimPx"),
            ("bevel", "BevelPx"),
            ("refract", "RefractPx"),
            ("dispersion", "ChromaticAberrationPx"),
            ("saturation", "CenterSaturation"),
            ("edge_darken", "EdgeDarken"),
            ("gloss", "TopGloss"),
            ("grain", "GrainOpacity"),
            ("shadow_blur", "ShadowBlurRadius"),
            ("shadow_depth", "ShadowDepth"),
            ("shadow_opacity", "ShadowOpacity"),
            ("rim_width", "StandaloneEdgeThickness"),
        ] {
            writeln!(generated, "{name}:{:?},", scalar(field)).unwrap();
        }
        let veil = ["veilA", "veilB", "veilC"].map(constant);
        let tint = ["tintR", "tintG", "tintB"].map(constant);
        let glow = constant("pressGlowEffective");
        let lift = constant("liftBias");
        writeln!(generated,"veil:{veil:?},tint:{tint:?},glow:{glow:?},lift:{lift:?},plate:{plate},foreground:{},secondary:{} }};",
            ink("ForegroundInkBrush"),ink("SecondaryInkBrush")).unwrap();
        let face = gradient(fields, "StandaloneFaceBrush", 2);
        let sheen = gradient(fields, "StandaloneSheenBrush", 4);
        let rim = gradient(fields, "StandaloneRimEdgeBrush", 5);
        let press = argb(after(
            value(fields, "StandalonePressGlowBrush"),
            "Color.FromArgb(",
        ));
        writeln!(generated,"const {prefix}_BRUSHES:Standalone=Standalone{{face:{face:?},sheen:{sheen:?},rim:{rim:?},press:{press}}};").unwrap();
    }
    fs::write(out.join("material.rs"), generated).expect("无法生成统一玻璃规格");
}
