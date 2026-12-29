// 海报级艺术字构图引擎与 Compose 画布承载组件（15 种高差异化构图全面路由，零撞脸）。

package dev.codaomni.android.ui.screens

import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.Path
import android.graphics.Typeface
import android.graphics.Bitmap
import androidx.compose.foundation.Image
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.runtime.remember
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.platform.LocalDensity
import kotlin.math.roundToInt
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import kotlin.math.max
import kotlin.math.min

/** 按构图类型返回艺术字画布最优高度，兼顾高挑衬线、双行叠排、环形徽章、田字方印与中文竖排舒展比例。 */
internal fun preferredWordmarkHeightDp(layout: WordmarkLayout): Dp = when (layout) {
    WordmarkLayout.CIRCULAR_EMBLEM -> 122.dp
    WordmarkLayout.CJK_STAMP_BLOCK -> 120.dp
    WordmarkLayout.VERTICAL_CJK_SEAL -> 116.dp
    WordmarkLayout.DUAL_LINE_STACK -> 108.dp
    WordmarkLayout.THERMAL_RECEIPT -> 104.dp
    WordmarkLayout.TUNNEL_PERSPECTIVE -> 102.dp
    WordmarkLayout.CJK_INK_ENSO -> 104.dp
    WordmarkLayout.ASYMMETRIC_GRID -> 98.dp
    WordmarkLayout.ART_DECO_RIBBON -> 98.dp
    WordmarkLayout.ARCH_CREST -> 96.dp
    WordmarkLayout.WAVE_FLOW -> 96.dp
    WordmarkLayout.CJK_GOLD_ARCH -> 96.dp
    WordmarkLayout.FRAMED_CINEMA -> 92.dp
    WordmarkLayout.ORIGAMI_FOLD -> 88.dp
    WordmarkLayout.CUTOUT_BLOCKS -> 86.dp
    WordmarkLayout.SINGLE_LINE -> 84.dp
}

/** 装配内置展示字体，通过原生 Skia 画布渲染所选模板。 */
@Composable
internal fun ArtisticWordmarkCanvas(
    title: String,
    plan: ResolvedWordmarkPlan,
    palette: WordmarkRenderPalette,
    modifier: Modifier = Modifier,
) {
    val context = LocalContext.current
    ArtisticWordmarkFonts.initialize(context.assets)
    val device = LocalDensity.current
    BoxWithConstraints(modifier.fillMaxWidth().clipToBounds()) {
        val width = constraints.maxWidth.coerceIn(1, 1440)
        val scale = width.toFloat() / constraints.maxWidth.coerceAtLeast(1)
        val density = device.density * scale
        val bitmap = remember(width, density, title, plan, palette) {
            renderTightWordmark(width, title, plan, palette, density).asImageBitmap()
        }
        val height = with(device) { (bitmap.height / scale).toDp() }
        Image(bitmap, title, Modifier.fillMaxWidth().height(minOf(height, maxHeight)), alignment = androidx.compose.ui.Alignment.BottomCenter)
    }
}

// 在带出血区的透明层一次性绘制。按实际非透明像素量裁切，容纳透视、阴影、冰锥、藤蔓和挤出。
internal fun renderTightWordmark(
    width: Int,
    title: String,
    plan: ResolvedWordmarkPlan,
    palette: WordmarkRenderPalette,
    density: Float,
): Bitmap {
    val height = (preferredWordmarkHeightDp(plan.template.layout).value * density).roundToInt().coerceAtLeast(1)
    val gutter = height / 2
    val layer = Bitmap.createBitmap(width + gutter * 2, height + gutter * 2, Bitmap.Config.ARGB_8888)
    val canvas = Canvas(layer)
    canvas.translate(gutter.toFloat(), gutter.toFloat())
    drawArtisticWordmarkToNativeCanvas(canvas, width.toFloat(), height.toFloat(), title, plan, palette, density)
    val row = IntArray(layer.width)
    var top = layer.height
    var bottom = -1
    var side = gutter
    for (y in 0 until layer.height) {
        layer.getPixels(row, 0, row.size, 0, y, row.size, 1)
        val first = row.indexOfFirst { (it ushr 24) > 16 }
        if (first < 0) continue
        val last = row.indexOfLast { (it ushr 24) > 16 }
        side = minOf(side, first, row.lastIndex - last)
        top = minOf(top, y)
        bottom = y
    }
    if (bottom < top) return layer
    val inset = (2f * density).roundToInt()
    top = (top - inset).coerceAtLeast(0)
    bottom = (bottom + inset).coerceAtMost(layer.height - 1)
    side = (side - inset).coerceAtLeast(0)
    return Bitmap.createBitmap(layer, side, top, layer.width - 2 * side, bottom - top + 1).also {
        if (it !== layer) layer.recycle()
    }
}

/** 详情页与原生高清预览图共用绘制入口。 */
internal fun drawArtisticWordmarkToNativeCanvas(
    canvas: Canvas,
    width: Float,
    height: Float,
    title: String,
    plan: ResolvedWordmarkPlan,
    palette: WordmarkRenderPalette,
    density: Float,
) {
    if (width <= 4f || height <= 4f || title.isBlank()) return
    val spec = plan.template
    val display = formatWordmarkText(title, spec)
    val safeW = width * 0.90f

    when (spec.layout) {
        WordmarkLayout.CIRCULAR_EMBLEM ->
            drawCircularEmblemWordmark(canvas, width, height, display, spec, palette, density)
        WordmarkLayout.ARCH_CREST ->
            drawArchCrestWordmark(canvas, width, height, display, spec, palette, density)
        WordmarkLayout.VERTICAL_CJK_SEAL ->
            drawVerticalCjkSealWordmark(canvas, width, height, display, spec, palette, density)
        WordmarkLayout.WAVE_FLOW ->
            drawWaveKineticFlowWordmark(canvas, width, height, safeW, display, spec, palette, density)
        WordmarkLayout.THERMAL_RECEIPT ->
            drawThermalReceiptWordmark(canvas, width, height, safeW, display, spec, density, plan.seedHash)
        WordmarkLayout.ORIGAMI_FOLD ->
            drawOrigamiFoldSplitWordmark(canvas, width, height, safeW, display, spec, palette, density)
        WordmarkLayout.TUNNEL_PERSPECTIVE ->
            drawPerspectiveTunnelWordmark(canvas, width, height, safeW, display, spec, palette, density)
        WordmarkLayout.CJK_STAMP_BLOCK ->
            drawCjkCarvedStampBlockWordmark(canvas, width, height, display, spec, density, plan.seedHash)
        WordmarkLayout.CJK_GOLD_ARCH ->
            drawCjkPorcelainArchWordmark(canvas, width, height, safeW, display, spec, density)
        WordmarkLayout.DUAL_LINE_STACK ->
            drawDualLineStackLayout(canvas, width, height, safeW, display, spec, palette, density, plan.seedHash)
        WordmarkLayout.ART_DECO_RIBBON ->
            drawArtDecoRibbonWordmark(canvas, width, height, safeW, display, spec, density)
        WordmarkLayout.CJK_INK_ENSO ->
            drawCjkInkEnsoWordmark(canvas, width, height, safeW, display, spec, density, plan.seedHash)
        WordmarkLayout.ASYMMETRIC_GRID ->
            drawAsymmetricGridLayout(canvas, width, height, safeW, display, spec, palette, density, plan.seedHash)
        WordmarkLayout.FRAMED_CINEMA ->
            drawEditorialAccentedLayout(canvas, width, height, safeW, display, spec, palette, density, plan.seedHash)
        WordmarkLayout.CUTOUT_BLOCKS ->
            drawZineCutoutBlocksLayout(canvas, width, height, safeW, display, spec, palette, density, plan.seedHash)
        WordmarkLayout.SINGLE_LINE ->
            drawSingleLineLayout(canvas, width, height, safeW, display, spec, palette, density, plan.seedHash)
    }
}

private fun drawSingleLineLayout(
    canvas: Canvas,
    width: Float,
    height: Float,
    safeW: Float,
    display: String,
    spec: WordmarkTemplateSpec,
    palette: WordmarkRenderPalette,
    density: Float,
    seedHash: Long,
) {
    val wideStipple = spec.surface == WordmarkSurface.TECH_STIPPLE_NOISE && analyzeTitleText(display).visualLength > 23f
    val tooLongForSingle = wideStipple || (display.length > 18 && spec.scaleY <= 1.25f)
    if (tooLongForSingle) {
        drawDualLineStackLayout(canvas, width, height, safeW, display, spec, palette, density, seedHash)
        return
    }
    val cx = width * 0.5f
    val maxBaseSize = ((height * 0.74f) / max(spec.scaleY, 1f)).coerceIn(22f * density, 54f * density)
    val finalSize = fitTextSizePx(display, spec, safeW, 16f * density, maxBaseSize)

    canvas.save()
    canvas.translate(cx, height * 0.5f)
    if (spec.scaleY != 1f) canvas.scale(1f, spec.scaleY)
    val baselineY = finalSize * 0.34f

    if (spec.id == ArtisticWordmarkId.MINIMAL_MONOLITH_CAPS) {
        val echoPaint = createBaseTextPaint(spec, finalSize, display).apply {
            style = Paint.Style.STROKE
            strokeWidth = 0.95f * density
            color = palette.primaryInk.copy(alpha = 0.36f).toArgb()
        }
        canvas.drawText(display, 0f, baselineY - 5.2f * density, echoPaint)
    }

    drawStyledTextLine(canvas, display, 0f, baselineY, finalSize, spec, palette, density, seedHash)
    canvas.restore()
}

private fun drawDualLineStackLayout(
    canvas: Canvas,
    width: Float,
    height: Float,
    safeW: Float,
    display: String,
    spec: WordmarkTemplateSpec,
    palette: WordmarkRenderPalette,
    density: Float,
    seedHash: Long,
) {
    val (line1, line2) = splitBalancedTwoLines(display)
    if (line2.isBlank()) {
        drawSingleLineLayout(canvas, width, height, safeW, line1, spec, palette, density, seedHash)
        return
    }
    val cx = width * 0.5f
    val maxLineSize = (height * 0.46f).coerceIn(20f * density, 46f * density)
    val size1 = fitTextSizePx(line1, spec, safeW * 0.86f, 16f * density, maxLineSize)
    val size2 = fitTextSizePx(line2, spec, safeW * 0.86f, 16f * density, maxLineSize)
    val unifiedSize = min(size1, size2)

    val lineStep = unifiedSize * 0.90f
    val y1 = height * 0.5f - lineStep * 0.14f
    val y2 = y1 + lineStep

    drawStyledTextLine(canvas, line1, cx, y1, unifiedSize, spec, palette, density, seedHash)
    drawStyledTextLine(canvas, line2, cx, y2, unifiedSize, spec, palette, density, seedHash xor 0x5A5A5A5AL)
}

/** 瑞士国际网格错落双行排布：Syne 重磅宽体左偏 + 细衬线斜切宽距右偏（避免与 MajorMono 撞脸）。 */
private fun drawAsymmetricGridLayout(
    canvas: Canvas,
    width: Float,
    height: Float,
    safeW: Float,
    display: String,
    spec: WordmarkTemplateSpec,
    palette: WordmarkRenderPalette,
    density: Float,
    seedHash: Long,
) {
    val (line1, line2) = splitBalancedTwoLines(display)
    if (line2.isBlank()) {
        drawSingleLineLayout(canvas, width, height, safeW, line1, spec, palette, density, seedHash)
        return
    }
    val cx = width * 0.5f
    val heavySpec = spec.copy(glyph = WordmarkGlyphStyle.GEOMETRIC_SANS, letterSpacingEm = 0.02f)
    val lightSpec = spec.copy(glyph = WordmarkGlyphStyle.WIDE_SCULPTED_SERIF, letterSpacingEm = 0.26f, skewX = -0.16f)
    val s1 = fitTextSizePx(line1, heavySpec, safeW * 0.78f, 18f * density, height * 0.42f)
    val s2 = fitTextSizePx(line2, lightSpec, safeW * 0.74f, 15f * density, s1 * 0.76f)
    val shift = min(safeW * 0.09f, 24f * density)

    drawStyledTextLine(canvas, line1, cx - shift, height * 0.46f, s1, heavySpec, palette, density, seedHash)
    drawStyledTextLine(canvas, line2, cx + shift, height * 0.84f, s2, lightSpec, palette, density, seedHash xor 0x99L)

    val barPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        color = palette.primaryInk.copy(alpha = 0.68f).toArgb()
        strokeWidth = 2.0f * density
    }
    val barLeft = cx - safeW * 0.36f
    val barY = height * 0.74f
    canvas.drawLine(barLeft, barY, barLeft + 24f * density, barY, barPaint)
    canvas.drawCircle(barLeft + 30f * density, barY, 1.5f * density, barPaint)
}

private fun drawEditorialAccentedLayout(
    canvas: Canvas,
    width: Float,
    height: Float,
    safeW: Float,
    display: String,
    spec: WordmarkTemplateSpec,
    palette: WordmarkRenderPalette,
    density: Float,
    seedHash: Long,
) {
    val cx = width * 0.5f
    val fitted = fitTextSizePx(display, spec, safeW * 0.84f, 16f * density, height * 0.46f)
    val paint = createBaseTextPaint(spec, fitted, display)
    val textW = min(paint.measureText(display), safeW * 0.84f)
    val accentInk = if (palette.accentLinked) palette.accentColor else palette.primaryInk

    when (spec.surface) {
        WordmarkSurface.CASSETTE_INDEX -> {
            val halfW = min(width * 0.43f, max(textW * 0.5f + 10f * density, 84f * density))
            val baseY = height * 0.49f
            drawStyledTextLine(canvas, display, cx, baseY, fitted, spec, palette, density, seedHash)

            val stripeY = height * 0.69f
            val stripeColors = listOf(Color(0xFFE85D3F), Color(0xFFF2AE30), Color(0xFF4CA6A8))
            val segW = (halfW * 2f) / 3f
            stripeColors.forEachIndexed { i, c ->
                val p = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = c.copy(alpha = 0.88f).toArgb() }
                val l = cx - halfW + i * segW
                canvas.drawRect(l, stripeY, l + segW - 2f * density, stripeY + 2.6f * density, p)
            }
            val metaPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
                typeface = Typeface.MONOSPACE
                textSize = 8.5f * density
                letterSpacing = 0.24f
                color = palette.primaryInk.copy(alpha = 0.52f).toArgb()
            }
            canvas.drawText("STEREO · TYPE II", cx - halfW, stripeY + 12f * density, metaPaint)
            return
        }

        WordmarkSurface.CYBER_HUD_SCAN -> {
            val boxHalfW = min(width * 0.46f, max(textW * 0.5f + 18f * density, 82f * density))
            val boxTop = height * 0.16f
            val boxBottom = height * 0.84f
            val corner = 11f * density
            val hudPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
                color = accentInk.copy(alpha = 0.78f).toArgb()
                strokeWidth = 1.4f * density
                style = Paint.Style.STROKE
            }
            val l = cx - boxHalfW
            val r = cx + boxHalfW
            canvas.drawLine(l, boxTop, l + corner, boxTop, hudPaint)
            canvas.drawLine(l, boxTop, l, boxTop + corner, hudPaint)
            canvas.drawLine(r, boxTop, r - corner, boxTop, hudPaint)
            canvas.drawLine(r, boxTop, r, boxTop + corner, hudPaint)
            canvas.drawLine(l, boxBottom, l + corner, boxBottom, hudPaint)
            canvas.drawLine(l, boxBottom, l, boxBottom - corner, hudPaint)
            canvas.drawLine(r, boxBottom, r - corner, boxBottom, hudPaint)
            canvas.drawLine(r, boxBottom, r, boxBottom - corner, hudPaint)

            val tickPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
                color = accentInk.copy(alpha = 0.36f).toArgb()
                strokeWidth = 0.85f * density
            }
            for (k in -2..2) {
                val tx = cx + k * 14f * density
                canvas.drawLine(tx, boxTop, tx, boxTop + 3.2f * density, tickPaint)
            }
        }

        else -> {
            val halfRule = min(width * 0.40f, max(textW * 0.48f, 76f * density))
            val ruleCol = Color(0xB8F3CB67)
            val linePaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
                color = ruleCol.toArgb()
                strokeWidth = 0.85f * density
            }
            val topY = height * 0.19f
            val botY = height * 0.81f
            canvas.drawLine(cx - halfRule, topY, cx - 8f * density, topY, linePaint)
            canvas.drawLine(cx + 8f * density, topY, cx + halfRule, topY, linePaint)
            canvas.drawLine(cx - halfRule, botY, cx - 8f * density, botY, linePaint)
            canvas.drawLine(cx + 8f * density, botY, cx + halfRule, botY, linePaint)
            fun drawDiamond(dy: Float) {
                val r = 2.6f * density
                val p = Path().apply {
                    moveTo(cx, dy - r); lineTo(cx + r, dy); lineTo(cx, dy + r); lineTo(cx - r, dy); close()
                }
                canvas.drawPath(p, Paint(Paint.ANTI_ALIAS_FLAG).apply { color = ruleCol.toArgb() })
            }
            drawDiamond(topY)
            drawDiamond(botY)
        }
    }

    val baselineY = height * 0.5f + fitted * 0.34f
    drawStyledTextLine(canvas, display, cx, baselineY, fitted, spec, palette, density, seedHash)
}

private fun drawZineCutoutBlocksLayout(
    canvas: Canvas,
    width: Float,
    height: Float,
    safeW: Float,
    display: String,
    spec: WordmarkTemplateSpec,
    palette: WordmarkRenderPalette,
    density: Float,
    seedHash: Long,
) {
    val rawWords = display.split(' ').filter { it.isNotBlank() }
    val tokens = when {
        rawWords.size >= 2 -> rawWords.take(4)
        display.length >= 4 -> display.chunked((display.length + 1) / 2)
        else -> listOf(display)
    }
    val joined = tokens.joinToString("  ")
    val fitted = fitTextSizePx(joined, spec, safeW * 0.84f, 16f * density, height * 0.42f)
    val probe = createBaseTextPaint(spec, fitted, joined)
    val padX = 10f * density
    val gap = 7f * density
    val boxWidths = tokens.map { probe.measureText(it) + padX * 2f }
    val totalW = boxWidths.sum() + gap * (tokens.size - 1)
    var cursorX = width * 0.5f - totalW * 0.5f
    val cy = height * 0.52f
    val boxH = fitted * 1.24f

    tokens.forEachIndexed { idx, token ->
        val bw = boxWidths[idx]
        val h = fnv1a64("cutout:$seedHash:$idx:$token")
        val angle = ((((h and 0xFF).toInt() / 255f) - 0.5f) * 6.8f)
        val dy = ((((h ushr 8) and 0xFF).toInt() / 255f) - 0.5f) * 4.5f * density
        val inverted = idx % 2 == 0
        val bgCol = if (inverted) Color(0xF6F4EFE6) else Color(0xF2121318)
        val fgCol = if (inverted) Color(0xFF14151B) else Color(0xFFF4EFE6)

        canvas.save()
        canvas.translate(cursorX + bw * 0.5f, cy + dy)
        canvas.rotate(angle)
        val j1 = (((h ushr 12) and 0x1F).toInt() / 31f - 0.5f) * 2.8f * density
        val j2 = (((h ushr 18) and 0x1F).toInt() / 31f - 0.5f) * 2.8f * density
        val paperPath = Path().apply {
            moveTo(-bw * 0.5f + j1, -boxH * 0.5f)
            lineTo(bw * 0.5f, -boxH * 0.5f + j2)
            lineTo(bw * 0.5f - j1, boxH * 0.5f)
            lineTo(-bw * 0.5f, boxH * 0.5f - j2)
            close()
        }
        val bgPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            color = bgCol.toArgb()
            setShadowLayer(4.5f * density, 0f, 2.2f * density, Color.Black.copy(alpha = 0.42f).toArgb())
        }
        canvas.drawPath(paperPath, bgPaint)

        val fgPaint = createBaseTextPaint(spec, fitted, token).apply {
            color = fgCol.toArgb()
            textAlign = Paint.Align.CENTER
            typeface = createWordmarkTypeface(
                if (inverted) WordmarkGlyphStyle.HEAVY_POSTER else WordmarkGlyphStyle.GRUNGE_MARKER,
                token,
            )
        }
        canvas.drawText(token, 0f, fitted * 0.34f, fgPaint)
        canvas.restore()

        cursorX += bw + gap
    }
}
