// DirectWrite 内存展示字体加载器：零落盘嵌入 9 套 SIL OFL 1.1 强性格展示字体并自动匹配中文书法/碑刻/木刻系统字面。
use super::catalog::WordmarkGlyphStyle;
use std::collections::HashMap;
use windows::{
    core::{Interface, Result, HSTRING},
    Win32::Graphics::DirectWrite::*,
};

static FONT_ABRIL_FATFACE: &[u8] = include_bytes!("../../assets/fonts/AbrilFatface-Regular.ttf");
static FONT_AUDIOWIDE: &[u8] = include_bytes!("../../assets/fonts/Audiowide-Regular.ttf");
static FONT_BLACK_OPS_ONE: &[u8] = include_bytes!("../../assets/fonts/BlackOpsOne-Regular.ttf");
static FONT_BUNGEE: &[u8] = include_bytes!("../../assets/fonts/Bungee-Regular.ttf");
static FONT_CINZEL_DECORATIVE: &[u8] =
    include_bytes!("../../assets/fonts/CinzelDecorative-Bold.ttf");
static FONT_MONOTON: &[u8] = include_bytes!("../../assets/fonts/Monoton-Regular.ttf");
static FONT_PIRATA_ONE: &[u8] = include_bytes!("../../assets/fonts/PirataOne-Regular.ttf");
static FONT_POIRET_ONE: &[u8] = include_bytes!("../../assets/fonts/PoiretOne-Regular.ttf");
static FONT_SEDGWICK_AVE: &[u8] =
    include_bytes!("../../assets/fonts/SedgwickAveDisplay-Regular.ttf");

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum EmbeddedFaceId {
    AbrilFatface,
    Audiowide,
    BlackOpsOne,
    Bungee,
    CinzelDecorative,
    Monoton,
    PirataOne,
    PoiretOne,
    SedgwickAve,
}

impl EmbeddedFaceId {
    const ALL: [Self; 9] = [
        Self::AbrilFatface,
        Self::Audiowide,
        Self::BlackOpsOne,
        Self::Bungee,
        Self::CinzelDecorative,
        Self::Monoton,
        Self::PirataOne,
        Self::PoiretOne,
        Self::SedgwickAve,
    ];

    const fn bytes(self) -> &'static [u8] {
        match self {
            Self::AbrilFatface => FONT_ABRIL_FATFACE,
            Self::Audiowide => FONT_AUDIOWIDE,
            Self::BlackOpsOne => FONT_BLACK_OPS_ONE,
            Self::Bungee => FONT_BUNGEE,
            Self::CinzelDecorative => FONT_CINZEL_DECORATIVE,
            Self::Monoton => FONT_MONOTON,
            Self::PirataOne => FONT_PIRATA_ONE,
            Self::PoiretOne => FONT_POIRET_ONE,
            Self::SedgwickAve => FONT_SEDGWICK_AVE,
        }
    }
}

/// 海报艺术字字面仓库：惰性初始化，进程生命周期内常驻复用，避免反复加载字体文件。
pub struct PosterFontBank {
    factory: IDWriteFactory,
    loader: Option<IDWriteInMemoryFontFileLoader>,
    embedded: HashMap<EmbeddedFaceId, IDWriteFontFace>,
    system: HashMap<&'static str, IDWriteFontFace>,
}

impl Drop for PosterFontBank {
    fn drop(&mut self) {
        self.embedded.clear();
        self.system.clear();
        if let Some(loader) = self.loader.take() {
            unsafe {
                let _ = self.factory.UnregisterFontFileLoader(&loader);
            }
        }
    }
}

impl PosterFontBank {
    pub fn new(factory: &IDWriteFactory) -> Result<Self> {
        let mut embedded = HashMap::with_capacity(EmbeddedFaceId::ALL.len());
        let mut loader_opt = None;

        // 通过 IDWriteFactory5 内存字体加载器直接载入 9 套内置 SIL OFL 1.1 展示字体（零临时文件）。
        if let Ok(f5) = factory.cast::<IDWriteFactory5>() {
            if let Ok(loader) = unsafe { f5.CreateInMemoryFontFileLoader() } {
                if unsafe { factory.RegisterFontFileLoader(&loader) }.is_ok() {
                    for id in EmbeddedFaceId::ALL {
                        let bytes = id.bytes();
                        if let Ok(file) = unsafe {
                            loader.CreateInMemoryFontFileReference(
                                factory,
                                bytes.as_ptr().cast(),
                                bytes.len() as u32,
                                None,
                            )
                        } {
                            if let Ok(face) = unsafe {
                                factory.CreateFontFace(
                                    DWRITE_FONT_FACE_TYPE_TRUETYPE,
                                    &[Some(file)],
                                    0,
                                    DWRITE_FONT_SIMULATIONS_NONE,
                                )
                            } {
                                embedded.insert(id, face);
                            }
                        }
                    }
                    loader_opt = Some(loader);
                }
            }
        }

        let mut system = HashMap::new();
        let mut sys_coll = None;
        if unsafe { factory.GetSystemFontCollection(&mut sys_coll, false) }.is_ok() {
            if let Some(coll) = sys_coll {
                // 预先查找 Windows 书法/碑刻/木刻/宽黑中文字面与拉丁回退字面。
                for &(name, weight, style) in SYSTEM_CANDIDATES {
                    if let Some(face) = find_system_face(&coll, name, weight, style) {
                        system.insert(name, face);
                    }
                }
            }
        }

        Ok(Self {
            factory: factory.clone(),
            loader: loader_opt,
            embedded,
            system,
        })
    }

    #[allow(dead_code)]
    pub fn factory(&self) -> &IDWriteFactory {
        &self.factory
    }

    /// 按字形性格解析拉丁展示字面（优先内置 OFL 展示字体，保证绝不落回平庸默认体）。
    pub fn latin_face(&self, style: WordmarkGlyphStyle) -> Option<&IDWriteFontFace> {
        let primary = match style {
            WordmarkGlyphStyle::TallSerif => EmbeddedFaceId::AbrilFatface,
            WordmarkGlyphStyle::HairlineSerif => EmbeddedFaceId::PoiretOne,
            WordmarkGlyphStyle::GeometricSans => EmbeddedFaceId::Bungee,
            WordmarkGlyphStyle::UltraThinSans => EmbeddedFaceId::PoiretOne,
            WordmarkGlyphStyle::HeavyPoster => EmbeddedFaceId::BlackOpsOne,
            WordmarkGlyphStyle::ScratchHand => EmbeddedFaceId::SedgwickAve,
            WordmarkGlyphStyle::GothicChisel => EmbeddedFaceId::PirataOne,
            WordmarkGlyphStyle::MonoTech => EmbeddedFaceId::Audiowide,
            WordmarkGlyphStyle::CalligraphySerif => EmbeddedFaceId::CinzelDecorative,
            WordmarkGlyphStyle::InlineRetro => EmbeddedFaceId::Monoton,
        };
        self.embedded
            .get(&primary)
            .or_else(|| self.embedded.get(&EmbeddedFaceId::Bungee))
            .or_else(|| self.system.get("Georgia"))
            .or_else(|| self.system.get("Segoe UI"))
    }

    /// 按字形性格解析中文/东亚艺术字面（优先行楷/新魏/隶书/琥珀/中宋/楷体等强表现力书刻体）。
    pub fn cjk_face(&self, style: WordmarkGlyphStyle) -> Option<&IDWriteFontFace> {
        let order: &[&str] = match style {
            WordmarkGlyphStyle::ScratchHand => {
                &["STXingkai", "FZShuTi", "STKaiTi", "KaiTi", "STSong", "SimSun"]
            }
            WordmarkGlyphStyle::CalligraphySerif | WordmarkGlyphStyle::TallSerif => {
                &["STXinwei", "STZhongsong", "STLiti", "LiSu", "STSong", "SimSun"]
            }
            WordmarkGlyphStyle::GothicChisel => {
                &["STXinwei", "STHupo", "STLiti", "SimHei", "SimSun"]
            }
            WordmarkGlyphStyle::HeavyPoster | WordmarkGlyphStyle::GeometricSans => {
                &["STHupo", "STXinwei", "SimHei", "Microsoft YaHei UI", "SimSun"]
            }
            WordmarkGlyphStyle::HairlineSerif | WordmarkGlyphStyle::UltraThinSans => {
                &["FangSong", "STFangsong", "STSong", "SimSun", "Microsoft YaHei UI"]
            }
            WordmarkGlyphStyle::MonoTech | WordmarkGlyphStyle::InlineRetro => {
                &["STHupo", "SimHei", "Microsoft YaHei UI", "SimSun"]
            }
        };
        for name in order {
            if let Some(face) = self.system.get(name) {
                return Some(face);
            }
        }
        self.system.get("Microsoft YaHei UI").or_else(|| self.system.get("SimSun"))
    }

    /// 按单个字符精确选择拥有该字形的最佳字面，返回 `(font_face, glyph_index)`。
    pub fn resolve_glyph(
        &self,
        ch: char,
        style: WordmarkGlyphStyle,
        prefer_cjk: bool,
    ) -> Option<(&IDWriteFontFace, u16)> {
        let cp = ch as u32;
        let is_cjk = super::mood::is_cjk_glyph(ch);
        let candidates: [Option<&IDWriteFontFace>; 5] = if is_cjk || prefer_cjk {
            [
                self.cjk_face(style),
                self.latin_face(style),
                self.system.get("Microsoft YaHei UI"),
                self.system.get("SimSun"),
                self.system.get("Segoe UI"),
            ]
        } else {
            [
                self.latin_face(style),
                self.embedded.get(&EmbeddedFaceId::Bungee),
                self.cjk_face(style),
                self.system.get("Georgia"),
                self.system.get("Segoe UI"),
            ]
        };

        for face in candidates.into_iter().flatten() {
            let mut gid = 0u16;
            if unsafe { face.GetGlyphIndices(&cp, 1, &mut gid) }.is_ok() && gid != 0 {
                return Some((face, gid));
            }
        }
        None
    }

    /// 嵌入式字体已成功载入的数量（供单测核验 9 套展示字体完整装配）。
    #[cfg(test)]
    pub fn embedded_count(&self) -> usize {
        self.embedded.len()
    }
}

const SYSTEM_CANDIDATES: &[(&str, DWRITE_FONT_WEIGHT, DWRITE_FONT_STYLE)] = &[
    ("STXingkai", DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_STYLE_NORMAL),
    ("FZShuTi", DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_STYLE_NORMAL),
    ("STXinwei", DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_STYLE_NORMAL),
    ("STZhongsong", DWRITE_FONT_WEIGHT_BOLD, DWRITE_FONT_STYLE_NORMAL),
    ("STLiti", DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_STYLE_NORMAL),
    ("LiSu", DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_STYLE_NORMAL),
    ("STHupo", DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_STYLE_NORMAL),
    ("STKaiTi", DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_STYLE_NORMAL),
    ("KaiTi", DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_STYLE_NORMAL),
    ("STFangsong", DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_STYLE_NORMAL),
    ("FangSong", DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_STYLE_NORMAL),
    ("STSong", DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_STYLE_NORMAL),
    ("SimSun", DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_STYLE_NORMAL),
    ("SimHei", DWRITE_FONT_WEIGHT_BOLD, DWRITE_FONT_STYLE_NORMAL),
    ("Microsoft YaHei UI", DWRITE_FONT_WEIGHT_BOLD, DWRITE_FONT_STYLE_NORMAL),
    ("Georgia", DWRITE_FONT_WEIGHT_BOLD, DWRITE_FONT_STYLE_NORMAL),
    ("Segoe UI", DWRITE_FONT_WEIGHT_BOLD, DWRITE_FONT_STYLE_NORMAL),
];

fn find_system_face(
    coll: &IDWriteFontCollection,
    family_name: &str,
    weight: DWRITE_FONT_WEIGHT,
    style: DWRITE_FONT_STYLE,
) -> Option<IDWriteFontFace> {
    let mut index = 0u32;
    let mut exists = windows::core::BOOL(0);
    let hname = HSTRING::from(family_name);
    unsafe {
        coll.FindFamilyName(&hname, &mut index, &mut exists).ok()?;
        if !exists.as_bool() {
            return None;
        }
        let family = coll.GetFontFamily(index).ok()?;
        let font = family
            .GetFirstMatchingFont(weight, DWRITE_FONT_STRETCH_NORMAL, style)
            .ok()?;
        font.CreateFontFace().ok()
    }
}
