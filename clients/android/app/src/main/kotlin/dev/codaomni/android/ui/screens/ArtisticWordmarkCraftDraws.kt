// 海报级艺术字高差异化工艺专项绘制：喷漆滴墨、波浪丝带、半调网点、热敏小票、折纸光影、光轨透视、双曝光与反白笔刷。

package dev.codaomni.android.ui.screens

import android.graphics.Canvas
import android.graphics.DiscretePathEffect
import android.graphics.LinearGradient
import android.graphics.Paint
import android.graphics.Path
import android.graphics.RectF
import android.graphics.Shader
import android.graphics.Typeface
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.graphics.toArgb
import kotlin.math.PI
import kotlin.math.cos
import kotlin.math.max
import kotlin.math.min
import kotlin.math.sin

/** #11 街头喷漆滴墨涂鸦：气溶胶雾化光晕 + 离散漆点飞溅 + 字母底端垂坠重力滴漆。 */
internal fun drawSprayPaintDripText(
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
    val spray = if (palette.accentLinked) palette.accentColor else Color(0xFF47F5B8)
    val measurePaint = createBaseTextPaint(spec, textSizePx, text).apply { textAlign = Paint.Align.LEFT }
    val totalW = measurePaint.measureText(text)
    val startX = cx - totalW * 0.5f

    // 1. 喷枪雾化底晕与离散喷漆颗粒
    val mist = createBaseTextPaint(spec, textSizePx, text).apply {
        color = spray.copy(alpha = 0.24f).toArgb()
        setShadowLayer(12f * density, 0f, 0f, spray.toArgb())
    }
    canvas.drawText(text, cx, baselineY, mist)

    val speckle = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = spray.copy(alpha = 0.58f).toArgb() }
    for (i in 0 until 38) {
        val h = fnv1a64("spray:$seedHash:$i")
        val px = startX - 10f * density + (((h and 0xFF).toInt() / 255f) * (totalW + 20f * density))
        val py = baselineY - textSizePx * 0.90f + ((((h ushr 8) and 0xFF).toInt() / 255f) * textSizePx * 1.18f)
        val r = (0.6f + (((h ushr 16) and 0x3F).toInt() / 63f) * 1.4f) * density
        canvas.drawCircle(px, py, r, speckle)
    }

    // 2. 重力滴漆（从字符底缘向下垂坠圆润漆珠）
    val dripPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        color = lerp(spray, Color.White, 0.20f).toArgb()
        strokeCap = Paint.Cap.ROUND
    }
    val dripCount = 5
    for (d in 0 until dripCount) {
        val h = fnv1a64("drip:$seedHash:$d")
        val dx = startX + totalW * (0.12f + d * 0.19f + (((h and 0x3F).toInt() / 63f) - 0.5f) * 0.06f)
        val dripLen = (9f + (((h ushr 8) and 0xFF).toInt() / 255f) * 18f) * density
        val strokeW = (1.8f + (((h ushr 16) and 0x3F).toInt() / 63f) * 1.3f) * density
        dripPaint.strokeWidth = strokeW
        canvas.drawLine(dx, baselineY - 2f * density, dx, baselineY + dripLen, dripPaint)
        canvas.drawCircle(dx, baselineY + dripLen, strokeW * 0.72f, dripPaint)
    }

    // 3. 喷漆字形本体（高光亮漆面 + 轻微粗犷边缘）
    val glyphPath = Path()
    measurePaint.getTextPath(text, 0, text.length, startX, baselineY, glyphPath)
    val corePaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        pathEffect = DiscretePathEffect(2.4f * density, 0.75f * density)
        shader = LinearGradient(
            cx, baselineY - textSizePx * 0.85f,
            cx, baselineY + textSizePx * 0.12f,
            intArrayOf(Color.White.toArgb(), lerp(Color.White, spray, 0.52f).toArgb(), spray.toArgb()),
            floatArrayOf(0f, 0.45f, 1f),
            Shader.TileMode.CLAMP,
        )
    }
    if (!glyphPath.isEmpty) {
        canvas.drawPath(glyphPath, corePaint)
    } else {
        canvas.drawText(text, cx, baselineY, createBaseTextPaint(spec, textSizePx, text).apply { color = spray.toArgb() })
    }
}

/** #12 波浪律动丝带字：逐字沿正弦 S 曲线起伏旋转 + 后方半透明律动丝带波纹。 */
internal fun drawWaveKineticFlowWordmark(
    canvas: Canvas,
    width: Float,
    height: Float,
    safeW: Float,
    display: String,
    spec: WordmarkTemplateSpec,
    palette: WordmarkRenderPalette,
    density: Float,
) {
    val cx = width * 0.5f
    val cy = height * 0.54f
    val fitted = fitTextSizePx(display, spec, safeW * 0.86f, 18f * density, height * 0.48f)
    val measurePaint = createBaseTextPaint(spec, fitted, display).apply { textAlign = Paint.Align.LEFT }
    val widths = FloatArray(display.length)
    measurePaint.getTextWidths(display, widths)
    val totalW = widths.sum().coerceAtLeast(1f)
    val startX = cx - totalW * 0.5f
    val amp = height * 0.15f

    // 背后双股柔光丝带波浪线
    val waveLine = Path()
    val steps = 40
    for (s in 0..steps) {
        val t = s / steps.toFloat()
        val x = startX - 10f * density + t * (totalW + 20f * density)
        val y = cy + sin(t * 2.0 * PI).toFloat() * amp
        if (s == 0) waveLine.moveTo(x, y) else waveLine.lineTo(x, y)
    }
    val ribbonPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        style = Paint.Style.STROKE
        strokeWidth = 1.4f * density
        color = palette.accentColor.copy(alpha = 0.44f).toArgb()
    }
    canvas.drawPath(waveLine, ribbonPaint)
    canvas.save()
    canvas.translate(0f, 6f * density)
    ribbonPaint.color = palette.primaryInk.copy(alpha = 0.22f).toArgb()
    canvas.drawPath(waveLine, ribbonPaint)
    canvas.restore()

    // 逐字沿正弦波切线自然倾斜律动
    val charPaint = createBaseTextPaint(spec, fitted, display).apply {
        textAlign = Paint.Align.CENTER
        shader = LinearGradient(
            cx, cy - fitted,
            cx, cy + fitted * 0.6f,
            intArrayOf(Color.White.toArgb(), lerp(Color.White, palette.accentColor, 0.34f).toArgb()),
            floatArrayOf(0f, 1f),
            Shader.TileMode.CLAMP,
        )
        setShadowLayer(4f * density, 0f, 2f * density, Color.Black.copy(alpha = 0.42f).toArgb())
    }
    var curX = startX
    for (i in display.indices) {
        val ch = display[i].toString()
        val cw = widths[i]
        if (ch.isNotBlank()) {
            val midX = curX + cw * 0.5f
            val t = ((midX - startX) / totalW).coerceIn(0f, 1f)
            val dy = sin(t * 2.0 * PI).toFloat() * amp
            val slopeRad = cos(t * 2.0 * PI).toFloat() * (amp * 2f * PI.toFloat() / totalW)
            val angleDeg = (Math.toDegrees(slopeRad.toDouble()).toFloat()).coerceIn(-16f, 16f)

            canvas.save()
            canvas.translate(midX, cy + dy)
            canvas.rotate(angleDeg)
            canvas.drawText(ch, 0f, fitted * 0.30f, charPaint)
            canvas.restore()
        }
        curX += cw
    }
}

/** #15 波普半调网点版画（Risograph 错位叠印 + 程序化半调圆点网纹裁切填充）。 */
internal fun drawHalftoneRisographText(
    canvas: Canvas,
    text: String,
    cx: Float,
    baselineY: Float,
    textSizePx: Float,
    spec: WordmarkTemplateSpec,
    palette: WordmarkRenderPalette,
    density: Float,
) {
    val measurePaint = createBaseTextPaint(spec, textSizePx, text).apply { textAlign = Paint.Align.LEFT }
    val totalW = measurePaint.measureText(text)
    val startX = cx - totalW * 0.5f
    val glyphPath = Path()
    measurePaint.getTextPath(text, 0, text.length, startX, baselineY, glyphPath)
    if (glyphPath.isEmpty) {
        canvas.drawText(text, cx, baselineY, createBaseTextPaint(spec, textSizePx, text).apply { color = palette.primaryInk.toArgb() })
        return
    }
    val bounds = RectF()
    glyphPath.computeBounds(bounds, true)

    // 1. Risograph 珊瑚红错位叠印底版
    val risoCoral = Color(0xFFFF5252)
    val offsetFill = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = risoCoral.copy(alpha = 0.86f).toArgb() }
    canvas.save()
    canvas.translate(3.4f * density, 3.2f * density)
    canvas.drawPath(glyphPath, offsetFill)
    canvas.restore()

    // 2. 暖纸白实心主面
    val creamFill = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = Color(0xFFFAF3E3).toArgb() }
    canvas.drawPath(glyphPath, creamFill)

    // 3. 在字形内部裁切绘制从下至上渐变的波普半调圆点阵
    canvas.save()
    canvas.clipPath(glyphPath)
    val dotPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = Color(0xFF1A2238).toArgb() }
    val step = max(3.6f * density, textSizePx * 0.095f)
    var row = 0
    var y = bounds.top
    while (y <= bounds.bottom + step) {
        val ratioY = ((y - bounds.top) / max(bounds.height(), 1f)).coerceIn(0f, 1f)
        val dotR = step * (0.12f + ratioY * 0.34f)
        val xShift = if (row % 2 == 0) 0f else step * 0.5f
        var x = bounds.left - step + xShift
        while (x <= bounds.right + step) {
            if (ratioY > 0.24f) canvas.drawCircle(x, y, dotR, dotPaint)
            x += step
        }
        y += step * 0.86f
        row++
    }
    canvas.restore()

    // 4. 锐利版画深墨描边锁边
    val outline = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        style = Paint.Style.STROKE
        strokeWidth = 1.1f * density
        color = Color(0xFF141824).toArgb()
    }
    canvas.drawPath(glyphPath, outline)
}

/** #16 热敏小票复古机打：微倾锯齿裁切热敏纸带 + 机打粗体标题 + 条形码索引条。 */
internal fun drawThermalReceiptWordmark(
    canvas: Canvas,
    width: Float,
    height: Float,
    safeW: Float,
    display: String,
    spec: WordmarkTemplateSpec,
    density: Float,
    seedHash: Long,
) {
    val cx = width * 0.5f
    val cy = height * 0.52f
    val fitted = fitTextSizePx(display, spec, safeW * 0.72f, 14f * density, height * 0.30f)
    val textPaint = createBaseTextPaint(spec, fitted, display).apply { color = Color(0xFF16181E).toArgb() }
    val textW = textPaint.measureText(display)
    val ticketW = min(safeW * 0.90f, max(textW + 34f * density, 160f * density))
    val ticketH = height * 0.76f
    val halfW = ticketW * 0.5f
    val halfH = ticketH * 0.5f

    canvas.save()
    canvas.translate(cx, cy)
    canvas.rotate(-2.4f)

    // 锯齿状热敏小票撕纸轮廓
    val toothW = 7f * density
    val toothH = 3.2f * density
    val teethCount = max(8, (ticketW / toothW).toInt())
    val stepX = ticketW / teethCount
    val paperPath = Path().apply {
        moveTo(-halfW, -halfH)
        for (i in 0 until teethCount) {
            val xMid = -halfW + i * stepX + stepX * 0.5f
            val xEnd = -halfW + (i + 1) * stepX
            lineTo(xMid, -halfH + toothH)
            lineTo(xEnd, -halfH)
        }
        lineTo(halfW, halfH)
        for (i in teethCount downTo 1) {
            val xMid = -halfW + i * stepX - stepX * 0.5f
            val xEnd = -halfW + (i - 1) * stepX
            lineTo(xMid, halfH - toothH)
            lineTo(xEnd, halfH)
        }
        close()
    }
    val paperPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        color = Color(0xFFF3EFE6).toArgb()
        setShadowLayer(7f * density, 0f, 3f * density, Color.Black.copy(alpha = 0.45f).toArgb())
    }
    canvas.drawPath(paperPath, paperPaint)

    // 顶部机打编号 + 中央主标题 + 底部虚线与条形码
    val monoPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        typeface = Typeface.MONOSPACE
        textSize = 7.5f * density
        textAlign = Paint.Align.CENTER
        letterSpacing = 0.16f
        color = Color(0x99181B22).toArgb()
    }
    canvas.drawText("AUDIO PRESSING // HI-RES MASTER", 0f, -halfH + 15f * density, monoPaint)
    canvas.drawText(display, 0f, 3f * density, textPaint)

    val barYTop = halfH - 19f * density
    val barYBot = halfH - 8f * density
    val barPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = Color(0xCC181B22).toArgb() }
    var bx = -halfW + 18f * density
    var idx = 0
    while (bx < halfW - 18f * density) {
        val h = fnv1a64("bar:$seedHash:$idx")
        val bw = (if ((h and 1L) == 0L) 1.2f else 2.6f) * density
        canvas.drawRect(bx, barYTop, min(bx + bw, halfW - 18f * density), barYBot, barPaint)
        bx += bw + (if (((h ushr 2) and 1L) == 0L) 1.6f else 3.0f) * density
        idx++
    }
    canvas.restore()
}

/** #17 折纸锐角光影切割：对角折痕将字形切为明暗双折面，模拟纸雕立体折角光影。 */
internal fun drawOrigamiFoldSplitWordmark(
    canvas: Canvas,
    width: Float,
    height: Float,
    safeW: Float,
    display: String,
    spec: WordmarkTemplateSpec,
    palette: WordmarkRenderPalette,
    density: Float,
) {
    val cx = width * 0.5f
    val cy = height * 0.52f
    val fitted = fitTextSizePx(display, spec, safeW * 0.84f, 17f * density, height * 0.50f)
    val baseY = cy + fitted * 0.34f
    val measurePaint = createBaseTextPaint(spec, fitted, display)
    val halfW = measurePaint.measureText(display) * 0.56f

    // 对角折痕线（从左下偏上斜切至右上偏下）
    val creaseLeftY = cy + fitted * 0.08f
    val creaseRightY = cy - fitted * 0.22f
    val upperMask = Path().apply {
        moveTo(0f, 0f); lineTo(width, 0f)
        lineTo(width, creaseRightY); lineTo(0f, creaseLeftY); close()
    }
    val lowerMask = Path().apply {
        moveTo(0f, creaseLeftY); lineTo(width, creaseRightY)
        lineTo(width, height); lineTo(0f, height); close()
    }

    // 上折面：纯白受光面
    val upperPaint = createBaseTextPaint(spec, fitted, display).apply { color = Color(0xFAFFFFFF).toArgb() }
    canvas.save()
    canvas.clipPath(upperMask)
    canvas.drawText(display, cx, baseY, upperPaint)
    canvas.restore()

    // 下折面：略微斜切偏折的冷灰背光面 + 折痕投影
    val lowerPaint = createBaseTextPaint(spec, fitted, display).apply {
        shader = LinearGradient(
            cx, creaseRightY, cx, baseY + 6f * density,
            intArrayOf(Color(0xFF7F8A9C).toArgb(), Color(0xFFD5DCE8).toArgb()),
            floatArrayOf(0f, 1f),
            Shader.TileMode.CLAMP,
        )
    }
    canvas.save()
    canvas.clipPath(lowerMask)
    canvas.translate(2.4f * density, 1.8f * density)
    canvas.drawText(display, cx, baseY, lowerPaint)
    canvas.restore()

    // 极细折纸棱脊亮线
    val creaseLine = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        color = Color(0x88FFFFFF).toArgb()
        strokeWidth = 0.85f * density
    }
    canvas.drawLine(cx - halfW, creaseLeftY, cx + halfW, creaseRightY, creaseLine)
}

/** #19 光轨透视叠层动感：5 层递增缩放透视纵深叠影 + 高反差斜切前景主字。 */
internal fun drawPerspectiveTunnelWordmark(
    canvas: Canvas,
    width: Float,
    height: Float,
    safeW: Float,
    display: String,
    spec: WordmarkTemplateSpec,
    palette: WordmarkRenderPalette,
    density: Float,
) {
    val cx = width * 0.5f
    val cy = height * 0.44f
    val fitted = fitTextSizePx(display, spec, safeW * 0.84f, 18f * density, height * 0.48f)

    for (layer in 5 downTo 1) {
        val scale = 1f - layer * 0.085f
        val alpha = (0.42f - layer * 0.068f).coerceAtLeast(0.08f)
        val echoPaint = createBaseTextPaint(spec, fitted, display).apply {
            style = Paint.Style.STROKE
            strokeWidth = 1.05f * density
            color = lerp(palette.primaryInk, palette.accentColor, layer / 6f).copy(alpha = alpha).toArgb()
        }
        canvas.save()
        canvas.translate(cx - layer * 2.2f * density, cy + layer * 6.8f * density)
        canvas.scale(scale, scale)
        canvas.drawText(display, 0f, fitted * 0.34f, echoPaint)
        canvas.restore()
    }

    val front = createBaseTextPaint(spec, fitted, display).apply {
        shader = LinearGradient(
            cx, cy - fitted * 0.5f, cx, cy + fitted * 0.5f,
            intArrayOf(Color.White.toArgb(), Color(0xFFD6E8F8).toArgb()),
            floatArrayOf(0f, 1f),
            Shader.TileMode.CLAMP,
        )
        setShadowLayer(6f * density, 0f, 3f * density, Color.Black.copy(alpha = 0.45f).toArgb())
    }
    canvas.drawText(display, cx, cy + fitted * 0.34f, front)
}

/** #23 35mm 暗房双曝光：暖琥珀移位重影 + 银盐象牙主字 + 右侧竖排胶片边码（彻底去除横线）。 */
internal fun drawDoubleExposureFilmText(
    canvas: Canvas,
    text: String,
    cx: Float,
    baselineY: Float,
    textSizePx: Float,
    spec: WordmarkTemplateSpec,
    palette: WordmarkRenderPalette,
    density: Float,
) {
    val ghost = createBaseTextPaint(spec, textSizePx, text).apply {
        color = Color(0x52FF9E4F).toArgb()
    }
    canvas.drawText(text, cx + 6.5f * density, baselineY - 3.2f * density, ghost)

    val ghostCyan = createBaseTextPaint(spec, textSizePx, text).apply {
        color = Color(0x2E7CE8FF).toArgb()
    }
    canvas.drawText(text, cx - 4.0f * density, baselineY + 2.0f * density, ghostCyan)

    val main = createBaseTextPaint(spec, textSizePx, text).apply {
        color = Color(0xFFFFF6E4).toArgb()
        setShadowLayer(4f * density, 0f, 1.5f * density, Color.Black.copy(alpha = 0.50f).toArgb())
    }
    canvas.drawText(text, cx, baselineY, main)

    val textW = main.measureText(text)
    val codePaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        typeface = Typeface.MONOSPACE
        textSize = 7.5f * density
        letterSpacing = 0.20f
        color = Color(0x88F7B267).toArgb()
    }
    canvas.save()
    canvas.translate(cx + textW * 0.5f + 12f * density, baselineY - textSizePx * 0.34f)
    canvas.rotate(90f)
    canvas.drawText("35MM·24A", -18f * density, 0f, codePaint)
    canvas.restore()
}

/** #25 黑红版画反白笔刷：倾斜厚重朱红干笔刷大色带 + 内部反白深墨力量大字与飞墨。 */
internal fun drawNegativeInkSlashText(
    canvas: Canvas,
    text: String,
    cx: Float,
    baselineY: Float,
    textSizePx: Float,
    spec: WordmarkTemplateSpec,
    density: Float,
    seedHash: Long,
) {
    val probe = createBaseTextPaint(spec, textSizePx, text)
    val halfW = probe.measureText(text) * 0.58f
    val midY = baselineY - textSizePx * 0.34f
    val bandH = textSizePx * 0.62f

    canvas.save()
    canvas.rotate(-4.2f, cx, midY)
    val ribbonPath = Path().apply {
        moveTo(cx - halfW * 1.08f, midY - bandH * 0.58f)
        lineTo(cx + halfW * 1.12f, midY - bandH * 0.72f)
        lineTo(cx + halfW * 1.04f, midY + bandH * 0.58f)
        lineTo(cx - halfW * 1.14f, midY + bandH * 0.72f)
        close()
    }
    val crimsonPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        color = Color(0xFFD93226).toArgb()
        pathEffect = DiscretePathEffect(3.8f * density, 1.8f * density)
    }
    canvas.drawPath(ribbonPath, crimsonPaint)

    // 边缘飞墨点
    val dropPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = Color(0xFFD93226).toArgb() }
    for (i in 0 until 8) {
        val h = fnv1a64("negink:$seedHash:$i")
        val dx = (((h and 0xFF).toInt() / 255f) - 0.5f) * halfW * 2.4f
        val dy = ((((h ushr 8) and 0xFF).toInt() / 255f) - 0.5f) * bandH * 2.0f
        val r = (1.0f + (((h ushr 16) and 0x3F).toInt() / 63f) * 2.0f) * density
        canvas.drawCircle(cx + dx, midY + dy, r, dropPaint)
    }

    // 色带内深墨反白大字
    val inkText = createBaseTextPaint(spec, textSizePx, text).apply { color = Color(0xFF101116).toArgb() }
    canvas.drawText(text, cx, baselineY, inkText)
    canvas.restore()
}
