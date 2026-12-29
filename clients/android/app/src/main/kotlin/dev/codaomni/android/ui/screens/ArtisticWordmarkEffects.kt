// 海报级艺术字原生 Canvas 开源展示字体装配、自动缩放与雕版拓印/银盐胶片/写意扫墨/黑曜石光影管线。

package dev.codaomni.android.ui.screens

import android.graphics.Canvas
import android.graphics.DiscretePathEffect
import android.graphics.LinearGradient
import android.graphics.Paint
import android.graphics.Path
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
    var lo = minSizePx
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

/** 统一单行特效分发入口。 */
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
        WordmarkSurface.GOLD_LEAF_EMBOSS ->
            drawGoldLeafEmbossText(canvas, text, cx, baselineY, textSizePx, spec, density)
        WordmarkSurface.CYBER_GLITCH_RGB ->
            drawCyberGlitchText(canvas, text, cx, baselineY, textSizePx, spec, palette, density)
        WordmarkSurface.CYBER_WIREFRAME_SLICE ->
            drawCyberWireframeSliceText(canvas, text, cx, baselineY, textSizePx, spec, palette, density)
        WordmarkSurface.NEON_TUBE_GLOW ->
            drawNeonTubeText(canvas, text, cx, baselineY, textSizePx, spec, palette, density)
        WordmarkSurface.CYBER_HUD_SCAN ->
            drawCyberHudText(canvas, text, cx, baselineY, textSizePx, spec, palette, density)
        WordmarkSurface.SCRATCH_DARK ->
            drawScratchHandText(canvas, text, cx, baselineY, textSizePx, spec, palette, density, seedHash)
        WordmarkSurface.DISTRESSED_GRUNGE ->
            drawDistressedGrungeText(canvas, text, cx, baselineY, textSizePx, spec, palette, density, seedHash)
        WordmarkSurface.INK_BRUSH_SLASH ->
            drawInkBrushSlashText(canvas, text, cx, baselineY, textSizePx, spec, palette, density, seedHash)
        WordmarkSurface.VINTAGE_HALATION ->
            drawVintageSilverFilmText(canvas, text, cx, baselineY, textSizePx, spec, palette, density)
        WordmarkSurface.LETTERPRESS_OBI ->
            drawLetterpressWoodblockText(canvas, text, cx, baselineY, textSizePx, spec, palette, density, seedHash)
        WordmarkSurface.CASSETTE_INDEX,
        WordmarkSurface.CLEAN_MATTE ->
            drawCleanMatteText(canvas, text, cx, baselineY, textSizePx, spec, palette, density)
        WordmarkSurface.OBSIDIAN_CARVED ->
            drawObsidianCarvedText(canvas, text, cx, baselineY, textSizePx, spec, palette, density)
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

/** 东方雕版石拓印痕（Path 级微凿边 + 打凹受光 + 碑拓飞白细纹，彻底呈现手工版画质感）。 */
private fun drawLetterpressWoodblockText(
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
    val measurePaint = createBaseTextPaint(spec, textSizePx, text).apply { textAlign = Paint.Align.LEFT }
    val widths = FloatArray(text.length)
    measurePaint.getTextWidths(text, widths)
    val totalW = widths.sum()
    var cursorX = cx - totalW * 0.5f

    val inkTop = if (palette.isBrightBackdrop) Color(0xFF1F1B18) else Color(0xFFF4EFE6)
    val inkBot = if (palette.isBrightBackdrop) Color(0xFF3E352D) else Color(0xFFD3C9B8)
    val pressPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        color = Color.Black.copy(alpha = if (palette.isBrightBackdrop) 0.24f else 0.72f).toArgb()
        pathEffect = DiscretePathEffect(2.8f * density, 0.55f * density)
    }
    val carvedPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        pathEffect = DiscretePathEffect(2.6f * density, 0.60f * density)
        shader = LinearGradient(
            cx, baselineY - textSizePx * 0.82f,
            cx, baselineY + textSizePx * 0.14f,
            intArrayOf(inkTop.toArgb(), inkBot.toArgb()),
            floatArrayOf(0f, 1f),
            Shader.TileMode.CLAMP,
        )
    }
    val stoneVoid = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        color = palette.canvasBackdrop.copy(alpha = 0.62f).toArgb()
        strokeWidth = 0.75f * density
    }
    val glyphPath = Path()

    for (i in text.indices) {
        val ch = text[i].toString()
        val cw = widths[i]
        if (ch.isNotBlank()) {
            val h = fnv1a64("wood:$seedHash:$i:$ch")
            val tilt = ((((h and 0xFF).toInt() / 255f) - 0.5f) * 3.2f)
            val dy = ((((h ushr 8) and 0xFF).toInt() / 255f) - 0.5f) * 2.2f * density

            canvas.save()
            canvas.translate(cursorX + cw * 0.5f, baselineY + dy)
            canvas.rotate(tilt)
            glyphPath.reset()
            measurePaint.getTextPath(ch, 0, 1, -cw * 0.5f, 0f, glyphPath)
            if (!glyphPath.isEmpty) {
                canvas.save()
                canvas.translate(-0.7f * density, -0.9f * density)
                canvas.drawPath(glyphPath, pressPaint)
                canvas.restore()
                canvas.drawPath(glyphPath, carvedPaint)
                // 碑拓石纹微裂与斑驳飞白
                for (k in 0 until 3) {
                    val kh = fnv1a64("grain:$h:$k")
                    val gx = (((kh and 0xFF).toInt() / 255f) - 0.5f) * cw * 0.62f
                    val gy = -(((kh ushr 8) and 0xFF).toInt() / 255f) * textSizePx * 0.66f
                    canvas.drawCircle(gx, gy, (0.55f + (((kh ushr 16) and 0x3F).toInt() / 63f) * 0.75f) * density, stoneVoid)
                }
                val crackY = -(((h ushr 20) and 0xFF).toInt() / 255f) * textSizePx * 0.52f - textSizePx * 0.14f
                canvas.drawLine(-cw * 0.28f, crackY, cw * 0.24f, crackY - 1.6f * density, stoneVoid)
            } else {
                canvas.drawText(ch, -cw * 0.5f, 0f, measurePaint.apply { color = inkTop.toArgb() })
            }
            canvas.restore()
        }
        cursorX += cw
    }
}

/** 写意干笔扫墨：倾斜毛笔飞白笔触 + 微飞墨点 + 凌厉力量大字。 */
private fun drawInkBrushSlashText(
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
    val paint = createBaseTextPaint(spec, textSizePx, text)
    val textW = paint.measureText(text)
    val inkTone = lerp(palette.accentColor, Color(0xFFD63B2F), 0.35f)
    val midY = baselineY - textSizePx * 0.34f
    val halfW = textW * 0.60f
    val bandH = textSizePx * 0.40f

    val layerAlphas = floatArrayOf(0.36f, 0.26f, 0.16f)
    canvas.save()
    canvas.rotate(-5.5f, cx, midY)
    for (k in 0..2) {
        val dy = (k - 1) * bandH * 0.28f
        val brushPath = Path().apply {
            moveTo(cx - halfW * (1.06f - k * 0.08f), midY + dy - bandH * 0.22f)
            lineTo(cx + halfW * (1.10f - k * 0.06f), midY + dy - bandH * 0.44f)
            lineTo(cx + halfW * (0.98f + k * 0.05f), midY + dy + bandH * 0.24f)
            lineTo(cx - halfW * (1.02f - k * 0.05f), midY + dy + bandH * 0.46f)
            close()
        }
        canvas.drawPath(brushPath, Paint(Paint.ANTI_ALIAS_FLAG).apply { color = inkTone.copy(alpha = layerAlphas[k]).toArgb() })
    }

    val bristle = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        color = inkTone.copy(alpha = 0.56f).toArgb()
        strokeWidth = 1.15f * density
    }
    canvas.drawLine(cx - halfW * 1.16f, midY + bandH * 0.20f, cx + halfW * 1.14f, midY - bandH * 0.36f, bristle)
    canvas.drawLine(cx - halfW * 0.94f, midY + bandH * 0.44f, cx + halfW * 1.18f, midY - bandH * 0.14f, bristle)
    val dropPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = inkTone.copy(alpha = 0.64f).toArgb() }
    for (i in 0 until 6) {
        val h = fnv1a64("ink:$seedHash:$i")
        val dx = (((h and 0xFF).toInt() / 255f) - 0.5f) * halfW * 2.2f
        val dy = ((((h ushr 8) and 0xFF).toInt() / 255f) - 0.5f) * bandH * 1.9f
        val r = (0.9f + (((h ushr 16) and 0x3F).toInt() / 63f) * 1.6f) * density
        canvas.drawCircle(cx + dx, midY + dy, r, dropPaint)
    }
    canvas.restore()

    paint.color = palette.primaryInk.toArgb()
    paint.setShadowLayer(4f * density, 0f, 2f * density, Color.Black.copy(alpha = 0.48f).toArgb())
    canvas.drawText(text, cx, baselineY, paint)
}

/** 35mm 银盐胶片字幕：纯净暖奶油银盐白 + 克制电影暗影。 */
private fun drawVintageSilverFilmText(
    canvas: Canvas,
    text: String,
    cx: Float,
    baselineY: Float,
    textSizePx: Float,
    spec: WordmarkTemplateSpec,
    palette: WordmarkRenderPalette,
    density: Float,
) {
    val filmIvory = if (palette.isBrightBackdrop) Color(0xFF261E17) else Color(0xFFFFF6E4)
    val main = createBaseTextPaint(spec, textSizePx, text).apply {
        color = filmIvory.toArgb()
        setShadowLayer(3.2f * density, 0f, 1.4f * density, Color.Black.copy(alpha = 0.48f).toArgb())
    }
    canvas.drawText(text, cx, baselineY, main)
}

/** 哥特黑曜石斜切阴刻雕塑浮雕。 */
private fun drawObsidianCarvedText(
    canvas: Canvas,
    text: String,
    cx: Float,
    baselineY: Float,
    textSizePx: Float,
    spec: WordmarkTemplateSpec,
    palette: WordmarkRenderPalette,
    density: Float,
) {
    val deepShadow = createBaseTextPaint(spec, textSizePx, text).apply { color = Color.Black.copy(alpha = 0.80f).toArgb() }
    canvas.drawText(text, cx - 1.2f * density, baselineY - 1.2f * density, deepShadow)

    val rimLight = createBaseTextPaint(spec, textSizePx, text).apply { color = Color.White.copy(alpha = 0.56f).toArgb() }
    canvas.drawText(text, cx + 1.0f * density, baselineY + 1.0f * density, rimLight)

    val core = createBaseTextPaint(spec, textSizePx, text).apply {
        shader = LinearGradient(
            cx, baselineY - textSizePx * 0.85f,
            cx, baselineY + textSizePx * 0.14f,
            intArrayOf(
                lerp(palette.primaryInk, Color(0xFFC4CDDB), 0.30f).toArgb(),
                lerp(palette.primaryInk, Color(0xFF5D6678), 0.54f).toArgb(),
            ),
            floatArrayOf(0f, 1f),
            Shader.TileMode.CLAMP,
        )
    }
    canvas.drawText(text, cx, baselineY, core)
}
