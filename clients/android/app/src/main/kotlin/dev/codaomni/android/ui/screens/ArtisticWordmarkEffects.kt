// 海报级艺术字原生 Canvas 开源展示字体装配、自动缩放与通用材质光影分发管线。

package dev.codaomni.android.ui.screens

import android.graphics.Canvas
import android.graphics.LinearGradient
import android.graphics.Paint
import android.graphics.Shader
import android.graphics.Typeface
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.graphics.toArgb
import kotlin.math.abs

internal data class WordmarkRenderPalette(
    val primaryInk: Color,
    val secondaryInk: Color,
    val accentColor: Color,
    val canvasBackdrop: Color,
    val isBrightBackdrop: Boolean,
    val accentLinked: Boolean,
)

/** 按模板字形性格与语种装配内置 SIL OFL / Apache-2.0 展示字体（自动区分中英文）。 */
internal fun createWordmarkTypeface(style: WordmarkGlyphStyle, sampleText: String = ""): Typeface =
    ArtisticWordmarkFonts.resolve(style, sampleText)

internal fun createBaseTextPaint(
    spec: WordmarkTemplateSpec,
    textSizePx: Float,
    sampleText: String = "",
): Paint = Paint(Paint.ANTI_ALIAS_FLAG or Paint.SUBPIXEL_TEXT_FLAG).apply {
    typeface = createWordmarkTypeface(spec.glyph, sampleText)
    textSize = textSizePx
    textAlign = Paint.Align.CENTER
    letterSpacing = spec.letterSpacingEm
    textScaleX = spec.scaleX
    if (spec.skewX != 0f) textSkewX = spec.skewX
}

/** 二分求最大适配字号，保证任意长度标题完整落入安全区不裁切。 */
internal fun fitTextSizePx(
    text: String,
    spec: WordmarkTemplateSpec,
    maxWidthPx: Float,
    minSizePx: Float,
    maxSizePx: Float,
): Float {
    if (text.isBlank()) return minSizePx
    val probe = createBaseTextPaint(spec, maxSizePx, text)
    if (probe.measureText(text) <= maxWidthPx) return maxSizePx
    // 窄屏上的长单词即使换行也可能超过最小字号的可用宽度，噪点体优先保证整词可见。
    var lo = if (spec.surface == WordmarkSurface.TECH_STIPPLE_NOISE) 1f else minSizePx
    var hi = maxSizePx
    repeat(10) {
        val mid = (lo + hi) * 0.5f
        probe.textSize = mid
        if (probe.measureText(text) <= maxWidthPx) lo = mid else hi = mid
    }
    return lo
}

internal fun formatWordmarkText(raw: String, spec: WordmarkTemplateSpec): String {
    val clean = raw.trim().replace(Regex("\\s+"), " ")
    return when {
        spec.lowercase -> clean.lowercase()
        spec.uppercase -> clean.uppercase()
        else -> clean
    }
}

/** 将标题按视觉平衡智能拆为两行（对齐先锋几何双行叠排与瑞士错落网格）。 */
internal fun splitBalancedTwoLines(text: String): Pair<String, String> {
    val words = text.split(' ').filter { it.isNotBlank() }
    if (words.size == 2) return words[0] to words[1]
    if (words.size > 2) {
        var bestIdx = 1
        var bestDiff = Int.MAX_VALUE
        for (i in 1 until words.size) {
            val left = words.subList(0, i).joinToString(" ")
            val right = words.subList(i, words.size).joinToString(" ")
            val diff = abs(left.length - right.length)
            if (diff < bestDiff) {
                bestDiff = diff
                bestIdx = i
            }
        }
        return words.subList(0, bestIdx).joinToString(" ") to
            words.subList(bestIdx, words.size).joinToString(" ")
    }
    if (text.length >= 4) {
        val mid = (text.length + 1) / 2
        return text.substring(0, mid) to text.substring(mid)
    }
    return text to ""
}

/** 统一单行材质特效分发入口。 */
internal fun drawStyledTextLine(
    canvas: Canvas,
    text: String,
    cx: Float,
    baselineY: Float,
    textSizePx: Float,
    spec: WordmarkTemplateSpec,
    palette: WordmarkRenderPalette,
    density: Float,
    seedHash: Long,
) {
    if (text.isBlank()) return
    when (spec.surface) {
        WordmarkSurface.BEVEL_3D_WARM ->
            drawChiseledBevel3dWarmText(canvas, text, cx, baselineY, textSizePx, spec, density)
        WordmarkSurface.LIQUID_CHROME ->
            drawLiquidChromeText(canvas, text, cx, baselineY, textSizePx, spec, palette, density)
        WordmarkSurface.SPRAY_PAINT_DRIP ->
            drawSprayPaintDripText(canvas, text, cx, baselineY, textSizePx, spec, palette, density, seedHash)
        WordmarkSurface.HALFTONE_RISO ->
            drawHalftoneRisographText(canvas, text, cx, baselineY, textSizePx, spec, palette, density)
        WordmarkSurface.GOLD_LEAF_EMBOSS ->
            drawGoldLeafEmbossText(canvas, text, cx, baselineY, textSizePx, spec, density)
        WordmarkSurface.CYBER_GLITCH_RGB ->
            drawCyberGlitchText(canvas, text, cx, baselineY, textSizePx, spec, palette, density)
        WordmarkSurface.TOKYO_SIGNBOARD_CYBER ->
            drawTokyoSignboardCyberText(canvas, text, cx, baselineY, textSizePx, spec, palette, density)
        WordmarkSurface.NEON_TUBE_GLOW ->
            drawNeonTubeText(canvas, text, cx, baselineY, textSizePx, spec, palette, density)
        WordmarkSurface.CYBER_HUD_SCAN ->
            drawCyberHudText(canvas, text, cx, baselineY, textSizePx, spec, palette, density)
        WordmarkSurface.SCRATCH_DARK ->
            drawScratchHandText(canvas, text, cx, baselineY, textSizePx, spec, palette, density, seedHash)
        WordmarkSurface.DISTRESSED_GRUNGE ->
            drawDistressedGrungeText(canvas, text, cx, baselineY, textSizePx, spec, palette, density, seedHash)
        WordmarkSurface.NEGATIVE_INK_SLASH ->
            drawNegativeInkSlashText(canvas, text, cx, baselineY, textSizePx, spec, density, seedHash)
        WordmarkSurface.DOUBLE_EXPOSURE_FILM ->
            drawDoubleExposureFilmText(canvas, text, cx, baselineY, textSizePx, spec, palette, density)
        WordmarkSurface.BLOOD_DRIP_HORROR ->
            drawBloodDripHorrorText(canvas, text, cx, baselineY, textSizePx, spec, density, seedHash)
        WordmarkSurface.TECH_PARTICLE_DISSOLVE ->
            drawTechParticleDissolveText(canvas, text, cx, baselineY, textSizePx, spec, palette, density, seedHash)
        WordmarkSurface.MOLTEN_LIQUID_BLOB ->
            drawMoltenLiquidBlobText(canvas, text, cx, baselineY, textSizePx, spec, palette, density, seedHash)
        WordmarkSurface.COMIC_POP_ACTION ->
            drawComicPopActionText(canvas, text, cx, baselineY, textSizePx, spec, density, seedHash)
        WordmarkSurface.BOTANICAL_LEAF_VINE ->
            drawBotanicalLeafVineText(canvas, text, cx, baselineY, textSizePx, spec, density, seedHash)
        WordmarkSurface.FROST_ICE_CRYSTAL ->
            drawFrostIceCrystalText(canvas, text, cx, baselineY, textSizePx, spec, density, seedHash)
        WordmarkSurface.INFERNO_EMBER_FLAME ->
            drawInfernoEmberFlameText(canvas, text, cx, baselineY, textSizePx, spec, density, seedHash)
        WordmarkSurface.RETRO_8BIT_ARCADE ->
            drawRetro8BitArcadeText(canvas, text, cx, baselineY, textSizePx, spec, palette, density)
        WordmarkSurface.GRAFFITI_BUBBLE_STICKER ->
            drawGraffitiBubbleStickerText(canvas, text, cx, baselineY, textSizePx, spec, density)
        WordmarkSurface.HOLOGRAPHIC_PRISM_FOIL ->
            drawHolographicPrismFoilText(canvas, text, cx, baselineY, textSizePx, spec, density)
        WordmarkSurface.TECH_STIPPLE_NOISE ->
            drawTechStippleNoiseText(canvas, text, cx, baselineY, textSizePx, spec, palette, density, seedHash)
        WordmarkSurface.CASSETTE_INDEX,
        WordmarkSurface.CLEAN_MATTE ->
            drawCleanMatteText(canvas, text, cx, baselineY, textSizePx, spec, palette, density)
        WordmarkSurface.VERTICAL_SHEEN ->
            drawVerticalSheenText(canvas, text, cx, baselineY, textSizePx, spec, palette, density)
    }
}

private fun drawCleanMatteText(
    canvas: Canvas,
    text: String,
    cx: Float,
    baselineY: Float,
    textSizePx: Float,
    spec: WordmarkTemplateSpec,
    palette: WordmarkRenderPalette,
    density: Float,
) {
    val ink = if (palette.accentLinked) palette.accentColor else palette.primaryInk
    val paint = createBaseTextPaint(spec, textSizePx, text).apply {
        color = ink.toArgb()
        val shadowCol = if (palette.isBrightBackdrop) Color.White.copy(alpha = 0.40f) else Color.Black.copy(alpha = 0.54f)
        setShadowLayer(4.2f * density, 0f, 1.8f * density, shadowCol.toArgb())
    }
    canvas.drawText(text, cx, baselineY, paint)
}

private fun drawVerticalSheenText(
    canvas: Canvas,
    text: String,
    cx: Float,
    baselineY: Float,
    textSizePx: Float,
    spec: WordmarkTemplateSpec,
    palette: WordmarkRenderPalette,
    density: Float,
) {
    val topCol = if (palette.accentLinked) lerp(palette.accentColor, Color.White, 0.22f) else palette.primaryInk
    val botCol = if (palette.accentLinked) palette.accentColor else palette.secondaryInk
    val shadowPaint = createBaseTextPaint(spec, textSizePx, text).apply {
        color = (if (palette.isBrightBackdrop) Color.White.copy(alpha = 0.30f) else Color.Black.copy(alpha = 0.48f)).toArgb()
    }
    canvas.drawText(text, cx, baselineY + 1.6f * density, shadowPaint)

    val paint = createBaseTextPaint(spec, textSizePx, text).apply {
        shader = LinearGradient(
            cx, baselineY - textSizePx * 0.85f,
            cx, baselineY + textSizePx * 0.14f,
            intArrayOf(topCol.toArgb(), botCol.toArgb()),
            floatArrayOf(0f, 1f),
            Shader.TileMode.CLAMP,
        )
    }
    canvas.drawText(text, cx, baselineY, paint)
}
