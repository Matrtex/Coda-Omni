// 海报级艺术字自然与有机主题 Path 专项绘制：暗黑流血滴落(#31)、液态熔融流体(#33)与自然树叶藤蔓(#35)。

package dev.codaomni.android.ui.screens

import android.graphics.Canvas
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

/** #31 暗黑流血滴落体：哥特锐角字形 + 逐字底缘粘稠垂滴血柱/悬垂血珠 + 湿润动脉绯红镜面高光。 */
internal fun drawBloodDripHorrorText(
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
    val widths = FloatArray(text.length)
    measurePaint.getTextWidths(text, widths)
    val totalW = widths.sum().coerceAtLeast(1f)
    val startX = cx - totalW * 0.5f

    val glyphPath = Path()
    measurePaint.getTextPath(text, 0, text.length, startX, baselineY, glyphPath)
    if (glyphPath.isEmpty) {
        canvas.drawText(text, cx, baselineY, createBaseTextPaint(spec, textSizePx, text).apply { color = Color(0xFFD90E22).toArgb() })
        return
    }
    val bounds = RectF()
    glyphPath.computeBounds(bounds, true)

    // 1. 构造逐字真实粘稠垂滴血柱与悬垂血珠 Path（从字符真实底缘自然垂落）
    val dripsPath = Path()
    val droplets = ArrayList<Triple<Float, Float, Float>>()
    val glossDots = ArrayList<Triple<Float, Float, Float>>()
    var curX = startX
    val charPath = Path()
    val charBounds = RectF()

    for (i in text.indices) {
        val ch = text[i]
        val cw = widths[i]
        if (!ch.isWhitespace()) {
            charPath.reset()
            measurePaint.getTextPath(text, i, i + 1, curX, baselineY, charPath)
            if (!charPath.isEmpty) {
                charPath.computeBounds(charBounds, true)
                val h = fnv1a64("blood:$seedHash:$i:$ch")
                val dripCount = if (cw > textSizePx * 0.55f) 2 else 1
                for (d in 0 until dripCount) {
                    val dh = fnv1a64("drip:$h:$d")
                    val frac = if (dripCount == 1) 0.50f else (0.28f + d * 0.44f)
                    val ax = charBounds.left + charBounds.width() * frac
                    val ay = charBounds.bottom - 2.2f * density
                    val dripLen = (9f + (((dh and 0xFF).toInt() / 255f) * 19f)) * density
                    val neckHalf = (2.6f + (((dh ushr 8) and 0x3F).toInt() / 63f) * 1.6f) * density
                    val waistHalf = neckHalf * 0.42f
                    val bulbR = neckHalf * 0.86f
                    val tipY = ay + dripLen

                    // 粘稠流体曲线：宽颈融合 -> 收腰拉丝 -> 饱满垂坠水滴球
                    dripsPath.moveTo(ax - neckHalf * 1.35f, ay - 1.5f * density)
                    dripsPath.cubicTo(
                        ax - neckHalf * 0.8f, ay + dripLen * 0.25f,
                        ax - waistHalf, ay + dripLen * 0.58f,
                        ax - bulbR, tipY - bulbR * 0.65f,
                    )
                    dripsPath.cubicTo(
                        ax - bulbR * 1.05f, tipY + bulbR * 0.65f,
                        ax + bulbR * 1.05f, tipY + bulbR * 0.65f,
                        ax + bulbR, tipY - bulbR * 0.65f,
                    )
                    dripsPath.cubicTo(
                        ax + waistHalf, ay + dripLen * 0.58f,
                        ax + neckHalf * 0.8f, ay + dripLen * 0.25f,
                        ax + neckHalf * 1.35f, ay - 1.5f * density,
                    )
                    dripsPath.close()

                    glossDots.add(Triple(ax - bulbR * 0.32f, tipY - bulbR * 0.18f, max(0.95f * density, bulbR * 0.32f)))
                    if (((dh ushr 16) and 0x3L) == 0L) {
                        val dropY = tipY + (5.5f + (((dh ushr 20) and 0x1F).toInt() / 31f) * 5.0f) * density
                        val dropR = max(1.3f * density, bulbR * 0.62f)
                        droplets.add(Triple(ax, dropY, dropR))
                        glossDots.add(Triple(ax - dropR * 0.28f, dropY - dropR * 0.20f, dropR * 0.30f))
                    }
                }
            }
        }
        curX += cw
    }

    val combined = Path(glyphPath).apply { addPath(dripsPath) }

    // 2. 深暗血凝硬投影（凸显厚重粘稠立体感，绝无灰雾阴影）
    val shadowPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = Color(0xE01A0205).toArgb() }
    canvas.save()
    canvas.translate(2.0f * density, 2.8f * density)
    canvas.drawPath(combined, shadowPaint)
    canvas.restore()

    // 3. 动脉鲜红→深黑樱桃渐变填充
    val bloodShader = LinearGradient(
        cx, bounds.top,
        cx, bounds.bottom + 24f * density,
        intArrayOf(
            Color(0xFFFF364A).toArgb(),
            Color(0xFFD10A1E).toArgb(),
            Color(0xFF860312).toArgb(),
            Color(0xFF3E0108).toArgb(),
        ),
        floatArrayOf(0f, 0.36f, 0.72f, 1f),
        Shader.TileMode.CLAMP,
    )
    val fillPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply { shader = bloodShader }
    canvas.drawPath(combined, fillPaint)

    // 独立滴落的悬空圆血珠
    for ((dx, dy, dr) in droplets) {
        val dropPath = Path().apply {
            moveTo(dx, dy - dr * 1.45f)
            cubicTo(dx + dr * 0.9f, dy - dr * 0.2f, dx + dr * 1.05f, dy + dr * 0.95f, dx, dy + dr)
            cubicTo(dx - dr * 1.05f, dy + dr * 0.95f, dx - dr * 0.9f, dy - dr * 0.2f, dx, dy - dr * 1.45f)
            close()
        }
        canvas.drawPath(dropPath, fillPaint)
    }

    // 4. 暗红边缘锁边 + 湿润血面顶部反光 + 血珠白色高光点
    val edgePaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        style = Paint.Style.STROKE
        strokeWidth = 0.95f * density
        strokeJoin = Paint.Join.ROUND
        color = Color(0xCC2B0207).toArgb()
    }
    canvas.drawPath(combined, edgePaint)

    canvas.save()
    canvas.clipPath(glyphPath)
    val wetTopBand = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        shader = LinearGradient(
            cx, bounds.top,
            cx, bounds.top + bounds.height() * 0.28f,
            intArrayOf(Color(0x88FFD6DC).toArgb(), Color.Transparent.toArgb()),
            floatArrayOf(0f, 1f),
            Shader.TileMode.CLAMP,
        )
    }
    canvas.drawRect(bounds.left, bounds.top, bounds.right, bounds.top + bounds.height() * 0.30f, wetTopBand)
    canvas.restore()

    val glossPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = Color(0xD6FFEAF0).toArgb() }
    for ((gx, gy, gr) in glossDots) {
        canvas.drawCircle(gx, gy, gr, glossPaint)
    }
}

/** #33 液态熔融流体体：圆润膨胀有机液态轮廓 + 字符间黏连液桥 + 镜面水银/油膜环境反射与湿润月牙高光。 */
internal fun drawMoltenLiquidBlobText(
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
    val totalW = widths.sum().coerceAtLeast(1f)
    val startX = cx - totalW * 0.5f

    val glyphPath = Path()
    measurePaint.getTextPath(text, 0, text.length, startX, baselineY, glyphPath)
    if (glyphPath.isEmpty) {
        canvas.drawText(text, cx, baselineY, createBaseTextPaint(spec, textSizePx, text).apply { color = palette.primaryInk.toArgb() })
        return
    }
    val bounds = RectF()
    glyphPath.computeBounds(bounds, true)

    // 1. 构造字符间黏连液桥与表面张力小液滴
    val bridges = Path()
    val droplets = ArrayList<Triple<Float, Float, Float>>()
    var curX = startX
    var prevRight = Float.NaN
    val charPath = Path()
    val cb = RectF()
    val charRects = ArrayList<RectF>()

    for (i in text.indices) {
        val ch = text[i]
        val cw = widths[i]
        if (!ch.isWhitespace()) {
            charPath.reset()
            measurePaint.getTextPath(text, i, i + 1, curX, baselineY, charPath)
            if (!charPath.isEmpty) {
                charPath.computeBounds(cb, true)
                charRects.add(RectF(cb))
                if (!prevRight.isNaN() && cb.left - prevRight < textSizePx * 0.24f) {
                    val h = fnv1a64("bridge:$seedHash:$i")
                    val midY = cb.top + cb.height() * (0.34f + (((h and 0xFF).toInt() / 255f) * 0.34f))
                    val x0 = prevRight - 2.5f * density
                    val x1 = cb.left + 2.5f * density
                    val xm = (x0 + x1) * 0.5f
                    val halfSpan = 4.2f * density
                    bridges.moveTo(x0, midY - halfSpan)
                    bridges.quadTo(xm, midY - halfSpan * 0.28f, x1, midY - halfSpan)
                    bridges.lineTo(x1, midY + halfSpan)
                    bridges.quadTo(xm, midY + halfSpan * 0.28f, x0, midY + halfSpan)
                    bridges.close()
                }
                prevRight = cb.right
            }
        } else {
            prevRight = Float.NaN
        }
        curX += cw
    }

    for (k in 0 until 4) {
        val h = fnv1a64("blobdot:$seedHash:$k")
        val rx = bounds.left + bounds.width() * (0.14f + k * 0.24f)
        val topSide = k % 2 == 0
        val ry = if (topSide) bounds.top - (4.5f + ((h and 0x1F).toInt() / 31f) * 5f) * density
        else bounds.bottom + (4.5f + ((h and 0x1F).toInt() / 31f) * 6f) * density
        val r = (2.4f + (((h ushr 8) and 0x3F).toInt() / 63f) * 2.2f) * density
        droplets.add(Triple(rx, ry, r))
    }

    // 2. 膨胀圆角轮廓阴影（液态水银饱满张力）
    val inflateWidth = max(3.8f * density, textSizePx * 0.13f)
    // 纯纵向熔融液态水银/虹彩反射（确保全词每个字母呈现饱满的液态镜面明暗地平线）
    val liquidShader = LinearGradient(
        cx, bounds.top - 4f * density,
        cx, bounds.bottom + 8f * density,
        intArrayOf(
            Color(0xFFFFFFFF).toArgb(),
            Color(0xFFB3F2FF).toArgb(),
            Color(0xFF425C8F).toArgb(),
            Color(0xFF171E38).toArgb(),
            Color(0xFF7D4FB8).toArgb(),
            Color(0xFFE7AFFF).toArgb(),
            Color(0xFFEBF9FF).toArgb(),
        ),
        floatArrayOf(0f, 0.22f, 0.42f, 0.54f, 0.68f, 0.86f, 1f),
        Shader.TileMode.CLAMP,
    )

    val dropShadowStroke = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        style = Paint.Style.FILL_AND_STROKE
        strokeWidth = inflateWidth
        strokeJoin = Paint.Join.ROUND
        strokeCap = Paint.Cap.ROUND
        color = Color(0xAA070B14).toArgb()
    }
    canvas.save()
    canvas.translate(1.5f * density, 3.8f * density)
    canvas.drawPath(glyphPath, dropShadowStroke)
    canvas.drawPath(bridges, Paint(Paint.ANTI_ALIAS_FLAG).apply { color = Color(0xAA070B14).toArgb() })
    canvas.restore()

    // 3. 膨胀液态本体与黏连液桥（高光水银环境反射）
    val moltenBody = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        style = Paint.Style.FILL_AND_STROKE
        strokeWidth = inflateWidth
        strokeJoin = Paint.Join.ROUND
        strokeCap = Paint.Cap.ROUND
        shader = liquidShader
    }
    canvas.drawPath(glyphPath, moltenBody)
    canvas.drawPath(bridges, Paint(Paint.ANTI_ALIAS_FLAG).apply { shader = liquidShader })
    for ((dx, dy, dr) in droplets) {
        canvas.drawCircle(dx, dy, dr, Paint(Paint.ANTI_ALIAS_FLAG).apply { shader = liquidShader })
        canvas.drawCircle(dx - dr * 0.30f, dy - dr * 0.30f, dr * 0.32f, Paint(Paint.ANTI_ALIAS_FLAG).apply { color = Color(0xF0FFFFFF).toArgb() })
    }

    // 4. 字符顶部弧形湿润高光反射月牙 + 外缘细银液面亮边
    val outerRim = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        style = Paint.Style.STROKE
        strokeWidth = 1.0f * density
        strokeJoin = Paint.Join.ROUND
        color = Color(0x88FFFFFF).toArgb()
    }
    canvas.drawPath(glyphPath, outerRim)

    val specArcPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        style = Paint.Style.STROKE
        strokeWidth = 1.7f * density
        strokeCap = Paint.Cap.ROUND
        color = Color(0xECFFFFFF).toArgb()
    }
    for (rect in charRects) {
        val arcRect = RectF(
            rect.left + rect.width() * 0.14f,
            rect.top + rect.height() * 0.05f,
            rect.left + rect.width() * 0.64f,
            rect.top + rect.height() * 0.30f,
        )
        canvas.drawArc(arcRect, 200f, 78f, false, specArcPaint)
    }
}

/** #35 自然树叶藤蔓体：森系有机字形 + 沿底缘与字冠自然攀援的矢量藤蔓 + 丰盈脉络双生叶片与花苞（不横穿遮挡字面）。 */
internal fun drawBotanicalLeafVineText(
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
        canvas.drawText(text, cx, baselineY, createBaseTextPaint(spec, textSizePx, text).apply { color = Color(0xFF7CE068).toArgb() })
        return
    }
    val bounds = RectF()
    glyphPath.computeBounds(bounds, true)

    fun drawLeaf(px: Float, py: Float, angleDeg: Float, length: Float, widthPx: Float, bright: Boolean) {
        canvas.save()
        canvas.translate(px, py)
        canvas.rotate(angleDeg)
        val leafPath = Path().apply {
            moveTo(0f, 0f)
            quadTo(length * 0.44f, -widthPx, length, 0f)
            quadTo(length * 0.44f, widthPx, 0f, 0f)
            close()
        }
        val leafPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            shader = LinearGradient(
                0f, -widthPx, length, widthPx,
                intArrayOf(
                    (if (bright) Color(0xFFE0FA8E) else Color(0xFF7ED962)).toArgb(),
                    (if (bright) Color(0xFF47B34B) else Color(0xFF1F6B35)).toArgb(),
                ),
                floatArrayOf(0f, 1f),
                Shader.TileMode.CLAMP,
            )
        }
        canvas.drawPath(leafPath, leafPaint)
        val edgeP = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            style = Paint.Style.STROKE
            strokeWidth = 0.65f * density
            color = Color(0x88123D1E).toArgb()
        }
        canvas.drawPath(leafPath, edgeP)
        val veinPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            color = Color(0xB8EFFFC8).toArgb()
            strokeWidth = 0.75f * density
        }
        canvas.drawLine(length * 0.08f, 0f, length * 0.86f, 0f, veinPaint)
        canvas.restore()
    }

    // 1. 底部托举波浪藤蔓与后景舒展大叶（沿字底托举，绝不横切遮挡字母主体）
    val lowerVine = Path().apply {
        moveTo(bounds.left - 8f * density, bounds.bottom + 3f * density)
        cubicTo(
            bounds.left + bounds.width() * 0.30f, bounds.bottom + 11f * density,
            bounds.left + bounds.width() * 0.68f, bounds.bottom - 4f * density,
            bounds.right + 10f * density, bounds.bottom + 4f * density,
        )
    }
    val upperTendril = Path().apply {
        moveTo(bounds.left + bounds.width() * 0.06f, bounds.top + 3f * density)
        cubicTo(
            bounds.left + bounds.width() * 0.34f, bounds.top - 10f * density,
            bounds.left + bounds.width() * 0.66f, bounds.top + 6f * density,
            bounds.right - bounds.width() * 0.04f, bounds.top - 5f * density,
        )
    }
    val vineStroke = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        style = Paint.Style.STROKE
        strokeWidth = 1.8f * density
        strokeCap = Paint.Cap.ROUND
        color = Color(0xFF439649).toArgb()
    }
    canvas.drawPath(lowerVine, vineStroke)
    vineStroke.strokeWidth = 1.35f * density
    vineStroke.color = Color(0xCC64BC56).toArgb()
    canvas.drawPath(upperTendril, vineStroke)

    // 后景顶部与底部的丰盈双生叶片簇
    for (k in 0 until 8) {
        val t = (k + 0.45f) / 8f
        val h = fnv1a64("leafback:$seedHash:$k")
        val lx = bounds.left + bounds.width() * t
        val topBranch = k % 2 == 0
        val ly = if (topBranch) bounds.top + 2f * density else bounds.bottom + 2f * density
        val angle = if (topBranch) -140f + (((h and 0xFF).toInt() / 255f) * 100f)
        else 30f + (((h and 0xFF).toInt() / 255f) * 120f)
        val len = (11f + (((h ushr 8) and 0x3F).toInt() / 63f) * 7.5f) * density
        drawLeaf(lx, ly, angle, len, len * 0.40f, bright = k % 3 == 0)
    }

    // 2. 森系有机渐变主字形（林荫深底影 + 嫩芽至深苔渐变 + 细叶脉暗勾边）
    canvas.save()
    canvas.translate(1.6f * density, 2.4f * density)
    canvas.drawPath(glyphPath, Paint(Paint.ANTI_ALIAS_FLAG).apply { color = Color(0xCC0A1F10).toArgb() })
    canvas.restore()

    val leafGlyphFill = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        shader = LinearGradient(
            cx, bounds.top,
            cx, bounds.bottom,
            intArrayOf(
                Color(0xFFE7FC9F).toArgb(),
                Color(0xFF83DC63).toArgb(),
                Color(0xFF2E8E45).toArgb(),
                Color(0xFF174F29).toArgb(),
            ),
            floatArrayOf(0f, 0.35f, 0.74f, 1f),
            Shader.TileMode.CLAMP,
        )
    }
    canvas.drawPath(glyphPath, leafGlyphFill)

    val outline = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        style = Paint.Style.STROKE
        strokeWidth = 1.0f * density
        color = Color(0xCC11361B).toArgb()
    }
    canvas.drawPath(glyphPath, outline)

    // 3. 前景字冠与底角自然生长的小嫩叶与花苞（错落攀附于字母边缘，保持字形通透清晰）
    val accentLeafPositions = listOf(
        Triple(bounds.left + bounds.width() * 0.04f, bounds.top + bounds.height() * 0.16f, -150f),
        Triple(bounds.left + bounds.width() * 0.24f, bounds.bottom - 1f * density, 140f),
        Triple(bounds.left + bounds.width() * 0.48f, bounds.top + bounds.height() * 0.08f, -45f),
        Triple(bounds.left + bounds.width() * 0.72f, bounds.bottom + 1f * density, 38f),
        Triple(bounds.right - bounds.width() * 0.04f, bounds.top + bounds.height() * 0.22f, -24f),
    )
    for ((lx, ly, ang) in accentLeafPositions) {
        drawLeaf(lx, ly, ang, 10.5f * density, 4.1f * density, bright = true)
        drawLeaf(lx, ly, ang + 34f, 7.2f * density, 2.8f * density, bright = false)
    }

    val petalPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = Color(0xFFFDF5B0).toArgb() }
    val budPoints = listOf(
        bounds.left + bounds.width() * 0.16f to bounds.top - 2f * density,
        bounds.left + bounds.width() * 0.58f to bounds.bottom + 5f * density,
        bounds.right - bounds.width() * 0.12f to bounds.top - 1f * density,
    )
    for ((bx, by) in budPoints) {
        canvas.drawCircle(bx, by, 2.3f * density, petalPaint)
        canvas.drawCircle(bx + 2.8f * density, by - 1.6f * density, 1.3f * density, petalPaint)
    }
}
