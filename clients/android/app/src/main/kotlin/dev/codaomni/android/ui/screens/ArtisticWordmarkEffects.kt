// 海报级艺术字原生 Canvas 字体装配、自动字号适配与立体金属/胶片/笔刷光影绘制管线。

package dev.codaomni.android.ui.screens

import android.graphics.Canvas
import android.graphics.LinearGradient
import android.graphics.Paint
import android.graphics.Path
import android.graphics.Shader
import android.graphics.Typeface
import android.os.Build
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

/** 按模板字形性格装配原生 Android Typeface（纯系统无外部授权依赖，API 26–36 兼容）。 */
internal fun createWordmarkTypeface(style: WordmarkGlyphStyle): Typeface {
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
        return when (style) {
            WordmarkGlyphStyle.TALL_SERIF -> Typeface.create(Typeface.SERIF, 700, false)
            WordmarkGlyphStyle.HAIRLINE_SERIF -> Typeface.create(Typeface.SERIF, 300, false)
            WordmarkGlyphStyle.GEOMETRIC_SANS -> Typeface.create(Typeface.SANS_SERIF, 600, false)
            WordmarkGlyphStyle.ULTRA_THIN_SANS -> Typeface.create(Typeface.SANS_SERIF, 200, false)
            WordmarkGlyphStyle.HEAVY_POSTER -> Typeface.create(Typeface.SANS_SERIF, 900, false)
            WordmarkGlyphStyle.SCRATCH_HAND -> Typeface.create(Typeface.SERIF, 600, true)
            WordmarkGlyphStyle.MONO_TECH -> Typeface.create(Typeface.MONOSPACE, 700, false)
            WordmarkGlyphStyle.CALLIGRAPHY_SERIF -> Typeface.create(Typeface.SERIF, 700, false)
            WordmarkGlyphStyle.BOLD_ITALIC -> Typeface.create(Typeface.SANS_SERIF, 900, true)
            WordmarkGlyphStyle.WIDE_SCULPTED_SERIF -> Typeface.create(Typeface.SERIF, 700, false)
        }
    }
    return when (style) {
        WordmarkGlyphStyle.TALL_SERIF,
        WordmarkGlyphStyle.WIDE_SCULPTED_SERIF,
        WordmarkGlyphStyle.CALLIGRAPHY_SERIF -> Typeface.create(Typeface.SERIF, Typeface.BOLD)
        WordmarkGlyphStyle.HAIRLINE_SERIF -> Typeface.create(Typeface.SERIF, Typeface.NORMAL)
        WordmarkGlyphStyle.GEOMETRIC_SANS,
        WordmarkGlyphStyle.HEAVY_POSTER -> Typeface.create(Typeface.SANS_SERIF, Typeface.BOLD)
        WordmarkGlyphStyle.ULTRA_THIN_SANS -> Typeface.create(Typeface.SANS_SERIF, Typeface.NORMAL)
        WordmarkGlyphStyle.SCRATCH_HAND -> Typeface.create(Typeface.SERIF, Typeface.BOLD_ITALIC)
        WordmarkGlyphStyle.MONO_TECH -> Typeface.create(Typeface.MONOSPACE, Typeface.BOLD)
        WordmarkGlyphStyle.BOLD_ITALIC -> Typeface.create(Typeface.SANS_SERIF, Typeface.BOLD_ITALIC)
    }
}

internal fun createBaseTextPaint(spec: WordmarkTemplateSpec, textSizePx: Float): Paint =
    Paint(Paint.ANTI_ALIAS_FLAG or Paint.SUBPIXEL_TEXT_FLAG).apply {
        typeface = createWordmarkTypeface(spec.glyph)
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
    val probe = createBaseTextPaint(spec, maxSizePx)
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

/** 将标题按视觉平衡智能拆为两行（对齐 David Bowie 几何双行叠排与瑞士错落网格）。 */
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

/** 统一单行特效分发入口：根据材质/光影策略绘制立体金属、霓虹、赛博故障、做旧、狂草或古典衬线。 */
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
            drawBevel3dWarmText(canvas, text, cx, baselineY, textSizePx, spec, density)
        WordmarkSurface.LIQUID_CHROME ->
            drawLiquidChromeText(canvas, text, cx, baselineY, textSizePx, spec, palette, density)
        WordmarkSurface.GOLD_LEAF_EMBOSS ->
            drawGoldLeafEmbossText(canvas, text, cx, baselineY, textSizePx, spec, density)
        WordmarkSurface.CYBER_GLITCH_RGB ->
            drawCyberGlitchText(canvas, text, cx, baselineY, textSizePx, spec, palette, density)
        WordmarkSurface.NEON_TUBE_GLOW ->
            drawNeonTubeText(canvas, text, cx, baselineY, textSizePx, spec, palette, density)
        WordmarkSurface.CYBER_HUD_SCAN ->
            drawCyberHudText(canvas, text, cx, baselineY, textSizePx, spec, palette, density)
        WordmarkSurface.SCRATCH_DARK ->
            drawScratchHandText(canvas, text, cx, baselineY, textSizePx, spec, palette, density, seedHash)
        WordmarkSurface.DISTRESSED_GRUNGE ->
            drawDistressedGrungeText(canvas, text, cx, baselineY, textSizePx, spec, palette, density, seedHash)
        WordmarkSurface.INK_BRUSH_SLASH ->
            drawInkBrushSlashText(canvas, text, cx, baselineY, textSizePx, spec, palette, density)
        WordmarkSurface.VINTAGE_HALATION ->
            drawVintageHalationText(canvas, text, cx, baselineY, textSizePx, spec, palette, density)
        WordmarkSurface.OBSIDIAN_CARVED ->
            drawObsidianCarvedText(canvas, text, cx, baselineY, textSizePx, spec, palette, density)
        WordmarkSurface.WOODBLOCK_FRAME,
        WordmarkSurface.VERTICAL_SHEEN ->
            drawVerticalSheenText(canvas, text, cx, baselineY, textSizePx, spec, palette, density)
        WordmarkSurface.CLEAN_MATTE ->
            drawCleanMatteText(canvas, text, cx, baselineY, textSizePx, spec, palette, density)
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
    val paint = createBaseTextPaint(spec, textSizePx).apply {
        color = ink.toArgb()
        val shadowCol = if (palette.isBrightBackdrop) Color.White.copy(alpha = 0.42f) else Color.Black.copy(alpha = 0.50f)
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
    val shadowPaint = createBaseTextPaint(spec, textSizePx).apply {
        color = (if (palette.isBrightBackdrop) Color.White.copy(alpha = 0.32f) else Color.Black.copy(alpha = 0.48f)).toArgb()
    }
    canvas.drawText(text, cx, baselineY + 1.8f * density, shadowPaint)

    val paint = createBaseTextPaint(spec, textSizePx).apply {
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

/** 致敬参考图 2（AC/DC）：多层 3D 暖橙金属斜向浮雕挤出 + 熔岩橙金渐变 + 锐利亮黄斜角高光描边。 */
private fun drawBevel3dWarmText(
    canvas: Canvas,
    text: String,
    cx: Float,
    baselineY: Float,
    textSizePx: Float,
    spec: WordmarkTemplateSpec,
    density: Float,
) {
    val depthSteps = 8
    val stepDx = 0.65f * density
    val stepDy = 0.88f * density
    val drop = createBaseTextPaint(spec, textSizePx).apply { color = Color(0x66000000).toArgb() }
    canvas.drawText(text, cx + depthSteps * stepDx + 1.5f * density, baselineY + depthSteps * stepDy + 2.5f * density, drop)

    for (step in depthSteps downTo 1) {
        val bevelCol = lerp(Color(0xFFC83E06), Color(0xFF5A1600), step / depthSteps.toFloat())
        val extrude = createBaseTextPaint(spec, textSizePx).apply {
            color = bevelCol.toArgb()
            style = Paint.Style.FILL_AND_STROKE
            strokeWidth = 1.6f * density
            strokeJoin = Paint.Join.BEVEL
        }
        canvas.drawText(text, cx + step * stepDx, baselineY + step * stepDy, extrude)
    }

    val rim = createBaseTextPaint(spec, textSizePx).apply {
        style = Paint.Style.STROKE
        strokeWidth = 1.8f * density
        strokeJoin = Paint.Join.BEVEL
        shader = LinearGradient(
            cx, baselineY - textSizePx * 0.90f,
            cx, baselineY + textSizePx * 0.15f,
            intArrayOf(Color(0xFFFFF49C).toArgb(), Color(0xFFFFA51E).toArgb(), Color(0xFFE05206).toArgb()),
            floatArrayOf(0f, 0.55f, 1f),
            Shader.TileMode.CLAMP,
        )
    }
    canvas.drawText(text, cx, baselineY, rim)

    val face = createBaseTextPaint(spec, textSizePx).apply {
        shader = LinearGradient(
            cx, baselineY - textSizePx * 0.88f,
            cx, baselineY + textSizePx * 0.12f,
            intArrayOf(Color(0xFFFFCF38).toArgb(), Color(0xFFFF6D12).toArgb(), Color(0xFFD93608).toArgb()),
            floatArrayOf(0f, 0.48f, 1f),
            Shader.TileMode.CLAMP,
        )
    }
    canvas.drawText(text, cx, baselineY, face)
}

/** 液态银铬 / 合成波地平线金属浮雕。 */
private fun drawLiquidChromeText(
    canvas: Canvas,
    text: String,
    cx: Float,
    baselineY: Float,
    textSizePx: Float,
    spec: WordmarkTemplateSpec,
    palette: WordmarkRenderPalette,
    density: Float,
) {
    val isSynthwave = spec.id == ArtisticWordmarkId.SYNTHWAVE_CHROME
    for (step in 6 downTo 1) {
        val extCol = if (isSynthwave) {
            lerp(Color(0xFF741F7E), Color(0xFF1A0928), step / 6f)
        } else {
            lerp(Color(0xFF42526B), Color(0xFF101520), step / 6f)
        }
        val extrude = createBaseTextPaint(spec, textSizePx).apply {
            color = extCol.toArgb()
            style = Paint.Style.FILL_AND_STROKE
            strokeWidth = 1.2f * density
        }
        canvas.drawText(text, cx + step * 0.45f * density, baselineY + step * 0.72f * density, extrude)
    }

    val colors = if (isSynthwave) {
        intArrayOf(
            Color(0xFFFFFFFF).toArgb(),
            Color(0xFF66F4FF).toArgb(),
            Color(0xFF28184A).toArgb(),
            Color(0xFFFF59C7).toArgb(),
            Color(0xFFFFE5A8).toArgb(),
        )
    } else {
        intArrayOf(
            Color(0xFFFFFFFF).toArgb(),
            Color(0xFFD6E3F4).toArgb(),
            Color(0xFF334157).toArgb(),
            lerp(Color(0xFFC4D7EF), palette.accentColor, 0.25f).toArgb(),
            Color(0xFFF6FAFF).toArgb(),
        )
    }
    val face = createBaseTextPaint(spec, textSizePx).apply {
        shader = LinearGradient(
            cx, baselineY - textSizePx * 0.88f,
            cx, baselineY + textSizePx * 0.12f,
            colors,
            floatArrayOf(0f, 0.34f, 0.52f, 0.74f, 1f),
            Shader.TileMode.CLAMP,
        )
    }
    canvas.drawText(text, cx, baselineY, face)

    val rim = createBaseTextPaint(spec, textSizePx).apply {
        style = Paint.Style.STROKE
        strokeWidth = 0.85f * density
        color = Color.White.copy(alpha = 0.78f).toArgb()
    }
    canvas.drawText(text, cx, baselineY, rim)
}

/** 巴洛克金箔立体浮雕。 */
private fun drawGoldLeafEmbossText(
    canvas: Canvas,
    text: String,
    cx: Float,
    baselineY: Float,
    textSizePx: Float,
    spec: WordmarkTemplateSpec,
    density: Float,
) {
    for (step in 4 downTo 1) {
        val ext = createBaseTextPaint(spec, textSizePx).apply {
            color = lerp(Color(0xFF8B641E), Color(0xFF2D1D06), step / 4f).toArgb()
        }
        canvas.drawText(text, cx + step * 0.45f * density, baselineY + step * 0.65f * density, ext)
    }
    val gold = createBaseTextPaint(spec, textSizePx).apply {
        shader = LinearGradient(
            cx, baselineY - textSizePx * 0.90f,
            cx, baselineY + textSizePx * 0.14f,
            intArrayOf(
                Color(0xFFFFF7D1).toArgb(),
                Color(0xFFF1C75B).toArgb(),
                Color(0xFFAD7B22).toArgb(),
                Color(0xFFFBE28E).toArgb(),
            ),
            floatArrayOf(0f, 0.38f, 0.68f, 1f),
            Shader.TileMode.CLAMP,
        )
    }
    canvas.drawText(text, cx, baselineY, gold)
}

/** 豪放干笔刷扫痕背景 + 斜切力量大字。 */
private fun drawInkBrushSlashText(
    canvas: Canvas,
    text: String,
    cx: Float,
    baselineY: Float,
    textSizePx: Float,
    spec: WordmarkTemplateSpec,
    palette: WordmarkRenderPalette,
    density: Float,
) {
    val paint = createBaseTextPaint(spec, textSizePx)
    val textW = paint.measureText(text)
    val slashColor = palette.accentColor.copy(alpha = if (palette.isBrightBackdrop) 0.24f else 0.34f)
    val brushPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        color = slashColor.toArgb()
        style = Paint.Style.FILL
    }
    val midY = baselineY - textSizePx * 0.34f
    val halfW = textW * 0.58f
    val bandH = textSizePx * 0.42f
    val slashPath = Path().apply {
        moveTo(cx - halfW, midY - bandH * 0.38f)
        lineTo(cx + halfW * 1.04f, midY - bandH * 0.72f)
        lineTo(cx + halfW * 0.94f, midY + bandH * 0.52f)
        lineTo(cx - halfW * 1.06f, midY + bandH * 0.74f)
        close()
    }
    canvas.drawPath(slashPath, brushPaint)

    val bristle = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        color = slashColor.copy(alpha = 0.55f).toArgb()
        strokeWidth = 1.4f * density
    }
    canvas.drawLine(cx - halfW * 1.10f, midY + bandH * 0.30f, cx + halfW * 1.08f, midY - bandH * 0.48f, bristle)

    paint.color = palette.primaryInk.toArgb()
    paint.setShadowLayer(4f * density, 0f, 2f * density, Color.Black.copy(alpha = 0.45f).toArgb())
    canvas.drawText(text, cx, baselineY, paint)
}

/** 复古 35mm 胶片字幕：暖胶片奶油白 + 柔和琥珀晕影（Halation）。 */
private fun drawVintageHalationText(
    canvas: Canvas,
    text: String,
    cx: Float,
    baselineY: Float,
    textSizePx: Float,
    spec: WordmarkTemplateSpec,
    palette: WordmarkRenderPalette,
    density: Float,
) {
    val filmCream = if (palette.isBrightBackdrop) Color(0xFF281F17) else Color(0xFFFFF4DC)
    val halation = if (palette.isBrightBackdrop) Color(0x30C86D2A) else Color(0x42FF9648)
    val halo = createBaseTextPaint(spec, textSizePx).apply {
        style = Paint.Style.STROKE
        strokeWidth = 3.2f * density
        color = halation.toArgb()
    }
    canvas.drawText(text, cx, baselineY, halo)

    val main = createBaseTextPaint(spec, textSizePx).apply {
        color = filmCream.toArgb()
        setShadowLayer(3.5f * density, 0f, 1.5f * density, Color.Black.copy(alpha = 0.38f).toArgb())
    }
    canvas.drawText(text, cx, baselineY, main)
}

/** 黑曜石阴刻雕塑浮雕。 */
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
    val deepShadow = createBaseTextPaint(spec, textSizePx).apply { color = Color.Black.copy(alpha = 0.72f).toArgb() }
    canvas.drawText(text, cx - 1.1f * density, baselineY - 1.1f * density, deepShadow)

    val rimLight = createBaseTextPaint(spec, textSizePx).apply { color = Color.White.copy(alpha = 0.60f).toArgb() }
    canvas.drawText(text, cx + 1.0f * density, baselineY + 1.0f * density, rimLight)

    val core = createBaseTextPaint(spec, textSizePx).apply {
        shader = LinearGradient(
            cx, baselineY - textSizePx * 0.85f,
            cx, baselineY + textSizePx * 0.14f,
            intArrayOf(
                lerp(palette.primaryInk, Color(0xFFB5BECC), 0.35f).toArgb(),
                lerp(palette.primaryInk, Color(0xFF6B7384), 0.48f).toArgb(),
            ),
            floatArrayOf(0f, 1f),
            Shader.TileMode.CLAMP,
        )
    }
    canvas.drawText(text, cx, baselineY, core)
}
