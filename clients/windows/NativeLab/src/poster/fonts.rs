// 仅使用内嵌 OFL 拉丁展示字面，缺字时由标题层整行回退。
use super::catalog::WordmarkGlyphStyle;
use std::collections::HashMap;
use windows::{
    core::{Interface, Result},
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
}

impl Drop for PosterFontBank {
    fn drop(&mut self) {
        self.embedded.clear();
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

        Ok(Self {
            factory: factory.clone(),
            loader: loader_opt,
            embedded,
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
            WordmarkGlyphStyle::GeometricSans => EmbeddedFaceId::Bungee,
            WordmarkGlyphStyle::HeavyPoster => EmbeddedFaceId::BlackOpsOne,
            WordmarkGlyphStyle::ScratchHand => EmbeddedFaceId::SedgwickAve,
            WordmarkGlyphStyle::GothicChisel => EmbeddedFaceId::PirataOne,
            WordmarkGlyphStyle::MonoTech => EmbeddedFaceId::Audiowide,
            WordmarkGlyphStyle::CalligraphySerif => EmbeddedFaceId::CinzelDecorative,
            WordmarkGlyphStyle::InlineRetro => EmbeddedFaceId::Monoton,
        };
        self.embedded.get(&primary)
    }

    pub fn resolve_glyph(&self, ch: char, style: WordmarkGlyphStyle) -> Option<(&IDWriteFontFace, u16)> {
        let face = self.latin_face(style)?;
        let mut gid = 0u16;
        unsafe { face.GetGlyphIndices(&(ch as u32), 1, &mut gid) }.ok()?;
        (gid != 0).then_some((face, gid))
    }

    /// 嵌入式字体已成功载入的数量（供单测核验 9 套展示字体完整装配）。
    #[cfg(test)]
    pub fn embedded_count(&self) -> usize {
        self.embedded.len()
    }
}
