// 海报级艺术字元素与光学主题 Path 专项绘制：冰晶霜裂寒霜(#36)、烈焰余烬灼烧(#37)、全息镭射棱镜箔(#40)与科技噪点粒子(#41)。

package dev.codaomni.android.ui.screens

import android.graphics.Canvas
import android.graphics.LinearGradient
import android.graphics.Paint
import android.graphics.Path
import android.graphics.PathMeasure
import android.graphics.RectF
import android.graphics.Shader
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.graphics.toArgb
import java.util.Random
import kotlin.math.cos
import kotlin.math.max
import kotlin.math.min
import kotlin.math.sin

/** #36 冰晶霜裂寒霜体：极地寒冰渐变 + 字内晶格冰裂纹 + 底缘倒悬冰锥 + 六角雪晶星芒。 */
internal fun drawFrostIceCrystalText(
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
        canvas.drawText(text, cx, baselineY, createBaseTextPaint(spec, textSizePx, text).apply { color = Color(0xFFB5F0FF).toArgb() })
        return
    }
    val bounds = RectF()
    glyphPath.computeBounds(bounds, true)

    // 1. 冰川深蓝厚重立体切面底影
    val deepIce = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = Color(0xFF0E4570).toArgb() }
    for (s in 3 downTo 1) {
        canvas.save()
        canvas.translate(s * 0.65f * density, s * 0.80f * density)
        canvas.drawPath(glyphPath, deepIce)
        canvas.restore()
    }

    // 2. 寒冰渐变主填充
    val iceShader = LinearGradient(
        cx, bounds.top,
        cx, bounds.bottom,
        intArrayOf(
            Color(0xFFFFFFFF).toArgb(),
            Color(0xFFC2F3FF).toArgb(),
            Color(0xFF4EB8F0).toArgb(),
            Color(0xFF1F74B5).toArgb(),
            Color(0xFFD6F7FF).toArgb(),
        ),
        floatArrayOf(0f, 0.30f, 0.56f, 0.82f, 1f),
        Shader.TileMode.CLAMP,
    )
    canvas.drawPath(glyphPath, Paint(Paint.ANTI_ALIAS_FLAG).apply { shader = iceShader })

    // 3. 字形内部冰晶霜裂折线（裁切在字形内部，真实模拟冻裂冰块折射）
    canvas.save()
    canvas.clipPath(glyphPath)
    val darkCrack = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        style = Paint.Style.STROKE
        strokeWidth = 1.0f * density
        color = Color(0xAA0C4B78).toArgb()
    }
    val brightCrack = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        style = Paint.Style.STROKE
        strokeWidth = 0.85f * density
        color = Color(0xE0FFFFFF).toArgb()
    }
    val crackCount = max(6, text.length + 2)
    for (c in 0 until crackCount) {
        val h = fnv1a64("crack:$seedHash:$c")
        val sx = bounds.left + bounds.width() * ((c + 0.3f) / crackCount)
        val sy = bounds.top + (((h and 0xFF).toInt() / 255f) * bounds.height() * 0.35f)
        val mx = sx + ((((h ushr 8) and 0xFF).toInt() / 255f) - 0.5f) * 14f * density
        val my = sy + bounds.height() * 0.34f
        val ex = mx + ((((h ushr 16) and 0xFF).toInt() / 255f) - 0.5f) * 14f * density
        val ey = min(bounds.bottom + 2f * density, my + bounds.height() * 0.38f)
        val p = Path().apply { moveTo(sx, sy); lineTo(mx, my); lineTo(ex, ey) }
        canvas.drawPath(p, darkCrack)
        canvas.save()
        canvas.translate(-0.7f * density, -0.7f * density)
        canvas.drawPath(p, brightCrack)
        canvas.restore()
    }
    canvas.restore()

    // 寒霜锐白外棱线
    canvas.drawPath(
        glyphPath,
        Paint(Paint.ANTI_ALIAS_FLAG).apply {
            style = Paint.Style.STROKE
            strokeWidth = 1.15f * density
            color = Color(0xE6EEFCFF).toArgb()
        },
    )

    // 4. 逐字底缘倒悬晶莹冰锥
    var curX = startX
    val chPath = Path()
    val cb = RectF()
    val icicleFill = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        shader = LinearGradient(
            cx, bounds.bottom - 2f * density,
            cx, bounds.bottom + 18f * density,
            intArrayOf(Color(0xE6DDF8FF).toArgb(), Color(0xB85AC8FA).toArgb()),
            floatArrayOf(0f, 1f),
            Shader.TileMode.CLAMP,
        )
    }
    val icicleHighlight = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        color = Color(0xE6FFFFFF).toArgb()
        strokeWidth = 0.75f * density
    }
    for (i in text.indices) {
        val cw = widths[i]
        if (!text[i].isWhitespace()) {
            chPath.reset()
            measurePaint.getTextPath(text, i, i + 1, curX, baselineY, chPath)
            if (!chPath.isEmpty) {
                chPath.computeBounds(cb, true)
                val h = fnv1a64("icicle:$seedHash:$i")
                val ix = cb.left + cb.width() * (0.28f + (((h and 0xFF).toInt() / 255f) * 0.44f))
                val iw = (2.2f + (((h ushr 8) and 0x3F).toInt() / 63f) * 1.5f) * density
                val ih = (7.5f + (((h ushr 16) and 0xFF).toInt() / 255f) * 11f) * density
                val icicle = Path().apply {
                    moveTo(ix - iw, cb.bottom - 1.5f * density)
                    lineTo(ix + iw, cb.bottom - 1.5f * density)
                    lineTo(ix + iw * 0.12f, cb.bottom + ih)
                    close()
                }
                canvas.drawPath(icicle, icicleFill)
                canvas.drawLine(ix - iw * 0.6f, cb.bottom - 1f * density, ix + iw * 0.12f, cb.bottom + ih, icicleHighlight)
            }
        }
        curX += cw
    }

    // 5. 六角霜晶星芒点缀
    val starPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        color = Color(0xE6FFFFFF).toArgb()
        strokeWidth = 1.0f * density
        strokeCap = Paint.Cap.ROUND
    }
    val stars = listOf(
        Triple(bounds.left + bounds.width() * 0.08f, bounds.top - 2f * density, 5.2f * density),
        Triple(bounds.left + bounds.width() * 0.54f, bounds.top - 4f * density, 4.2f * density),
        Triple(bounds.right - bounds.width() * 0.06f, bounds.top + 3f * density, 5.6f * density),
    )
    for ((sx, sy, sr) in stars) {
        for (a in 0 until 3) {
            val rad = Math.toRadians(a * 60.0)
            val dx = (cos(rad) * sr).toFloat()
            val dy = (sin(rad) * sr).toFloat()
            canvas.drawLine(sx - dx, sy - dy, sx + dx, sy + dy, starPaint)
        }
    }
}

/** #37 烈焰余烬灼烧体：白炽黑体热辐射主字 + 顶缘升腾曲线火舌 + 飘散炽热火星余烬。 */
internal fun drawInfernoEmberFlameText(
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
        canvas.drawText(text, cx, baselineY, createBaseTextPaint(spec, textSizePx, text).apply { color = Color(0xFFFF6A00).toArgb() })
        return
    }
    val bounds = RectF()
    glyphPath.computeBounds(bounds, true)

    // 1. 升腾三层曲线火舌（外层暗绯红 -> 中层炽橙 -> 内层白黄焰心）
    val outerFlames = Path()
    val midFlames = Path()
    val innerFlames = Path()
    var curX = startX
    val chPath = Path()
    val cb = RectF()

    fun addFlameTongue(target: Path, bx: Float, by: Float, halfW: Float, heightPx: Float, lean: Float) {
        target.moveTo(bx - halfW, by + 3f * density)
        target.cubicTo(
            bx - halfW * 0.9f, by - heightPx * 0.35f,
            bx + lean * 0.4f - halfW * 0.35f, by - heightPx * 0.72f,
            bx + lean, by - heightPx,
        )
        target.cubicTo(
            bx + lean * 0.4f + halfW * 0.55f, by - heightPx * 0.62f,
            bx + halfW * 0.95f, by - heightPx * 0.28f,
            bx + halfW, by + 3f * density,
        )
        target.close()
    }

    for (i in text.indices) {
        val cw = widths[i]
        if (!text[i].isWhitespace()) {
            chPath.reset()
            measurePaint.getTextPath(text, i, i + 1, curX, baselineY, chPath)
            if (!chPath.isEmpty) {
                chPath.computeBounds(cb, true)
                val count = if (cw > textSizePx * 0.52f) 2 else 1
                for (f in 0 until count) {
                    val h = fnv1a64("flame:$seedHash:$i:$f")
                    val frac = if (count == 1) 0.50f else (0.30f + f * 0.40f)
                    val fx = cb.left + cb.width() * frac
                    val fy = cb.top + 3.5f * density
                    val fh = (10f + (((h and 0xFF).toInt() / 255f) * 11f)) * density
                    val fw = (5.0f + (((h ushr 8) and 0x3F).toInt() / 63f) * 3.0f) * density
                    val lean = ((((h ushr 16) and 0xFF).toInt() / 255f) - 0.5f) * 9f * density
                    addFlameTongue(outerFlames, fx, fy, fw, fh, lean)
                    addFlameTongue(midFlames, fx, fy + 1f * density, fw * 0.70f, fh * 0.76f, lean * 0.72f)
                    addFlameTongue(innerFlames, fx, fy + 2f * density, fw * 0.42f, fh * 0.50f, lean * 0.45f)
                }
            }
        }
        curX += cw
    }

    canvas.drawPath(outerFlames, Paint(Paint.ANTI_ALIAS_FLAG).apply { color = Color(0xE8C81A08).toArgb() })
    canvas.drawPath(midFlames, Paint(Paint.ANTI_ALIAS_FLAG).apply { color = Color(0xF0FF7400).toArgb() })
    canvas.drawPath(innerFlames, Paint(Paint.ANTI_ALIAS_FLAG).apply { color = Color(0xF2FFE659).toArgb() })

    // 2. 焦炭暗边锁形 + 白炽底→炽橙→暗红焦顶黑体热辐射主字
    val charBorder = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        style = Paint.Style.STROKE
        strokeWidth = 2.4f * density
        strokeJoin = Paint.Join.ROUND
        color = Color(0xE0260704).toArgb()
    }
    canvas.drawPath(glyphPath, charBorder)

    val heatFill = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        shader = LinearGradient(
            cx, bounds.bottom,
            cx, bounds.top,
            intArrayOf(
                Color(0xFFFFFDF0).toArgb(),
                Color(0xFFFFE14A).toArgb(),
                Color(0xFFFF6600).toArgb(),
                Color(0xFFC91808).toArgb(),
            ),
            floatArrayOf(0f, 0.28f, 0.68f, 1f),
            Shader.TileMode.CLAMP,
        )
    }
    canvas.drawPath(glyphPath, heatFill)

    // 3. 向上飘散的炽热余烬火星（收束在火舌上方安全区内，避免贴顶）
    val emberPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply { strokeCap = Paint.Cap.ROUND }
    for (e in 0 until 20) {
        val h = fnv1a64("ember:$seedHash:$e")
        val ex = bounds.left - 6f * density + (((h and 0xFF).toInt() / 255f) * (bounds.width() + 12f * density))
        val ey = bounds.top - 3f * density - ((((h ushr 8) and 0xFF).toInt() / 255f) * 15f * density)
        val er = (0.85f + (((h ushr 16) and 0x3F).toInt() / 63f) * 1.4f) * density
        emberPaint.color = if (e % 3 == 0) Color(0xFFFFF4A3).toArgb() else Color(0xFFFF7A18).toArgb()
        canvas.drawCircle(ex, ey, er, emberPaint)
    }
}

/** #40 全息镭射棱镜箔：光谱色散双棱边 + 多段银虹全息镭射箔面 + 斜向金属反光光带与菱形棱镜星芒。 */
internal fun drawHolographicPrismFoilText(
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
        canvas.drawText(text, cx, baselineY, createBaseTextPaint(spec, textSizePx, text).apply { color = Color(0xFFD6F5FF).toArgb() })
        return
    }
    val bounds = RectF()
    glyphPath.computeBounds(bounds, true)

    // 1. 棱镜色散双光谱外移细边（左青 + 右品红）
    val dispCyan = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        style = Paint.Style.STROKE
        strokeWidth = 1.6f * density
        strokeJoin = Paint.Join.ROUND
        color = Color(0xCC2EF4FF).toArgb()
    }
    val dispMagenta = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        style = Paint.Style.STROKE
        strokeWidth = 1.6f * density
        strokeJoin = Paint.Join.ROUND
        color = Color(0xCCFF4FD8).toArgb()
    }
    canvas.save()
    canvas.translate(-2.2f * density, -1.1f * density)
    canvas.drawPath(glyphPath, dispCyan)
    canvas.restore()
    canvas.save()
    canvas.translate(2.4f * density, 1.4f * density)
    canvas.drawPath(glyphPath, dispMagenta)
    canvas.restore()

    // 2. 全息银虹镭射箔主渐变（采用高奢珍珠银虹金属光泽）
    val foilFill = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        shader = LinearGradient(
            bounds.left, bounds.top,
            bounds.right, bounds.bottom,
            intArrayOf(
                Color(0xFFF5FCFF).toArgb(),
                Color(0xFF8EF4FF).toArgb(),
                Color(0xFFE6A8FF).toArgb(),
                Color(0xFFFFF4B8).toArgb(),
                Color(0xFF9BFFDE).toArgb(),
                Color(0xFFC8BEFF).toArgb(),
                Color(0xFFF7FAFF).toArgb(),
            ),
            floatArrayOf(0f, 0.18f, 0.36f, 0.54f, 0.72f, 0.88f, 1f),
            Shader.TileMode.CLAMP,
        )
    }
    canvas.drawPath(glyphPath, foilFill)

    // 3. 字形内部斜向镜面镭射折光亮带（模拟转角反光）
    canvas.save()
    canvas.clipPath(glyphPath)
    val bandOffsets = listOf(0.16f to 8.5f, 0.50f to 13.0f, 0.80f to 6.5f)
    for ((pos, bwDp) in bandOffsets) {
        val bx = bounds.left + bounds.width() * pos
        val bw = bwDp * density
        val skew = bounds.height() * 0.62f
        val band = Path().apply {
            moveTo(bx - bw * 0.5f + skew, bounds.top - 4f * density)
            lineTo(bx + bw * 0.5f + skew, bounds.top - 4f * density)
            lineTo(bx + bw * 0.5f - skew, bounds.bottom + 4f * density)
            lineTo(bx - bw * 0.5f - skew, bounds.bottom + 4f * density)
            close()
        }
        canvas.drawPath(
            band,
            Paint(Paint.ANTI_ALIAS_FLAG).apply {
                shader = LinearGradient(
                    bx - bw, bounds.top,
                    bx + bw, bounds.top,
                    intArrayOf(Color.Transparent.toArgb(), Color(0x9CFFFFFF).toArgb(), Color.Transparent.toArgb()),
                    floatArrayOf(0f, 0.5f, 1f),
                    Shader.TileMode.CLAMP,
                )
            },
        )
    }
    canvas.restore()

    // 4. 珍珠白高光细棱边 + 锋利四角棱镜折射星芒
    canvas.drawPath(
        glyphPath,
        Paint(Paint.ANTI_ALIAS_FLAG).apply {
            style = Paint.Style.STROKE
            strokeWidth = 0.95f * density
            color = Color(0xF0FFFFFF).toArgb()
        },
    )

    val flarePaint = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = Color(0xF2FFFFFF).toArgb() }
    fun drawPrismFlare(fx: Float, fy: Float, r: Float) {
        val p = Path().apply {
            moveTo(fx, fy - r); lineTo(fx + r * 0.18f, fy - r * 0.18f); lineTo(fx + r, fy)
            lineTo(fx + r * 0.18f, fy + r * 0.18f); lineTo(fx, fy + r); lineTo(fx - r * 0.18f, fy + r * 0.18f)
            lineTo(fx - r, fy); lineTo(fx - r * 0.18f, fy - r * 0.18f); close()
        }
        canvas.drawPath(p, flarePaint)
    }
    drawPrismFlare(bounds.left + bounds.width() * 0.24f, bounds.top + 2f * density, 7.5f * density)
    drawPrismFlare(bounds.left + bounds.width() * 0.78f, bounds.bottom - 3f * density, 6.4f * density)
}

/** #41 科技噪点粒子体，沿整组字形均匀采样，无方向性消散。 */
internal fun drawTechStippleNoiseText(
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
    val glyphs = Path()
    paint.getTextPath(text, 0, text.length, cx, baselineY, glyphs)
    if (glyphs.isEmpty) {
        paint.color = palette.primaryInk.toArgb()
        canvas.drawText(text, cx, baselineY, paint)
        return
    }
    val bounds = RectF()
    glyphs.computeBounds(bounds, true)
    val bright = palette.isBrightBackdrop
    val accent = when {
        palette.accentLinked -> palette.accentColor
        bright -> Color(0xFF075071)
        else -> Color(0xFF43F9DE)
    }
    val core = if (bright) Color(0xFF051730) else Color(0xFFF0FFFE)
    val blue = if (bright) Color(0xFF243687) else Color(0xFF469EFF)
    val violet = if (bright) Color(0xFF462680) else Color(0xFFAB96FF)
    val random = Random(seedHash)
    // 薄底光保留窄笔画和字腔，明暗两种画布反转明度方向。
    val underlay = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        shader = LinearGradient(
            bounds.left, bounds.top, bounds.left, bounds.bottom,
            intArrayOf(core.copy(.24f).toArgb(), accent.copy(.23f).toArgb(), blue.copy(.29f).toArgb()),
            null, Shader.TileMode.CLAMP,
        )
    }
    canvas.drawPath(glyphs, underlay)

    // 沿实际轮廓采样，外侧按平方距离衰减，内孔和细笔画附近保留负空间。
    val edge = Paint(Paint.ANTI_ALIAS_FLAG)
    val measure = PathMeasure(glyphs, false)
    val pos = FloatArray(2)
    val tangent = FloatArray(2)
    val spread = min(textSizePx * .14f, 6.5f * density)
    canvas.save()
    canvas.clipOutPath(glyphs)
    do {
        val length = measure.length
        var d = random.nextFloat() * 2f
        while (d < length) {
            if (measure.getPosTan(d, pos, tangent)) {
                val distance = random.nextFloat()
                val offset = (.8f + spread * distance * distance) * if (random.nextBoolean()) 1f else -1f
                val color = when (random.nextInt(6)) {
                    0 -> violet
                    1 -> core
                    else -> accent
                }
                edge.color = color.copy(alpha = .85f - .67f * distance).toArgb()
                canvas.drawCircle(
                    pos[0] + tangent[1] * offset, pos[1] - tangent[0] * offset,
                    .5f + .45f * random.nextFloat(), edge,
                )
            }
            d += 1.15f + random.nextFloat() * 2.8f
        }
    } while (measure.nextContour())
    canvas.restore()

    // 直径为物理像素，和屏幕密度、字号解耦。按亮度分桶批量提交，内循环不创建对象。
    val inks = listOf(violet, blue, lerp(blue, accent, .58f), accent, lerp(accent, core, .5f), core)
    val dots = inks.mapIndexed { index, ink ->
        Paint(Paint.ANTI_ALIAS_FLAG).apply {
            strokeCap = Paint.Cap.ROUND
            strokeWidth = 1f + index * .30f
            color = ink.copy(alpha = .78f + index * .044f).toArgb()
        }
    }
    val points = Array(dots.size) { FloatArray(1024) }
    val counts = IntArray(dots.size)
    val cell = if (textSizePx < 44f) 1.72f else 2.02f
    val phase = random.nextFloat() * 6.28f
    canvas.save()
    canvas.clipPath(glyphs)
    var y = bounds.top
    while (y <= bounds.bottom + cell) {
        val v = (y - bounds.top) / max(bounds.height(), 1f)
        var x = bounds.left
        while (x <= bounds.right + cell) {
            val u = (x - bounds.left) / max(bounds.width(), 1f)
            val shimmer = sin(phase + 32f * u + 5f * v) * .10f
            val tone = random.nextFloat() * .87f + .21f - .17f * v + shimmer
            val bin = (tone * dots.size).toInt().coerceIn(dots.indices)
            val batch = points[bin]
            batch[counts[bin]++] = x + (random.nextFloat() - .5f) * cell
            batch[counts[bin]++] = y + (random.nextFloat() - .5f) * cell
            if (counts[bin] == batch.size) {
                canvas.drawPoints(batch, dots[bin])
                counts[bin] = 0
            }
            x += cell
        }
        y += cell
    }
    for (i in dots.indices) if (counts[i] > 0) canvas.drawPoints(points[i], 0, counts[i], dots[i])
    canvas.restore()

    edge.style = Paint.Style.STROKE
    edge.strokeWidth = .75f
    edge.color = lerp(core, accent, .45f).copy(alpha = .36f).toArgb()
    canvas.drawPath(glyphs, edge)
}
