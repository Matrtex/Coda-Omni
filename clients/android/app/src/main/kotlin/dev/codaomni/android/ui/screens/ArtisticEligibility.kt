// 严格区分字形覆盖和主题证据，避免仅凭暗色或高反差封面误选强装饰。
package dev.codaomni.android.ui.screens

import androidx.compose.ui.graphics.Color
import dev.codaomni.android.ui.screens.ArtisticWordmarkId.*
import dev.codaomni.android.ui.screens.ThemeSignal.*

internal fun ArtisticWordmarkId.accepts(context: ArtisticThemeContext): Boolean {
    val text = context.text
    val limit = when (text.script) {
        TitleScript.LATIN -> latinLimit
        TitleScript.CJK -> cjkLimit
        TitleScript.MIXED -> mixedLimit
        TitleScript.OTHER -> 0
    }
    if (text.normalized.length !in 1..limit) return false
    val signals = context.semantics
    fun strong(vararg keys: ThemeSignal) = keys.any { (signals[it] ?: 0f) >= .85f }
    if (strong(FOLK, INK) && this in setOf(BLOOD_DRIP_HORROR, KORN_SCRATCH_DARK, INFERNO_EMBER_FLAME)) return false
    return when (this) {
        BLOOD_DRIP_HORROR -> strong(HORROR, METAL, DARK)
        INFERNO_EMBER_FLAME -> strong(FIRE)
        COMIC_POP_ACTION -> strong(COMIC)
        RETRO_8BIT_ARCADE -> strong(ARCADE)
        CYBER_GLITCH_SPLIT, CYBER_NEON_TUBE, CYBER_HUD_TERMINAL, CJK_NEON_TOKYOPOP -> strong(CYBER, SYNTH)
        SYNTHWAVE_CHROME -> strong(SYNTH, ELECTRONIC)
        KORN_SCRATCH_DARK, ACDC_WARM_BEVEL_3D -> strong(METAL, ROCK, GRUNGE)
        GREENDAY_GRUNGE_POSTER, PUNK_CUTOUT_RANSOM, INK_BRUSH_SLASH -> strong(PUNK, ROCK, GRUNGE)
        BOTANICAL_LEAF_VINE -> strong(NATURE, FOLK)
        FROST_ICE_CRYSTAL -> strong(FROST)
        GRAFFITI_BUBBLE_STICKER -> strong(STREET)
        TECH_PARTICLE_DISSOLVE, TECH_STIPPLE_NOISE -> strong(FUTURE, STIPPLE, DISSOLVE)
        MOLTEN_LIQUID_BLOB -> strong(LIQUID)
        else -> true
    }
}

internal fun ArtisticWordmarkId.signatureColor(): Color? = when (this) {
    BLOOD_DRIP_HORROR, INK_BRUSH_SLASH, CJK_RETRO_WOODBLOCK -> Color(0xFFDD2342)
    INFERNO_EMBER_FLAME, ACDC_WARM_BEVEL_3D -> Color(0xFFFF762B)
    CYBER_GLITCH_SPLIT, CYBER_NEON_TUBE, CYBER_HUD_TERMINAL, CJK_NEON_TOKYOPOP -> Color(0xFF23DEEB)
    BOTANICAL_LEAF_VINE -> Color(0xFF55B276)
    FROST_ICE_CRYSTAL, CJK_CALLIGRAPHY_SONG -> Color(0xFF6CBFFF)
    BAROQUE_GOLD_LEAF, COMIC_POP_ACTION -> Color(0xFFFFBA39)
    else -> null
}
