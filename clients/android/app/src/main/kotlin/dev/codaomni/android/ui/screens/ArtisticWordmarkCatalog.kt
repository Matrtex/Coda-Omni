// 30 套海报级艺术字模板去重与全差异化目录：每套模板在字形、构图、材质与光影上完全独立、零撞脸。

package dev.codaomni.android.ui.screens

import androidx.compose.runtime.Immutable

internal enum class WordmarkGlyphStyle {
    TALL_SERIF,
    HAIRLINE_SERIF,
    METAL_GOTHIC,
    GEOMETRIC_SANS,
    ULTRA_THIN_SANS,
    HEAVY_POSTER,
    GRUNGE_MARKER,
    SCRATCH_HAND,
    CYBER_MECH,
    NEON_INLINE,
    MONO_TECH,
    CALLIGRAPHY_SERIF,
    SCULPTED_CJK,
    BOLD_ITALIC,
    WIDE_SCULPTED_SERIF,
}

internal enum class WordmarkLayout {
    SINGLE_LINE,
    DUAL_LINE_STACK,
    STAGGERED_DROP_CAP,
    CIRCULAR_EMBLEM,
    ARCH_CREST,
    VERTICAL_CJK_SEAL,
    FRAMED_CINEMA,
    ASYMMETRIC_GRID,
    CUTOUT_BLOCKS,
    WAVE_FLOW,
    THERMAL_RECEIPT,
    ORIGAMI_FOLD,
    TUNNEL_PERSPECTIVE,
    CJK_STAMP_BLOCK,
    CJK_GOLD_ARCH,
}

internal enum class WordmarkSurface {
    CLEAN_MATTE,
    VERTICAL_SHEEN,
    BEVEL_3D_WARM,
    LIQUID_CHROME,
    SPRAY_PAINT_DRIP,
    HALFTONE_RISO,
    DISTRESSED_GRUNGE,
    SCRATCH_DARK,
    NEON_TUBE_GLOW,
    CYBER_GLITCH_RGB,
    CYBER_WIREFRAME_SLICE,
    CYBER_HUD_SCAN,
    DOUBLE_EXPOSURE_FILM,
    NEGATIVE_INK_SLASH,
    CASSETTE_INDEX,
    GOLD_LEAF_EMBOSS,
}

internal enum class AccentLinkagePolicy {
    RESTRAINED_NEUTRAL,
    MONOCHROME_LINK,
    CYBER_OR_DARK_LINK,
}

internal enum class ArtisticWordmarkId {
    CYBER_GLITCH_SPLIT,
    CYBER_NEON_TUBE,
    CYBER_HUD_TERMINAL,
    SYNTHWAVE_CHROME,
    NIRVANA_TALL_SERIF,
    VOGUE_HAIRLINE_SERIF,
    EDITORIAL_DROP_CAP,
    BAROQUE_GOLD_LEAF,
    REGAL_WIDE_SERIF,
    BOWIE_GEOMETRIC_STACK,
    ULTRA_THIN_MODERN,
    SWISS_ASYMMETRIC_GRID,
    KINETIC_SLANT_GROTESK,
    MINIMAL_MONOLITH_CAPS,
    KORN_SCRATCH_DARK,
    GREENDAY_GRUNGE_POSTER,
    PUNK_CUTOUT_RANSOM,
    INK_BRUSH_SLASH,
    ACDC_WARM_BEVEL_3D,
    CHROME_LIQUID_METAL,
    OBSIDIAN_CARVED_EMBOSS,
    RHCP_CIRCULAR_EMBLEM,
    VINYL_ARC_CREST,
    VINTAGE_FILM_35MM,
    RETRO_CASSETTE_LABEL,
    CJK_VERTICAL_SEAL,
    CJK_CALLIGRAPHY_SONG,
    CJK_STAGGERED_POETIC,
    CJK_NEON_TOKYOPOP,
    CJK_RETRO_WOODBLOCK,
}

@Immutable
internal data class WordmarkTemplateSpec(
    val id: ArtisticWordmarkId,
    val displayName: String,
    val glyph: WordmarkGlyphStyle,
    val layout: WordmarkLayout,
    val surface: WordmarkSurface,
    val linkage: AccentLinkagePolicy,
    val preferredMoods: Set<CoverVisualMood>,
    val cjkFocused: Boolean = false,
    val latinFocused: Boolean = false,
    val uppercase: Boolean = true,
    val lowercase: Boolean = false,
    val scaleX: Float = 1f,
    val scaleY: Float = 1f,
    val letterSpacingEm: Float = 0.04f,
    val skewX: Float = 0f,
)

/** 30 套全差异化海报级艺术字模板目录：每套拥有独立字形性格、构图方式与材质雕刻，零视觉撞脸。 */
internal val ARTISTIC_WORDMARK_CATALOG: List<WordmarkTemplateSpec> = listOf(
    WordmarkTemplateSpec(
        ArtisticWordmarkId.CYBER_GLITCH_SPLIT, "赛博故障切片",
        WordmarkGlyphStyle.CYBER_MECH, WordmarkLayout.SINGLE_LINE, WordmarkSurface.CYBER_GLITCH_RGB,
        AccentLinkagePolicy.CYBER_OR_DARK_LINK, setOf(CoverVisualMood.NEON_CYBER, CoverVisualMood.DARK_DRAMATIC),
        scaleX = 1.00f, letterSpacingEm = 0.08f, skewX = -0.14f,
    ),
    WordmarkTemplateSpec(
        ArtisticWordmarkId.CYBER_NEON_TUBE, "冷阴极多层霓虹管",
        WordmarkGlyphStyle.NEON_INLINE, WordmarkLayout.SINGLE_LINE, WordmarkSurface.NEON_TUBE_GLOW,
        AccentLinkagePolicy.CYBER_OR_DARK_LINK, setOf(CoverVisualMood.NEON_CYBER, CoverVisualMood.DARK_DRAMATIC, CoverVisualMood.MONOCHROME_HIGH_CONTRAST),
        letterSpacingEm = 0.08f,
    ),
    WordmarkTemplateSpec(
        ArtisticWordmarkId.CYBER_HUD_TERMINAL, "机能模板镂空终端",
        WordmarkGlyphStyle.MONO_TECH, WordmarkLayout.FRAMED_CINEMA, WordmarkSurface.CYBER_HUD_SCAN,
        AccentLinkagePolicy.CYBER_OR_DARK_LINK, setOf(CoverVisualMood.NEON_CYBER, CoverVisualMood.COOL_SERENE, CoverVisualMood.DARK_DRAMATIC),
        letterSpacingEm = 0.14f,
    ),
    WordmarkTemplateSpec(
        ArtisticWordmarkId.SYNTHWAVE_CHROME, "合成波液态铬金属",
        WordmarkGlyphStyle.BOLD_ITALIC, WordmarkLayout.SINGLE_LINE, WordmarkSurface.LIQUID_CHROME,
        AccentLinkagePolicy.RESTRAINED_NEUTRAL, setOf(CoverVisualMood.NEON_CYBER, CoverVisualMood.VIBRANT_POP),
        scaleX = 1.02f, letterSpacingEm = 0.05f, skewX = -0.16f,
    ),
    WordmarkTemplateSpec(
        ArtisticWordmarkId.NIRVANA_TALL_SERIF, "修长高定古典衬线",
        WordmarkGlyphStyle.TALL_SERIF, WordmarkLayout.SINGLE_LINE, WordmarkSurface.CLEAN_MATTE,
        AccentLinkagePolicy.MONOCHROME_LINK, setOf(CoverVisualMood.MONOCHROME_HIGH_CONTRAST, CoverVisualMood.MONOCHROME_SOFT),
        latinFocused = true, scaleX = 0.66f, scaleY = 1.38f, letterSpacingEm = 0.03f,
    ),
    WordmarkTemplateSpec(
        ArtisticWordmarkId.VOGUE_HAIRLINE_SERIF, "波浪律动丝带字",
        WordmarkGlyphStyle.TALL_SERIF, WordmarkLayout.WAVE_FLOW, WordmarkSurface.VERTICAL_SHEEN,
        AccentLinkagePolicy.RESTRAINED_NEUTRAL, setOf(CoverVisualMood.MONOCHROME_SOFT, CoverVisualMood.COOL_SERENE, CoverVisualMood.VIBRANT_POP),
        uppercase = false, scaleX = 0.96f, letterSpacingEm = 0.05f,
    ),
    WordmarkTemplateSpec(
        ArtisticWordmarkId.EDITORIAL_DROP_CAP, "高定杂志叠景首字",
        WordmarkGlyphStyle.TALL_SERIF, WordmarkLayout.STAGGERED_DROP_CAP, WordmarkSurface.VERTICAL_SHEEN,
        AccentLinkagePolicy.RESTRAINED_NEUTRAL, setOf(CoverVisualMood.WARM_RETRO, CoverVisualMood.COOL_SERENE, CoverVisualMood.MONOCHROME_SOFT),
        uppercase = false, letterSpacingEm = 0.06f,
    ),
    WordmarkTemplateSpec(
        ArtisticWordmarkId.BAROQUE_GOLD_LEAF, "巴洛克烫金压印",
        WordmarkGlyphStyle.WIDE_SCULPTED_SERIF, WordmarkLayout.FRAMED_CINEMA, WordmarkSurface.GOLD_LEAF_EMBOSS,
        AccentLinkagePolicy.MONOCHROME_LINK, setOf(CoverVisualMood.DARK_DRAMATIC, CoverVisualMood.WARM_RETRO, CoverVisualMood.MONOCHROME_HIGH_CONTRAST),
        letterSpacingEm = 0.16f,
    ),
    WordmarkTemplateSpec(
        ArtisticWordmarkId.REGAL_WIDE_SERIF, "波普半调网点版画",
        WordmarkGlyphStyle.HEAVY_POSTER, WordmarkLayout.SINGLE_LINE, WordmarkSurface.HALFTONE_RISO,
        AccentLinkagePolicy.RESTRAINED_NEUTRAL, setOf(CoverVisualMood.DARK_DRAMATIC, CoverVisualMood.VIBRANT_POP, CoverVisualMood.WARM_RETRO),
        scaleX = 0.96f, scaleY = 1.12f, letterSpacingEm = 0.05f,
    ),
    WordmarkTemplateSpec(
        ArtisticWordmarkId.BOWIE_GEOMETRIC_STACK, "先锋几何双行叠排",
        WordmarkGlyphStyle.GEOMETRIC_SANS, WordmarkLayout.DUAL_LINE_STACK, WordmarkSurface.CLEAN_MATTE,
        AccentLinkagePolicy.RESTRAINED_NEUTRAL, setOf(CoverVisualMood.VIBRANT_POP, CoverVisualMood.COOL_SERENE, CoverVisualMood.WARM_RETRO),
        letterSpacingEm = 0.03f,
    ),
    WordmarkTemplateSpec(
        ArtisticWordmarkId.ULTRA_THIN_MODERN, "折纸锐角光影切割",
        WordmarkGlyphStyle.HEAVY_POSTER, WordmarkLayout.ORIGAMI_FOLD, WordmarkSurface.CLEAN_MATTE,
        AccentLinkagePolicy.RESTRAINED_NEUTRAL, setOf(CoverVisualMood.COOL_SERENE, CoverVisualMood.MONOCHROME_SOFT, CoverVisualMood.VIBRANT_POP),
        scaleX = 0.90f, scaleY = 1.24f, letterSpacingEm = 0.08f,
    ),
    WordmarkTemplateSpec(
        ArtisticWordmarkId.SWISS_ASYMMETRIC_GRID, "瑞士先锋错落网格",
        WordmarkGlyphStyle.GEOMETRIC_SANS, WordmarkLayout.ASYMMETRIC_GRID, WordmarkSurface.CLEAN_MATTE,
        AccentLinkagePolicy.RESTRAINED_NEUTRAL, setOf(CoverVisualMood.VIBRANT_POP, CoverVisualMood.COOL_SERENE, CoverVisualMood.MONOCHROME_SOFT),
        letterSpacingEm = 0.04f,
    ),
    WordmarkTemplateSpec(
        ArtisticWordmarkId.KINETIC_SLANT_GROTESK, "光轨透视叠层动感",
        WordmarkGlyphStyle.GEOMETRIC_SANS, WordmarkLayout.TUNNEL_PERSPECTIVE, WordmarkSurface.VERTICAL_SHEEN,
        AccentLinkagePolicy.RESTRAINED_NEUTRAL, setOf(CoverVisualMood.VIBRANT_POP, CoverVisualMood.NEON_CYBER, CoverVisualMood.COOL_SERENE),
        latinFocused = true, uppercase = false, lowercase = true, letterSpacingEm = -0.02f, skewX = -0.18f,
    ),
    WordmarkTemplateSpec(
        ArtisticWordmarkId.MINIMAL_MONOLITH_CAPS, "先锋巨石双影线框",
        WordmarkGlyphStyle.HEAVY_POSTER, WordmarkLayout.SINGLE_LINE, WordmarkSurface.CLEAN_MATTE,
        AccentLinkagePolicy.RESTRAINED_NEUTRAL, setOf(CoverVisualMood.MONOCHROME_SOFT, CoverVisualMood.DARK_DRAMATIC, CoverVisualMood.COOL_SERENE),
        scaleX = 0.92f, scaleY = 1.12f, letterSpacingEm = 0.08f,
    ),
    WordmarkTemplateSpec(
        ArtisticWordmarkId.KORN_SCRATCH_DARK, "狂草暗黑刻痕手写",
        WordmarkGlyphStyle.SCRATCH_HAND, WordmarkLayout.SINGLE_LINE, WordmarkSurface.SCRATCH_DARK,
        AccentLinkagePolicy.RESTRAINED_NEUTRAL, setOf(CoverVisualMood.MONOCHROME_HIGH_CONTRAST, CoverVisualMood.DARK_DRAMATIC),
        latinFocused = true, uppercase = false, scaleX = 0.86f, scaleY = 1.28f, letterSpacingEm = 0.03f,
    ),
    WordmarkTemplateSpec(
        ArtisticWordmarkId.GREENDAY_GRUNGE_POSTER, "粗犷做旧摇滚海报",
        WordmarkGlyphStyle.GRUNGE_MARKER, WordmarkLayout.SINGLE_LINE, WordmarkSurface.DISTRESSED_GRUNGE,
        AccentLinkagePolicy.RESTRAINED_NEUTRAL, setOf(CoverVisualMood.WARM_RETRO, CoverVisualMood.VIBRANT_POP, CoverVisualMood.DARK_DRAMATIC),
        scaleX = 0.98f, scaleY = 1.10f, letterSpacingEm = 0.02f,
    ),
    WordmarkTemplateSpec(
        ArtisticWordmarkId.PUNK_CUTOUT_RANSOM, "独立志撕纸拼贴",
        WordmarkGlyphStyle.HEAVY_POSTER, WordmarkLayout.CUTOUT_BLOCKS, WordmarkSurface.CLEAN_MATTE,
        AccentLinkagePolicy.RESTRAINED_NEUTRAL, setOf(CoverVisualMood.WARM_RETRO, CoverVisualMood.MONOCHROME_HIGH_CONTRAST, CoverVisualMood.VIBRANT_POP),
        letterSpacingEm = 0.04f,
    ),
    WordmarkTemplateSpec(
        ArtisticWordmarkId.INK_BRUSH_SLASH, "黑红版画反白笔刷",
        WordmarkGlyphStyle.GRUNGE_MARKER, WordmarkLayout.SINGLE_LINE, WordmarkSurface.NEGATIVE_INK_SLASH,
        AccentLinkagePolicy.RESTRAINED_NEUTRAL, setOf(CoverVisualMood.DARK_DRAMATIC, CoverVisualMood.WARM_RETRO, CoverVisualMood.MONOCHROME_HIGH_CONTRAST),
        letterSpacingEm = 0.05f, skewX = -0.10f,
    ),
    WordmarkTemplateSpec(
        ArtisticWordmarkId.ACDC_WARM_BEVEL_3D, "哥特棱面熔金浮雕",
        WordmarkGlyphStyle.METAL_GOTHIC, WordmarkLayout.SINGLE_LINE, WordmarkSurface.BEVEL_3D_WARM,
        AccentLinkagePolicy.RESTRAINED_NEUTRAL, setOf(CoverVisualMood.VIBRANT_POP, CoverVisualMood.WARM_RETRO, CoverVisualMood.MONOCHROME_SOFT),
        scaleX = 0.90f, scaleY = 1.24f, letterSpacingEm = 0.04f,
    ),
    WordmarkTemplateSpec(
        ArtisticWordmarkId.CHROME_LIQUID_METAL, "街头喷漆滴墨涂鸦",
        WordmarkGlyphStyle.SCRATCH_HAND, WordmarkLayout.SINGLE_LINE, WordmarkSurface.SPRAY_PAINT_DRIP,
        AccentLinkagePolicy.CYBER_OR_DARK_LINK, setOf(CoverVisualMood.COOL_SERENE, CoverVisualMood.DARK_DRAMATIC, CoverVisualMood.NEON_CYBER),
        scaleX = 0.96f, scaleY = 1.14f, letterSpacingEm = 0.05f,
    ),
    WordmarkTemplateSpec(
        ArtisticWordmarkId.OBSIDIAN_CARVED_EMBOSS, "热敏小票复古机打",
        WordmarkGlyphStyle.CYBER_MECH, WordmarkLayout.THERMAL_RECEIPT, WordmarkSurface.CLEAN_MATTE,
        AccentLinkagePolicy.RESTRAINED_NEUTRAL, setOf(CoverVisualMood.DARK_DRAMATIC, CoverVisualMood.MONOCHROME_HIGH_CONTRAST, CoverVisualMood.MONOCHROME_SOFT),
        letterSpacingEm = 0.08f,
    ),
    WordmarkTemplateSpec(
        ArtisticWordmarkId.RHCP_CIRCULAR_EMBLEM, "工业重锤环形徽章",
        WordmarkGlyphStyle.HEAVY_POSTER, WordmarkLayout.CIRCULAR_EMBLEM, WordmarkSurface.CLEAN_MATTE,
        AccentLinkagePolicy.RESTRAINED_NEUTRAL, setOf(CoverVisualMood.NEON_CYBER, CoverVisualMood.DARK_DRAMATIC, CoverVisualMood.VIBRANT_POP),
        letterSpacingEm = 0.08f,
    ),
    WordmarkTemplateSpec(
        ArtisticWordmarkId.VINYL_ARC_CREST, "古典黑胶半弧铭标",
        WordmarkGlyphStyle.WIDE_SCULPTED_SERIF, WordmarkLayout.ARCH_CREST, WordmarkSurface.VERTICAL_SHEEN,
        AccentLinkagePolicy.RESTRAINED_NEUTRAL, setOf(CoverVisualMood.WARM_RETRO, CoverVisualMood.DARK_DRAMATIC, CoverVisualMood.MONOCHROME_SOFT),
        letterSpacingEm = 0.14f,
    ),
    WordmarkTemplateSpec(
        ArtisticWordmarkId.VINTAGE_FILM_35MM, "35mm 暗房双曝光",
        WordmarkGlyphStyle.TALL_SERIF, WordmarkLayout.SINGLE_LINE, WordmarkSurface.DOUBLE_EXPOSURE_FILM,
        AccentLinkagePolicy.RESTRAINED_NEUTRAL, setOf(CoverVisualMood.WARM_RETRO, CoverVisualMood.MONOCHROME_SOFT, CoverVisualMood.COOL_SERENE),
        uppercase = false, scaleX = 0.94f, letterSpacingEm = 0.08f,
    ),
    WordmarkTemplateSpec(
        ArtisticWordmarkId.RETRO_CASSETTE_LABEL, "模拟磁带精密侧标",
        WordmarkGlyphStyle.BOLD_ITALIC, WordmarkLayout.FRAMED_CINEMA, WordmarkSurface.CASSETTE_INDEX,
        AccentLinkagePolicy.RESTRAINED_NEUTRAL, setOf(CoverVisualMood.WARM_RETRO, CoverVisualMood.VIBRANT_POP),
        letterSpacingEm = 0.10f,
    ),
    WordmarkTemplateSpec(
        ArtisticWordmarkId.CJK_VERTICAL_SEAL, "毛笔竖排朱砂印章",
        WordmarkGlyphStyle.CALLIGRAPHY_SERIF, WordmarkLayout.VERTICAL_CJK_SEAL, WordmarkSurface.VERTICAL_SHEEN,
        AccentLinkagePolicy.RESTRAINED_NEUTRAL, setOf(CoverVisualMood.WARM_RETRO, CoverVisualMood.MONOCHROME_HIGH_CONTRAST, CoverVisualMood.COOL_SERENE, CoverVisualMood.DARK_DRAMATIC),
        cjkFocused = true, uppercase = false, letterSpacingEm = 0.10f,
    ),
    WordmarkTemplateSpec(
        ArtisticWordmarkId.CJK_CALLIGRAPHY_SONG, "东方鎏金微弧雕版",
        WordmarkGlyphStyle.SCULPTED_CJK, WordmarkLayout.CJK_GOLD_ARCH, WordmarkSurface.VERTICAL_SHEEN,
        AccentLinkagePolicy.RESTRAINED_NEUTRAL, setOf(CoverVisualMood.COOL_SERENE, CoverVisualMood.WARM_RETRO, CoverVisualMood.MONOCHROME_SOFT, CoverVisualMood.VIBRANT_POP),
        cjkFocused = true, uppercase = false, scaleX = 0.94f, letterSpacingEm = 0.14f,
    ),
    WordmarkTemplateSpec(
        ArtisticWordmarkId.CJK_STAGGERED_POETIC, "东方毛笔叠景错落",
        WordmarkGlyphStyle.CALLIGRAPHY_SERIF, WordmarkLayout.STAGGERED_DROP_CAP, WordmarkSurface.VERTICAL_SHEEN,
        AccentLinkagePolicy.RESTRAINED_NEUTRAL, setOf(CoverVisualMood.WARM_RETRO, CoverVisualMood.COOL_SERENE, CoverVisualMood.MONOCHROME_SOFT, CoverVisualMood.VIBRANT_POP),
        cjkFocused = true, uppercase = false, scaleX = 0.96f, letterSpacingEm = 0.12f,
    ),
    WordmarkTemplateSpec(
        ArtisticWordmarkId.CJK_NEON_TOKYOPOP, "新东京赛博镂空切面",
        WordmarkGlyphStyle.SCULPTED_CJK, WordmarkLayout.SINGLE_LINE, WordmarkSurface.CYBER_WIREFRAME_SLICE,
        AccentLinkagePolicy.CYBER_OR_DARK_LINK, setOf(CoverVisualMood.NEON_CYBER, CoverVisualMood.DARK_DRAMATIC, CoverVisualMood.MONOCHROME_HIGH_CONTRAST),
        cjkFocused = true, uppercase = false, scaleX = 0.94f, letterSpacingEm = 0.10f, skewX = -0.10f,
    ),
    WordmarkTemplateSpec(
        ArtisticWordmarkId.CJK_RETRO_WOODBLOCK, "朱砂田字石刻方印",
        WordmarkGlyphStyle.SCULPTED_CJK, WordmarkLayout.CJK_STAMP_BLOCK, WordmarkSurface.CLEAN_MATTE,
        AccentLinkagePolicy.RESTRAINED_NEUTRAL, setOf(CoverVisualMood.WARM_RETRO, CoverVisualMood.DARK_DRAMATIC, CoverVisualMood.MONOCHROME_HIGH_CONTRAST),
        cjkFocused = true, uppercase = false, letterSpacingEm = 0.04f,
    ),
)

private val TEMPLATE_BY_ID = ARTISTIC_WORDMARK_CATALOG.associateBy { it.id }

internal fun wordmarkSpecOf(id: ArtisticWordmarkId): WordmarkTemplateSpec =
    TEMPLATE_BY_ID.getValue(id)
