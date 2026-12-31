// 详情页常规标题与封面色板，海报与控件仅使用通过对比校验的同一计划。
package dev.codaomni.android.ui.screens

import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.codaomni.android.ui.components.AdaptiveContrast
import dev.codaomni.android.ui.components.AdaptiveContrastPalette

internal data class ArtistTonePalette(
    val canvasTop: Color,
    val canvasBottom: Color,
    val portraitTopLuminance: Float,
    val contrast: AdaptiveContrastPalette,
    val primaryButtonBg: Color,
    val primaryButtonFg: Color,
) {
    fun withPoster(plan: RenderPlan?) = if (plan == null) this else copy(
        primaryButtonBg = plan.colors.button,
        primaryButtonFg = neutralOn(plan.colors.button),
    )
}

internal fun neutralOn(bg: Color) =
    if (computeContrastRatio(Color.White, bg) > computeContrastRatio(Color.Black, bg)) Color.White else Color.Black

internal data class PosterColors(val ink: Color, val button: Color, val backdrop: Color)

internal fun posterColors(mode: InkMode, backdrop: Color, hue: Float?): PosterColors {
    val neutral = neutralOn(backdrop)
    val fixed = mode.hue
    val linked = when {
        mode == InkMode.MULTI || hue == null -> null
        fixed == null -> hue
        circularHueDistance(fixed, hue) <= 20f -> fixed
        else -> null
    }
    fun tune(h: Float?): Color {
        if (h == null) return neutral
        for (i in 0..22) {
            val light = if (neutral == Color.White) .52f + .02f * i else .48f - .02f * i
            val c = Color.hsl(h, .75f, light)
            if (computeContrastRatio(c, backdrop) >= 4.5f && computeContrastRatio(c, neutralOn(c)) >= 4.5f) return c
        }
        return neutral
    }
    val ink = when (mode) {
        InkMode.MULTI, InkMode.NEUTRAL -> neutral
        else -> tune(fixed ?: linked)
    }
    return PosterColors(ink, tune(linked), backdrop)
}

@Composable
internal fun rememberDetailTonePalette(cover: ImageBitmap?, isLight: Boolean) =
    remember(cover, isLight) { baseTone(analyzeCoverMood(cover, isLight), isLight) }

internal fun baseTone(analysis: CoverMoodAnalysis, isLight: Boolean): ArtistTonePalette {
    val saturation = analysis.dominantSat
    val light = analysis.dominantLight
    val mono = saturation < .11f
    val dark = analysis.mood == CoverVisualMood.DARK_DRAMATIC || analysis.mood == CoverVisualMood.NEON_CYBER
    val canvas = when {
        !analysis.fromArtwork -> if (isLight) Color(0xFFE9EBEF) else Color(0xFF1C1E24)
        mono -> Color.hsl(analysis.dominantHue, saturation * .42f, light.coerceIn(.08f, if (isLight) .78f else .30f))
        dark -> Color.hsl(analysis.dominantHue, (saturation * .78f).coerceIn(.18f, .54f), light.coerceIn(.10f, .28f))
        else -> Color.hsl(analysis.dominantHue, (saturation * .80f).coerceIn(.16f, .56f), light.coerceIn(.22f, .72f))
    }
    val ink = neutralOn(canvas)
    val bright = ink == Color.Black
    val contrast = AdaptiveContrast.resolve(if (bright) .8f else .16f).copy(
        inkPrimary = ink, inkSecondary = ink,
    )
    return ArtistTonePalette(
        canvas, lerp(canvas, if (bright) Color.White else Color.Black, .16f),
        analysis.portraitTopLuminance, contrast, ink, neutralOn(ink),
    )
}

@Composable
internal fun ArtistHeroTitleText(
    title: String,
    tone: ArtistTonePalette,
    artist: Boolean,
    compact: Boolean,
    waiting: Boolean,
    plan: RenderPlan?,
) {
    val density = LocalDensity.current
    when {
        waiting -> Box(
            Modifier.size(116.dp, 12.dp).background(tone.contrast.inkPrimary.copy(alpha = .16f), CircleShape)
                .semantics { contentDescription = title },
        )
        plan != null -> Image(
            bitmap = plan.bitmap,
            contentDescription = title,
            contentScale = ContentScale.None,
            modifier = with(density) { Modifier.size(plan.bitmap.width.toDp(), plan.bitmap.height.toDp()) },
        )
        else -> {
            val size = when {
                compact -> 24
                artist -> 34
                else -> 30
            }
            Text(
                text = title,
                color = tone.contrast.inkPrimary,
                fontSize = size.sp,
                lineHeight = (size * 1.18f).sp,
                fontWeight = FontWeight.SemiBold,
                textAlign = TextAlign.Center,
                maxLines = 2,
                overflow = TextOverflow.Ellipsis,
                modifier = Modifier.fillMaxWidth(),
            )
        }
    }
}
