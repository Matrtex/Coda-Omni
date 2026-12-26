// 对齐原生桌面端的两套液态玻璃配方，所有调用方只指定几何、主题、用途及按压状态。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Variant {
    Pill,
    Panel,
    Standalone,
    FeatheredNav,
}

pub struct Spec {
    pub blur: f32,
    pub bleed: f32,
    reference: f64,
    bevel: f64,
    refract: f64,
    dispersion: f64,
    rim_width: f32,
    pub saturation: f64,
    pub veil: [f32; 3],
    pub lift: f32,
    pub tint: [f32; 3],
    pub edge_darken: f32,
    pub gloss: f32,
    pub glow: f32,
    pub grain: f32,
    pub shadow_blur: f64,
    pub shadow_depth: f64,
    pub shadow_opacity: f32,
    pub plate: u8,
    foreground: u32,
    secondary: u32,
}

include!(concat!(env!("OUT_DIR"), "/material.rs"));

fn spec(light: bool) -> &'static Spec {
    if light {
        &LIGHT
    } else {
        &DARK
    }
}

pub fn ink(light: bool, secondary: bool) -> (u32, f32) {
    let s = spec(light);
    let argb = if secondary { s.secondary } else { s.foreground };
    (argb & 0x00ff_ffff, (argb >> 24) as f32 / 255.0)
}

// 无背景表面统一使用 ARGB 画刷止点，供 D3D 主窗口和独立桌面歌词窗口共享。
pub struct Standalone {
    pub face: [(f32, u32); 2],
    pub sheen: [(f32, u32); 4],
    pub rim: [(f32, u32); 5],
    pub press: u32,
}

pub fn standalone(light: bool) -> Standalone {
    if light {
        LIGHT_BRUSHES
    } else {
        DARK_BRUSHES
    }
}

impl Standalone {
    pub fn palette(&self) -> [[f32; 4]; 13] {
        let mut data = [[0.; 4]; 13];
        for (dst, col) in data.iter_mut().zip(
            self.face
                .iter()
                .chain(&self.sheen)
                .chain(&self.rim)
                .map(|s| s.1)
                .chain([self.press]),
        ) {
            let [a, r, g, b] = col.to_be_bytes();
            *dst = [r, g, b, a].map(|v| v as f32 / 255.);
        }
        data[12] = [
            self.sheen[1].0,
            self.sheen[2].0,
            self.rim[1].0,
            self.rim[3].0,
        ];
        data
    }
}

// Params0..5 按原版 LightLiquidGlassEffect.UpdateBounds 排序，直接送入共享着色器。
#[repr(C)]
#[derive(Default, Debug, PartialEq)]
pub struct Lens {
    pub params: [[f32; 4]; 6],
    pub shadow: [f32; 4],
    pub finish: [f32; 4],
}

impl Lens {
    pub fn new(size: [f32; 2], radius: f32, light: bool, variant: Variant, press: f32) -> Self {
        let s = spec(light);
        let [w, h] = size.map(|v| v.max(1.0));
        let dim = w.min(h);
        let r = if radius < 0.0 {
            dim * 0.5
        } else {
            radius.min(dim * 0.5)
        };
        let scale = (f64::from(dim) / s.reference).clamp(0.45, 1.12);
        let bevel = (s.bevel * scale).max(4.5);
        let press = press.clamp(0.0, 1.0);
        let nav = variant == Variant::FeatheredNav;
        let factor = if nav {
            0.52
        } else if dim <= 1.0 {
            1.0
        } else {
            (f64::from(dim) / s.reference).clamp(0.44, 1.0)
        };
        let round = |v: f64| ((v * factor * 10.0).round_ties_even() / 10.) as f32;
        let material = match variant {
            Variant::Pill | Variant::Panel => 0.0,
            Variant::Standalone => 1.0,
            Variant::FeatheredNav => 2.0,
        };
        Self {
            params: [
                [w, h, w * 0.5, h * 0.5],
                [1.0 / w, 1.0 / h, w * 0.5 - r, h * 0.5 - r],
                [
                    (s.refract * scale) as f32,
                    (s.dispersion * scale) as f32,
                    (s.saturation - 1.0) as f32,
                    s.veil[0],
                ],
                [s.veil[1], s.veil[2], s.edge_darken, s.lift],
                [s.tint[0], s.tint[1], s.tint[2], s.gloss],
                [r, bevel.recip() as f32, s.glow * press, 0.0],
            ],
            shadow: [
                round(s.shadow_blur),
                round(s.shadow_depth),
                s.shadow_opacity * if nav { 0.42 } else { 1.0 },
                s.plate as f32 / 255.0,
            ],
            finish: [
                material,
                press,
                s.grain * if nav && !light { 0.64 } else { 1.0 },
                match variant {
                    Variant::Standalone => s.rim_width,
                    Variant::FeatheredNav if !light => 0.6,
                    _ => 0.0,
                },
            ],
        }
    }
}

pub fn backdrop(light: bool, variant: Variant) -> (f32, f32) {
    let s = spec(light);
    match variant {
        Variant::Panel => (s.blur.max(26.0), s.bleed.max(36.0)),
        Variant::Pill => (s.blur, s.bleed),
        Variant::Standalone | Variant::FeatheredNav => (0.0, 0.0),
    }
}

// 与 FilmGrainHelper.SubtleGrainBrush 的 256×256 平铺纹理逐字节一致，双通道保存预乘亮度与透明度。
pub fn grain() -> Vec<u8> {
    let mut state = 0x5a17_c93du32;
    let mut next = || {
        state ^= state << 13;
        state ^= state >> 17;
        state ^= state << 5;
        (state & 255) as i16
    };
    let mut bytes = Vec::with_capacity(256 * 256 * 2);
    for _ in 0..256 * 256 {
        let v = ((next() + next()) >> 1) - 128;
        let (lum, alpha): (u16, u16) = if v >= 0 {
            (242, (v as f64 * 1.15) as u16)
        } else {
            (10, (-v) as u16)
        };
        bytes.extend_from_slice(&[((lum * alpha + 127) / 255) as u8, alpha as u8]);
    }
    bytes
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spec_matches_wpf_source() {
        let source =
            include_str!("../../CodaOmni.Windows/Services/Platform/LiquidGlassMaterial.cs");
        for (label, s) in [("LightSpec", &LIGHT), ("DarkSpec", &DARK)] {
            let fields = source
                .split_once(&format!(" {label} {{ get; }} = new()"))
                .unwrap()
                .1
                .split_once("};")
                .unwrap()
                .0;
            for (key, expected) in [
                ("BackdropBlurRadius", s.blur),
                ("BlurBleedPx", s.bleed),
                ("ReferenceMinDimPx", 52.0),
                ("BevelPx", 7.5),
                ("RefractPx", 6.5),
                ("ChromaticAberrationPx", 0.75),
                ("CenterSaturation", s.saturation as f32),
                ("EdgeDarken", s.edge_darken),
                ("TopGloss", s.gloss),
                ("GrainOpacity", s.grain),
                ("ShadowBlurRadius", s.shadow_blur as f32),
                ("ShadowDepth", s.shadow_depth as f32),
                ("ShadowOpacity", s.shadow_opacity),
                ("EdgeThickness", 0.0),
                ("StandaloneEdgeThickness", 0.85),
            ] {
                let value = fields
                    .split_once(&format!("{key} = "))
                    .unwrap()
                    .1
                    .split(',')
                    .next()
                    .unwrap()
                    .parse::<f32>()
                    .unwrap();
                assert_eq!(value, expected, "{label}.{key}");
            }
            assert!(fields.contains(&format!("ShadowPlateAlpha = 0x{:02X}", s.plate)));
            for (key, argb) in [
                ("ForegroundInkBrush", s.foreground),
                ("SecondaryInkBrush", s.secondary),
            ] {
                let [a, r, g, b] = argb.to_be_bytes();
                assert!(fields.contains(&format!(
                    "{key} = CreateFrozenSolid(0x{a:02X}, 0x{r:02X}, 0x{g:02X}, 0x{b:02X})"
                )));
            }
        }
    }

    #[test]
    fn variants_share_optics_and_split_only_backdrop_geometry() {
        for light in [false, true] {
            let lens = |v| Lens::new([644.0, 52.0], 26.0, light, v, 1.5);
            let pill = lens(Variant::Pill);
            assert_eq!(pill, lens(Variant::Panel));
            assert_eq!(pill.params[2][..2], [6.5, 0.75]);
            assert_eq!(pill.params[5][2], if light { 0.18 } else { 0.14 });
            assert_eq!(pill.finish[3], 0.0);
            assert_eq!(lens(Variant::Standalone).finish[3], 0.85);
            assert_eq!(backdrop(light, Variant::Panel), (26.0, 36.0));
            assert_eq!(backdrop(light, Variant::FeatheredNav), (0.0, 0.0));
            let tiny = Lens::new([17.0, 15.0], 22.0, light, Variant::Pill, -1.0);
            assert_eq!(tiny.params[5], [7.5, 1.0 / 4.5, 0.0, 0.0]);
            assert_eq!(tiny.params[2][0], 6.5 * 0.45);
        }
    }
}
