// 歌手海报目录保留双端设计稿原编号，语种、字数、风格和封面共同决定准入。
use super::mood::CoverVisualMood;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum WordmarkGlyphStyle {
    TallSerif,
    GeometricSans,
    HeavyPoster,
    ScratchHand,
    GothicChisel,
    MonoTech,
    CalligraphySerif,
    InlineRetro,
}

/// 真实字形矢量轮廓变形策略（由 DirectWrite 轮廓提取 + Rust 顶点雕刻驱动，彻底打破规整系统字感）。
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum GlyphDeform {
    None,
    DistressedGrunge,
    DiagonalSlice,
    WaveLiquid,
    PerspectiveWedge,
    OrganicBrush,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum WordmarkLayout {
    SingleLine,
    DualLineStack,
    ArchCrest,
    FramedCinema,
    CutoutBlocks,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum WordmarkSurface {
    CleanMatte,
    VerticalSheen,
    Bevel3dWarm,
    LiquidChrome,
    NeonTubeGlow,
    CyberGlitchRgb,
    CyberHudScan,
    VintageHalation,
    InkBrushSlash,
    GoldLeafEmboss,
    FoldedPaper,
    Graffiti,
    Receipt,
    Dissolve,
    Molten,
    Frost,
    Ember,
    Arcade,
    Prism,
    Stipple,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum AccentLinkagePolicy {
    RestrainedNeutral,
    MonochromeLink,
    CyberOrDarkLink,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
#[repr(u8)]
pub enum ArtisticWordmarkId {
    CyberGlitchSplit = 1,
    CyberNeonTube = 2,
    CyberHudTerminal = 3,
    SynthwaveChrome = 4,
    NirvanaTallSerif = 5,
    VogueHairlineSerif = 6,
    EditorialDropCap = 7,
    BowieGeometricStack = 10,
    UltraThinModern = 11,
    PunkCutoutRansom = 17,
    InkBrushSlash = 18,
    AcDcWarmBevel3d = 19,
    ChromeLiquidMetal = 20,
    ObsidianCarvedEmboss = 21,
    VinylArcCrest = 23,
    VintageFilm35mm = 24,
    TechParticleDissolve = 32,
    MoltenLiquidBlob = 33,
    FrostIceCrystal = 36,
    InfernoEmberFlame = 37,
    Retro8bitArcade = 38,
    HolographicPrismFoil = 40,
    TechStippleNoise = 41,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tier { A, B, C }

#[derive(Clone, Copy, Debug)]
pub struct WordmarkTemplateSpec {
    pub id: ArtisticWordmarkId,
    #[cfg_attr(not(test), allow(dead_code))]
    pub display_name: &'static str,
    pub tier: Tier,
    pub length: (usize, usize),
    pub anchors: &'static [&'static str],
    pub context: &'static [&'static str],
    pub glyph: WordmarkGlyphStyle,
    pub deform: GlyphDeform,
    pub layout: WordmarkLayout,
    pub surface: WordmarkSurface,
    pub linkage: AccentLinkagePolicy,
    pub preferred_moods: u8,
    pub uppercase: bool,
    pub scale_x: f32,
    pub scale_y: f32,
    pub letter_spacing_em: f32,
    pub skew_x: f32,
}

const M_MONO_HI: u8 = CoverVisualMood::MonochromeHighContrast.bit();
const M_MONO_SOFT: u8 = CoverVisualMood::MonochromeSoft.bit();
const M_WARM: u8 = CoverVisualMood::WarmRetro.bit();
const M_CYBER: u8 = CoverVisualMood::NeonCyber.bit();
const M_COOL: u8 = CoverVisualMood::CoolSerene.bit();
const M_POP: u8 = CoverVisualMood::VibrantPop.bit();
const M_DARK: u8 = CoverVisualMood::DarkDramatic.bit();

macro_rules! style {
    ($id:ident, $name:literal, $tier:ident, $length:expr, $glyph:ident, $deform:ident,
     $layout:ident, $surface:ident, $link:ident, $moods:expr, $shape:expr, $anchors:expr, $context:expr) => {{
        let (scale_x, scale_y, letter_spacing_em, skew_x) = $shape;
        WordmarkTemplateSpec {
            id: ArtisticWordmarkId::$id, display_name: $name, tier: Tier::$tier, length: $length,
            glyph: WordmarkGlyphStyle::$glyph, deform: GlyphDeform::$deform, layout: WordmarkLayout::$layout,
            surface: WordmarkSurface::$surface, linkage: AccentLinkagePolicy::$link, preferred_moods: $moods,
            uppercase: !matches!(ArtisticWordmarkId::$id, ArtisticWordmarkId::VogueHairlineSerif | ArtisticWordmarkId::VintageFilm35mm),
            scale_x, scale_y, letter_spacing_em, skew_x, anchors: $anchors, context: $context,
        }
    }};
}

pub const ARTISTIC_WORDMARK_CATALOG: [WordmarkTemplateSpec; 23] = [
    style!(CyberGlitchSplit, "赛博故障切片", C, (3, 10), MonoTech, DiagonalSlice,
        SingleLine, CyberGlitchRgb, CyberOrDarkLink, M_CYBER | M_DARK,
        (1.04, 1.02, 0.08, -0.16),
        &["glitch", "glitch electronic", "cyberpunk", "故障电子", "赛博朋克"], &["electronic", "electronica", "电子", "电子音乐", "故障电子", "实验电子"]),
    style!(CyberNeonTube, "冷阴极多层霓虹管", C, (3, 10), InlineRetro, None,
        SingleLine, NeonTubeGlow, CyberOrDarkLink, M_CYBER | M_DARK | M_MONO_HI,
        (1.02, 1.06, 0.14, 0.),
        &["neon synth", "霓虹电子"], &[]),
    style!(CyberHudTerminal, "机能模板镂空终端", C, (4, 12), MonoTech, DiagonalSlice,
        FramedCinema, CyberHudScan, CyberOrDarkLink, M_CYBER | M_COOL | M_DARK,
        (1., 1.04, 0.06, 0.),
        &["科幻机能", "赛博工业", "cyber industrial"], &["electronic", "electronica", "电子", "电子音乐", "故障电子", "实验电子"]),
    style!(SynthwaveChrome, "合成波液态铬金属", B, (4, 12), MonoTech, WaveLiquid,
        SingleLine, LiquidChrome, RestrainedNeutral, M_CYBER | M_POP,
        (1.06, 1.08, 0.05, -0.20),
        &["合成波", "synthwave", "retrowave"], &[]),
    style!(NirvanaTallSerif, "修长高定古典衬线", A, (3, 12), TallSerif, None,
        SingleLine, CleanMatte, MonochromeLink, M_MONO_HI | M_MONO_SOFT,
        (0.76, 1.38, 0.04, 0.),
        &["古典", "古典音乐", "classical", "folk", "民谣", "民謠", "singer-songwriter", "jazz", "爵士", "爵士乐", "indie", "独立", "独立音乐", "rock", "摇滚", "摇滚乐"], &[]),
    style!(VogueHairlineSerif, "波浪律动丝带字", B, (3, 12), TallSerif, WaveLiquid,
        SingleLine, VerticalSheen, RestrainedNeutral, M_MONO_SOFT | M_COOL | M_POP,
        (0.9, 1.15, 0.06, 0.),
        &["ambient", "氛围", "dream pop", "梦幻流行", "folk", "民谣", "民謠", "singer-songwriter"], &[]),
    style!(EditorialDropCap, "装饰艺术鎏金缎带", B, (4, 14), TallSerif, None,
        SingleLine, GoldLeafEmboss, RestrainedNeutral, M_WARM | M_COOL | M_MONO_SOFT,
        (1., 1.04, 0.06, 0.),
        &["art deco", "装饰艺术", "jazz", "爵士", "爵士乐", "古典", "古典音乐", "classical"], &[]),
    style!(BowieGeometricStack, "先锋几何双行叠排", A, (4, 18), GeometricSans, None,
        DualLineStack, CleanMatte, RestrainedNeutral, M_POP | M_COOL | M_WARM,
        (0.88, 1.08, 0.06, 0.),
        &["indie", "独立", "独立音乐", "pop", "流行", "流行音乐", "folk", "民谣", "民謠", "singer-songwriter", "rock", "摇滚", "摇滚乐"], &[]),
    style!(UltraThinModern, "折纸锐角光影切割", B, (3, 11), HeavyPoster, PerspectiveWedge,
        SingleLine, FoldedPaper, RestrainedNeutral, M_COOL | M_MONO_SOFT | M_POP,
        (1., 1.04, 0.06, 0.),
        &["origami", "折纸", "几何实验", "experimental geometry"], &[]),
    style!(PunkCutoutRansom, "独立志撕纸拼贴", C, (4, 14), HeavyPoster, DistressedGrunge,
        CutoutBlocks, CleanMatte, RestrainedNeutral, M_WARM | M_MONO_HI | M_POP,
        (1., 1.04, 0.06, 0.),
        &["punk collage", "朋克拼贴", "diy zine"], &["punk", "朋克", "硬核朋克"]),
    style!(InkBrushSlash, "黑红版画反白笔刷", C, (3, 11), ScratchHand, OrganicBrush,
        SingleLine, InkBrushSlash, RestrainedNeutral, M_DARK | M_WARM | M_MONO_HI,
        (1.02, 1.12, 0.05, -0.10),
        &["hardcore punk", "硬核朋克", "反叛版画", "rebel print"], &[]),
    style!(AcDcWarmBevel3d, "哥特棱面熔金浮雕", C, (3, 11), GothicChisel, PerspectiveWedge,
        SingleLine, Bevel3dWarm, RestrainedNeutral, M_POP | M_WARM | M_MONO_SOFT | M_DARK,
        (0.92, 1.24, 0.04, 0.),
        &["heavy metal", "重金属", "重金属音乐", "hard rock", "硬摇滚"], &[]),
    style!(ChromeLiquidMetal, "街头喷漆滴墨涂鸦", C, (3, 10), ScratchHand, OrganicBrush,
        SingleLine, Graffiti, RestrainedNeutral, M_COOL | M_DARK | M_CYBER,
        (1., 1.12, 0.04, -0.12),
        &["street graffiti", "街头涂鸦"], &["hip hop", "hip-hop", "嘻哈", "punk", "朋克", "硬核朋克"]),
    style!(ObsidianCarvedEmboss, "热敏小票复古机打", B, (4, 15), MonoTech, None,
        SingleLine, Receipt, RestrainedNeutral, M_DARK | M_MONO_HI | M_MONO_SOFT,
        (0.84, 1., 0.1, 0.),
        &["模拟复古", "analog retro", "lo-fi tape", "lo-fi 磁带"], &[]),
    style!(VinylArcCrest, "古典黑胶半弧铭标", B, (4, 14), CalligraphySerif, None,
        ArchCrest, VerticalSheen, RestrainedNeutral, M_WARM | M_DARK | M_MONO_SOFT,
        (1., 1.04, 0.06, 0.),
        &["vinyl", "黑胶", "jazz", "爵士", "爵士乐", "古典", "古典音乐", "classical"], &[]),
    style!(VintageFilm35mm, "35mm 暗房双曝光", B, (3, 14), TallSerif, None,
        FramedCinema, VintageHalation, RestrainedNeutral, M_WARM | M_MONO_SOFT | M_COOL,
        (1., 1.04, 0.06, 0.),
        &["电影", "胶片", "film", "cinema", "原声带", "soundtrack"], &[]),
    style!(TechParticleDissolve, "科技粒子消散体", C, (3, 10), MonoTech, None,
        SingleLine, Dissolve, RestrainedNeutral, M_CYBER | M_COOL | M_DARK,
        (1., 1.04, 0.06, 0.),
        &["粒子消散", "particle dissolution", "数字解构", "digital deconstruction"], &["实验电子", "experimental electronic", "experimental electronica"]),
    style!(MoltenLiquidBlob, "液态熔融流体体", C, (3, 10), HeavyPoster, WaveLiquid,
        SingleLine, Molten, RestrainedNeutral, M_COOL | M_CYBER | M_DARK,
        (1., 1.04, 0.06, 0.),
        &["液态迷幻", "acid psychedelia"], &[]),
    style!(FrostIceCrystal, "冰晶霜裂寒霜体", C, (3, 11), CalligraphySerif, None,
        SingleLine, Frost, RestrainedNeutral, M_COOL | M_MONO_HI | M_DARK,
        (1., 1.04, 0.06, 0.),
        &["冰雪", "极地氛围", "polar ambient", "ice crystal"], &[]),
    style!(InfernoEmberFlame, "烈焰余烬灼烧体", C, (3, 9), GothicChisel, PerspectiveWedge,
        SingleLine, Ember, RestrainedNeutral, M_WARM | M_DARK | M_POP,
        (1., 1.04, 0.06, 0.),
        &["火焰主题", "烈焰主题", "火焰", "fire theme", "flame theme"], &["heavy metal", "重金属", "重金属音乐", "hard rock", "硬摇滚"]),
    style!(Retro8bitArcade, "复古 8-Bit 像素街机", C, (2, 8), HeavyPoster, None,
        SingleLine, Arcade, RestrainedNeutral, M_CYBER | M_POP | M_DARK,
        (1., 1.04, 0.06, 0.),
        &["chiptune", "8-bit", "8-bit music", "8位音乐", "芯片音乐"], &[]),
    style!(HolographicPrismFoil, "全息镭射棱镜箔", B, (3, 11), GeometricSans, None,
        SingleLine, Prism, RestrainedNeutral, M_CYBER | M_COOL | M_POP | M_MONO_SOFT,
        (1., 1.04, 0.06, 0.),
        &["未来流行", "future pop", "幻彩电子", "prism electronic"], &[]),
    style!(TechStippleNoise, "科技噪点粒子体", C, (3, 11), HeavyPoster, None,
        SingleLine, Stipple, RestrainedNeutral, M_CYBER | M_DARK | M_COOL,
        (1., 1.04, 0.06, 0.),
        &["颗粒噪声艺术", "granular noise art"], &["实验电子", "experimental electronic", "experimental electronica"]),
];

#[cfg(test)]
pub fn wordmark_spec(id: ArtisticWordmarkId) -> &'static WordmarkTemplateSpec {
    ARTISTIC_WORDMARK_CATALOG.iter().find(|spec| spec.id == id).unwrap()
}

pub const fn preferred_wordmark_height(layout: WordmarkLayout) -> f32 {
    match layout {
        WordmarkLayout::DualLineStack => 106.,
        WordmarkLayout::ArchCrest => 96.,
        WordmarkLayout::FramedCinema => 92.,
        WordmarkLayout::CutoutBlocks => 86.,
        WordmarkLayout::SingleLine => 88.,
    }
}
