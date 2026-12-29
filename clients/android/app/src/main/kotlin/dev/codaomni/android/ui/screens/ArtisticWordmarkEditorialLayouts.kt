// 海报级艺术字重做构图专项绘制：装饰艺术鎏金缎带(#13)与禅意水墨圆相飞白狂草(#28)。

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
import kotlin.math.cos
import kotlin.math.min
import kotlin.math.sin

/** #13 装饰艺术鎏金缎带（1920s Art Deco 阶梯拱冠 + 铂金香槟双层金属字 + 细金菱形绶带，彻底告别呆板底字）。 */
internal fun drawArtDecoRibbonWordmark(
    canvas: Canvas,
    width: Float,
    height: Float,
    safeW: Float,
    display: String,
    spec: WordmarkTemplateSpec,
    density: Float,
) {
    val cx = width * 0.5f
    val goldBright = Color(0xFFF6DC9A)
    val goldMid = Color(0xFFD5A64A)
    val goldDark = Color(0xFF7D581F)
    val words = display.split(' ').filter { it.isNotBlank() }
    val hasTwoParts = words.size >= 2
    val primary = if (hasTwoParts) words.first().uppercase() else display.uppercase()
    val secondary = if (hasTwoParts) words.drop(1).joinToString(" ").uppercase() else ""

    // 1. 顶部与两侧装饰艺术阶梯几何拱线（极克制细金线条，零笨重外框）
    val decoLine = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        style = Paint.Style.STROKE
        strokeWidth = 0.95f * density
        color = goldBright.copy(alpha = 0.72f).toArgb()
    }
    val archW = min(safeW * 0.84f, 224f * density)
    val archTopY = height * 0.12f
    val archStep = 6.5f * density
    val archPath = Path().apply {
        moveTo(cx - archW * 0.5f, archTopY + archStep * 2f)
        lineTo(cx - archW * 0.5f + archStep, archTopY + archStep * 2f)
        lineTo(cx - archW * 0.5f + archStep, archTopY + archStep)
        lineTo(cx - archW * 0.18f, archTopY + archStep)
        lineTo(cx - archW * 0.12f, archTopY)
        lineTo(cx + archW * 0.12f, archTopY)
        lineTo(cx + archW * 0.18f, archTopY + archStep)
        lineTo(cx + archW * 0.5f - archStep, archTopY + archStep)
        lineTo(cx + archW * 0.5f - archStep, archTopY + archStep * 2f)
        lineTo(cx + archW * 0.5f, archTopY + archStep * 2f)
    }
    canvas.drawPath(archPath, decoLine)

    // 顶部正中菱形拱心宝石
    val dR = 3.2f * density
    val gemPath = Path().apply {
        moveTo(cx, archTopY - dR)
        lineTo(cx + dR, archTopY)
        lineTo(cx, archTopY + dR)
        lineTo(cx - dR, archTopY)
        close()
    }
    canvas.drawPath(gemPath, Paint(Paint.ANTI_ALIAS_FLAG).apply { color = goldBright.toArgb() })

    // 2. 主标题：雕塑感香槟金到象牙白金属切面 + 硬朗实色暗金投影
    val topSpec = spec.copy(glyph = WordmarkGlyphStyle.TALL_SERIF, letterSpacingEm = 0.08f, uppercase = true)
    val topMaxSize = if (hasTwoParts) height * 0.44f else height * 0.54f
    val topSize = fitTextSizePx(primary, topSpec, safeW * 0.80f, 18f * density, topMaxSize)
    val topBaseY = if (hasTwoParts) height * 0.54f else height * 0.65f

    val carveShadow = createBaseTextPaint(topSpec, topSize, primary).apply {
        color = Color(0xCC120D08).toArgb()
    }
    canvas.drawText(primary, cx + 1.8f * density, topBaseY + 2.2f * density, carveShadow)

    val goldFill = createBaseTextPaint(topSpec, topSize, primary).apply {
        shader = LinearGradient(
            cx, topBaseY - topSize * 0.84f,
            cx, topBaseY + topSize * 0.08f,
            intArrayOf(
                Color(0xFFFFFDF5).toArgb(),
                goldBright.toArgb(),
                goldMid.toArgb(),
                Color(0xFFFFF0C4).toArgb(),
            ),
            floatArrayOf(0f, 0.42f, 0.52f, 1f),
            Shader.TileMode.CLAMP,
        )
    }
    canvas.drawText(primary, cx, topBaseY, goldFill)

    val rimPaint = createBaseTextPaint(topSpec, topSize, primary).apply {
        style = Paint.Style.STROKE
        strokeWidth = 0.65f * density
        color = goldDark.copy(alpha = 0.65f).toArgb()
    }
    canvas.drawText(primary, cx, topBaseY, rimPaint)

    // 3. 底部流线鎏金绶带与宽距副标（或底部对称 Deco 菱角收尾）
    val ribbonY = height * 0.80f
    if (hasTwoParts) {
        val botSpec = spec.copy(glyph = WordmarkGlyphStyle.WIDE_SCULPTED_SERIF, letterSpacingEm = 0.28f, uppercase = true)
        val botSize = fitTextSizePx(secondary, botSpec, safeW * 0.56f, 11f * density, topSize * 0.42f)
        val botPaint = createBaseTextPaint(botSpec, botSize, secondary).apply {
            color = goldBright.toArgb()
        }
        val botW = botPaint.measureText(secondary)
        val ribbonHalf = min(safeW * 0.45f, botW * 0.5f + 26f * density)
        val bandH = botSize * 0.78f

        decoLine.color = goldMid.copy(alpha = 0.82f).toArgb()
        canvas.drawLine(cx - ribbonHalf, ribbonY - bandH * 0.55f, cx + ribbonHalf, ribbonY - bandH * 0.55f, decoLine)
        canvas.drawLine(cx - ribbonHalf, ribbonY + bandH * 0.55f, cx + ribbonHalf, ribbonY + bandH * 0.55f, decoLine)
        val wing = 8f * density
        canvas.drawLine(cx - ribbonHalf, ribbonY - bandH * 0.55f, cx - ribbonHalf - wing, ribbonY, decoLine)
        canvas.drawLine(cx - ribbonHalf - wing, ribbonY, cx - ribbonHalf, ribbonY + bandH * 0.55f, decoLine)
        canvas.drawLine(cx + ribbonHalf, ribbonY - bandH * 0.55f, cx + ribbonHalf + wing, ribbonY, decoLine)
        canvas.drawLine(cx + ribbonHalf + wing, ribbonY, cx + ribbonHalf, ribbonY + bandH * 0.55f, decoLine)

        canvas.drawText(secondary, cx, ribbonY + botSize * 0.34f, botPaint)
    } else {
        val halfRule = min(safeW * 0.38f, 96f * density)
        canvas.drawLine(cx - halfRule, ribbonY, cx - 10f * density, ribbonY, decoLine)
        canvas.drawLine(cx + 10f * density, ribbonY, cx + halfRule, ribbonY, decoLine)
        val botGem = Path().apply {
            moveTo(cx, ribbonY - dR)
            lineTo(cx + dR, ribbonY)
            lineTo(cx, ribbonY + dR)
            lineTo(cx - dR, ribbonY)
            close()
        }
        canvas.drawPath(botGem, Paint(Paint.ANTI_ALIAS_FLAG).apply { color = goldBright.toArgb() })
    }
}

/** #28 水墨圆相飞白狂草（禅意泼墨圆相 Enso + 飞白枯笔裂纹 + 马善政狂草主字起势，彻底告别呆板红线）。 */
internal fun drawCjkInkEnsoWordmark(
    canvas: Canvas,
    width: Float,
    height: Float,
    safeW: Float,
    display: String,
    spec: WordmarkTemplateSpec,
    density: Float,
    seedHash: Long,
) {
    val chars = display.filter { !it.isWhitespace() }.toList()
    if (chars.isEmpty()) return
    val cx = width * 0.5f
    val cy = height * 0.52f

    // 1. 禅意水墨圆相（Enso）：多段变宽枯笔弧线模拟宣纸一挥而就的开放墨圈
    val ensoR = min(width * 0.24f, height * 0.44f).coerceIn(34f * density, 54f * density)
    val ensoCx = cx - safeW * 0.14f
    val ensoCy = cy + 1f * density
    val ensoRect = RectF(ensoCx - ensoR, ensoCy - ensoR, ensoCx + ensoR, ensoCy + ensoR)

    val washHalo = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        style = Paint.Style.STROKE
        strokeWidth = 11f * density
        strokeCap = Paint.Cap.ROUND
        color = Color(0x24D6C198).toArgb()
        pathEffect = DiscretePathEffect(4.2f * density, 1.8f * density)
    }
    canvas.drawArc(ensoRect, -135f, 308f, false, washHalo)

    val bristleLayers = listOf(
        Triple(6.4f * density, 0.34f, -138f to 276f),
        Triple(3.8f * density, 0.50f, -130f to 296f),
        Triple(1.6f * density, 0.36f, -124f to 318f),
    )
    for ((sw, alpha, angles) in bristleLayers) {
        val brushPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            style = Paint.Style.STROKE
            strokeWidth = sw
            strokeCap = Paint.Cap.ROUND
            color = Color(0xFFE7D3A6).copy(alpha = alpha).toArgb()
            pathEffect = DiscretePathEffect(3.0f * density, 1.35f * density)
        }
        canvas.drawArc(ensoRect, angles.first, angles.second, false, brushPaint)
    }

    // 飞墨微点环绕圆相收笔处
    val inkDot = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = Color(0x88EBD8AE).toArgb() }
    for (k in 0 until 10) {
        val h = fnv1a64("enso:$seedHash:$k")
        val ang = Math.toRadians(125.0 + (((h and 0xFF).toInt() / 255.0) * 95.0))
        val dist = ensoR * (0.86f + (((h ushr 8) and 0xFF).toInt() / 255f) * 0.34f)
        val r = (0.7f + (((h ushr 16) and 0x3F).toInt() / 63f) * 1.4f) * density
        canvas.drawCircle(
            ensoCx + (cos(ang) * dist).toFloat(),
            ensoCy + (sin(ang) * dist).toFloat(),
            r,
            inkDot,
        )
    }

    // 2. 狂草主字行气布局：首字大起势落于圆相中心，其余诸字沿微斜诗行流淌展开
    val baseSize = ((safeW * 0.72f) / (chars.size * 1.12f)).coerceIn(24f * density, 40f * density)
    val charSpecs = chars.mapIndexed { idx, _ ->
        val scale = when (idx) {
            0 -> 1.36f
            1 -> 0.94f
            2 -> 1.08f
            else -> 0.96f
        }
        val tilt = when (idx) {
            0 -> -4.5f
            1 -> 2.8f
            2 -> -2.2f
            else -> 2.0f
        }
        val yOff = when (idx) {
            0 -> -2.0f * density
            1 -> 5.5f * density
            2 -> -1.5f * density
            else -> 4.0f * density
        }
        Triple(baseSize * scale, tilt, yOff)
    }
    val stepX = baseSize * 1.16f
    val totalSpan = (chars.size - 1) * stepX
    val startX = cx - totalSpan * 0.44f

    chars.forEachIndexed { idx, ch ->
        val (charPx, tilt, dy) = charSpecs[idx]
        val px = startX + idx * stepX
        val py = cy + dy + charPx * 0.30f

        canvas.save()
        canvas.rotate(tilt, px, py - charPx * 0.30f)

        val inkShadow = createBaseTextPaint(spec, charPx, ch.toString()).apply {
            color = Color(0xCC0A0D14).toArgb()
        }
        canvas.drawText(ch.toString(), px + 2.0f * density, py + 2.4f * density, inkShadow)

        val brushGlyph = createBaseTextPaint(spec, charPx, ch.toString()).apply {
            pathEffect = DiscretePathEffect(2.4f * density, 0.70f * density)
            shader = LinearGradient(
                px, py - charPx * 0.85f,
                px, py + charPx * 0.14f,
                intArrayOf(Color(0xFFFFFDF7).toArgb(), Color(0xFFF3DEC0).toArgb(), Color(0xFFD9BC8C).toArgb()),
                floatArrayOf(0f, 0.58f, 1f),
                Shader.TileMode.CLAMP,
            )
        }
        val gp = Path()
        val measureP = createBaseTextPaint(spec, charPx, ch.toString()).apply { textAlign = Paint.Align.LEFT }
        val cw = measureP.measureText(ch.toString())
        measureP.getTextPath(ch.toString(), 0, 1, px - cw * 0.5f, py, gp)
        if (!gp.isEmpty) {
            canvas.drawPath(gp, brushGlyph)
        } else {
            canvas.drawText(ch.toString(), px, py, brushGlyph)
        }
        canvas.restore()
    }

    // 3. 右下角精致朱砂椭圆闲章（极小点睛，绝非生硬长红线）
    val sealX = startX + totalSpan + baseSize * 0.62f
    val sealY = cy + baseSize * 0.32f
    val sealRect = RectF(sealX - 5.5f * density, sealY - 9.0f * density, sealX + 5.5f * density, sealY + 9.0f * density)
    canvas.drawOval(sealRect, Paint(Paint.ANTI_ALIAS_FLAG).apply { color = Color(0xFFD1362A).toArgb() })
    val sealChar = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        typeface = createWordmarkTypeface(WordmarkGlyphStyle.CALLIGRAPHY_SERIF, "韵")
        textSize = 8.5f * density
        textAlign = Paint.Align.CENTER
        color = Color(0xFFFDF5EE).toArgb()
    }
    canvas.drawText("韵", sealX, sealY + 3.2f * density, sealChar)
}
