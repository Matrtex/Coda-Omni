// 为每套艺术字声明色域、年代、页面构图和有序语义偏好，字形与联动资格沿用模板目录。
package dev.codaomni.android.ui.screens

import dev.codaomni.android.ui.screens.ArtisticWordmarkId.*
import dev.codaomni.android.ui.screens.DetailEntityKind.*
import dev.codaomni.android.ui.screens.EraAffinity.*
import dev.codaomni.android.ui.screens.ThemeColor.*
import dev.codaomni.android.ui.screens.ThemeSignal.*

// 六列依次为 1970 年前、70 / 80 / 90 年代、千禧十年、2010 年后。
internal enum class EraAffinity(vararg val weights: Float) {
    ARCHIVE(1f, .95f, .64f, .4f, .2f, .1f),
    CLASSIC_ROCK(.45f, 1f, .95f, .76f, .3f, .15f),
    EIGHTIES(.1f, .48f, 1f, .67f, .15f, .05f),
    NINETIES(.05f, .18f, .5f, 1f, .74f, .2f),
    Y2K(.05f, .1f, .2f, .65f, 1f, .54f),
    CONTEMPORARY(.05f, .08f, .1f, .2f, .55f, 1f),
    TIMELESS(.68f, .6f, .54f, .5f, .5f, .53f),
}

internal enum class ThemeColor(
    val hue: Float?,
    val light: Float,
    val saturation: Float,
    val contrast: Float,
    val warmth: Float,
) {
    GRAPHITE(null, .31f, .06f, .72f, 0f),
    PAPER(null, .67f, .15f, .3f, 0f),
    NIGHT(246f, .16f, .33f, .58f, -.35f),
    ELECTRIC(184f, .24f, .76f, .69f, -.75f),
    ULTRAVIOLET(284f, .3f, .8f, .55f, -.42f),
    RUBY(353f, .19f, .64f, .72f, .76f),
    EMBER(19f, .35f, .78f, .6f, .9f),
    OCHRE(36f, .48f, .44f, .42f, .85f),
    GOLDEN(46f, .36f, .5f, .56f, .64f),
    PINK(331f, .57f, .8f, .52f, .4f),
    MOSS(117f, .45f, .47f, .36f, 0f),
    GLACIAL(197f, .72f, .35f, .42f, -.8f),
    COBALT(216f, .45f, .53f, .5f, -.7f),
}

internal class ThemeProfile(
    val color: ThemeColor,
    val era: EraAffinity,
    val kind: DetailEntityKind,
    val idealWidth: IntRange,
    val primary: ThemeSignal,
    val secondary: ThemeSignal,
    val tertiary: ThemeSignal,
)

// 穷举枚举值，新模板缺少画像时直接在编译期报错。
internal val THEME_PROFILES = ArtisticWordmarkId.entries.associateWith { id ->
    when (id) {
        CYBER_GLITCH_SPLIT -> ThemeProfile(ELECTRIC, CONTEMPORARY, ARTIST, 5..16, CYBER, ELECTRONIC, FUTURE)
        CYBER_NEON_TUBE -> ThemeProfile(ULTRAVIOLET, Y2K, PLAYLIST, 4..14, ELECTRONIC, CYBER, DANCE)
        CYBER_HUD_TERMINAL -> ThemeProfile(ELECTRIC, CONTEMPORARY, ALBUM, 5..17, FUTURE, CYBER, INDIE)
        SYNTHWAVE_CHROME -> ThemeProfile(ULTRAVIOLET, EIGHTIES, ALBUM, 4..13, SYNTH, RETRO, ELECTRONIC)
        NIRVANA_TALL_SERIF -> ThemeProfile(GRAPHITE, NINETIES, ARTIST, 4..9, GRUNGE, CLASSICAL, ROCK)
        VOGUE_HAIRLINE_SERIF -> ThemeProfile(GLACIAL, TIMELESS, PLAYLIST, 5..16, AMBIENT, FOLK, LIQUID)
        EDITORIAL_DROP_CAP -> ThemeProfile(GOLDEN, ARCHIVE, ALBUM, 5..18, LUXURY, JAZZ, CLASSICAL)
        BAROQUE_GOLD_LEAF -> ThemeProfile(GOLDEN, TIMELESS, ALBUM, 4..18, CLASSICAL, LUXURY, VINYL)
        REGAL_WIDE_SERIF -> ThemeProfile(EMBER, CLASSIC_ROCK, ARTIST, 3..12, POP, COMIC, RETRO)
        BOWIE_GEOMETRIC_STACK -> ThemeProfile(PAPER, CLASSIC_ROCK, ARTIST, 6..20, INDIE, POP, ROCK)
        ULTRA_THIN_MODERN -> ThemeProfile(PAPER, CONTEMPORARY, ALBUM, 4..13, INDIE, AMBIENT, POP)
        SWISS_ASYMMETRIC_GRID -> ThemeProfile(PINK, CONTEMPORARY, PLAYLIST, 7..21, INDIE, ELECTRONIC, JAZZ)
        KINETIC_SLANT_GROTESK -> ThemeProfile(COBALT, Y2K, PLAYLIST, 4..14, DANCE, ELECTRONIC, POP)
        MINIMAL_MONOLITH_CAPS -> ThemeProfile(GRAPHITE, Y2K, ALBUM, 4..15, DARK, INDIE, AMBIENT)
        KORN_SCRATCH_DARK -> ThemeProfile(GRAPHITE, Y2K, ARTIST, 3..9, DARK, METAL, ROCK)
        GREENDAY_GRUNGE_POSTER -> ThemeProfile(OCHRE, NINETIES, ARTIST, 4..14, ROCK, GRUNGE, PUNK)
        PUNK_CUTOUT_RANSOM -> ThemeProfile(OCHRE, CLASSIC_ROCK, PLAYLIST, 4..15, PUNK, GRUNGE, STREET)
        INK_BRUSH_SLASH -> ThemeProfile(RUBY, NINETIES, ALBUM, 4..15, PUNK, DARK, ROCK)
        ACDC_WARM_BEVEL_3D -> ThemeProfile(EMBER, CLASSIC_ROCK, ARTIST, 3..11, METAL, ROCK, FIRE)
        CHROME_LIQUID_METAL -> ThemeProfile(NIGHT, NINETIES, ARTIST, 4..16, STREET, PUNK, DARK)
        OBSIDIAN_CARVED_EMBOSS -> ThemeProfile(PAPER, Y2K, PLAYLIST, 4..16, RETRO, INDIE, TAPE)
        RHCP_CIRCULAR_EMBLEM -> ThemeProfile(RUBY, NINETIES, ARTIST, 9..24, ROCK, METAL, DANCE)
        VINYL_ARC_CREST -> ThemeProfile(OCHRE, ARCHIVE, ALBUM, 5..19, VINYL, JAZZ, CLASSICAL)
        VINTAGE_FILM_35MM -> ThemeProfile(OCHRE, ARCHIVE, ALBUM, 5..17, FILM, JAZZ, RETRO)
        RETRO_CASSETTE_LABEL -> ThemeProfile(OCHRE, EIGHTIES, PLAYLIST, 5..19, TAPE, RETRO, SYNTH)
        CJK_VERTICAL_SEAL -> ThemeProfile(PAPER, TIMELESS, ARTIST, 3..8, ORIENTAL, INK, FOLK)
        CJK_CALLIGRAPHY_SONG -> ThemeProfile(COBALT, TIMELESS, ALBUM, 3..10, PORCELAIN, ORIENTAL, CLASSICAL)
        CJK_STAGGERED_POETIC -> ThemeProfile(GRAPHITE, TIMELESS, PLAYLIST, 4..10, INK, ORIENTAL, AMBIENT)
        CJK_NEON_TOKYOPOP -> ThemeProfile(ULTRAVIOLET, Y2K, PLAYLIST, 4..14, CYBER, POP, COMIC)
        CJK_RETRO_WOODBLOCK -> ThemeProfile(RUBY, ARCHIVE, ARTIST, 4..7, SEAL, ORIENTAL, RETRO)
        BLOOD_DRIP_HORROR -> ThemeProfile(RUBY, NINETIES, ALBUM, 3..13, HORROR, DARK, METAL)
        TECH_PARTICLE_DISSOLVE -> ThemeProfile(ELECTRIC, CONTEMPORARY, ARTIST, 4..12, DISSOLVE, FUTURE, CYBER)
        MOLTEN_LIQUID_BLOB -> ThemeProfile(COBALT, CLASSIC_ROCK, ALBUM, 3..13, LIQUID, INDIE, ELECTRONIC)
        COMIC_POP_ACTION -> ThemeProfile(PINK, Y2K, PLAYLIST, 3..12, COMIC, POP, DANCE)
        BOTANICAL_LEAF_VINE -> ThemeProfile(MOSS, TIMELESS, PLAYLIST, 4..16, NATURE, FOLK, AMBIENT)
        FROST_ICE_CRYSTAL -> ThemeProfile(GLACIAL, TIMELESS, PLAYLIST, 3..15, FROST, AMBIENT, CLASSICAL)
        INFERNO_EMBER_FLAME -> ThemeProfile(EMBER, CLASSIC_ROCK, ARTIST, 3..13, FIRE, ROCK, METAL)
        RETRO_8BIT_ARCADE -> ThemeProfile(ULTRAVIOLET, EIGHTIES, PLAYLIST, 4..14, ARCADE, RETRO, SYNTH)
        GRAFFITI_BUBBLE_STICKER -> ThemeProfile(PINK, Y2K, PLAYLIST, 3..14, STREET, POP, PUNK)
        HOLOGRAPHIC_PRISM_FOIL -> ThemeProfile(ULTRAVIOLET, CONTEMPORARY, ALBUM, 4..16, POP, FUTURE, DANCE)
        TECH_STIPPLE_NOISE -> ThemeProfile(NIGHT, CONTEMPORARY, ALBUM, 3..17, STIPPLE, FUTURE, ELECTRONIC)
    }
}
