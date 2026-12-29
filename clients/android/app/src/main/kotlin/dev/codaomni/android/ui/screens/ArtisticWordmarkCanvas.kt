// 海报级艺术字构图引擎与 Compose 画布承载组件（支持全布局构图与原生 Bitmap 离线对比渲染）。

package dev.codaomni.android.ui.screens

import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.RectF
import androidx.compose.foundation.Canvas as ComposeCanvas
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.nativeCanvas
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import kotlin.math.max
import kotlin.math.min

/** 按构图类型返回艺术字画布最优高度，兼顾高挑衬线、双行叠排、环形徽章与中文竖排舒展比例。 */
internal fun preferredWordmarkHeightDp(layout: WordmarkLayout): Dp = when (layout) {
    WordmarkLayout.CIRCULAR_EMBLEM -> 122.dp
    WordmarkLayout.VERTICAL_CJK_SEAL -> 116.dp
    WordmarkLayout.DUAL_LINE_STACK -> 108.dp
    WordmarkLayout.ASYMMETRIC_GRID -> 98.dp
    WordmarkLayout.ARCH_CREST -> 96.dp
    WordmarkLayout.STAGGERED_DROP_CAP -> 92.dp
    WordmarkLayout.FRAMED_CINEMA -> 88.dp
    WordmarkLayout.CUTOUT_BLOCKS -> 84.dp
    WordmarkLayout.SINGLE_LINE -> 84.dp
}

/** Compose 艺术字画布组件：零 WebView、零外部字体，直接驱动原生 Skia Canvas 渲染 30 套海报级模板。 */
@Composable
internal fun ArtisticWordmarkCanvas(
    title: String,
    plan: ResolvedWordmarkPlan,
    palette: WordmarkRenderPalette,
    modifier: Modifier = Modifier,
) {
    val heightDp = preferredWordmarkHeightDp(plan.template.layout)
    ComposeCanvas(
        modifier = modifier
            .fillMaxWidth()
            .height(heightDp)
            .semantics { contentDescription = title },
    ) {
        drawArtisticWordmarkToNativeCanvas(
            canvas = drawContext.canvas.nativeCanvas,
            width = size.width,
            height = size.height,
            title = title,
            plan = plan,
            palette = palette,
            density = density,
        )
    }
}

/** 纯原生 Canvas 绘制入口：既服务 Jetpack Compose 实时渲染，也供测试导出高清多风格对比图。 */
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

        WordmarkLayout.DUAL_LINE_STACK ->
            drawDualLineStackLayout(canvas, width, height, safeW, display, spec, palette, density, plan.seedHash)

        WordmarkLayout.STAGGERED_DROP_CAP ->
            drawStaggeredDropCapLayout(canvas, width, height, safeW, display, spec, palette, density, plan.seedHash)

        WordmarkLayout.ASYMMETRIC_GRID ->
            drawAsymmetricGridLayout(canvas, width, height, safeW, display, spec, palette, density, plan.seedHash)

        WordmarkLayout.FRAMED_CINEMA ->
            drawFramedCinemaLayout(canvas, width, height, safeW, display, spec, palette, density, plan.seedHash)

        WordmarkLayout.CUTOUT_BLOCKS ->
            drawCutoutBlocksLayout(canvas, width, height, safeW, display, spec, palette, density, plan.seedHash)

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
    // 若标题过长且非强制单行短词，则自动柔和双行排布，防止字号过小失去海报感。
    val tooLongForSingle = display.length > 18 && spec.scaleY <= 1.25f
    if (tooLongForSingle) {
        drawDualLineStackLayout(canvas, width, height, safeW, display, spec, palette, density, seedHash)
        return
    }

    val cx = width * 0.5f
    val maxBaseSize = ((height * 0.74f) / max(spec.scaleY, 1f)).coerceIn(22f * density, 54f * density)
    val fitted = fitTextSizePx(display, spec, safeW, 17f * density, maxBaseSize)

    canvas.save()
    canvas.translate(cx, height * 0.5f)
    if (spec.scaleY != 1f) canvas.scale(1f, spec.scaleY)
    val baselineY = fitted * 0.34f
    drawStyledTextLine(canvas, display, 0f, baselineY, fitted, spec, palette, density, seedHash)
    canvas.restore()

    // 极细摩登建筑体底部极简微光横线
    if (spec.id == ArtisticWordmarkId.ULTRA_THIN_MODERN) {
        val lineW = min(safeW * 0.56f, 160f * density)
        val linePaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            color = palette.primaryInk.copy(alpha = 0.45f).toArgb()
            strokeWidth = 0.9f * density
        }
        val y = height * 0.86f
        canvas.drawLine(cx - lineW * 0.5f, y, cx + lineW * 0.5f, y, linePaint)
    }
}

/** 致敬参考图 3（David Bowie）：极简几何双行紧密叠排，两行独立适配实现雕塑感方块构图。 */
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
    val size1 = fitTextSizePx(line1, spec, safeW * 0.88f, 16f * density, maxLineSize)
    val size2 = fitTextSizePx(line2, spec, safeW * 0.88f, 16f * density, maxLineSize)
    val unifiedSize = min(size1, size2)

    val lineStep = unifiedSize * 0.94f
    val y1 = height * 0.5f - lineStep * 0.14f
    val y2 = y1 + lineStep

    drawStyledTextLine(canvas, line1, cx, y1, unifiedSize, spec, palette, density, seedHash)
    drawStyledTextLine(canvas, line2, cx, y2, unifiedSize, spec, palette, density, seedHash xor 0x5A5A5A5AL)
}

/** 杂志错落大小字 / 中文诗意错落排：首字或核心词放大压阵 + 后段精致宽距错落。 */
private fun drawStaggeredDropCapLayout(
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
    val words = display.split(' ').filter { it.isNotBlank() }
    val (lead, rest) = when {
        words.size >= 2 -> words.first() to words.drop(1).joinToString(" ")
        display.length >= 2 -> display.substring(0, 1) to display.substring(1)
        else -> display to ""
    }
    if (rest.isBlank()) {
        drawSingleLineLayout(canvas, width, height, safeW, lead, spec, palette, density, seedHash)
        return
    }

    val cx = width * 0.5f
    val leadMax = (height * 0.62f).coerceIn(28f * density, 54f * density)
    val restMax = (leadMax * 0.58f).coerceIn(16f * density, 30f * density)
    val leadSize = fitTextSizePx(lead, spec, safeW * 0.54f, 22f * density, leadMax)
    val restSize = fitTextSizePx(rest, spec, safeW * 0.54f, 15f * density, restMax)

    val leadPaint = createBaseTextPaint(spec, leadSize)
    val restPaint = createBaseTextPaint(spec, restSize).apply {
        letterSpacing = spec.letterSpacingEm + 0.12f
    }
    val leadW = leadPaint.measureText(lead)
    val restW = restPaint.measureText(rest)
    val gap = 12f * density
    val totalW = leadW + gap + restW

    if (totalW <= safeW) {
        val startX = cx - totalW * 0.5f
        val leadCx = startX + leadW * 0.5f
        val restCx = startX + leadW + gap + restW * 0.5f
        val leadBaseY = height * 0.58f
        val restBaseY = height * 0.62f
        drawStyledTextLine(canvas, lead, leadCx, leadBaseY, leadSize, spec, palette, density, seedHash)

        // 中间纤细竖隔线点缀
        val ruleX = startX + leadW + gap * 0.5f
        val rulePaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            color = (if (palette.accentLinked) palette.accentColor else palette.primaryInk).copy(alpha = 0.42f).toArgb()
            strokeWidth = 1.0f * density
        }
        canvas.drawLine(ruleX, height * 0.28f, ruleX, height * 0.72f, rulePaint)
        drawStyledTextLine(canvas, rest, restCx, restBaseY, restSize, spec, palette, density, seedHash xor 0x33L)
    } else {
        // 宽标题自动转为上下大小字错落构图
        val topLead = fitTextSizePx(lead, spec, safeW * 0.84f, 22f * density, height * 0.50f)
        val botRest = fitTextSizePx(rest, spec, safeW * 0.84f, 15f * density, topLead * 0.56f)
        drawStyledTextLine(canvas, lead, cx - 8f * density, height * 0.48f, topLead, spec, palette, density, seedHash)
        drawStyledTextLine(canvas, rest, cx + 10f * density, height * 0.84f, botRest, spec, palette, density, seedHash xor 0x33L)
    }
}

/** 瑞士国际网格错落双行排布：主词偏左厚重 + 副词偏右精炼 + 极简水平引导条。 */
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
    val s1 = fitTextSizePx(line1, spec, safeW * 0.76f, 18f * density, height * 0.42f)
    val s2 = fitTextSizePx(line2, spec, safeW * 0.72f, 16f * density, s1 * 0.86f)
    val shift = min(safeW * 0.09f, 26f * density)

    drawStyledTextLine(canvas, line1, cx - shift, height * 0.44f, s1, spec, palette, density, seedHash)
    drawStyledTextLine(canvas, line2, cx + shift, height * 0.84f, s2, spec, palette, density, seedHash xor 0x99L)

    // 左下瑞士极简细短杠填补负空间
    val barPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        color = palette.primaryInk.copy(alpha = 0.65f).toArgb()
        strokeWidth = 2.0f * density
    }
    val barLeft = cx - safeW * 0.34f
    val barY = height * 0.74f
    canvas.drawLine(barLeft, barY, barLeft + 26f * density, barY, barPaint)
}

/** 电影胶片框 / 机能终端 HUD 框 / 复古木刻双框 / 巴洛克菱形装饰线框。 */
private fun drawFramedCinemaLayout(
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
    val fitted = fitTextSizePx(display, spec, safeW * 0.82f, 16f * density, height * 0.46f)
    val paint = createBaseTextPaint(spec, fitted)
    val textW = min(paint.measureText(display), safeW * 0.82f)
    val padX = 18f * density
    val boxHalfW = min(width * 0.46f, max(textW * 0.5f + padX, 82f * density))
    val boxTop = height * 0.16f
    val boxBottom = height * 0.84f
    val accentInk = if (palette.accentLinked) palette.accentColor else palette.primaryInk

    when (spec.surface) {
        WordmarkSurface.CYBER_HUD_SCAN -> {
            // 赛博机能四角 L 型取景器标尺
            val corner = 11f * density
            val hudPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
                color = accentInk.copy(alpha = 0.78f).toArgb()
                strokeWidth = 1.6f * density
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
        }
        WordmarkSurface.WOODBLOCK_FRAME -> {
            // 传统双线唱片木刻/磁带框 + 朱红/点睛圆点角标
            val outer = Paint(Paint.ANTI_ALIAS_FLAG).apply {
                style = Paint.Style.STROKE
                strokeWidth = 1.6f * density
                color = palette.primaryInk.copy(alpha = 0.72f).toArgb()
            }
            val inner = Paint(Paint.ANTI_ALIAS_FLAG).apply {
                style = Paint.Style.STROKE
                strokeWidth = 0.75f * density
                color = palette.primaryInk.copy(alpha = 0.36f).toArgb()
            }
            val outerRect = RectF(cx - boxHalfW, boxTop, cx + boxHalfW, boxBottom)
            val inset = 3.5f * density
            val innerRect = RectF(outerRect.left + inset, outerRect.top + inset, outerRect.right - inset, outerRect.bottom - inset)
            canvas.drawRoundRect(outerRect, 4f * density, 4f * density, outer)
            canvas.drawRoundRect(innerRect, 2f * density, 2f * density, inner)
            val dotPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = Color(0xFFE04B3E).toArgb() }
            canvas.drawCircle(outerRect.right - 9f * density, outerRect.top + 9f * density, 2.3f * density, dotPaint)
        }
        else -> {
            // 复古 35mm 胶片 / 巴洛克金箔上下对称细线与中央微菱形
            val ruleCol = if (spec.surface == WordmarkSurface.GOLD_LEAF_EMBOSS) Color(0xCCF3CB67) else palette.primaryInk.copy(alpha = 0.44f)
            val linePaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
                color = ruleCol.toArgb()
                strokeWidth = 1.0f * density
            }
            val halfRule = boxHalfW * 0.72f
            canvas.drawLine(cx - halfRule, boxTop + 2f * density, cx + halfRule, boxTop + 2f * density, linePaint)
            canvas.drawLine(cx - halfRule, boxBottom - 2f * density, cx + halfRule, boxBottom - 2f * density, linePaint)
            val diamond = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = ruleCol.toArgb() }
            canvas.drawCircle(cx, boxTop + 2f * density, 2.1f * density, diamond)
            canvas.drawCircle(cx, boxBottom - 2f * density, 2.1f * density, diamond)
        }
    }

    val baselineY = height * 0.5f + fitted * 0.34f
    drawStyledTextLine(canvas, display, cx, baselineY, fitted, spec, palette, density, seedHash)
}

/** 朋克拼贴剪报块：按词/音节分块交替反色倾斜卡片贴纸。 */
private fun drawCutoutBlocksLayout(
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
    val fitted = fitTextSizePx(joined, spec, safeW * 0.84f, 16f * density, height * 0.44f)
    val probe = createBaseTextPaint(spec, fitted)
    val padX = 9f * density
    val gap = 8f * density
    val boxWidths = tokens.map { probe.measureText(it) + padX * 2f }
    val totalW = boxWidths.sum() + gap * (tokens.size - 1)
    var cursorX = width * 0.5f - totalW * 0.5f
    val cy = height * 0.52f
    val boxH = fitted * 1.24f

    tokens.forEachIndexed { idx, token ->
        val bw = boxWidths[idx]
        val h = fnv1a64("cutout:$seedHash:$idx:$token")
        val angle = ((((h and 0xFF).toInt() / 255f) - 0.5f) * 7.6f)
        val dy = ((((h ushr 8) and 0xFF).toInt() / 255f) - 0.5f) * 5.0f * density
        val inverted = idx % 2 == 0
        val bgCol = if (inverted) Color(0xF5FFFFFF) else Color(0xF014161D)
        val fgCol = if (inverted) Color(0xFF101218) else Color(0xFFF6F7FA)

        canvas.save()
        canvas.translate(cursorX + bw * 0.5f, cy + dy)
        canvas.rotate(angle)
        val rect = RectF(-bw * 0.5f, -boxH * 0.5f, bw * 0.5f, boxH * 0.5f)
        val bgPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            color = bgCol.toArgb()
            setShadowLayer(4f * density, 0f, 2f * density, Color.Black.copy(alpha = 0.36f).toArgb())
        }
        canvas.drawRoundRect(rect, 3f * density, 3f * density, bgPaint)
        val fgPaint = createBaseTextPaint(spec, fitted).apply {
            color = fgCol.toArgb()
            textAlign = Paint.Align.CENTER
        }
        canvas.drawText(token, 0f, fitted * 0.34f, fgPaint)
        canvas.restore()

        cursorX += bw + gap
    }
}
