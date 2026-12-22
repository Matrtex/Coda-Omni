// Android 统一动态背景感知亮度自适应对比度组件（1:1 对齐 Windows AdaptiveContrast：默认纯白，背景偏白自动微调墨色深度）。

package dev.codaomni.android.ui.components

import androidx.compose.runtime.Immutable
import androidx.compose.ui.graphics.Color
import kotlin.math.roundToInt

@Immutable
data class AdaptiveContrastPalette(
    val isBrightBackdrop: Boolean,
    val luminance: Float,
    val inkPrimary: Color,
    val inkSecondary: Color,
    val inkMuted: Color,
    val trackBg: Color,
    val trackFill: Color,
    val surface: Color,
    val border: Color,
)

object AdaptiveContrast {
    const val BRIGHT_BACKDROP_THRESHOLD = 0.62f

    private val darkBackdropPalette = buildPalette(0.16f)

    fun computeRelativeLuminance(color: Color): Float =
        0.2126f * color.red + 0.7152f * color.green + 0.0722f * color.blue

    fun resolve(luminance: Float): AdaptiveContrastPalette {
        val clamped = luminance.coerceIn(0f, 1f)
        if (clamped < BRIGHT_BACKDROP_THRESHOLD) return darkBackdropPalette
        return buildPalette(clamped)
    }

    private fun buildPalette(lum: Float): AdaptiveContrastPalette {
        val bright = lum >= BRIGHT_BACKDROP_THRESHOLD
        if (!bright) {
            return AdaptiveContrastPalette(
                isBrightBackdrop = false,
                luminance = lum,
                inkPrimary = Color(0xF6FFFFFF),
                inkSecondary = Color(0xB8FFFFFF),
                inkMuted = Color(0x7CFFFFFF),
                trackBg = Color(0x3DFFFFFF),
                trackFill = Color(0xF2FFFFFF),
                surface = Color(0x1CFFFFFF),
                border = Color(0x22FFFFFF),
            )
        }
        val t = ((lum - BRIGHT_BACKDROP_THRESHOLD) / (1f - BRIGHT_BACKDROP_THRESHOLD)).coerceIn(0f, 1f)
        val primaryAlpha = (0xDC + t * (0xF5 - 0xDC)).roundToInt().coerceIn(0xDC, 0xFF)
        val secondaryAlpha = (0xA4 + t * (0xBD - 0xA4)).roundToInt().coerceIn(0xA4, 0xFF)
        val mutedAlpha = (0x74 + t * (0x8B - 0x74)).roundToInt().coerceIn(0x74, 0xFF)
        return AdaptiveContrastPalette(
            isBrightBackdrop = true,
            luminance = lum,
            inkPrimary = Color(red = 0x14, green = 0x16, blue = 0x20, alpha = primaryAlpha),
            inkSecondary = Color(red = 0x18, green = 0x1B, blue = 0x28, alpha = secondaryAlpha),
            inkMuted = Color(red = 0x18, green = 0x1B, blue = 0x28, alpha = mutedAlpha),
            trackBg = Color(0x2E141620),
            trackFill = Color(0xEB141620),
            surface = Color(0x14141620),
            border = Color(0x20141620),
        )
    }
}
