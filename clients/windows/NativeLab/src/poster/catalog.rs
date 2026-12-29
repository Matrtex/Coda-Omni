// 30 套海报级艺术字模板模块化目录：强性格展示字体 × 字形级轮廓变形 × 9 种海报构图 × 16 种雕刻材质 × 克制点缀色联动。
use super::mood::CoverVisualMood;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum WordmarkGlyphStyle {
    TallSerif,
    HairlineSerif,
    GeometricSans,
    UltraThinSans,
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
    TornScratch,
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
    StaggeredDropCap,
    CircularEmblem,
    ArchCrest,
    VerticalCjkSeal,
    FramedCinema,
    AsymmetricGrid,
    CutoutBlocks,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum WordmarkSurface {
    CleanMatte,
    VerticalSheen,
    Bevel3dWarm,
    LiquidChrome,
    DistressedGrunge,
    ScratchDark,
    NeonTubeGlow,
    CyberGlitchRgb,
    CyberWireframeSlice,
    CyberHudScan,
    VintageHalation,
    InkBrushSlash,
    LetterpressObi,
    CassetteIndex,
    GoldLeafEmboss,
    ObsidianCarved,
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
    CyberGlitchSplit = 0,
    CyberNeonTube = 1,
    CyberHudTerminal = 2,
    SynthwaveChrome = 3,
    NirvanaTallSerif = 4,
    VogueHairlineSerif = 5,
    EditorialDropCap = 6,
    BaroqueGoldLeaf = 7,
    RegalWideSerif = 8,
    BowieGeometricStack = 9,
    UltraThinModern = 10,
    SwissAsymmetricGrid = 11,
    KineticSlantGrotesk = 12,
    MinimalMonolithCaps = 13,
    KornScratchDark = 14,
    GreenDayGrungePoster = 15,
    PunkCutoutRansom = 16,
    InkBrushSlash = 17,
    AcDcWarmBevel3d = 18,
    ChromeLiquidMetal = 19,
    ObsidianCarvedEmboss = 20,
    RhcpCircularEmblem = 21,
    VinylArcCrest = 22,
    VintageFilm35mm = 23,
    RetroCassetteLabel = 24,
    CjkVerticalSeal = 25,
    CjkCalligraphySong = 26,
    CjkStaggeredPoetic = 27,
    CjkNeonTokyoPop = 28,
    CjkRetroWoodblock = 29,
}

#[derive(Clone, Copy, Debug)]
pub struct WordmarkTemplateSpec {
    pub id: ArtisticWordmarkId,
    pub display_name: &'static str,
    pub glyph: WordmarkGlyphStyle,
    pub deform: GlyphDeform,
    pub layout: WordmarkLayout,
    pub surface: WordmarkSurface,
    pub linkage: AccentLinkagePolicy,
    pub preferred_moods: u8,
    pub cjk_focused: bool,
    pub latin_focused: bool,
    pub uppercase: bool,
    pub lowercase: bool,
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

const CJK: u8 = 1;
const LAT: u8 = 2;
const UP: u8 = 4;

#[allow(clippy::too_many_arguments)]
const fn tmpl(
    id: ArtisticWordmarkId,
    display_name: &'static str,
    glyph: WordmarkGlyphStyle,
    deform: GlyphDeform,
    layout: WordmarkLayout,
    surface: WordmarkSurface,
    linkage: AccentLinkagePolicy,
    preferred_moods: u8,
    flags: u8,
    scale_x: f32,
    scale_y: f32,
    letter_spacing_em: f32,
    skew_x: f32,
) -> WordmarkTemplateSpec {
    WordmarkTemplateSpec {
        id,
        display_name,
        glyph,
        deform,
        layout,
        surface,
        linkage,
        preferred_moods,
        cjk_focused: (flags & CJK) != 0,
        latin_focused: (flags & LAT) != 0,
        uppercase: (flags & UP) != 0,
        lowercase: false,
        scale_x,
        scale_y,
        letter_spacing_em,
        skew_x,
    }
}

use AccentLinkagePolicy as P;
use ArtisticWordmarkId as Id;
use GlyphDeform as D;
use WordmarkGlyphStyle as G;
use WordmarkLayout as L;
use WordmarkSurface as S;

/// 30 套精选海报级艺术字模板全集：每套均配备强性格展示字体与字形级轮廓变形，彻底告别规整系统字。
pub const ARTISTIC_WORDMARK_CATALOG: [WordmarkTemplateSpec; 30] = [
    tmpl(Id::CyberGlitchSplit, "赛博故障切片", G::MonoTech, D::DiagonalSlice, L::SingleLine, S::CyberGlitchRgb, P::CyberOrDarkLink, M_CYBER | M_DARK, UP, 1.04, 1.02, 0.08, -0.16),
    tmpl(Id::CyberNeonTube, "冷阴极玻璃霓虹管", G::InlineRetro, D::None, L::SingleLine, S::NeonTubeGlow, P::CyberOrDarkLink, M_CYBER | M_DARK | M_MONO_HI, UP, 1.02, 1.06, 0.14, 0.0),
    tmpl(Id::CyberHudTerminal, "机能模板雷达终端", G::MonoTech, D::DiagonalSlice, L::FramedCinema, S::CyberHudScan, P::CyberOrDarkLink, M_CYBER | M_COOL | M_DARK, UP, 1.0, 1.0, 0.16, 0.0),
    tmpl(Id::SynthwaveChrome, "合成波液态地平线铬", G::MonoTech, D::WaveLiquid, L::SingleLine, S::LiquidChrome, P::RestrainedNeutral, M_CYBER | M_POP, UP, 1.06, 1.08, 0.05, -0.20),
    tmpl(Id::NirvanaTallSerif, "修长高定古典衬线", G::TallSerif, D::None, L::SingleLine, S::CleanMatte, P::MonochromeLink, M_MONO_HI | M_MONO_SOFT, LAT | UP, 0.66, 1.46, 0.03, 0.0),
    tmpl(Id::VogueHairlineSerif, "高定装饰刀锋衬线", G::HairlineSerif, D::None, L::SingleLine, S::VerticalSheen, P::RestrainedNeutral, M_MONO_SOFT | M_COOL | M_POP, UP, 0.84, 1.24, 0.24, 0.0),
    tmpl(Id::EditorialDropCap, "高定杂志叠景首字", G::CalligraphySerif, D::None, L::StaggeredDropCap, S::VerticalSheen, P::RestrainedNeutral, M_WARM | M_COOL | M_MONO_SOFT, 0, 1.0, 1.04, 0.10, 0.0),
    tmpl(Id::BaroqueGoldLeaf, "巴洛克雕花烫金压印", G::CalligraphySerif, D::PerspectiveWedge, L::FramedCinema, S::GoldLeafEmboss, P::MonochromeLink, M_DARK | M_WARM | M_MONO_HI, UP, 1.0, 1.06, 0.16, 0.0),
    tmpl(Id::RegalWideSerif, "帝国铭碑雕花宽衬线", G::CalligraphySerif, D::None, L::SingleLine, S::VerticalSheen, P::RestrainedNeutral, M_DARK | M_COOL | M_MONO_SOFT, UP, 1.06, 1.0, 0.22, 0.0),
    tmpl(Id::BowieGeometricStack, "极简装饰双行叠排", G::GeometricSans, D::None, L::DualLineStack, S::CleanMatte, P::RestrainedNeutral, M_POP | M_COOL | M_WARM, UP, 0.88, 1.08, 0.06, 0.0),
    tmpl(Id::UltraThinModern, "装饰艺术纤细美术馆体", G::UltraThinSans, D::None, L::SingleLine, S::CleanMatte, P::RestrainedNeutral, M_COOL | M_MONO_SOFT | M_POP, UP, 0.94, 1.14, 0.30, 0.0),
    tmpl(Id::SwissAsymmetricGrid, "瑞士粗细对比错落网格", G::HeavyPoster, D::None, L::AsymmetricGrid, S::CleanMatte, P::RestrainedNeutral, M_POP | M_COOL | M_MONO_SOFT, UP, 1.0, 1.0, 0.05, 0.0),
    tmpl(Id::KineticSlantGrotesk, "动感斜切残影叠层", G::MonoTech, D::PerspectiveWedge, L::SingleLine, S::VerticalSheen, P::RestrainedNeutral, M_POP | M_CYBER | M_COOL, LAT | UP, 1.02, 1.04, 0.02, -0.22),
    tmpl(Id::MinimalMonolithCaps, "巨石镂空双影雕塑", G::HeavyPoster, D::PerspectiveWedge, L::SingleLine, S::CleanMatte, P::RestrainedNeutral, M_MONO_SOFT | M_DARK | M_COOL, UP, 0.90, 1.18, 0.12, 0.0),
    tmpl(Id::KornScratchDark, "狂草暗黑撕裂刻痕", G::ScratchHand, D::TornScratch, L::SingleLine, S::ScratchDark, P::RestrainedNeutral, M_MONO_HI | M_DARK, LAT, 0.90, 1.26, 0.07, 0.0),
    tmpl(Id::GreenDayGrungePoster, "粗犷做旧撕裂海报", G::HeavyPoster, D::DistressedGrunge, L::SingleLine, S::DistressedGrunge, P::RestrainedNeutral, M_WARM | M_POP | M_DARK, UP, 1.02, 1.10, 0.03, 0.0),
    tmpl(Id::PunkCutoutRansom, "地下摇滚撕纸拼贴", G::HeavyPoster, D::DistressedGrunge, L::CutoutBlocks, S::CleanMatte, P::RestrainedNeutral, M_WARM | M_MONO_HI | M_POP, UP, 1.0, 1.0, 0.04, 0.0),
    tmpl(Id::InkBrushSlash, "狂野干笔飞白扫墨", G::ScratchHand, D::OrganicBrush, L::SingleLine, S::InkBrushSlash, P::RestrainedNeutral, M_DARK | M_WARM | M_MONO_HI, 0, 1.02, 1.12, 0.05, -0.10),
    tmpl(Id::AcDcWarmBevel3d, "哥特棱面熔金浮雕", G::GothicChisel, D::PerspectiveWedge, L::SingleLine, S::Bevel3dWarm, P::RestrainedNeutral, M_POP | M_WARM | M_MONO_SOFT, UP, 0.92, 1.24, 0.04, 0.0),
    tmpl(Id::ChromeLiquidMetal, "液态水银雕塑铬", G::HeavyPoster, D::WaveLiquid, L::SingleLine, S::LiquidChrome, P::RestrainedNeutral, M_COOL | M_DARK | M_CYBER, UP, 0.96, 1.16, 0.06, 0.0),
    tmpl(Id::ObsidianCarvedEmboss, "黑曜石哥特阴刻浮雕", G::GothicChisel, D::None, L::SingleLine, S::ObsidianCarved, P::RestrainedNeutral, M_DARK | M_MONO_HI, 0, 1.0, 1.16, 0.12, 0.0),
    tmpl(Id::RhcpCircularEmblem, "环形徽章星芒图腾", G::HeavyPoster, D::None, L::CircularEmblem, S::CleanMatte, P::RestrainedNeutral, M_CYBER | M_DARK | M_POP, UP, 1.0, 1.0, 0.08, 0.0),
    tmpl(Id::VinylArcCrest, "黑胶唱片半弧铭标", G::CalligraphySerif, D::None, L::ArchCrest, S::VerticalSheen, P::RestrainedNeutral, M_WARM | M_DARK | M_MONO_SOFT, UP, 1.0, 1.0, 0.14, 0.0),
    tmpl(Id::VintageFilm35mm, "35mm 银盐雕花字幕", G::TallSerif, D::None, L::FramedCinema, S::VintageHalation, P::RestrainedNeutral, M_WARM | M_MONO_SOFT | M_COOL, 0, 0.92, 1.06, 0.12, 0.0),
    tmpl(Id::RetroCassetteLabel, "复古波普磁带侧标", G::InlineRetro, D::None, L::FramedCinema, S::CassetteIndex, P::RestrainedNeutral, M_WARM | M_POP, UP, 1.0, 1.04, 0.12, 0.0),
    tmpl(Id::CjkVerticalSeal, "中文竖排行楷朱砂印章", G::ScratchHand, D::OrganicBrush, L::VerticalCjkSeal, S::VerticalSheen, P::RestrainedNeutral, M_WARM | M_MONO_HI | M_COOL | M_DARK, CJK, 1.0, 1.0, 0.14, 0.0),
    tmpl(Id::CjkCalligraphySong, "高定碑刻飞白魏书", G::CalligraphySerif, D::OrganicBrush, L::SingleLine, S::VerticalSheen, P::RestrainedNeutral, M_COOL | M_WARM | M_MONO_SOFT | M_POP, CJK, 0.88, 1.16, 0.26, 0.0),
    tmpl(Id::CjkStaggeredPoetic, "东方狂草叠景错落", G::ScratchHand, D::OrganicBrush, L::StaggeredDropCap, S::VerticalSheen, P::RestrainedNeutral, M_WARM | M_COOL | M_MONO_SOFT | M_POP, CJK, 0.92, 1.06, 0.18, 0.0),
    tmpl(Id::CjkNeonTokyoPop, "新东京赛博斜切镂空", G::HeavyPoster, D::DiagonalSlice, L::SingleLine, S::CyberWireframeSlice, P::CyberOrDarkLink, M_CYBER | M_DARK | M_MONO_HI, CJK, 0.92, 1.06, 0.10, -0.10),
    tmpl(Id::CjkRetroWoodblock, "东方木刻做旧黑胶侧标", G::CalligraphySerif, D::DistressedGrunge, L::FramedCinema, S::LetterpressObi, P::RestrainedNeutral, M_WARM | M_DARK | M_MONO_HI, CJK, 0.84, 1.20, 0.24, 0.0),
];

pub const fn wordmark_spec(id: ArtisticWordmarkId) -> &'static WordmarkTemplateSpec {
    &ARTISTIC_WORDMARK_CATALOG[id as usize]
}

/// 按构图类型返回桌面端艺术字画布最优高度（DIP），兼顾高挑衬线、双行叠排、环形徽章与中文竖排舒展比例。
pub const fn preferred_wordmark_height(layout: WordmarkLayout) -> f32 {
    match layout {
        WordmarkLayout::CircularEmblem => 122.0,
        WordmarkLayout::VerticalCjkSeal => 116.0,
        WordmarkLayout::DualLineStack => 106.0,
        WordmarkLayout::AsymmetricGrid => 98.0,
        WordmarkLayout::ArchCrest => 96.0,
        WordmarkLayout::StaggeredDropCap => 98.0,
        WordmarkLayout::FramedCinema => 92.0,
        WordmarkLayout::CutoutBlocks => 86.0,
        WordmarkLayout::SingleLine => 88.0,
    }
}
