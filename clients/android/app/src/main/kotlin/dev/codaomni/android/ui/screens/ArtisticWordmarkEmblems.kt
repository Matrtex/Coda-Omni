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
