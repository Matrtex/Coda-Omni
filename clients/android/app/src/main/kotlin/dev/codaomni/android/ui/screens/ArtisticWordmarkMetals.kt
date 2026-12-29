// 海报级艺术字精雕金属质感管线：棱面熔金立体浮雕、80s 合成波/液态水银铬与巴洛克烫金压印。

package dev.codaomni.android.ui.screens

import android.graphics.Canvas
import android.graphics.LinearGradient
import android.graphics.Paint
import android.graphics.Path
import android.graphics.RectF
import android.graphics.Shader
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.graphics.toArgb

/**
 * 棱面熔金立体金属浮雕（对标参考图 2 AC/DC）：
 * 锐角衬线字形路径 + 硬切 45° 棱面分明暗受光面 + 亮金内脊高光 + 精雕闪电分割符，彻底去除木制匾牌感。
 */
internal fun drawChiseledBevel3dWarmText(
    canvas: Canvas,
    text: String,
    cx: Float,
    baselineY: Float,
    textSizePx: Float,
    spec: WordmarkTemplateSpec,
    density: Float,
) {
    val hasSlash = text.contains('/') && text.length <= 12
    val glyphPath = Path()
    val measurePaint = createBaseTextPaint(spec, textSizePx, text).apply { textAlign = Paint.Align.LEFT }

    if (hasSlash) {
        val parts = text.split('/', limit = 2)
        val leftTxt = parts[0].trim()
        val rightTxt = parts.getOrElse(1) { "" }.trim()
        val leftW = measurePaint.measureText(leftTxt)
        val rightW = measurePaint.measureText(rightTxt)
        val boltW = textSizePx * 0.36f
        val gap = textSizePx * 0.05f
        val totalW = leftW + rightW + boltW + gap * 2f
        val startX = cx - totalW * 0.5f

        val pLeft = Path()
        val pRight = Path()
        measurePaint.getTextPath(leftTxt, 0, leftTxt.length, startX, baselineY, pLeft)
        measurePaint.getTextPath(rightTxt, 0, rightTxt.length, startX + leftW + boltW + gap * 2f, baselineY, pRight)
        glyphPath.addPath(pLeft)
        glyphPath.addPath(pRight)

        val bx = startX + leftW + gap + boltW * 0.5f
        val topY = baselineY - textSizePx * 0.82f
        val botY = baselineY + textSizePx * 0.12f
        val midY = (topY + botY) * 0.50f
        val boltPath = Path().apply {
            moveTo(bx + boltW * 0.34f, topY)
            lineTo(bx - boltW * 0.38f, midY + textSizePx * 0.02f)
            lineTo(bx + boltW * 0.04f, midY + textSizePx * 0.02f)
            lineTo(bx - boltW * 0.32f, botY)
            lineTo(bx + boltW * 0.44f, midY - textSizePx * 0.08f)
            lineTo(bx + boltW * 0.02f, midY - textSizePx * 0.08f)
            close()
        }
        glyphPath.addPath(boltPath)
    } else {
        val totalW = measurePaint.measureText(text)
        measurePaint.getTextPath(text, 0, text.length, cx - totalW * 0.5f, baselineY, glyphPath)
    }

    if (glyphPath.isEmpty) {
        val fallback = createBaseTextPaint(spec, textSizePx, text).apply { color = Color(0xFFFF8A18).toArgb() }
        canvas.drawText(text, cx, baselineY, fallback)
        return
    }

    val bounds = RectF()
    glyphPath.computeBounds(bounds, true)

    // 1. 紧凑铸铁深铜投影
    val castShadow = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        color = Color(0x780A0402).toArgb()
        style = Paint.Style.FILL
    }
    canvas.save()
    canvas.translate(2.6f * density, 3.8f * density)
    canvas.drawPath(glyphPath, castShadow)
    canvas.restore()

    // 2. 锐角 3D 金属铸壁（短促硬朗 4 层斜切，暗青铜到深熔岩红）
    val wallSteps = 4
    for (step in wallSteps downTo 1) {
        val wallPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            color = lerp(Color(0xFF9C2504), Color(0xFF3E0D02), step / wallSteps.toFloat()).toArgb()
            style = Paint.Style.FILL_AND_STROKE
            strokeWidth = 1.6f * density
            strokeJoin = Paint.Join.MITER
            strokeMiter = 6f
        }
        canvas.save()
        canvas.translate(step * 0.52f * density, step * 0.72f * density)
        canvas.drawPath(glyphPath, wallPaint)
        canvas.restore()
    }

    // 3. 金属底面（深焰橙红背光棱面）
    val lowerFacetPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        shader = LinearGradient(
            bounds.left, bounds.top,
            bounds.left + bounds.width() * 0.25f, bounds.bottom,
            intArrayOf(Color(0xFFFF7A1A).toArgb(), Color(0xFFE03E09).toArgb(), Color(0xFF9E1F03).toArgb()),
            floatArrayOf(0f, 0.52f, 1f),
            Shader.TileMode.CLAMP,
        )
    }
    canvas.drawPath(glyphPath, lowerFacetPaint)

    // 4. 上斜棱面受光区 + 棱脊镜面反光线 + 内侧锐角亮金倒角
    canvas.save()
    canvas.clipPath(glyphPath)
    val ridgeY = bounds.top + bounds.height() * 0.48f
    val upperFacetPoly = Path().apply {
        moveTo(bounds.left - 20f, bounds.top - 20f)
        lineTo(bounds.right + 20f, bounds.top - 20f)
        lineTo(bounds.right + 20f, ridgeY - bounds.height() * 0.08f)
        lineTo(bounds.left - 20f, ridgeY + bounds.height() * 0.12f)
        close()
    }
    val upperFacetPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        shader = LinearGradient(
            bounds.left, bounds.top,
            bounds.left, ridgeY + bounds.height() * 0.12f,
            intArrayOf(Color(0xFFFFF099).toArgb(), Color(0xFFFFB224).toArgb(), Color(0xFFFF6D14).toArgb()),
            floatArrayOf(0f, 0.48f, 1f),
            Shader.TileMode.CLAMP,
        )
    }
    canvas.drawPath(upperFacetPoly, upperFacetPaint)

    val ridgeLine = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        color = Color(0x99FFF7CC).toArgb()
        strokeWidth = 1.0f * density
    }
    canvas.drawLine(
        bounds.left - 10f, ridgeY + bounds.height() * 0.12f,
        bounds.right + 10f, ridgeY - bounds.height() * 0.08f,
        ridgeLine,
    )

    val innerSpecular = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        style = Paint.Style.STROKE
        strokeWidth = 1.6f * density
        strokeJoin = Paint.Join.MITER
        color = Color(0xD8FFF5B8).toArgb()
    }
    canvas.save()
    canvas.translate(0.75f * density, 0.75f * density)
    canvas.drawPath(glyphPath, innerSpecular)
    canvas.restore()
    canvas.restore()

    // 5. 外缘锐利金属精修边线锁住轮廓
    val crispEdge = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        style = Paint.Style.STROKE
        strokeWidth = 0.9f * density
        strokeJoin = Paint.Join.MITER
        shader = LinearGradient(
            bounds.left, bounds.top,
            bounds.left, bounds.bottom,
            intArrayOf(Color(0xFFFFF5B3).toArgb(), Color(0xFFFF981A).toArgb(), Color(0xFF7D1B03).toArgb()),
            floatArrayOf(0f, 0.50f, 1f),
            Shader.TileMode.CLAMP,
        )
    }
    canvas.drawPath(glyphPath, crispEdge)
}

/** 液态水银雕塑铬 / 80s 合成波地平线铬金属（含锐尖四芒星高光点睛）。 */
internal fun drawLiquidChromeText(
    canvas: Canvas,
    text: String,
    cx: Float,
    baselineY: Float,
    textSizePx: Float,
    spec: WordmarkTemplateSpec,
    palette: WordmarkRenderPalette,
    density: Float,
) {
    val isSynthwave = spec.id == ArtisticWordmarkId.SYNTHWAVE_CHROME
    for (step in 5 downTo 1) {
        val extCol = if (isSynthwave) {
            lerp(Color(0xFF741F7E), Color(0xFF150624), step / 5f)
        } else {
            lerp(Color(0xFF3A4960), Color(0xFF0C1018), step / 5f)
        }
        val extrude = createBaseTextPaint(spec, textSizePx, text).apply {
            color = extCol.toArgb()
            style = Paint.Style.FILL_AND_STROKE
            strokeWidth = 1.1f * density
        }
        canvas.drawText(text, cx + step * 0.42f * density, baselineY + step * 0.68f * density, extrude)
    }

    val colors = if (isSynthwave) {
        intArrayOf(
            Color(0xFFFFFFFF).toArgb(),
            Color(0xFF66F4FF).toArgb(),
            Color(0xFF1E0D3D).toArgb(),
            Color(0xFFFF4EC2).toArgb(),
            Color(0xFFFFEAB5).toArgb(),
        )
    } else {
        intArrayOf(
            Color(0xFFFFFFFF).toArgb(),
            Color(0xFFDDE8F7).toArgb(),
            Color(0xFF232F42).toArgb(),
            lerp(Color(0xFFC0D3EA), palette.accentColor, 0.22f).toArgb(),
            Color(0xFFF6FAFF).toArgb(),
        )
    }
    val face = createBaseTextPaint(spec, textSizePx, text).apply {
        shader = LinearGradient(
            cx, baselineY - textSizePx * 0.88f,
            cx, baselineY + textSizePx * 0.12f,
            colors,
            floatArrayOf(0f, 0.36f, 0.52f, 0.72f, 1f),
            Shader.TileMode.CLAMP,
        )
    }
    canvas.drawText(text, cx, baselineY, face)

    val rim = createBaseTextPaint(spec, textSizePx, text).apply {
        style = Paint.Style.STROKE
        strokeWidth = 0.8f * density
        color = Color.White.copy(alpha = 0.82f).toArgb()
    }
    canvas.drawText(text, cx, baselineY, rim)

    val textW = face.measureText(text)
    drawSpecularGlint(canvas, cx - textW * 0.40f, baselineY - textSizePx * 0.72f, 8.5f * density)
    drawSpecularGlint(canvas, cx + textW * 0.35f, baselineY - textSizePx * 0.22f, 6.0f * density)
}

private fun drawSpecularGlint(canvas: Canvas, x: Float, y: Float, radius: Float) {
    val inner = radius * 0.16f
    val starPath = Path().apply {
        moveTo(x, y - radius)
        lineTo(x + inner, y - inner)
        lineTo(x + radius, y)
        lineTo(x + inner, y + inner)
        lineTo(x, y + radius)
        lineTo(x - inner, y + inner)
        lineTo(x - radius, y)
        lineTo(x - inner, y - inner)
        close()
    }
    canvas.drawCircle(x, y, radius * 0.36f, Paint(Paint.ANTI_ALIAS_FLAG).apply { color = Color(0x44FFFFFF).toArgb() })
    canvas.drawPath(starPath, Paint(Paint.ANTI_ALIAS_FLAG).apply { color = Color(0xF5FFFFFF).toArgb() })
}

/** 巴洛克烫金压印：香槟金到古铜金多段拉丝光泽 + 微压印深度。 */
internal fun drawGoldLeafEmbossText(
    canvas: Canvas,
    text: String,
    cx: Float,
    baselineY: Float,
    textSizePx: Float,
    spec: WordmarkTemplateSpec,
    density: Float,
) {
    for (step in 3 downTo 1) {
        val ext = createBaseTextPaint(spec, textSizePx, text).apply {
            color = lerp(Color(0xFF7D5818), Color(0xFF241604), step / 3f).toArgb()
        }
        canvas.drawText(text, cx + step * 0.40f * density, baselineY + step * 0.58f * density, ext)
    }
    val gold = createBaseTextPaint(spec, textSizePx, text).apply {
        shader = LinearGradient(
            cx, baselineY - textSizePx * 0.88f,
            cx, baselineY + textSizePx * 0.14f,
            intArrayOf(
                Color(0xFFFFF8DC).toArgb(),
                Color(0xFFEDC258).toArgb(),
                Color(0xFFA06E1B).toArgb(),
                Color(0xFFF9DF8E).toArgb(),
            ),
            floatArrayOf(0f, 0.36f, 0.66f, 1f),
            Shader.TileMode.CLAMP,
        )
    }
    canvas.drawText(text, cx, baselineY, gold)
}
