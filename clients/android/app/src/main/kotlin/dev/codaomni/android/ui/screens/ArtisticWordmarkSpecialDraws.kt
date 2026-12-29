// 海报级艺术字特效专项绘制：赛博故障/霓虹灯管/终端扫描、狂草手写、做旧海报、环形徽章、黑胶半弧与中文竖排印章。

package dev.codaomni.android.ui.screens

import android.graphics.Canvas
import android.graphics.DiscretePathEffect
import android.graphics.LinearGradient
import android.graphics.Paint
import android.graphics.Path
import android.graphics.RectF
import android.graphics.Shader
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.graphics.toArgb
import kotlin.math.PI
import kotlin.math.cos
import kotlin.math.max
import kotlin.math.min
import kotlin.math.sin

/** 赛博故障双色错位（青/品红 RGB 色差切片 + 水平扫描微线）。 */
internal fun drawCyberGlitchText(
    canvas: Canvas,
    text: String,
    cx: Float,
    baselineY: Float,
    textSizePx: Float,
    spec: WordmarkTemplateSpec,
    palette: WordmarkRenderPalette,
    density: Float,
) {
    val shift = max(2.2f * density, textSizePx * 0.045f)
    val cyanPaint = createBaseTextPaint(spec, textSizePx).apply { color = Color(0xD800F0FF).toArgb() }
    val magentaPaint = createBaseTextPaint(spec, textSizePx).apply { color = Color(0xD8FF2079).toArgb() }
    canvas.drawText(text, cx - shift, baselineY - 0.8f * density, cyanPaint)
    canvas.drawText(text, cx + shift, baselineY + 1.0f * density, magentaPaint)

    val corePaint = createBaseTextPaint(spec, textSizePx).apply {
        val coreBot = if (palette.accentLinked) lerp(Color.White, palette.accentColor, 0.45f) else Color(0xFFE6FAFF)
        shader = LinearGradient(
            cx, baselineY - textSizePx * 0.85f,
            cx, baselineY + textSizePx * 0.12f,
            intArrayOf(Color.White.toArgb(), coreBot.toArgb()),
            floatArrayOf(0f, 1f),
            Shader.TileMode.CLAMP,
        )
    }
    canvas.drawText(text, cx, baselineY, corePaint)

    val textWidth = corePaint.measureText(text)
    val bandY = baselineY - textSizePx * 0.44f
    val bandH = max(2.0f * density, textSizePx * 0.09f)
    canvas.save()
    canvas.clipRect(cx - textWidth * 0.6f, bandY, cx + textWidth * 0.6f, bandY + bandH)
    canvas.drawText(text, cx + shift * 1.45f, baselineY, corePaint)
    canvas.restore()

    val tickPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        color = (if (palette.accentLinked) palette.accentColor else Color(0xFF00F0FF)).copy(alpha = 0.85f).toArgb()
        strokeWidth = 1.6f * density
    }
    val halfW = min(textWidth * 0.46f, cx * 0.82f)
    val barY = baselineY + 6.5f * density
    canvas.drawLine(cx - halfW, barY, cx - halfW * 0.22f, barY, tickPaint)
    canvas.drawLine(cx + halfW * 0.12f, barY, cx + halfW, barY, tickPaint)
}

/** 赛博霓虹灯管：三层弥散外光晕 + 霓虹管描边 + 白炽灯芯内填。 */
internal fun drawNeonTubeText(
    canvas: Canvas,
    text: String,
    cx: Float,
    baselineY: Float,
    textSizePx: Float,
    spec: WordmarkTemplateSpec,
    palette: WordmarkRenderPalette,
    density: Float,
) {
    val neon = palette.accentColor
    val glowLayers = listOf(
        Triple(8.5f * density, 0.16f, neon),
        Triple(5.0f * density, 0.30f, neon),
        Triple(2.6f * density, 0.58f, lerp(neon, Color.White, 0.22f)),
    )
    for ((strokeW, alpha, col) in glowLayers) {
        val glow = createBaseTextPaint(spec, textSizePx).apply {
            style = Paint.Style.STROKE
            strokeWidth = strokeW
            strokeJoin = Paint.Join.ROUND
            strokeCap = Paint.Cap.ROUND
            color = col.copy(alpha = alpha).toArgb()
        }
        canvas.drawText(text, cx, baselineY, glow)
    }
    val innerCore = createBaseTextPaint(spec, textSizePx).apply {
        color = lerp(Color.White, neon, 0.24f).toArgb()
    }
    canvas.drawText(text, cx, baselineY, innerCore)
}

/** 赛博机能终端矩阵（HUD 扫描线与点缀荧光）。 */
internal fun drawCyberHudText(
    canvas: Canvas,
    text: String,
    cx: Float,
    baselineY: Float,
    textSizePx: Float,
    spec: WordmarkTemplateSpec,
    palette: WordmarkRenderPalette,
    density: Float,
) {
    val hudInk = if (palette.accentLinked) palette.accentColor else Color(0xFF6EF7FF)
    val glow = createBaseTextPaint(spec, textSizePx).apply {
        style = Paint.Style.STROKE
        strokeWidth = 3.2f * density
        color = hudInk.copy(alpha = 0.28f).toArgb()
    }
    canvas.drawText(text, cx, baselineY, glow)

    val main = createBaseTextPaint(spec, textSizePx).apply {
        color = lerp(Color.White, hudInk, 0.45f).toArgb()
    }
    canvas.drawText(text, cx, baselineY, main)

    val w = main.measureText(text)
    val scanPaint = Paint().apply {
        color = palette.canvasBackdrop.copy(alpha = 0.34f).toArgb()
        strokeWidth = 0.9f * density
    }
    var y = baselineY - textSizePx * 0.82f
    val step = max(2.8f * density, textSizePx * 0.08f)
    while (y < baselineY + textSizePx * 0.12f) {
        canvas.drawLine(cx - w * 0.55f, y, cx + w * 0.55f, y, scanPaint)
        y += step
    }
}

/** 致敬参考图 1（Korn）：逐字不规则垂直抖动、微倾角与离散粗糙笔锋轮廓。 */
internal fun drawScratchHandText(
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
    val measurePaint = createBaseTextPaint(spec, textSizePx).apply { textAlign = Paint.Align.LEFT }
    val widths = FloatArray(text.length)
    measurePaint.getTextWidths(text, widths)
    val totalW = widths.sum()
    var cursorX = cx - totalW * 0.5f

    val ink = if (palette.accentLinked) palette.accentColor else palette.primaryInk
    val fillPaint = createBaseTextPaint(spec, textSizePx).apply {
        textAlign = Paint.Align.LEFT
        color = ink.toArgb()
        pathEffect = DiscretePathEffect(2.4f * density, 1.35f * density)
    }
    val roughStroke = createBaseTextPaint(spec, textSizePx).apply {
        textAlign = Paint.Align.LEFT
        style = Paint.Style.STROKE
        strokeWidth = 1.2f * density
        color = ink.toArgb()
        pathEffect = DiscretePathEffect(1.9f * density, 1.6f * density)
    }

    val glyphPath = Path()
    for (i in text.indices) {
        val ch = text[i].toString()
        val cw = widths[i]
        if (ch.isNotBlank()) {
            val h = fnv1a64("$seedHash:$i:$ch")
            val jitterY = (((h and 0xFF).toInt() / 255f) - 0.5f) * 7.5f * density
            val tiltDeg = ((((h ushr 8) and 0xFF).toInt() / 255f) - 0.5f) * 14f
            val stretchY = 1.06f + ((((h ushr 16) and 0xFF).toInt() / 255f) * 0.24f)

            canvas.save()
            canvas.translate(cursorX + cw * 0.5f, baselineY + jitterY)
            canvas.rotate(tiltDeg)
            canvas.scale(1f, stretchY)
            glyphPath.reset()
            measurePaint.getTextPath(ch, 0, 1, -cw * 0.5f, 0f, glyphPath)
            if (!glyphPath.isEmpty) {
                canvas.drawPath(glyphPath, fillPaint)
                canvas.drawPath(glyphPath, roughStroke)
            } else {
                canvas.drawText(ch, -cw * 0.5f, 0f, fillPaint)
            }
            canvas.restore()
        }
        cursorX += cw
    }
}

/** 致敬参考图 4（Green Day）：粗犷做旧海报块字 + 逐字有机基线微摆 + 丝网印刷斑驳飞白颗粒。 */
internal fun drawDistressedGrungeText(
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
    val measurePaint = createBaseTextPaint(spec, textSizePx).apply { textAlign = Paint.Align.LEFT }
    val widths = FloatArray(text.length)
    measurePaint.getTextWidths(text, widths)
    val totalW = widths.sum()
    var cursorX = cx - totalW * 0.5f

    val ink = if (palette.accentLinked) palette.accentColor else palette.primaryInk
    val fillPaint = createBaseTextPaint(spec, textSizePx).apply {
        textAlign = Paint.Align.LEFT
        color = ink.toArgb()
        pathEffect = DiscretePathEffect(3.0f * density, 1.15f * density)
    }
    val gritPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        color = palette.canvasBackdrop.copy(alpha = 0.68f).toArgb()
    }
    val glyphPath = Path()

    for (i in text.indices) {
        val ch = text[i].toString()
        val cw = widths[i]
        if (ch.isNotBlank()) {
            val h = fnv1a64("grunge:$seedHash:$i:$ch")
            val bounceY = (((h and 0xFF).toInt() / 255f) - 0.5f) * 3.6f * density
            val tiltDeg = ((((h ushr 8) and 0xFF).toInt() / 255f) - 0.5f) * 5.2f
            val scale = 0.96f + ((((h ushr 16) and 0xFF).toInt() / 255f) * 0.09f)

            canvas.save()
            canvas.translate(cursorX + cw * 0.5f, baselineY + bounceY)
            canvas.rotate(tiltDeg)
            canvas.scale(scale, scale)
            glyphPath.reset()
            measurePaint.getTextPath(ch, 0, 1, -cw * 0.5f, 0f, glyphPath)
            if (!glyphPath.isEmpty) {
                canvas.drawPath(glyphPath, fillPaint)
            } else {
                canvas.drawText(ch, -cw * 0.5f, 0f, fillPaint)
            }
            for (dot in 0 until 4) {
                val dh = fnv1a64("dot:$h:$dot")
                val dx = (((dh and 0xFF).toInt() / 255f) - 0.5f) * cw * 0.65f
                val dy = -(((dh ushr 8) and 0xFF).toInt() / 255f) * textSizePx * 0.68f
                val r = (0.7f + (((dh ushr 16) and 0x3F).toInt() / 63f) * 1.1f) * density
                canvas.drawCircle(dx, dy, r, gritPaint)
            }
            canvas.restore()
        }
        cursorX += cw
    }
}

/** 致敬参考图 5（RHCP）：圆环路径弧形排字 + 中央几何八芒星徽章。 */
internal fun drawCircularEmblemWordmark(
    canvas: Canvas,
    width: Float,
    height: Float,
    title: String,
    spec: WordmarkTemplateSpec,
    palette: WordmarkRenderPalette,
    density: Float,
) {
    val cx = width * 0.5f
    val cy = height * 0.5f
    val ink = if (palette.accentLinked) palette.accentColor else palette.primaryInk
    val outerR = min(width * 0.24f, height * 0.44f).coerceAtLeast(36f * density)
    val textR = outerR * 0.74f
    val badgeText = "$title  ·  ".uppercase()
    val circumference = (2.0 * PI * textR).toFloat()
    val rawSize = (outerR * 0.34f).coerceIn(11f * density, 19f * density)
    val paint = createBaseTextPaint(spec, rawSize).apply {
        textAlign = Paint.Align.CENTER
        color = ink.toArgb()
        letterSpacing = 0.09f
    }
    var measured = paint.measureText(badgeText)
    if (measured > circumference * 0.94f) {
        paint.textSize = rawSize * (circumference * 0.94f / measured)
    } else if (measured < circumference * 0.84f && badgeText.length >= 6) {
        // 微调字距让环形徽章文字自然均匀铺满整圈，避免顶部留出明显缺口。
        val extraPerChar = (circumference * 0.88f - measured) / badgeText.length
        val deltaEm = (extraPerChar / paint.textSize).coerceIn(0f, 0.24f)
        paint.letterSpacing = 0.09f + deltaEm
        measured = paint.measureText(badgeText)
        if (measured > circumference * 0.94f) paint.letterSpacing = 0.09f
    }

    val circlePath = Path().apply { addCircle(cx, cy, textR, Path.Direction.CW) }
    canvas.save()
    canvas.rotate(-90f, cx, cy)
    paint.setShadowLayer(3.5f * density, 0f, 1.5f * density, Color.Black.copy(alpha = 0.45f).toArgb())
    canvas.drawTextOnPath(badgeText, circlePath, 0f, paint.textSize * 0.34f, paint)
    canvas.restore()

    val armLen = outerR * 0.48f
    val armStroke = (outerR * 0.145f).coerceIn(4.5f * density, 8.5f * density)
    val starPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        color = ink.toArgb()
        strokeWidth = armStroke
        strokeCap = Paint.Cap.BUTT
    }
    for (k in 0 until 4) {
        val rad = (k * 45.0) * PI / 180.0
        val dx = (cos(rad) * armLen).toFloat()
        val dy = (sin(rad) * armLen).toFloat()
        canvas.drawLine(cx - dx, cy - dy, cx + dx, cy + dy, starPaint)
    }
    canvas.drawCircle(cx, cy, armStroke * 0.72f, Paint(Paint.ANTI_ALIAS_FLAG).apply { color = ink.toArgb() })
}

/** 黑胶唱片半弧顶拱徽章 + 同心纤细音轨弧线。 */
internal fun drawArchCrestWordmark(
    canvas: Canvas,
    width: Float,
    height: Float,
    title: String,
    spec: WordmarkTemplateSpec,
    palette: WordmarkRenderPalette,
    density: Float,
) {
    val cx = width * 0.5f
    val archR = min(width * 0.44f, height * 1.48f).coerceAtLeast(110f * density)
    val centerY = height * 0.24f + archR
    val ink = if (palette.accentLinked) palette.accentColor else palette.primaryInk

    val arcSpanDeg = 104f
    val arcLen = (archR * Math.toRadians(arcSpanDeg.toDouble())).toFloat()
    val sizePx = fitTextSizePx(title, spec, arcLen * 0.90f, 18f * density, 34f * density)
    val paint = createBaseTextPaint(spec, sizePx).apply {
        color = ink.toArgb()
        setShadowLayer(4f * density, 0f, 2f * density, Color.Black.copy(alpha = 0.42f).toArgb())
    }

    val oval = RectF(cx - archR, centerY - archR, cx + archR, centerY + archR)
    val path = Path().apply { addArc(oval, -90f - arcSpanDeg * 0.5f, arcSpanDeg) }
    canvas.drawTextOnPath(title, path, 0f, sizePx * 0.22f, paint)

    val groovePaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        style = Paint.Style.STROKE
        strokeWidth = 1.0f * density
        color = ink.copy(alpha = 0.42f).toArgb()
    }
    for (dr in listOf(sizePx * 0.56f, sizePx * 0.78f)) {
        val innerR = (archR - dr).coerceAtLeast(40f * density)
        val innerOval = RectF(cx - innerR, centerY - innerR, cx + innerR, centerY + innerR)
        canvas.drawArc(innerOval, -90f - 34f, 68f, false, groovePaint)
    }
    val dotY = centerY - archR + sizePx * 0.95f
    canvas.drawCircle(cx, dotY, 2.4f * density, Paint(Paint.ANTI_ALIAS_FLAG).apply { color = ink.copy(alpha = 0.75f).toArgb() })
}

/** 东方美学：中文竖排宋体 + 朱砂红传统方印章（短题单列竖排，5~6 字双列错落竖排确保舒展）。 */
internal fun drawVerticalCjkSealWordmark(
    canvas: Canvas,
    width: Float,
    height: Float,
    title: String,
    spec: WordmarkTemplateSpec,
    palette: WordmarkRenderPalette,
    density: Float,
) {
    val chars = title.filter { !it.isWhitespace() }.toList()
    if (chars.isEmpty()) return
    val cx = width * 0.5f
    val ink = if (palette.accentLinked) palette.accentColor else palette.primaryInk

    val twoColumns = chars.size >= 5
    val col1 = if (twoColumns) chars.take((chars.size + 1) / 2) else chars
    val col2 = if (twoColumns) chars.drop((chars.size + 1) / 2) else emptyList()
    val maxRows = max(col1.size, col2.size).coerceAtLeast(1)

    val charSize = ((height * 0.86f) / (maxRows * 1.16f)).coerceIn(18f * density, 30f * density)
    val rowStep = charSize * 1.14f
    val colGap = charSize * 1.48f

    val paint = createBaseTextPaint(spec, charSize).apply {
        textAlign = Paint.Align.CENTER
        color = ink.toArgb()
        setShadowLayer(4f * density, 0f, 1.8f * density, Color.Black.copy(alpha = 0.45f).toArgb())
    }

    fun drawColumn(items: List<Char>, colX: Float, yOffset: Float) {
        val colH = items.size * rowStep
        val startY = (height - colH) * 0.5f + charSize * 0.84f + yOffset
        items.forEachIndexed { idx, ch ->
            paint.textSize = if (idx == 0) charSize * 1.07f else charSize
            canvas.drawText(ch.toString(), colX, startY + idx * rowStep, paint)
        }
    }

    if (!twoColumns) {
        drawColumn(col1, cx, 0f)
    } else {
        drawColumn(col1, cx + colGap * 0.46f, -3f * density)
        drawColumn(col2, cx - colGap * 0.46f, 5f * density)
    }

    val sealSize = (charSize * 0.62f).coerceIn(14f * density, 20f * density)
    val sealLeft = if (twoColumns) cx + colGap * 0.46f + charSize * 0.72f else cx + charSize * 0.76f
    val sealTop = height * 0.5f + (maxRows * rowStep * 0.5f) - sealSize * 1.15f
    val sealRect = RectF(sealLeft, sealTop, sealLeft + sealSize, sealTop + sealSize)
    canvas.drawRoundRect(sealRect, 2.4f * density, 2.4f * density, Paint(Paint.ANTI_ALIAS_FLAG).apply { color = Color(0xFFD63B2F).toArgb() })

    val sealBorder = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        style = Paint.Style.STROKE
        strokeWidth = 0.9f * density
        color = Color(0xE6FFF2EC).toArgb()
    }
    canvas.drawRoundRect(
        RectF(sealRect.left + 1.6f * density, sealRect.top + 1.6f * density, sealRect.right - 1.6f * density, sealRect.bottom - 1.6f * density),
        1.4f * density,
        1.4f * density,
        sealBorder,
    )
    val sealGlyph = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        typeface = createWordmarkTypeface(WordmarkGlyphStyle.CALLIGRAPHY_SERIF)
        textSize = sealSize * 0.58f
        textAlign = Paint.Align.CENTER
        color = Color(0xFFFDF5EE).toArgb()
    }
    canvas.drawText("乐", sealRect.centerX(), sealRect.centerY() + sealSize * 0.21f, sealGlyph)
}
