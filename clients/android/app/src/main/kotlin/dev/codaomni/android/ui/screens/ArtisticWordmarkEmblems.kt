// 海报级艺术字徽章与东方竖排专项绘制：工业重锤环形徽章、古典黑胶半弧铭标与毛笔竖排朱砂印章。

package dev.codaomni.android.ui.screens

import android.graphics.Canvas
import android.graphics.DiscretePathEffect
import android.graphics.LinearGradient
import android.graphics.Paint
import android.graphics.Path
import android.graphics.RectF
import android.graphics.Shader
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.toArgb
import kotlin.math.PI
import kotlin.math.cos
import kotlin.math.max
import kotlin.math.min
import kotlin.math.sin

/** 致敬参考图 5（RHCP）：Bungee 工业重锤圆环排字 + 中央几何八芒星徽章。 */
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
    val rawSize = (outerR * 0.33f).coerceIn(11f * density, 18.5f * density)
    val paint = createBaseTextPaint(spec, rawSize, badgeText).apply {
        textAlign = Paint.Align.CENTER
        color = ink.toArgb()
        letterSpacing = 0.08f
    }
    var measured = paint.measureText(badgeText)
    if (measured > circumference * 0.94f) {
        paint.textSize = rawSize * (circumference * 0.94f / measured)
    } else if (measured < circumference * 0.84f && badgeText.length >= 6) {
        val extraPerChar = (circumference * 0.88f - measured) / badgeText.length
        val deltaEm = (extraPerChar / paint.textSize).coerceIn(0f, 0.22f)
        paint.letterSpacing = 0.08f + deltaEm
        measured = paint.measureText(badgeText)
        if (measured > circumference * 0.94f) paint.letterSpacing = 0.08f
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

/** 古典黑胶唱片半弧顶拱徽章（Cinzel 罗马衬线 + 同心微光音轨弧线）。 */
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
    val paint = createBaseTextPaint(spec, sizePx, title).apply {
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

/** 东方美学：马善政毛笔书法竖排 + 宣纸行韵微摆 + 雕石朱砂红方印章。 */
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

    val charSize = ((height * 0.90f) / (maxRows * 1.12f)).coerceIn(22f * density, 34f * density)
    val rowStep = charSize * 1.10f
    val colGap = charSize * 1.44f

    val paint = createBaseTextPaint(spec, charSize, title).apply {
        textAlign = Paint.Align.CENTER
        color = ink.toArgb()
        setShadowLayer(4f * density, 0f, 1.8f * density, Color.Black.copy(alpha = 0.45f).toArgb())
    }

    fun drawColumn(items: List<Char>, colX: Float, yOffset: Float) {
        val colH = items.size * rowStep
        val startY = (height - colH) * 0.5f + charSize * 0.84f + yOffset
        val scaleRhythm = floatArrayOf(1.16f, 0.94f, 1.06f, 0.96f)
        val xSway = floatArrayOf(-1.4f, 1.6f, -1.0f, 1.2f)
        items.forEachIndexed { idx, ch ->
            paint.textSize = charSize * scaleRhythm[idx % scaleRhythm.size]
            canvas.drawText(ch.toString(), colX + xSway[idx % xSway.size] * density, startY + idx * rowStep, paint)
        }
    }

    if (!twoColumns) {
        drawColumn(col1, cx, 0f)
    } else {
        drawColumn(col1, cx + colGap * 0.46f, -3f * density)
        drawColumn(col2, cx - colGap * 0.46f, 5f * density)
    }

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

    val sealSize = (charSize * 0.58f).coerceIn(14f * density, 20f * density)
    val sealLeft = if (twoColumns) cx + colGap * 0.46f + charSize * 0.72f else cx + charSize * 0.76f
    val sealTop = height * 0.5f + (maxRows * rowStep * 0.5f) - sealSize * 1.15f
    val sealRect = RectF(sealLeft, sealTop, sealLeft + sealSize, sealTop + sealSize)
    canvas.drawRoundRect(
        sealRect,
        2.0f * density,
        2.0f * density,
        Paint(Paint.ANTI_ALIAS_FLAG).apply {
            color = Color(0xFFD1362A).toArgb()
            pathEffect = DiscretePathEffect(3.0f * density, 0.45f * density)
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
        typeface = createWordmarkTypeface(WordmarkGlyphStyle.CALLIGRAPHY_SERIF, "乐")
        textSize = sealSize * 0.62f
        textAlign = Paint.Align.CENTER
        color = Color(0xFFFDF5EE).toArgb()
    }
    canvas.drawText("乐", sealRect.centerX(), sealRect.centerY() + sealSize * 0.22f, sealGlyph)
}

/** #27 青花釉裂碑刻：宋瓷开片冰裂瓷片 + 釉下青花深钴主字 + 错落留白素瓷副字与极细金缮裂脉（彻底摒弃发光字与老土弧线）。 */
internal fun drawCjkPorcelainArchWordmark(
    canvas: Canvas,
    width: Float,
    height: Float,
    safeW: Float,
    display: String,
    spec: WordmarkTemplateSpec,
    density: Float,
) {
    val chars = display.filter { !it.isWhitespace() }.toList()
    if (chars.isEmpty()) return
    val cx = width * 0.5f
    val cy = height * 0.52f
    val cobaltInk = Color(0xFF133B76)
    val porcelainIvory = Color(0xFFF3F5F8)
    val glazeTint = Color(0xFFE4ECF4)
    val crackCobalt = Color(0x883A6BA8)
    val kintsugiHair = Color(0xFFD2B066)
    val seed = fnv1a64("porcelain:$display")

    // 单字极简瓷碑兜底
    if (chars.size == 1) {
        val sz = min(safeW * 0.45f, height * 0.64f)
        val p = createBaseTextPaint(spec, sz, display).apply { color = porcelainIvory.toArgb() }
        canvas.drawText(chars[0].toString(), cx, cy + sz * 0.34f, p)
        return
    }

    val leadChar = chars.first().toString()
    val tailChars = chars.drop(1)

    // 尺寸与非对称现代中文海报版式计算
    val leadSize = (height * 0.58f).coerceIn(34f * density, 54f * density)
    val shardW = leadSize * 1.18f
    val shardH = leadSize * 1.24f
    val tailCharSize = if (tailChars.size <= 2) leadSize * 0.72f else (leadSize * 0.60f).coerceAtLeast(22f * density)
    val tailStepX = tailCharSize * 1.18f
    val tailTotalW = tailChars.size * tailStepX
    val totalBlockW = shardW + 14f * density + tailTotalW
    val leftEdge = cx - min(safeW * 0.48f, totalBlockW * 0.5f)

    // 1. 左侧青花素瓷开片方碑（带右侧自然瓷裂缺口，极干净无发光模糊）
    val shardLeft = leftEdge
    val shardTop = cy - shardH * 0.52f
    val shardRight = shardLeft + shardW
    val shardBottom = shardTop + shardH
    val shardPath = Path().apply {
        moveTo(shardLeft, shardTop)
        lineTo(shardRight - 4f * density, shardTop)
        lineTo(shardRight, shardTop + shardH * 0.34f)
        lineTo(shardRight - 3.2f * density, shardTop + shardH * 0.56f)
        lineTo(shardRight + 1.5f * density, shardTop + shardH * 0.78f)
        lineTo(shardRight - 2.5f * density, shardBottom)
        lineTo(shardLeft, shardBottom)
        close()
    }

    // 瓷片微弱实体落影（纯硬阴影，非发光外晕）
    canvas.save()
    canvas.translate(2.4f * density, 3.0f * density)
    canvas.drawPath(shardPath, Paint(Paint.ANTI_ALIAS_FLAG).apply { color = Color(0x8808111D).toArgb() })
    canvas.restore()

    // 素瓷微冷青白釉面渐变
    val shardFill = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        shader = LinearGradient(
            shardLeft, shardTop,
            shardRight, shardBottom,
            intArrayOf(porcelainIvory.toArgb(), glazeTint.toArgb(), Color(0xFFD9E5F0).toArgb()),
            floatArrayOf(0f, 0.58f, 1f),
            Shader.TileMode.CLAMP,
        )
    }
    canvas.drawPath(shardPath, shardFill)

    // 2. 瓷片内部哥窑冰裂纹 + 一道克制极细金缮修补脉线
    canvas.save()
    canvas.clipPath(shardPath)
    val crackPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        style = Paint.Style.STROKE
        strokeWidth = 0.72f * density
        color = crackCobalt.toArgb()
    }
    val crackA = Path().apply {
        moveTo(shardLeft + shardW * 0.12f, shardTop)
        lineTo(shardLeft + shardW * 0.34f, shardTop + shardH * 0.32f)
        lineTo(shardLeft + shardW * 0.18f, shardTop + shardH * 0.68f)
        lineTo(shardLeft + shardW * 0.42f, shardBottom)
    }
    val crackB = Path().apply {
        moveTo(shardLeft + shardW * 0.34f, shardTop + shardH * 0.32f)
        lineTo(shardRight - shardW * 0.16f, shardTop + shardH * 0.48f)
        lineTo(shardRight, shardTop + shardH * 0.34f)
    }
    canvas.drawPath(crackA, crackPaint)
    canvas.drawPath(crackB, crackPaint)

    // 一道贯穿瓷片右上至左下的极细金缮线（0.95dp，高级工艺点睛）
    val kintsugiPath = Path().apply {
        moveTo(shardRight - shardW * 0.14f, shardTop)
        lineTo(shardLeft + shardW * 0.66f, shardTop + shardH * 0.36f)
        lineTo(shardLeft + shardW * 0.44f, shardTop + shardH * 0.64f)
        lineTo(shardLeft, shardTop + shardH * 0.84f)
    }
    canvas.drawPath(
        kintsugiPath,
        Paint(Paint.ANTI_ALIAS_FLAG).apply {
            style = Paint.Style.STROKE
            strokeWidth = 1.0f * density
            color = kintsugiHair.toArgb()
        },
    )

    // 瓷片内深青花首字（釉下钴蓝，沉稳凝练）
    val leadPaint = createBaseTextPaint(spec, leadSize, leadChar).apply {
        textAlign = Paint.Align.CENTER
        color = cobaltInk.toArgb()
    }
    canvas.drawText(leadChar, (shardLeft + shardRight) * 0.5f - 1f * density, cy + leadSize * 0.34f, leadPaint)
    canvas.restore()

    // 瓷片极细钴蓝锁边
    canvas.drawPath(
        shardPath,
        Paint(Paint.ANTI_ALIAS_FLAG).apply {
            style = Paint.Style.STROKE
            strokeWidth = 0.85f * density
            color = Color(0x993664A2).toArgb()
        },
    )

    // 3. 右侧破格错落留白素瓷副字（纯净冷白瓷面 + 字内极细青花开片纹，彻底脱离平庸横排）
    val tailStartX = shardRight + 16f * density + tailCharSize * 0.45f
    val verticalShifts = floatArrayOf(-10f, 12f, -6f, 10f)
    val scaleRhythm = floatArrayOf(1.06f, 0.94f, 1.02f, 0.92f)

    // 极细竖向装帧分隔线与窑口空心微环
    val ruleX = shardRight + 8.5f * density
    canvas.drawLine(
        ruleX, shardTop + 8f * density,
        ruleX, shardBottom - 8f * density,
        Paint(Paint.ANTI_ALIAS_FLAG).apply {
            color = Color(0x6674A8D8).toArgb()
            strokeWidth = 0.75f * density
        },
    )

    tailChars.forEachIndexed { idx, ch ->
        val charPx = tailCharSize * scaleRhythm[idx % scaleRhythm.size]
        val px = tailStartX + idx * tailStepX
        val py = cy + verticalShifts[idx % verticalShifts.size] * density + charPx * 0.32f
        val s = ch.toString()

        val measureP = createBaseTextPaint(spec, charPx, s).apply { textAlign = Paint.Align.LEFT }
        val cw = measureP.measureText(s)
        val gp = Path()
        measureP.getTextPath(s, 0, 1, px - cw * 0.5f, py, gp)

        // 硬朗深海青底影（零发光雾）
        canvas.save()
        canvas.translate(1.8f * density, 2.2f * density)
        if (!gp.isEmpty) {
            canvas.drawPath(gp, Paint(Paint.ANTI_ALIAS_FLAG).apply { color = Color(0xB8081424).toArgb() })
        }
        canvas.restore()

        val ivoryPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            shader = LinearGradient(
                px, py - charPx * 0.85f,
                px, py + charPx * 0.14f,
                intArrayOf(Color(0xFFFFFFFF).toArgb(), Color(0xFFDCE7F2).toArgb()),
                floatArrayOf(0f, 1f),
                Shader.TileMode.CLAMP,
            )
        }
        if (!gp.isEmpty) {
            canvas.drawPath(gp, ivoryPaint)
            // 字形内部裁切极细青花开片裂纹
            val cb = RectF()
            gp.computeBounds(cb, true)
            canvas.save()
            canvas.clipPath(gp)
            val h = fnv1a64("tailcrack:$seed:$idx")
            val cx1 = cb.left + cb.width() * (0.20f + ((h and 0x3F).toInt() / 63f) * 0.30f)
            val cx2 = cb.left + cb.width() * (0.55f + (((h ushr 8) and 0x3F).toInt() / 63f) * 0.30f)
            val cPath = Path().apply {
                moveTo(cx1, cb.top)
                lineTo(cb.centerX(), cb.centerY())
                lineTo(cx2, cb.bottom)
            }
            canvas.drawPath(
                cPath,
                Paint(Paint.ANTI_ALIAS_FLAG).apply {
                    style = Paint.Style.STROKE
                    strokeWidth = 0.85f * density
                    color = Color(0xAA295C9E).toArgb()
                },
            )
            canvas.restore()
        } else {
            canvas.drawText(s, px, py, createBaseTextPaint(spec, charPx, s).apply { color = porcelainIvory.toArgb() })
        }
    }

    // 右上角极小克制窑印圆点环（高级东方平面装帧细节）
    val markX = tailStartX + (tailChars.size - 1) * tailStepX + tailCharSize * 0.56f
    val markY = shardTop + 8f * density
    canvas.drawCircle(
        markX, markY, 3.2f * density,
        Paint(Paint.ANTI_ALIAS_FLAG).apply {
            style = Paint.Style.STROKE
            strokeWidth = 0.9f * density
            color = kintsugiHair.copy(alpha = 0.85f).toArgb()
        },
    )
}

/** #30 朱砂田字石刻方印：传统手工凿刻朱砂大方印 + 2×2 田字四宫格阴文阳刻石印纹理。 */
internal fun drawCjkCarvedStampBlockWordmark(
    canvas: Canvas,
    width: Float,
    height: Float,
    display: String,
    spec: WordmarkTemplateSpec,
    density: Float,
    seedHash: Long,
) {
    val rawChars = display.filter { !it.isWhitespace() }.toList()
    if (rawChars.isEmpty()) return
    val cells = when {
        rawChars.size >= 4 -> rawChars.take(4)
        rawChars.size == 3 -> listOf(rawChars[0], rawChars[1], rawChars[2], '印')
        rawChars.size == 2 -> listOf(rawChars[0], rawChars[1], '音', '印')
        else -> listOf(rawChars[0], '乐', '之', '印')
    }

    val cx = width * 0.5f
    val cy = height * 0.50f
    val sealSide = min(width * 0.34f, height * 0.86f).coerceIn(74f * density, 118f * density)
    val half = sealSide * 0.5f
    val rect = RectF(cx - half, cy - half, cx + half, cy + half)

    canvas.save()
    canvas.rotate(-2.2f, cx, cy)

    val sealFill = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        color = Color(0xFFC93026).toArgb()
        pathEffect = DiscretePathEffect(3.4f * density, 0.85f * density)
        setShadowLayer(6f * density, 0f, 3f * density, Color.Black.copy(alpha = 0.46f).toArgb())
    }
    canvas.drawRoundRect(rect, 5f * density, 5f * density, sealFill)

    val innerInset = 4.2f * density
    val innerRect = RectF(rect.left + innerInset, rect.top + innerInset, rect.right - innerInset, rect.bottom - innerInset)
    val linePaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        style = Paint.Style.STROKE
        strokeWidth = 1.15f * density
        color = Color(0xE0FBF2E6).toArgb()
        pathEffect = DiscretePathEffect(3.0f * density, 0.45f * density)
    }
    canvas.drawRoundRect(innerRect, 2.5f * density, 2.5f * density, linePaint)
    linePaint.strokeWidth = 0.7f * density
    linePaint.color = Color(0x70FBF2E6).toArgb()
    canvas.drawLine(cx, innerRect.top + 3f * density, cx, innerRect.bottom - 3f * density, linePaint)
    canvas.drawLine(innerRect.left + 3f * density, cy, innerRect.right - 3f * density, cy, linePaint)

    val cellSize = innerRect.width() * 0.5f
    val charPx = cellSize * 0.68f
    val glyphPaint = createBaseTextPaint(spec, charPx, display).apply {
        textAlign = Paint.Align.CENTER
        color = Color(0xFFFDF5EB).toArgb()
    }
    val positions = listOf(
        Pair(cx + cellSize * 0.48f, cy - cellSize * 0.46f),
        Pair(cx + cellSize * 0.48f, cy + cellSize * 0.50f),
        Pair(cx - cellSize * 0.48f, cy - cellSize * 0.46f),
        Pair(cx - cellSize * 0.48f, cy + cellSize * 0.50f),
    )
    cells.forEachIndexed { i, ch ->
        val (px, py) = positions[i]
        canvas.drawText(ch.toString(), px, py + charPx * 0.34f, glyphPaint)
    }

    val flakePaint = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = Color(0x751B1412).toArgb() }
    for (k in 0 until 16) {
        val h = fnv1a64("seal:$seedHash:$k")
        val fx = rect.left + (((h and 0xFF).toInt() / 255f) * sealSide)
        val fy = rect.top + ((((h ushr 8) and 0xFF).toInt() / 255f) * sealSide)
        val r = (0.6f + (((h ushr 16) and 0x3F).toInt() / 63f) * 1.1f) * density
        canvas.drawCircle(fx, fy, r, flakePaint)
    }
    canvas.restore()
}
