// 海报级艺术字赛博与粗犷 Path 专项绘制：新东京赛博切面、冷阴极多层霓虹管、模板镂空终端、赛博故障、狂草刻痕与丝网做旧。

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
import kotlin.math.max

/** 赛博故障双色错位（4 段水平位错切片 + 青/品红 RGB 色差 + 精密遥测基线）。 */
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
    val cyanPaint = createBaseTextPaint(spec, textSizePx, text).apply { color = Color(0xD400F0FF).toArgb() }
    val magentaPaint = createBaseTextPaint(spec, textSizePx, text).apply { color = Color(0xD4FF2079).toArgb() }
    canvas.drawText(text, cx - shift, baselineY - 0.8f * density, cyanPaint)
    canvas.drawText(text, cx + shift, baselineY + 1.0f * density, magentaPaint)

    val corePaint = createBaseTextPaint(spec, textSizePx, text).apply {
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
        Triple(baselineY - textSizePx * 0.72f, max(1.8f * density, textSizePx * 0.07f), -shift * 1.45f),
        Triple(baselineY - textSizePx * 0.44f, max(2.2f * density, textSizePx * 0.08f), shift * 1.65f),
        Triple(baselineY - textSizePx * 0.18f, max(1.6f * density, textSizePx * 0.06f), -shift * 1.15f),
    )
    for ((by, bh, dx) in bands) {
        canvas.save()
        canvas.clipRect(cx - textWidth * 0.64f, by, cx + textWidth * 0.64f, by + bh)
        canvas.drawText(text, cx + dx, baselineY, corePaint)
        canvas.restore()
    }

    val tickPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        color = (if (palette.accentLinked) palette.accentColor else Color(0xFF00F0FF)).copy(alpha = 0.88f).toArgb()
        strokeWidth = 1.4f * density
    }
    val halfW = textWidth * 0.47f
    val barY = baselineY + 7.0f * density
    canvas.drawLine(cx - halfW, barY, cx - halfW * 0.16f, barY, tickPaint)
    canvas.drawLine(cx + halfW * 0.12f, barY, cx + halfW * 0.80f, barY, tickPaint)
    canvas.drawCircle(cx + halfW * 0.94f, barY, 1.5f * density, tickPaint)
}

/** 新东京赛博镂空切面：精密矢量镂空线框叠影 + 凌厉斜切位错断层 + 激光切缝线 + 精密十字准星。 */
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
    val measurePaint = createBaseTextPaint(spec, textSizePx, text).apply { textAlign = Paint.Align.LEFT }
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

    val wirePaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        style = Paint.Style.STROKE
        strokeWidth = 1.05f * density
        strokeJoin = Paint.Join.MITER
        color = accent.copy(alpha = 0.62f).toArgb()
    }
    canvas.save()
    canvas.translate(4.8f * density, 3.8f * density)
    if (!glyphPath.isEmpty) {
        canvas.drawPath(glyphPath, wirePaint)
    } else {
        val fallbackWire = createBaseTextPaint(spec, textSizePx, text).apply {
            style = Paint.Style.STROKE
            strokeWidth = 1.05f * density
            color = accent.copy(alpha = 0.62f).toArgb()
        }
        canvas.drawText(text, cx, baselineY, fallbackWire)
    }
    canvas.restore()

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

    val corePaint = createBaseTextPaint(spec, textSizePx, text).apply {
        shader = LinearGradient(
            cx, bounds.top,
            cx, bounds.bottom,
            intArrayOf(Color(0xFFFFFFFF).toArgb(), lerp(Color.White, accent, 0.24f).toArgb()),
            floatArrayOf(0f, 1f),
            Shader.TileMode.CLAMP,
        )
    }

    val shearPx = 2.8f * density
    canvas.save()
    canvas.clipPath(topMask)
    canvas.drawText(text, cx + shearPx, baselineY, corePaint)
    canvas.restore()

    canvas.save()
    canvas.clipPath(botMask)
    canvas.drawText(text, cx - shearPx * 0.78f, baselineY, corePaint)
    canvas.restore()

    val laserLine = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        color = accent.copy(alpha = 0.94f).toArgb()
        strokeWidth = 1.2f * density
        strokeCap = Paint.Cap.SQUARE
    }
    canvas.drawLine(bounds.left - 10f * density, cutYLeft + 0.8f * density, bounds.right + 10f * density, cutYRight + 0.8f * density, laserLine)

    val crossPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        color = accent.copy(alpha = 0.76f).toArgb()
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

/** 冷阴极多层霓虹管：Monoton 多线并行灯管原生保真渲染 + 柔和大气溢光 + 白炽等离子核心。 */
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
    val isInlineMultiTube = spec.glyph == WordmarkGlyphStyle.NEON_INLINE && text.none { it.isCjkGlyph() }

    if (isInlineMultiTube) {
        val outerBloom = createBaseTextPaint(spec, textSizePx, text).apply {
            color = neon.copy(alpha = 0.34f).toArgb()
            setShadowLayer(12f * density, 0f, 0f, neon.toArgb())
        }
        canvas.drawText(text, cx, baselineY, outerBloom)

        val tubeGlow = createBaseTextPaint(spec, textSizePx, text).apply {
            color = lerp(neon, Color.White, 0.42f).toArgb()
            setShadowLayer(5.0f * density, 0f, 0f, neon.toArgb())
        }
        canvas.drawText(text, cx, baselineY, tubeGlow)

        val core = createBaseTextPaint(spec, textSizePx, text).apply {
            color = lerp(Color.White, neon, 0.22f).toArgb()
        }
        canvas.drawText(text, cx, baselineY, core)
        return
    }

    val ambient = createBaseTextPaint(spec, textSizePx, text).apply {
        style = Paint.Style.STROKE
        strokeWidth = 9.0f * density
        strokeJoin = Paint.Join.ROUND
        color = neon.copy(alpha = 0.12f).toArgb()
    }
    canvas.drawText(text, cx, baselineY, ambient)

    val midHalo = createBaseTextPaint(spec, textSizePx, text).apply {
        style = Paint.Style.STROKE
        strokeWidth = 4.4f * density
        strokeJoin = Paint.Join.ROUND
        color = neon.copy(alpha = 0.28f).toArgb()
    }
    canvas.drawText(text, cx, baselineY, midHalo)

    val tubeCavity = createBaseTextPaint(spec, textSizePx, text).apply {
        color = lerp(palette.canvasBackdrop, neon, 0.22f).toArgb()
    }
    canvas.drawText(text, cx, baselineY, tubeCavity)

    val tubeWall = createBaseTextPaint(spec, textSizePx, text).apply {
        style = Paint.Style.STROKE
        strokeWidth = 2.2f * density
        strokeJoin = Paint.Join.ROUND
        color = neon.copy(alpha = 0.94f).toArgb()
    }
    canvas.drawText(text, cx, baselineY, tubeWall)

    val filament = createBaseTextPaint(spec, textSizePx, text).apply {
        style = Paint.Style.STROKE
        strokeWidth = 0.9f * density
        strokeJoin = Paint.Join.ROUND
        color = lerp(Color.White, neon, 0.16f).toArgb()
    }
    canvas.drawText(text, cx, baselineY, filament)
}

/** 机能模板镂空终端：MajorMono 几何字符 + 水平模板断桥镂空切口 + 荧光扫描细线。 */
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
    val glow = createBaseTextPaint(spec, textSizePx, text).apply {
        style = Paint.Style.STROKE
        strokeWidth = 2.4f * density
        color = hudInk.copy(alpha = 0.24f).toArgb()
    }
    canvas.drawText(text, cx, baselineY, glow)

    val main = createBaseTextPaint(spec, textSizePx, text).apply {
        color = lerp(Color.White, hudInk, 0.44f).toArgb()
    }
    canvas.drawText(text, cx, baselineY, main)

    val w = main.measureText(text)
    val stencilCut = Paint().apply {
        color = palette.canvasBackdrop.copy(alpha = 0.88f).toArgb()
        strokeWidth = 1.6f * density
    }
    val cutY = baselineY - textSizePx * 0.38f
    canvas.drawLine(cx - w * 0.56f, cutY, cx + w * 0.56f, cutY, stencilCut)

    val scanPaint = Paint().apply {
        color = palette.canvasBackdrop.copy(alpha = 0.34f).toArgb()
        strokeWidth = 0.8f * density
    }
    var y = baselineY - textSizePx * 0.82f
    val step = max(2.6f * density, textSizePx * 0.08f)
    while (y < baselineY + textSizePx * 0.12f) {
        canvas.drawLine(cx - w * 0.55f, y, cx + w * 0.55f, y, scanPaint)
        y += step
    }
}

/** 致敬参考图 1（Korn）：街头狂草笔刷字体 + 逐字垂直抖动/拉伸 + 离散粗糙笔锋轮廓。 */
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
    val measurePaint = createBaseTextPaint(spec, textSizePx, text).apply { textAlign = Paint.Align.LEFT }
    val widths = FloatArray(text.length)
    measurePaint.getTextWidths(text, widths)
    val totalW = widths.sum()
    var cursorX = cx - totalW * 0.5f

    val ink = if (palette.accentLinked) palette.accentColor else palette.primaryInk
    val fillPaint = createBaseTextPaint(spec, textSizePx, text).apply {
        textAlign = Paint.Align.LEFT
        color = ink.toArgb()
        pathEffect = DiscretePathEffect(2.4f * density, 1.35f * density)
    }
    val roughStroke = createBaseTextPaint(spec, textSizePx, text).apply {
        textAlign = Paint.Align.LEFT
        style = Paint.Style.STROKE
        strokeWidth = 1.15f * density
        color = ink.toArgb()
        pathEffect = DiscretePathEffect(1.9f * density, 1.55f * density)
    }

    val glyphPath = Path()
    for (i in text.indices) {
        val ch = text[i].toString()
        val cw = widths[i]
        if (ch.isNotBlank()) {
            val h = fnv1a64("$seedHash:$i:$ch")
            val jitterY = (((h and 0xFF).toInt() / 255f) - 0.5f) * 7.2f * density
            val tiltDeg = ((((h ushr 8) and 0xFF).toInt() / 255f) - 0.5f) * 13f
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

/** 致敬参考图 4（Green Day）：粗犷马克笔摇滚字形 + 逐字有机基线微摆 + 丝网印刷裂纹与飞白肌理。 */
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
    val measurePaint = createBaseTextPaint(spec, textSizePx, text).apply { textAlign = Paint.Align.LEFT }
    val widths = FloatArray(text.length)
    measurePaint.getTextWidths(text, widths)
    val totalW = widths.sum()
    var cursorX = cx - totalW * 0.5f

    val ink = if (palette.accentLinked) palette.accentColor else palette.primaryInk
    val fillPaint = createBaseTextPaint(spec, textSizePx, text).apply {
        textAlign = Paint.Align.LEFT
        color = ink.toArgb()
        pathEffect = DiscretePathEffect(2.8f * density, 1.10f * density)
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
            val bounceY = (((h and 0xFF).toInt() / 255f) - 0.5f) * 3.8f * density
            val tiltDeg = ((((h ushr 8) and 0xFF).toInt() / 255f) - 0.5f) * 5.6f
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
            val scY = -(((h ushr 24) and 0xFF).toInt() / 255f) * textSizePx * 0.58f - textSizePx * 0.10f
            canvas.drawLine(-cw * 0.35f, scY, cw * 0.32f, scY - 2.2f * density, gritPaint)
            canvas.restore()
        }
        cursorX += cw
    }
}
