// 海报级艺术字构图引擎与 Compose 画布承载组件（彻底摒弃 PPT 方框与竖线，落地杂志叠景/瑞士网格/黑胶侧标/撕纸拼贴）。

package dev.codaomni.android.ui.screens

import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.Path
import android.graphics.Typeface
import androidx.compose.foundation.Canvas as ComposeCanvas
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.nativeCanvas
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.platform.LocalContext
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
    WordmarkLayout.STAGGERED_DROP_CAP -> 98.dp
    WordmarkLayout.FRAMED_CINEMA -> 92.dp
    WordmarkLayout.CUTOUT_BLOCKS -> 86.dp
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
    val context = LocalContext.current
    ArtisticWordmarkFonts.initialize(context.assets)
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

/** 纯原生 Canvas 绘制入口：既服务 Jetpack Compose 实时渲染，也供测试导出 30 套全量高清对比图。 */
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
            drawPoeticDepthStaggeredLayout(canvas, width, height, safeW, display, spec, palette, density, plan.seedHash)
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
    val tooLongForSingle = display.length > 18 && spec.scaleY <= 1.25f
    if (tooLongForSingle) {
        drawDualLineStackLayout(canvas, width, height, safeW, display, spec, palette, density, seedHash)
        return
    }

    val cx = width * 0.5f
    val effectiveSafeW = if (spec.id == ArtisticWordmarkId.ULTRA_THIN_MODERN) safeW * 0.78f else safeW
    val maxBaseSize = ((height * 0.74f) / max(spec.scaleY, 1f)).coerceIn(22f * density, 54f * density)
    val fitted = fitTextSizePx(display, spec, effectiveSafeW, 16f * density, maxBaseSize)

    // 高定雕版雅宋：手绘精致微距小圆点分隔（替代生硬系统居中圆点，呈现艺术画册呼吸感）
    if (spec.id == ArtisticWordmarkId.CJK_CALLIGRAPHY_SONG && display.length in 2..6 && !display.contains(' ')) {
        val chars = display.toList()
        val charSize = ((safeW * 0.72f) / (chars.size * 1.42f)).coerceIn(22f * density, 40f * density)
        val stepX = charSize * 1.42f
        val startX = cx - (chars.size - 1) * stepX * 0.5f
        val dotPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            color = palette.primaryInk.copy(alpha = 0.52f).toArgb()
        }
        canvas.save()
        canvas.translate(0f, height * 0.5f)
        if (spec.scaleY != 1f) canvas.scale(1f, spec.scaleY)
        val baseY = charSize * 0.34f
        chars.forEachIndexed { i, ch ->
            val x = startX + i * stepX
            drawStyledTextLine(canvas, ch.toString(), x, baseY, charSize, spec, palette, density, seedHash xor i.toLong())
            if (i + 1 < chars.size) {
                canvas.drawCircle(x + stepX * 0.5f, 0f, 1.8f * density, dotPaint)
            }
        }
        canvas.restore()
        return
    }

    val renderedText = display
    val finalSize = fitted

    canvas.save()
    canvas.translate(cx, height * 0.5f)
    if (spec.scaleY != 1f) canvas.scale(1f, spec.scaleY)
    val baselineY = finalSize * 0.34f

    // 动感斜切叠影体：后方两层递减速度感空心残影线框
    if (spec.id == ArtisticWordmarkId.KINETIC_SLANT_GROTESK) {
        for (echo in listOf(2 to 0.14f, 1 to 0.28f)) {
            val echoPaint = createBaseTextPaint(spec, finalSize, renderedText).apply {
                style = Paint.Style.STROKE
                strokeWidth = 0.9f * density
                color = palette.primaryInk.copy(alpha = echo.second).toArgb()
            }
            canvas.drawText(renderedText, -echo.first * 4.5f * density, baselineY + echo.first * 2.2f * density, echoPaint)
        }
    }

    // 极简巨石双影线框：上方错位极细建筑线框叠层
    if (spec.id == ArtisticWordmarkId.MINIMAL_MONOLITH_CAPS) {
        val echoPaint = createBaseTextPaint(spec, finalSize, renderedText).apply {
            style = Paint.Style.STROKE
            strokeWidth = 0.95f * density
            color = palette.primaryInk.copy(alpha = 0.34f).toArgb()
        }
        canvas.drawText(renderedText, 0f, baselineY - 5.2f * density, echoPaint)
    }

    drawStyledTextLine(canvas, renderedText, 0f, baselineY, finalSize, spec, palette, density, seedHash)
    canvas.restore()

    // 极细摩登美术馆体：底部极简微点标尺
    if (spec.id == ArtisticWordmarkId.ULTRA_THIN_MODERN) {
        val lineW = min(safeW * 0.42f, 128f * density)
        val linePaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            color = palette.primaryInk.copy(alpha = 0.34f).toArgb()
            strokeWidth = 0.75f * density
        }
        val y = height * 0.84f
        canvas.drawLine(cx - lineW * 0.5f, y, cx + lineW * 0.5f, y, linePaint)
        canvas.drawCircle(cx - lineW * 0.5f, y, 1.4f * density, Paint(Paint.ANTI_ALIAS_FLAG).apply { color = palette.primaryInk.copy(alpha = 0.65f).toArgb() })
    }
}

/** 致敬参考图 3（David Bowie）：极简几何双行紧密叠排，两行按视觉宽独立对齐为雕塑方块。 */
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

/**
 * 彻底重做「东方诗意叠景错落 / 高定杂志叠景首字」（对标金曲奖颜伯骏/聂永真 + Tokyo TDC）：
 * 零 PPT 竖线 `|`！以大号极淡硫酸纸水印首字营造空间景深，前景字逐字高低起伏错落韵律排布。
 */
private fun drawPoeticDepthStaggeredLayout(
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
    val isCjk = display.any { it.isCjkGlyph() }

    if (isCjk) {
        val chars = display.filter { !it.isWhitespace() }.toList()
        if (chars.size < 2) {
            drawSingleLineLayout(canvas, width, height, safeW, display, spec, palette, density, seedHash)
            return
        }
        val leadChar = chars.first().toString()
        // 1. 底层半透明大号宣纸毛笔水印字（营造唱片透明内页景深）
        val ghostSize = (height * 0.96f).coerceIn(48f * density, 90f * density)
        val ghostPaint = createBaseTextPaint(spec, ghostSize, leadChar).apply {
            color = palette.primaryInk.copy(alpha = if (palette.isBrightBackdrop) 0.08f else 0.10f).toArgb()
        }
        canvas.drawText(leadChar, cx - safeW * 0.24f, height * 0.76f, ghostPaint)

        // 2. 前景逐字错落高低韵律（毛笔书法逐字轻倾 + 大小节奏，绝无规整平庸感）
        val baseSize = ((safeW * 0.76f) / (chars.size * 1.18f)).coerceIn(24f * density, 42f * density)
        val scalePattern = floatArrayOf(1.26f, 0.90f, 1.08f, 0.94f, 1.10f, 0.92f)
        val yShiftPattern = floatArrayOf(-0.12f, 0.10f, -0.06f, 0.08f, -0.07f, 0.05f)
        val tiltPattern = floatArrayOf(-4.5f, 3.0f, -2.5f, 3.5f, -3.0f, 2.0f)
        val totalSpan = (chars.size - 1) * baseSize * 1.24f
        val startX = cx - totalSpan * 0.5f
        val midY = height * 0.58f

        chars.forEachIndexed { idx, ch ->
            val sc = scalePattern[idx % scalePattern.size]
            val dy = yShiftPattern[idx % yShiftPattern.size] * height
            val tilt = tiltPattern[idx % tiltPattern.size]
            val x = startX + idx * baseSize * 1.24f
            val charPx = baseSize * sc
            canvas.save()
            canvas.rotate(tilt, x, midY + dy)
            drawStyledTextLine(canvas, ch.toString(), x, midY + dy, charPx, spec, palette, density, seedHash xor idx.toLong())
            canvas.restore()
        }

        // 3. 首字左下方极克制朱砂/暖金微短划（如金曲奖唱片装帧坐标落款）
        val accentMark = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            color = Color(0xCCD84B3E).toArgb()
            strokeWidth = 1.6f * density
            strokeCap = Paint.Cap.ROUND
        }
        val markY = midY + baseSize * 0.36f
        canvas.drawLine(startX - baseSize * 0.34f, markY, startX + baseSize * 0.34f, markY, accentMark)
        return
    }

    // 英文高定杂志叠景首字（Vogue / Criterion 风格：背景超大水印首字母 + 前景斜体/宽距叠层双行）
    val words = display.split(' ').filter { it.isNotBlank() }
    val lead = words.firstOrNull().orEmpty()
    val rest = words.drop(1).joinToString(" ")
    val monogram = lead.take(1).uppercase()
    val ghostSize = (height * 1.02f).coerceIn(52f * density, 96f * density)
    val ghostPaint = createBaseTextPaint(spec, ghostSize, monogram).apply {
        color = palette.primaryInk.copy(alpha = if (palette.isBrightBackdrop) 0.08f else 0.09f).toArgb()
    }
    canvas.drawText(monogram, cx - safeW * 0.24f, height * 0.80f, ghostPaint)

    if (rest.isBlank()) {
        drawSingleLineLayout(canvas, width, height, safeW, display, spec, palette, density, seedHash)
        return
    }
    val topSize = fitTextSizePx(lead, spec, safeW * 0.82f, 22f * density, height * 0.46f)
    val botSpec = spec.copy(letterSpacingEm = 0.24f, uppercase = true)
    val botSize = fitTextSizePx(rest.uppercase(), botSpec, safeW * 0.80f, 13f * density, topSize * 0.46f)
    drawStyledTextLine(canvas, lead, cx - 8f * density, height * 0.50f, topSize, spec, palette, density, seedHash)
    drawStyledTextLine(canvas, rest.uppercase(), cx + 10f * density, height * 0.80f, botSize, botSpec, palette, density, seedHash xor 0x33L)
}

/** 瑞士国际网格错落双行排布：强字重反差（上粗左偏 + 下细宽距右偏 + 瑞士结构短杠与定位点）。 */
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
    val heavySpec = spec.copy(glyph = WordmarkGlyphStyle.HEAVY_POSTER, letterSpacingEm = 0.02f)
    val lightSpec = spec.copy(glyph = WordmarkGlyphStyle.ULTRA_THIN_SANS, letterSpacingEm = 0.22f)
    val s1 = fitTextSizePx(line1, heavySpec, safeW * 0.78f, 18f * density, height * 0.44f)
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

/**
 * 彻底重做精致装帧构图（移除一切廉价闭合方框！）：
 * - 东方黑胶压印侧标（开放式极细美术馆对角标尺 + 左侧朱砂 OBI 竖条 + 窄高雅宋打凹压印）
 * - 模拟磁带精密侧标（TDK/Maxell 风格底部双色精密色带 + 极简对齐刻度）
 * - 机能雷达终端（精密带刻度光学取景器角标）
 * - 35mm 胶片字幕（左右两侧 2.39:1 胶片齿孔微刻度）
 * - 巴洛克烫金压印（上下极细雕花菱形饰线）
 */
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
    val maxTextH = if (spec.surface == WordmarkSurface.LETTERPRESS_OBI) height * 0.52f else height * 0.46f
    val fitted = fitTextSizePx(display, spec, safeW * 0.84f, 16f * density, maxTextH)
    val paint = createBaseTextPaint(spec, fitted, display)
    val textW = min(paint.measureText(display), safeW * 0.84f)
    val accentInk = if (palette.accentLinked) palette.accentColor else palette.primaryInk

    when (spec.surface) {
        WordmarkSurface.LETTERPRESS_OBI -> {
            // 零方框！开放式极简美术馆对角折线 + 左侧精致朱砂黑胶 OBI 竖标 + 窄高雅宋打凹压印
            val halfW = min(width * 0.45f, max(textW * 0.5f + 16f * density, 74f * density))
            val topY = height * 0.16f
            val botY = height * 0.84f
            val tick = 10f * density
            val hair = Paint(Paint.ANTI_ALIAS_FLAG).apply {
                color = palette.primaryInk.copy(alpha = 0.34f).toArgb()
                strokeWidth = 0.85f * density
            }
            // 仅左上与右下两处开放对角极细标尺（留白呼吸感 *Ma*）
            canvas.drawLine(cx - halfW, topY, cx - halfW + tick * 1.6f, topY, hair)
            canvas.drawLine(cx - halfW, topY, cx - halfW, topY + tick, hair)
            canvas.drawLine(cx + halfW, botY, cx + halfW - tick * 1.6f, botY, hair)
            canvas.drawLine(cx + halfW, botY, cx + halfW, botY - tick, hair)

            // 左侧日系黑胶 OBI 朱砂细竖标（2.2dp × 16dp）
            val obiPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = Color(0xFFD63B2F).toArgb() }
            val obiX = cx - textW * 0.5f - 10f * density
            canvas.drawRect(obiX - 1.2f * density, height * 0.36f, obiX + 1.2f * density, height * 0.62f, obiPaint)

            canvas.save()
            canvas.translate(cx + 2f * density, height * 0.5f)
            if (spec.scaleY != 1f) canvas.scale(1f, spec.scaleY)
            drawStyledTextLine(canvas, display, 0f, fitted * 0.33f, fitted, spec, palette, density, seedHash)
            canvas.restore()
            return
        }

        WordmarkSurface.CASSETTE_INDEX -> {
            // 经典 1980s TDK / Maxell 模拟磁带精密多色带索引条（无套框！）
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

            // 顶边微刻度点增加工业仪表精度
            val tickPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
                color = accentInk.copy(alpha = 0.36f).toArgb()
                strokeWidth = 0.85f * density
            }
            for (k in -2..2) {
                val tx = cx + k * 14f * density
                canvas.drawLine(tx, boxTop, tx, boxTop + 3.2f * density, tickPaint)
            }
        }

        WordmarkSurface.VINTAGE_HALATION -> {
            // 35mm 电影胶片：极克制左右画幅微标尺与上下微弱宽银幕参考线
            val halfRule = min(width * 0.42f, max(textW * 0.56f, 92f * density))
            val ruleCol = palette.primaryInk.copy(alpha = 0.28f)
            val linePaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
                color = ruleCol.toArgb()
                strokeWidth = 0.75f * density
            }
            canvas.drawLine(cx - halfRule, height * 0.20f, cx + halfRule, height * 0.20f, linePaint)
            canvas.drawLine(cx - halfRule, height * 0.80f, cx + halfRule, height * 0.80f, linePaint)
            // 左右各两枚微胶片齿孔刻度
            val sprocket = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = palette.primaryInk.copy(alpha = 0.32f).toArgb() }
            for (sx in listOf(cx - halfRule - 6f * density, cx + halfRule + 3.5f * density)) {
                canvas.drawRect(sx, height * 0.36f, sx + 2.5f * density, height * 0.46f, sprocket)
                canvas.drawRect(sx, height * 0.54f, sx + 2.5f * density, height * 0.64f, sprocket)
            }
        }

        else -> {
            // 巴洛克烫金压印：上下对称极细雕花菱形饰线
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
                    moveTo(cx, dy - r)
                    lineTo(cx + r, dy)
                    lineTo(cx, dy + r)
                    lineTo(cx - r, dy)
                    close()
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

/** 独立杂志撕纸拼贴剪报：手工感微梯形斜切纸片 + 纸色与墨黑高反差交替 + 柔和立体投影。 */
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
        // 手工剪裁微梯形不规则边缘（告别机械圆角矩形）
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
