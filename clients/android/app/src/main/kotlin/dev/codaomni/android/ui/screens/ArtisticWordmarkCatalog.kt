// 歌手海报固定编号与准入表，编号沿用原设计稿，删项后不重排。
package dev.codaomni.android.ui.screens

import dev.codaomni.android.ui.screens.Anchor.*
import dev.codaomni.android.ui.screens.CoverVisualMood.*
import dev.codaomni.android.ui.screens.InkMode.*
import dev.codaomni.android.ui.screens.ThemeColor.*
import dev.codaomni.android.ui.screens.Tier.*
import dev.codaomni.android.ui.screens.WordmarkGlyphStyle.*

internal enum class Tier(val threshold: Int) { A(6200), B(7200), C(8400) }

internal enum class InkMode(val hue: Float? = null) {
    NEUTRAL, TINT, MULTI, RED(351f), GOLD(46f), AMBER(32f), ICE(197f), FIRE(19f),
}

internal enum class ThemeColor(val hue: Float?, val light: Float, val contrast: Float) {
    COBALT(216f, .45f, .5f),
    ELECTRIC(184f, .24f, .69f),
    EMBER(19f, .35f, .6f),
    GLACIAL(197f, .72f, .42f),
    GOLDEN(46f, .36f, .56f),
    GRAPHITE(null, .31f, .72f),
    NIGHT(246f, .16f, .58f),
    OCHRE(36f, .48f, .42f),
    PAPER(null, .67f, .3f),
    RUBY(353f, .19f, .72f),
    ULTRAVIOLET(284f, .3f, .55f),
}

internal enum class WordmarkGlyphStyle(val file: String) {
    BOLD_ITALIC("audiowide.ttf"),
    CYBER_MECH("coda_orbitron_extrabold.ttf"),
    GEOMETRIC_SANS("coda_syne_extrabold.ttf"),
    GRUNGE_MARKER("permanent_marker.ttf"),
    HEAVY_POSTER("bungee.ttf"),
    METAL_GOTHIC("metal_mania.ttf"),
    MONO_TECH("major_mono.ttf"),
    NEON_INLINE("monoton.ttf"),
    SCRATCH_HAND("sedgwick_brush.ttf"),
    TALL_SERIF("abril_fatface.ttf"),
    WIDE_SCULPTED_SERIF("coda_cinzel_bold.ttf"),
}

internal enum class ArtisticWordmarkId(
    val number: Int,
    val displayName: String,
    val tier: Tier,
    val length: IntRange,
    val glyph: WordmarkGlyphStyle,
    val ink: InkMode,
    val target: ThemeColor,
    val moods: Set<CoverVisualMood>,
    val anchors: Set<Anchor>,
    val context: Set<Anchor> = emptySet(),
) {
    CYBER_GLITCH_SPLIT(1, "赛博故障切片", C, 3..10, CYBER_MECH, MULTI, ELECTRIC,
        setOf(NEON_CYBER, DARK_DRAMATIC), setOf(GLITCH), setOf(ELECTRONIC)),
    CYBER_NEON_TUBE(2, "冷阴极多层霓虹管", C, 3..10, NEON_INLINE, TINT, ULTRAVIOLET,
        setOf(NEON_CYBER, DARK_DRAMATIC, MONOCHROME_HIGH_CONTRAST), setOf(NEON)),
    CYBER_HUD_TERMINAL(3, "机能模板镂空终端", C, 4..12, MONO_TECH, TINT, ELECTRIC,
        setOf(NEON_CYBER, COOL_SERENE, DARK_DRAMATIC), setOf(TECH), setOf(ELECTRONIC)),
    SYNTHWAVE_CHROME(4, "合成波液态铬金属", B, 4..12, BOLD_ITALIC, MULTI, ULTRAVIOLET,
        setOf(NEON_CYBER, VIBRANT_POP), setOf(SYNTH)),
    NIRVANA_TALL_SERIF(5, "修长高定古典衬线", A, 3..12, TALL_SERIF, TINT, GRAPHITE,
        setOf(MONOCHROME_HIGH_CONTRAST, MONOCHROME_SOFT), setOf(CLASSICAL, FOLK, JAZZ, INDIE, ROCK)),
    VOGUE_HAIRLINE_SERIF(6, "波浪律动丝带字", B, 3..12, TALL_SERIF, TINT, GLACIAL,
        setOf(MONOCHROME_SOFT, COOL_SERENE, VIBRANT_POP), setOf(AMBIENT, DREAM, FOLK)),
    EDITORIAL_DROP_CAP(7, "装饰艺术鎏金缎带", B, 4..14, TALL_SERIF, GOLD, GOLDEN,
        setOf(WARM_RETRO, COOL_SERENE, MONOCHROME_SOFT), setOf(DECO, JAZZ, CLASSICAL)),
    BOWIE_GEOMETRIC_STACK(10, "先锋几何双行叠排", A, 4..18, GEOMETRIC_SANS, NEUTRAL, PAPER,
        setOf(VIBRANT_POP, COOL_SERENE, WARM_RETRO), setOf(INDIE, POP, FOLK, ROCK)),
    ULTRA_THIN_MODERN(11, "折纸锐角光影切割", B, 3..11, HEAVY_POSTER, NEUTRAL, PAPER,
        setOf(COOL_SERENE, MONOCHROME_SOFT, VIBRANT_POP), setOf(ORIGAMI, GEOMETRY)),
    PUNK_CUTOUT_RANSOM(17, "独立志撕纸拼贴", C, 4..14, HEAVY_POSTER, NEUTRAL, OCHRE,
        setOf(WARM_RETRO, MONOCHROME_HIGH_CONTRAST, VIBRANT_POP), setOf(ZINE), setOf(PUNK)),
    INK_BRUSH_SLASH(18, "黑红版画反白笔刷", C, 3..11, GRUNGE_MARKER, RED, RUBY,
        setOf(DARK_DRAMATIC, WARM_RETRO, MONOCHROME_HIGH_CONTRAST), setOf(HARDCORE, PRINT)),
    ACDC_WARM_BEVEL_3D(19, "哥特棱面熔金浮雕", C, 3..11, METAL_GOTHIC, AMBER, EMBER,
        setOf(VIBRANT_POP, WARM_RETRO, MONOCHROME_SOFT, DARK_DRAMATIC), setOf(METAL, HARD_ROCK)),
    CHROME_LIQUID_METAL(20, "街头喷漆滴墨涂鸦", C, 3..10, SCRATCH_HAND, TINT, NIGHT,
        setOf(COOL_SERENE, DARK_DRAMATIC, NEON_CYBER), setOf(GRAFFITI), setOf(HIPHOP, PUNK)),
    OBSIDIAN_CARVED_EMBOSS(21, "热敏小票复古机打", B, 4..15, CYBER_MECH, NEUTRAL, PAPER,
        setOf(DARK_DRAMATIC, MONOCHROME_HIGH_CONTRAST, MONOCHROME_SOFT), setOf(ANALOG, TAPE)),
    VINYL_ARC_CREST(23, "古典黑胶半弧铭标", B, 4..14, WIDE_SCULPTED_SERIF, NEUTRAL, OCHRE,
        setOf(WARM_RETRO, DARK_DRAMATIC, MONOCHROME_SOFT), setOf(VINYL, JAZZ, CLASSICAL)),
    VINTAGE_FILM_35MM(24, "35mm 暗房双曝光", B, 3..14, TALL_SERIF, MULTI, OCHRE,
        setOf(WARM_RETRO, MONOCHROME_SOFT, COOL_SERENE), setOf(FILM, SOUNDTRACK)),
    TECH_PARTICLE_DISSOLVE(32, "科技粒子消散体", C, 3..10, CYBER_MECH, TINT, ELECTRIC,
        setOf(NEON_CYBER, COOL_SERENE, DARK_DRAMATIC), setOf(PARTICLE, DIGITAL), setOf(EXPERIMENTAL)),
    MOLTEN_LIQUID_BLOB(33, "液态熔融流体体", C, 3..10, HEAVY_POSTER, MULTI, COBALT,
        setOf(COOL_SERENE, NEON_CYBER, DARK_DRAMATIC), setOf(ACID)),
    FROST_ICE_CRYSTAL(36, "冰晶霜裂寒霜体", C, 3..11, WIDE_SCULPTED_SERIF, ICE, GLACIAL,
        setOf(COOL_SERENE, MONOCHROME_HIGH_CONTRAST, DARK_DRAMATIC), setOf(FROST)),
    INFERNO_EMBER_FLAME(37, "烈焰余烬灼烧体", C, 3..9, METAL_GOTHIC, FIRE, EMBER,
        setOf(WARM_RETRO, DARK_DRAMATIC, VIBRANT_POP), setOf(FLAME), setOf(METAL, HARD_ROCK)),
    RETRO_8BIT_ARCADE(38, "复古 8-Bit 像素街机", C, 2..8, HEAVY_POSTER, MULTI, ULTRAVIOLET,
        setOf(NEON_CYBER, VIBRANT_POP, DARK_DRAMATIC), setOf(CHIP)),
    HOLOGRAPHIC_PRISM_FOIL(40, "全息镭射棱镜箔", B, 3..11, GEOMETRIC_SANS, MULTI, ULTRAVIOLET,
        setOf(NEON_CYBER, COOL_SERENE, VIBRANT_POP, MONOCHROME_SOFT), setOf(FUTURE, PRISM)),
    TECH_STIPPLE_NOISE(41, "科技噪点粒子体", C, 3..11, HEAVY_POSTER, MULTI, NIGHT,
        setOf(NEON_CYBER, DARK_DRAMATIC, COOL_SERENE), setOf(NOISE), setOf(EXPERIMENTAL)),
}
