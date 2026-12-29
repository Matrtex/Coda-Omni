// 海报级艺术字科技与潮流主题 Path 专项绘制：科技粒子消散(#32)、美漫波普爆裂(#34)、复古 8-Bit 像素(#38)与涂鸦气泡贴纸(#39)。

package dev.codaomni.android.ui.screens

import android.graphics.Bitmap
import android.graphics.Canvas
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
import kotlin.math.roundToInt
import kotlin.math.sin

/** #32 科技粒子消散体：左侧精密发光点阵字形 + 右侧逐级崩解为飘散科技粒子流与速度光丝。 */
internal fun drawTechParticleDissolveText(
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
    val accent = if (palette.accentLinked) palette.accentColor else Color(0xFF28F0FF)
    val measurePaint = createBaseTextPaint(spec, textSizePx, text).apply { textAlign = Paint.Align.LEFT }
    val totalW = measurePaint.measureText(text).coerceAtLeast(1f)
    val startX = cx - totalW * 0.5f

    val glyphPath = Path()
    measurePaint.getTextPath(text, 0, text.length, startX, baselineY, glyphPath)
    if (glyphPath.isEmpty) {
        canvas.drawText(text, cx, baselineY, createBaseTextPaint(spec, textSizePx, text).apply { color = accent.toArgb() })
        return
    }
    val bounds = RectF()
    glyphPath.computeBounds(bounds, true)

    // 1. 左侧全息底层微光（从左 60% 向右平缓消隐，保证强辨识度同时保留点阵粒子通透感）
    val underlayPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        shader = LinearGradient(
            bounds.left, bounds.top,
            bounds.right, bounds.top,
            intArrayOf(
                Color(0x88E8FFFF).toArgb(),
                accent.copy(alpha = 0.52f).toArgb(),
                accent.copy(alpha = 0.14f).toArgb(),
                Color.Transparent.toArgb(),
            ),
            floatArrayOf(0f, 0.52f, 0.78f, 0.96f),
            Shader.TileMode.CLAMP,
        )
    }
    canvas.drawPath(glyphPath, underlayPaint)

    // 2. 字形内部精密科技发光微粒点阵（左侧紧密规整，右侧逐渐稀疏并出现随机空洞）
    val step = max(2.4f * density, textSizePx * 0.062f)
    val dotPaint = Paint(Paint.ANTI_ALIAS_FLAG)
    canvas.save()
    canvas.clipPath(glyphPath)
    var gy = bounds.top
    var row = 0
    while (gy <= bounds.bottom + step) {
        var gx = bounds.left
        var col = 0
        while (gx <= bounds.right + step) {
            val ratioX = ((gx - bounds.left) / max(bounds.width(), 1f)).coerceIn(0f, 1f)
            val h = fnv1a64("pdot:$seedHash:$row:$col")
            val rnd = (h and 0xFF).toInt() / 255f
            val keepThreshold = when {
                ratioX < 0.56f -> 0.96f
                ratioX < 0.80f -> 0.96f - (ratioX - 0.56f) * 1.8f
                else -> 0.52f - (ratioX - 0.80f) * 1.6f
            }
            if (rnd < keepThreshold) {
                val r = step * (0.32f + (((h ushr 8) and 0x1F).toInt() / 31f) * 0.14f)
                val colInk = lerp(Color.White, accent, (ratioX * 1.15f).coerceIn(0f, 1f))
                dotPaint.color = colInk.copy(alpha = (0.98f - ratioX * 0.25f).coerceIn(0.45f, 1f)).toArgb()
                if ((h and 3L) == 0L) {
                    canvas.drawRect(gx - r, gy - r, gx + r, gy + r, dotPaint)
                } else {
                    canvas.drawCircle(gx, gy, r, dotPaint)
                }
            }
            gx += step
            col++
        }
        gy += step
        row++
    }
    canvas.restore()

    // 3. 右侧消散粒子流与水平科技速度光丝（向右侧飘散，营造量子解构张力）
    val streakPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply { strokeCap = Paint.Cap.ROUND }
    val scatterCount = 86
    for (i in 0 until scatterCount) {
        val h = fnv1a64("dissolve:$seedHash:$i")
        val rx = ((h and 0xFF).toInt() / 255f)
        val ry = (((h ushr 8) and 0xFF).toInt() / 255f)
        val drift = rx * rx // 越靠右越稀疏加速飘散，同时收束在画布安全宽内不越界
        val px = min(bounds.right + 16f * density, bounds.left + bounds.width() * (0.56f + drift * 0.56f))
        val py = bounds.top - 4f * density + ry * (bounds.height() + 8f * density)
        val alpha = ((1f - drift) * 0.92f).coerceIn(0.14f, 0.95f)
        val pColor = if (i % 4 == 0) Color(0xFF9C7BFF) else lerp(Color.White, accent, min(1f, 0.35f + drift))
        val size = (0.95f + (((h ushr 16) and 0x3F).toInt() / 63f) * 2.1f) * density * (1f - drift * 0.35f)

        dotPaint.color = pColor.copy(alpha = alpha).toArgb()
        when (i % 5) {
            0 -> {
                val dp = Path().apply {
                    moveTo(px, py - size); lineTo(px + size, py); lineTo(px, py + size); lineTo(px - size, py); close()
                }
                canvas.drawPath(dp, dotPaint)
            }
            1 -> canvas.drawRect(px - size * 0.8f, py - size * 0.8f, px + size * 0.8f, py + size * 0.8f, dotPaint)
            else -> canvas.drawCircle(px, py, size * 0.85f, dotPaint)
        }

        if (i % 7 == 0) {
            streakPaint.color = accent.copy(alpha = alpha * 0.55f).toArgb()
            streakPaint.strokeWidth = 0.9f * density
            val len = (5f + (((h ushr 22) and 0x1F).toInt() / 31f) * 12f) * density
            canvas.drawLine(px - len, py, px, py, streakPaint)
        }
    }
}

/** #34 美漫波普爆裂体：背后锯齿漫画爆裂星芒 + 硬黑 3D 墨块挤出 + 红黄波普半调网点 + 粗黑漫画外框与速度高光。 */
internal fun drawComicPopActionText(
    canvas: Canvas,
    text: String,
    cx: Float,
    baselineY: Float,
    textSizePx: Float,
    spec: WordmarkTemplateSpec,
    density: Float,
    seedHash: Long,
) {
    val measurePaint = createBaseTextPaint(spec, textSizePx, text).apply { textAlign = Paint.Align.LEFT }
    val totalW = measurePaint.measureText(text).coerceAtLeast(1f)
    val startX = cx - totalW * 0.5f

    val glyphPath = Path()
    measurePaint.getTextPath(text, 0, text.length, startX, baselineY, glyphPath)
    if (glyphPath.isEmpty) {
        canvas.drawText(text, cx, baselineY, createBaseTextPaint(spec, textSizePx, text).apply { color = Color(0xFFFFE633).toArgb() })
        return
    }
    val bounds = RectF()
    glyphPath.computeBounds(bounds, true)

    // 1. 背后动感锯齿漫画爆裂底牌（收束边界确保左右锯齿完整留白不裁切）
    val midX = bounds.centerX()
    val midY = bounds.centerY()
    val rxOuter = bounds.width() * 0.56f + 7f * density
    val ryOuter = bounds.height() * 0.88f + 10f * density
    val spikes = 16
    val burstPath = Path()
    for (s in 0 until spikes * 2) {
        val ang = (s * PI / spikes).toFloat()
        val isTip = s % 2 == 0
        val h = fnv1a64("burst:$seedHash:$s")
        val jitter = if (isTip) 0.92f + ((h and 0x1F).toInt() / 31f) * 0.18f else 0.58f + ((h and 0x1F).toInt() / 31f) * 0.10f
        val px = midX + cos(ang) * rxOuter * jitter
        val py = midY + sin(ang) * ryOuter * jitter
        if (s == 0) burstPath.moveTo(px, py) else burstPath.lineTo(px, py)
    }
    burstPath.close()

    canvas.drawPath(burstPath, Paint(Paint.ANTI_ALIAS_FLAG).apply { color = Color(0xFFE62542).toArgb() })
    canvas.drawPath(
        burstPath,
        Paint(Paint.ANTI_ALIAS_FLAG).apply {
            style = Paint.Style.STROKE
            strokeWidth = 2.0f * density
            strokeJoin = Paint.Join.MITER
            color = Color(0xFF0E0F14).toArgb()
        },
    )

    // 2. 纯黑硬朗美漫 3D 立体墨块挤出（6 阶实色零模糊）
    val inkBlack = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = Color(0xFF0E0F14).toArgb() }
    val inkBlackStroke = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        style = Paint.Style.FILL_AND_STROKE
        strokeWidth = 2.6f * density
        strokeJoin = Paint.Join.ROUND
        color = Color(0xFF0E0F14).toArgb()
    }
    for (step in 5 downTo 1) {
        canvas.save()
        canvas.translate(step * 1.15f * density, step * 1.05f * density)
        canvas.drawPath(glyphPath, inkBlackStroke)
        canvas.restore()
    }

    // 3. 明黄→炽橙漫画主填色 + 下半部 Ben-Day 绯红波普半调圆点
    val comicFill = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        shader = LinearGradient(
            cx, bounds.top,
            cx, bounds.bottom,
            intArrayOf(Color(0xFFFFF44F).toArgb(), Color(0xFFFFC107).toArgb(), Color(0xFFFF6D00).toArgb()),
            floatArrayOf(0f, 0.52f, 1f),
            Shader.TileMode.CLAMP,
        )
    }
    canvas.drawPath(glyphPath, comicFill)

    canvas.save()
    canvas.clipPath(glyphPath)
    val benDayPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = Color(0xDDE01E37).toArgb() }
    val dotStep = max(3.6f * density, textSizePx * 0.092f)
    var y = bounds.top + bounds.height() * 0.36f
    var row = 0
    while (y <= bounds.bottom + dotStep) {
        val ratio = ((y - (bounds.top + bounds.height() * 0.36f)) / max(bounds.height() * 0.64f, 1f)).coerceIn(0f, 1f)
        val dr = dotStep * (0.14f + ratio * 0.28f)
        val xOff = if (row % 2 == 0) 0f else dotStep * 0.5f
        var x = bounds.left - dotStep + xOff
        while (x <= bounds.right + dotStep) {
            canvas.drawCircle(x, y, dr, benDayPaint)
            x += dotStep
        }
        y += dotStep * 0.84f
        row++
    }
    canvas.restore()

    // 4. 粗黑漫画硬描边 + 顶部白色漫画高光短划
    canvas.drawPath(
        glyphPath,
        Paint(Paint.ANTI_ALIAS_FLAG).apply {
            style = Paint.Style.STROKE
            strokeWidth = 2.6f * density
            strokeJoin = Paint.Join.ROUND
            color = Color(0xFF0E0F14).toArgb()
        },
    )

    val speedPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        color = Color(0xF0FFFFFF).toArgb()
        strokeWidth = 1.6f * density
        strokeCap = Paint.Cap.ROUND
    }
    canvas.drawLine(bounds.left - 10f * density, midY - 6f * density, bounds.left - 3f * density, midY - 6f * density, speedPaint)
    canvas.drawLine(bounds.left - 12f * density, midY + 4f * density, bounds.left - 4f * density, midY + 4f * density, speedPaint)
    canvas.drawLine(bounds.right + 3f * density, midY - 4f * density, bounds.right + 11f * density, midY - 4f * density, speedPaint)
    canvas.drawLine(bounds.right + 4f * density, midY + 6f * density, bounds.right + 10f * density, midY + 6f * density, speedPaint)
}

/** #38 复古 8-Bit 像素街机：真实低分辨率离屏量化采样 -> 锐利像素方阵 + 3D 阶梯像素阴影 + 街机落日霓虹分层配色。 */
internal fun drawRetro8BitArcadeText(
    canvas: Canvas,
    text: String,
    cx: Float,
    baselineY: Float,
    textSizePx: Float,
    spec: WordmarkTemplateSpec,
    palette: WordmarkRenderPalette,
    density: Float,
) {
    val gridRows = 14
    val samplePaint = Paint().apply {
        isAntiAlias = false
        typeface = createWordmarkTypeface(spec.glyph, text)
        textSize = gridRows.toFloat()
        textAlign = Paint.Align.LEFT
        letterSpacing = spec.letterSpacingEm
        color = Color.White.toArgb()
    }
    val rawW = samplePaint.measureText(text).coerceAtLeast(8f)
    val bmpW = (rawW + 4f).roundToInt().coerceIn(12, 136)
    val bmpH = (gridRows + 4).coerceAtLeast(16)

    val temp = Bitmap.createBitmap(bmpW, bmpH, Bitmap.Config.ARGB_8888)
    try {
        val tc = Canvas(temp)
        tc.drawText(text, 2f, gridRows.toFloat(), samplePaint)

        // 查找有效像素包围盒
        var minX = bmpW
        var maxX = -1
        var minY = bmpH
        var maxY = -1
        val pixels = IntArray(bmpW * bmpH)
        temp.getPixels(pixels, 0, bmpW, 0, 0, bmpW, bmpH)
        for (py in 0 until bmpH) {
            for (px in 0 until bmpW) {
                val a = (pixels[py * bmpW + px] ushr 24) and 0xFF
                if (a >= 96) {
                    if (px < minX) minX = px
                    if (px > maxX) maxX = px
                    if (py < minY) minY = py
                    if (py > maxY) maxY = py
                }
            }
        }
        if (maxX < minX || maxY < minY) {
            canvas.drawText(text, cx, baselineY, createBaseTextPaint(spec, textSizePx, text).apply { color = palette.primaryInk.toArgb() })
            return
        }

        val usedW = (maxX - minX + 1).coerceAtLeast(1)
        val usedH = (maxY - minY + 1).coerceAtLeast(1)
        val targetPaint = createBaseTextPaint(spec, textSizePx, text)
        val targetW = targetPaint.measureText(text).coerceAtLeast(textSizePx * 1.4f)
        val cell = min(targetW / usedW, (textSizePx * 0.88f) / usedH).coerceIn(2.0f * density, 6.2f * density)
        val drawW = usedW * cell
        val drawH = usedH * cell
        val originX = cx - drawW * 0.5f
        val originY = baselineY - drawH * 0.88f
        val gap = cell * 0.12f

        // 1. 2 阶深紫红像素 3D 阶梯阴影
        val shadowDeep = Paint().apply { color = Color(0xFF1A0B3B).toArgb() }
        val shadowMid = Paint().apply { color = Color(0xFF8C1D6A).toArgb() }
        for (py in minY..maxY) {
            for (px in minX..maxX) {
                if (((pixels[py * bmpW + px] ushr 24) and 0xFF) < 96) continue
                val bx = originX + (px - minX) * cell
                val by = originY + (py - minY) * cell
                canvas.drawRect(bx + cell * 1.4f, by + cell * 1.4f, bx + cell * 2.4f - gap, by + cell * 2.4f - gap, shadowDeep)
                canvas.drawRect(bx + cell * 0.7f, by + cell * 0.7f, bx + cell * 1.7f - gap, by + cell * 1.7f - gap, shadowMid)
            }
        }

        // 2. 经典 80s 街机分层彩色像素块（白青 -> 霓虹青 -> 街机金黄 -> 落日橙 -> 炽品红）
        val rowPalette = arrayOf(
            Color(0xFFFFFFFF),
            Color(0xFF72F9FF),
            Color(0xFF39D8FF),
            Color(0xFFFFF04D),
            Color(0xFFFFA826),
            Color(0xFFFF3888),
        )
        val frontPaint = Paint()
        val hiPaint = Paint().apply { color = Color(0x66FFFFFF).toArgb() }
        for (py in minY..maxY) {
            val rowFrac = ((py - minY).toFloat() / max(usedH - 1, 1)).coerceIn(0f, 1f)
            val pIdx = (rowFrac * (rowPalette.size - 1)).roundToInt().coerceIn(0, rowPalette.lastIndex)
            frontPaint.color = rowPalette[pIdx].toArgb()
            for (px in minX..maxX) {
                if (((pixels[py * bmpW + px] ushr 24) and 0xFF) < 96) continue
                val bx = originX + (px - minX) * cell
                val by = originY + (py - minY) * cell
                canvas.drawRect(bx, by, bx + cell - gap, by + cell - gap, frontPaint)
                canvas.drawRect(bx, by, bx + cell - gap, by + cell * 0.24f, hiPaint)
            }
        }
    } finally {
        temp.recycle()
    }
}

/** #39 美式涂鸦气泡贴纸：加厚纯白异形模切贴纸白边 + 厚重街头黑墨外框 + 撞色气泡渐变与弧形高光。 */
internal fun drawGraffitiBubbleStickerText(
    canvas: Canvas,
    text: String,
    cx: Float,
    baselineY: Float,
    textSizePx: Float,
    spec: WordmarkTemplateSpec,
    density: Float,
) {
    val measurePaint = createBaseTextPaint(spec, textSizePx, text).apply { textAlign = Paint.Align.LEFT }
    val totalW = measurePaint.measureText(text).coerceAtLeast(1f)
    val startX = cx - totalW * 0.5f

    val glyphPath = Path()
    measurePaint.getTextPath(text, 0, text.length, startX, baselineY, glyphPath)
    if (glyphPath.isEmpty) {
        canvas.drawText(text, cx, baselineY, createBaseTextPaint(spec, textSizePx, text).apply { color = Color(0xFFFF4D94).toArgb() })
        return
    }
    val bounds = RectF()
    glyphPath.computeBounds(bounds, true)

    // 1. 异形贴纸落地阴影 + 纯白乙烯基模切厚白边（Die-cut Vinyl Sticker）
    val vinylWidth = max(9.5f * density, textSizePx * 0.28f)
    val stickerShadow = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        style = Paint.Style.FILL_AND_STROKE
        strokeWidth = vinylWidth
        strokeJoin = Paint.Join.ROUND
        strokeCap = Paint.Cap.ROUND
        color = Color(0x7807080D).toArgb()
    }
    canvas.save()
    canvas.translate(2.2f * density, 4.2f * density)
    canvas.drawPath(glyphPath, stickerShadow)
    canvas.restore()

    val whiteVinyl = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        style = Paint.Style.FILL_AND_STROKE
        strokeWidth = vinylWidth
        strokeJoin = Paint.Join.ROUND
        strokeCap = Paint.Cap.ROUND
        color = Color(0xFFFAF8F4).toArgb()
    }
    canvas.drawPath(glyphPath, whiteVinyl)

    // 2. 贴纸内部深紫 3D 涂鸦立体底块 + 粗黑街头墨线勾边
    val purpleBlock = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        style = Paint.Style.FILL_AND_STROKE
        strokeWidth = max(3.6f * density, textSizePx * 0.11f)
        strokeJoin = Paint.Join.ROUND
        color = Color(0xFF3E187A).toArgb()
    }
    canvas.save()
    canvas.translate(2.8f * density, 3.0f * density)
    canvas.drawPath(glyphPath, purpleBlock)
    canvas.restore()

    val blackInk = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        style = Paint.Style.FILL_AND_STROKE
        strokeWidth = max(3.8f * density, textSizePx * 0.115f)
        strokeJoin = Paint.Join.ROUND
        color = Color(0xFF13141C).toArgb()
    }
    canvas.drawPath(glyphPath, blackInk)

    // 3. 撞色街头涂鸦渐变填充（炽粉 -> 活力橘 -> 柠檬黄）
    val graffitiFill = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        shader = LinearGradient(
            bounds.left, bounds.top,
            bounds.left, bounds.bottom,
            intArrayOf(
                Color(0xFFFFEE4A).toArgb(),
                Color(0xFFFF7D2D).toArgb(),
                Color(0xFFFF2B88).toArgb(),
            ),
            floatArrayOf(0f, 0.48f, 1f),
            Shader.TileMode.CLAMP,
        )
    }
    canvas.drawPath(glyphPath, graffitiFill)

    // 4. 贴纸内部顶缘气泡白色弧光点缀 + 角落涂鸦闪星
    canvas.save()
    canvas.clipPath(glyphPath)
    val bubbleShine = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        color = Color(0xA8FFFFFF).toArgb()
        strokeWidth = 2.4f * density
        strokeCap = Paint.Cap.ROUND
    }
    val shineY = bounds.top + bounds.height() * 0.16f
    canvas.drawLine(bounds.left + 4f * density, shineY, bounds.right - 4f * density, shineY, bubbleShine)
    canvas.restore()

    val starPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = Color(0xFFFFEE4A).toArgb() }
    val starStroke = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        style = Paint.Style.STROKE
        strokeWidth = 1.2f * density
        color = Color(0xFF13141C).toArgb()
    }
    fun drawPopStar(sx: Float, sy: Float, r: Float) {
        val p = Path().apply {
            moveTo(sx, sy - r); lineTo(sx + r * 0.34f, sy - r * 0.34f); lineTo(sx + r, sy)
            lineTo(sx + r * 0.34f, sy + r * 0.34f); lineTo(sx, sy + r); lineTo(sx - r * 0.34f, sy + r * 0.34f)
            lineTo(sx - r, sy); lineTo(sx - r * 0.34f, sy - r * 0.34f); close()
        }
        canvas.drawPath(p, starPaint)
        canvas.drawPath(p, starStroke)
    }
    drawPopStar(bounds.left - 8f * density, bounds.top + 4f * density, 6.2f * density)
    drawPopStar(bounds.right + 9f * density, bounds.bottom - 5f * density, 5.4f * density)
}
