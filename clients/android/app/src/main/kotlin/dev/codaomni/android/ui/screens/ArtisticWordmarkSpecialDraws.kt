// 海报级艺术字专项绘制：新东京赛博镂空切面、冷阴极玻璃霓虹管、赛博故障、狂草刻痕、丝网做旧、环形徽章、黑胶半弧与竖排朱砂印章。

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

/** 赛博故障双色错位（多段水平位错切片 + 青/品红 RGB 色差 + 精密遥测基线）。 */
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
    val shift = max(2.0f * density, textSizePx * 0.042f)
    val cyanPaint = createBaseTextPaint(spec, textSizePx).apply { color = Color(0xCC00F0FF).toArgb() }
    val magentaPaint = createBaseTextPaint(spec, textSizePx).apply { color = Color(0xCCFF2079).toArgb() }
    canvas.drawText(text, cx - shift, baselineY - 0.7f * density, cyanPaint)
    canvas.drawText(text, cx + shift, baselineY + 0.9f * density, magentaPaint)

    val corePaint = createBaseTextPaint(spec, textSizePx).apply {
        val coreBot = if (palette.accentLinked) lerp(Color.White, palette.accentColor, 0.36f) else Color(0xFFE8FAFF)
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
    val bands = listOf(
        Triple(baselineY - textSizePx * 0.62f, max(1.8f * density, textSizePx * 0.07f), -shift * 1.25f),
        Triple(baselineY - textSizePx * 0.34f, max(2.2f * density, textSizePx * 0.09f), shift * 1.50f),
    )
    for ((by, bh, dx) in bands) {
        canvas.save()
        canvas.clipRect(cx - textWidth * 0.62f, by, cx + textWidth * 0.62f, by + bh)
        canvas.drawText(text, cx + dx, baselineY, corePaint)
        canvas.restore()
    }

    val tickPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        color = (if (palette.accentLinked) palette.accentColor else Color(0xFF00F0FF)).copy(alpha = 0.85f).toArgb()
        strokeWidth = 1.4f * density
    }
    val halfW = textWidth * 0.47f
    val barY = baselineY + 7.0f * density
    canvas.drawLine(cx - halfW, barY, cx - halfW * 0.16f, barY, tickPaint)
    canvas.drawLine(cx + halfW * 0.12f, barY, cx + halfW * 0.80f, barY, tickPaint)
    canvas.drawCircle(cx + halfW * 0.94f, barY, 1.5f * density, tickPaint)
}

/**
 * 彻底重做新东京赛博汉字（对标 Tokyo TDC / Acid Graphics）：
 * 零糊光 WordArt！改用精密镂空线框叠影 + 凌厉斜切位错断层 + 激光切缝线 + 极简精密十字准星。
 */
internal fun drawCyberWireframeSliceText(
    canvas: Canvas,
    text: String,
    cx: Float,
    baselineY: Float,
    textSizePx: Float,
    spec: WordmarkTemplateSpec,
    palette: WordmarkRenderPalette,
    density: Float,
) {
    val accent = palette.accentColor
    val measurePaint = createBaseTextPaint(spec, textSizePx).apply { textAlign = Paint.Align.LEFT }
    val totalW = measurePaint.measureText(text)
    val startX = cx - totalW * 0.5f

    val glyphPath = Path()
    measurePaint.getTextPath(text, 0, text.length, startX, baselineY, glyphPath)
    val bounds = RectF()
    if (!glyphPath.isEmpty) {
        glyphPath.computeBounds(bounds, true)
    } else {
        bounds.set(startX, baselineY - textSizePx * 0.82f, startX + totalW, baselineY + textSizePx * 0.10f)
    }

    // 1. 背后精密镂空线框建筑叠影（纯矢量 1.05dp 锐线，零模糊）
    val wirePaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        style = Paint.Style.STROKE
        strokeWidth = 1.05f * density
        strokeJoin = Paint.Join.MITER
        color = accent.copy(alpha = 0.58f).toArgb()
    }
    canvas.save()
    canvas.translate(4.6f * density, 3.8f * density)
    if (!glyphPath.isEmpty) {
        canvas.drawPath(glyphPath, wirePaint)
    } else {
        val fallbackWire = createBaseTextPaint(spec, textSizePx).apply {
            style = Paint.Style.STROKE
            strokeWidth = 1.05f * density
            color = accent.copy(alpha = 0.58f).toArgb()
        }
        canvas.drawText(text, cx, baselineY, fallbackWire)
    }
    canvas.restore()

    // 2. 前景高反差实心冷白字形 + 锐利斜切位错（上切面右移、下切面左移）
    val cutYLeft = bounds.top + bounds.height() * 0.54f
    val cutYRight = bounds.top + bounds.height() * 0.40f
    val topMask = Path().apply {
        moveTo(bounds.left - 36f, bounds.top - 36f)
        lineTo(bounds.right + 36f, bounds.top - 36f)
        lineTo(bounds.right + 36f, cutYRight)
        lineTo(bounds.left - 36f, cutYLeft)
        close()
    }
    val botMask = Path().apply {
        moveTo(bounds.left - 36f, cutYLeft + 1.8f * density)
        lineTo(bounds.right + 36f, cutYRight + 1.8f * density)
        lineTo(bounds.right + 36f, bounds.bottom + 36f)
        lineTo(bounds.left - 36f, bounds.bottom + 36f)
        close()
    }

    val corePaint = createBaseTextPaint(spec, textSizePx).apply {
        shader = LinearGradient(
            cx, bounds.top,
            cx, bounds.bottom,
            intArrayOf(Color(0xFFFFFFFF).toArgb(), lerp(Color.White, accent, 0.24f).toArgb()),
            floatArrayOf(0f, 1f),
            Shader.TileMode.CLAMP,
        )
    }

    val shearPx = 2.6f * density
    canvas.save()
    canvas.clipPath(topMask)
    canvas.drawText(text, cx + shearPx, baselineY, corePaint)
    canvas.restore()

    canvas.save()
    canvas.clipPath(botMask)
    canvas.drawText(text, cx - shearPx * 0.75f, baselineY, corePaint)
    canvas.restore()

    // 3. 切缝锐利激光细线（划穿错层交界）
    val laserLine = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        color = accent.copy(alpha = 0.92f).toArgb()
        strokeWidth = 1.2f * density
        strokeCap = Paint.Cap.SQUARE
    }
    canvas.drawLine(bounds.left - 10f * density, cutYLeft + 0.7f * density, bounds.right + 10f * density, cutYRight + 0.7f * density, laserLine)

    // 4. 对角极简精密十字准星（Tokyo TDC 工业标尺点缀）
    val crossPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        color = accent.copy(alpha = 0.74f).toArgb()
        strokeWidth = 0.95f * density
    }
    val arm = 3.6f * density
    fun drawCross(px: Float, py: Float) {
        canvas.drawLine(px - arm, py, px + arm, py, crossPaint)
        canvas.drawLine(px, py - arm, px, py + arm, crossPaint)
    }
    drawCross(bounds.left - 15f * density, bounds.top + 1f * density)
    drawCross(bounds.right + 15f * density, bounds.bottom + 1f * density)
}

/** 升级版冷阴极玻璃霓虹灯管：外扩散冷光晕 + 暗玻璃管壁 + 饱和灯管轮廓 + 极细白炽等离子灯芯。 */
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
    // 克制柔和的外层大气散射
    val ambient = createBaseTextPaint(spec, textSizePx).apply {
        style = Paint.Style.STROKE
        strokeWidth = 9.0f * density
        strokeJoin = Paint.Join.ROUND
        color = neon.copy(alpha = 0.11f).toArgb()
    }
    canvas.drawText(text, cx, baselineY, ambient)

    val midHalo = createBaseTextPaint(spec, textSizePx).apply {
        style = Paint.Style.STROKE
        strokeWidth = 4.6f * density
        strokeJoin = Paint.Join.ROUND
        color = neon.copy(alpha = 0.28f).toArgb()
    }
    canvas.drawText(text, cx, baselineY, midHalo)

    // 空心玻璃灯管主体（暗管腔 + 饱和霓虹壁 + 白炽细灯丝，真玻璃管立体感）
    val tubeCavity = createBaseTextPaint(spec, textSizePx).apply {
        color = lerp(palette.canvasBackdrop, neon, 0.20f).toArgb()
    }
    canvas.drawText(text, cx, baselineY, tubeCavity)

    val tubeWall = createBaseTextPaint(spec, textSizePx).apply {
        style = Paint.Style.STROKE
        strokeWidth = 2.4f * density
        strokeJoin = Paint.Join.ROUND
        color = neon.copy(alpha = 0.94f).toArgb()
    }
    canvas.drawText(text, cx, baselineY, tubeWall)

    val filament = createBaseTextPaint(spec, textSizePx).apply {
        style = Paint.Style.STROKE
        strokeWidth = 0.95f * density
        strokeJoin = Paint.Join.ROUND
        color = lerp(Color.White, neon, 0.16f).toArgb()
    }
    canvas.drawText(text, cx, baselineY, filament)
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
        strokeWidth = 2.6f * density
        color = hudInk.copy(alpha = 0.22f).toArgb()
    }
    canvas.drawText(text, cx, baselineY, glow)

    val main = createBaseTextPaint(spec, textSizePx).apply {
        color = lerp(Color.White, hudInk, 0.42f).toArgb()
    }
    canvas.drawText(text, cx, baselineY, main)

    val w = main.measureText(text)
    val scanPaint = Paint().apply {
        color = palette.canvasBackdrop.copy(alpha = 0.36f).toArgb()
        strokeWidth = 0.85f * density
    }
    var y = baselineY - textSizePx * 0.82f
    val step = max(2.6f * density, textSizePx * 0.08f)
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

/** 致敬参考图 4（Green Day）：粗犷做旧海报块字 + 逐字有机基线微摆 + 丝网印刷裂纹与飞白肌理。 */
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
        color = palette.canvasBackdrop.copy(alpha = 0.72f).toArgb()
        strokeWidth = 0.9f * density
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
            // 做旧丝网裂纹划痕 + 飞白颗粒
            for (dot in 0 until 4) {
                val dh = fnv1a64("dot:$h:$dot")
                val dx = (((dh and 0xFF).toInt() / 255f) - 0.5f) * cw * 0.65f
                val dy = -(((dh ushr 8) and 0xFF).toInt() / 255f) * textSizePx * 0.68f
                val r = (0.7f + (((dh ushr 16) and 0x3F).toInt() / 63f) * 1.1f) * density
                canvas.drawCircle(dx, dy, r, gritPaint)
            }
            val scY = -(((h ushr 24) and 0xFF).toInt() / 255f) * textSizePx * 0.58f - textSizePx * 0.10f
            canvas.drawLine(-cw * 0.35f, scY, cw * 0.32f, scY - 2.2f * density, gritPaint)
            canvas.restore()
        }
        cursorX += cw
    }
}

/** 致敬参考图 5（RHCP）：圆环路径均匀排字 + 中央几何八芒星徽章。 */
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

/** 黑胶唱片半弧顶拱徽章 + 同心微光音轨弧线。 */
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
        strokeWidth = 0.9f * density
        shader = LinearGradient(
            cx - archR * 0.6f, centerY - archR,
            cx + archR * 0.6f, centerY - archR,
            intArrayOf(ink.copy(alpha = 0.08f).toArgb(), ink.copy(alpha = 0.58f).toArgb(), ink.copy(alpha = 0.08f).toArgb()),
            floatArrayOf(0f, 0.5f, 1f),
            Shader.TileMode.CLAMP,
        )
    }
    for (dr in listOf(sizePx * 0.52f, sizePx * 0.72f, sizePx * 0.92f)) {
        val innerR = (archR - dr).coerceAtLeast(40f * density)
        val innerOval = RectF(cx - innerR, centerY - innerR, cx + innerR, centerY + innerR)
        canvas.drawArc(innerOval, -90f - 36f, 72f, false, groovePaint)
    }
    val dotY = centerY - archR + sizePx * 1.10f
    canvas.drawCircle(cx, dotY, 2.2f * density, Paint(Paint.ANTI_ALIAS_FLAG).apply { color = ink.copy(alpha = 0.75f).toArgb() })
}

/** 东方美学：中文竖排雅宋 + 极细左翼书脊线 + 雕石朱砂红方印章。 */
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
            paint.textSize = if (idx == 0) charSize * 1.08f else charSize
            canvas.drawText(ch.toString(), colX, startY + idx * rowStep, paint)
        }
    }

    if (!twoColumns) {
        drawColumn(col1, cx, 0f)
    } else {
        drawColumn(col1, cx + colGap * 0.46f, -3f * density)
        drawColumn(col2, cx - colGap * 0.46f, 5f * density)
    }

    // 极细宣纸竖行界线（古典古籍刻本呼吸感）
    val guideX = if (twoColumns) cx - colGap * 0.46f - charSize * 0.82f else cx - charSize * 0.86f
    val guideH = maxRows * rowStep * 0.72f
    canvas.drawLine(
        guideX, height * 0.5f - guideH * 0.5f,
        guideX, height * 0.5f + guideH * 0.5f,
        Paint(Paint.ANTI_ALIAS_FLAG).apply {
            color = ink.copy(alpha = 0.24f).toArgb()
            strokeWidth = 0.75f * density
        },
    )

    val sealSize = (charSize * 0.62f).coerceIn(14f * density, 20f * density)
    val sealLeft = if (twoColumns) cx + colGap * 0.46f + charSize * 0.72f else cx + charSize * 0.76f
    val sealTop = height * 0.5f + (maxRows * rowStep * 0.5f) - sealSize * 1.15f
    val sealRect = RectF(sealLeft, sealTop, sealLeft + sealSize, sealTop + sealSize)
    canvas.drawRoundRect(
        sealRect,
        2.0f * density,
        2.0f * density,
        Paint(Paint.ANTI_ALIAS_FLAG).apply {
            color = Color(0xFFD1362A).toArgb()
            pathEffect = DiscretePathEffect(3.2f * density, 0.45f * density)
        },
    )
    val sealBorder = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        style = Paint.Style.STROKE
        strokeWidth = 0.85f * density
        color = Color(0xE6FFF2EC).toArgb()
    }
    canvas.drawRoundRect(
        RectF(sealRect.left + 1.5f * density, sealRect.top + 1.5f * density, sealRect.right - 1.5f * density, sealRect.bottom - 1.5f * density),
        1.2f * density,
        1.2f * density,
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
