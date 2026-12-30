// 唱片内页共用分组、开关、读数及等宽拨档。开关整行只有一个命中节点。
package dev.codaomni.android.ui.components

import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.*
import androidx.compose.foundation.*
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.selection.*
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.*
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.*
import androidx.compose.ui.graphics.drawscope.Fill
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.*
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.*
import dev.codaomni.android.R
import kotlin.math.roundToInt

internal val LiquidGlassSpec.groupPaper get() = if (isLight) Color(0xFFF2F2F6) else Color(0xFF1B1C20)
internal val LiquidGlassSpec.indexMuted get() = if (isLight) Color(0xFF6E6E73) else Color(0xFFB1B3BC)
internal val LiquidGlassSpec.rule get() = foregroundInk.copy(alpha = if (isLight) .065f else .075f)
internal val indexEase = CubicBezierEasing(.2f, 0f, 0f, 1f)

/** 全页与后台页统一的同心连续曲率圆角标尺。 */
internal object IndexRadii {
    val GroupCard = 20.dp
    val MediumCard = 18.dp
    val SegmentTrack = 14.dp
    val SegmentInset = 3.dp
    val SegmentThumb = concentricRadius(SegmentTrack, SegmentInset)
    val Sheet = 30.dp
    val Dialog = 26.dp
    val ConfirmDialog = 24.dp
    val Input = 14.dp
    val Pill = 10.dp
}

/** 同心连续曲率圆角法则：内圆角随外圆角与内边距严格递减。 */
internal fun concentricRadius(outer: Dp, inset: Dp, minRadius: Dp = 6.dp): Dp =
    maxOf(minRadius, outer - inset)

/** Segmented Control 槽底与选中滑块色板：深色采用正统 iOS 哑光暗灰实底，仅顶缘保留 0.5dp 微高光。 */
internal fun segmentTrackFill(isLight: Boolean): Color =
    if (isLight) Color(0xFFE0E1E6) else Color(0xFF28292F)

internal fun segmentThumbFill(isLight: Boolean): Color =
    if (isLight) Color(0xFFFCFCFE) else Color(0xFF4A4C56)

internal fun segmentThumbTopHighlight(isLight: Boolean): Color =
    Color.White.copy(alpha = if (isLight) 0.55f else 0.08f)

/** 复用 Coda-Omni 官方「02 · 破界飞跃双音」纯音乐符号，去底框并统一着色为主题珊瑚红。 */
@Composable
internal fun IndexMark(spec: LiquidGlassSpec, size: Dp = 20.dp) {
    Image(
        painter = painterResource(R.drawable.ic_coda_brand_mark),
        contentDescription = null,
        colorFilter = ColorFilter.tint(spec.platformAccent),
        modifier = Modifier.size(size),
    )
}

/** 唱片目录五项正统 Apple Music / SF Symbols 裸图标规格（无底框、居中对齐槽）。 */
internal object IndexSlotIconSpec {
    val SlotSize = 24.dp
    val CompactSlotSize = 22.dp
    val GlyphSize = 20.dp
    val CompactGlyphSize = 18.5.dp
    const val StrokeRatio = 0.088f
}

/** 唱片目录五项正统 Apple Music / SF Symbols 无底框图标。 */
@Composable
internal fun IndexSlotIcon(slot: Int, spec: LiquidGlassSpec, sheet: Boolean, compact: Boolean = false) {
    val slotSize = if (compact) IndexSlotIconSpec.CompactSlotSize else IndexSlotIconSpec.SlotSize
    val glyphSize = if (compact) IndexSlotIconSpec.CompactGlyphSize else IndexSlotIconSpec.GlyphSize
    val tint = if (sheet) spec.platformAccent else spec.foregroundInk
    Box(
        modifier = Modifier.size(slotSize),
        contentAlignment = Alignment.Center,
    ) {
        Spacer(
            Modifier
                .size(glyphSize)
                .drawWithCache {
                    val w = size.width
                    val h = size.height
                    val strokeW = w * IndexSlotIconSpec.StrokeRatio
                    // 翻面用实心轮廓，补回原描边的外半宽，保持图标外沿不变。
                    val outset = if (sheet) 0f else strokeW / 2f
                    val glyphStyle = if (sheet) Stroke(width = strokeW, cap = StrokeCap.Round, join = StrokeJoin.Round) else Fill

                    fun fourPointStar(cx: Float, cy: Float, outerR: Float): Path = Path().apply {
                        moveTo(cx, cy - outerR)
                        quadraticTo(cx, cy, cx + outerR, cy)
                        quadraticTo(cx, cy, cx, cy + outerR)
                        quadraticTo(cx, cy, cx - outerR, cy)
                        quadraticTo(cx, cy, cx, cy - outerR)
                        close()
                    }

                    val moonPath = if (slot == 1 && !spec.isLight) {
                        val outer = Path().apply {
                            addOval(Rect(center = Offset(w * 0.45f, h * 0.54f), radius = w * 0.35f + outset))
                        }
                        val cutout = Path().apply {
                            addOval(Rect(center = Offset(w * 0.64f, h * 0.35f), radius = w * 0.30f))
                        }
                        Path.combine(PathOperation.Difference, outer, cutout)
                    } else null
                    val starLarge = if (slot == 1 && !spec.isLight) {
                        fourPointStar(w * 0.72f, h * 0.24f, w * 0.115f)
                    } else null
                    val starSmall = if (slot == 1 && !spec.isLight) {
                        fourPointStar(w * 0.85f, h * 0.43f, w * 0.072f)
                    } else null

                    val gearOuterPath = if (slot !in 0..3) {
                        val cx = w * 0.5f
                        val cy = h * 0.5f
                        val teeth = android.graphics.Path()
                        val toothHalfW = w * 0.078f + outset
                        val toothHalfH = h * 0.43f + outset
                        val toothCorner = w * 0.052f + outset
                        val rect = android.graphics.RectF(
                            cx - toothHalfW,
                            cy - toothHalfH,
                            cx + toothHalfW,
                            cy + toothHalfH,
                        )
                        for (deg in listOf(0f, 45f, 90f, 135f)) {
                            val bar = android.graphics.Path().apply {
                                addRoundRect(rect, toothCorner, toothCorner, android.graphics.Path.Direction.CW)
                            }
                            if (deg != 0f) {
                                val matrix = android.graphics.Matrix().apply { postRotate(deg, cx, cy) }
                                bar.transform(matrix)
                            }
                            teeth.op(bar, android.graphics.Path.Op.UNION)
                        }
                        val body = android.graphics.Path().apply {
                            addCircle(cx, cy, w * 0.315f + outset, android.graphics.Path.Direction.CW)
                        }
                        teeth.op(body, android.graphics.Path.Op.UNION)
                        if (!sheet) {
                            val hub = android.graphics.Path().apply {
                                addCircle(cx, cy, w * 0.16f, android.graphics.Path.Direction.CW)
                            }
                            teeth.op(hub, android.graphics.Path.Op.DIFFERENCE)
                        }
                        teeth.asComposePath()
                    } else null

                    onDrawBehind {
                        when (slot) {
                            // 音乐平台与插件：SF square.grid.2x2
                            0 -> {
                                val cell = w * 0.305f + 2f * outset
                                val gap = w * 0.17f - 2f * outset
                                val pad = (w - cell * 2f - gap) * 0.5f
                                val r = CornerRadius(cell * 0.28f, cell * 0.28f)
                                for (row in 0..1) for (col in 0..1) {
                                    drawRoundRect(
                                        color = tint,
                                        topLeft = Offset(pad + col * (cell + gap), pad + row * (cell + gap)),
                                        size = Size(cell, cell),
                                        cornerRadius = r,
                                        style = glyphStyle,
                                    )
                                }
                            }
                            // 外观模式：浅色态 SF sun.max，深色态 SF moon.stars
                            1 -> if (spec.isLight) {
                                drawCircle(
                                    color = tint,
                                    radius = w * 0.195f + outset,
                                    center = center,
                                    style = glyphStyle,
                                )
                                val inner = w * 0.335f
                                val outer = w * 0.43f
                                for (i in 0 until 8) {
                                    val rad = i * kotlin.math.PI / 4.0
                                    val dx = kotlin.math.cos(rad).toFloat()
                                    val dy = kotlin.math.sin(rad).toFloat()
                                    drawLine(
                                        color = tint,
                                        start = Offset(center.x + dx * inner, center.y + dy * inner),
                                        end = Offset(center.x + dx * outer, center.y + dy * outer),
                                        strokeWidth = strokeW,
                                        cap = StrokeCap.Round,
                                    )
                                }
                            } else {
                                moonPath?.let { drawPath(it, tint, style = glyphStyle) }
                                starLarge?.let { drawPath(it, tint) }
                                starSmall?.let { drawPath(it, tint) }
                            }
                            // 音质与缓存：SF slider.horizontal.3（3 条圆头横轨 + 3 个圆形滑钮）
                            2 -> {
                                val x0 = w * 0.10f
                                val x1 = w * 0.90f
                                val knobR = w * 0.092f + outset
                                val rows = listOf(
                                    0.20f to 0.68f,
                                    0.50f to 0.34f,
                                    0.80f to 0.62f,
                                )
                                rows.forEach { (yf, kxf) ->
                                    val y = h * yf
                                    val kx = w * kxf
                                    if (kx - knobR > x0) {
                                        drawLine(tint, Offset(x0, y), Offset(kx - knobR, y), strokeW, StrokeCap.Round)
                                    }
                                    if (kx + knobR < x1) {
                                        drawLine(tint, Offset(kx + knobR, y), Offset(x1, y), strokeW, StrokeCap.Round)
                                    }
                                    drawCircle(tint, knobR, Offset(kx, y), style = glyphStyle)
                                }
                            }
                            // 听歌报告：SF chart.bar（Apple Music Replay 风格 3 根圆顶不等高柱条）
                            3 -> {
                                val barW = w * 0.195f + 2f * outset
                                val gap = w * 0.135f - 2f * outset
                                val startX = (w - barW * 3f - gap * 2f) * 0.5f
                                val bottomY = h * 0.87f + outset
                                val corner = CornerRadius(w * 0.055f + outset, w * 0.055f + outset)
                                val topFractions = listOf(0.48f, 0.15f, 0.33f)
                                topFractions.forEachIndexed { idx, topF ->
                                    val topY = h * topF - outset
                                    drawRoundRect(
                                        color = tint,
                                        topLeft = Offset(startX + idx * (barW + gap), topY),
                                        size = Size(barW, bottomY - topY),
                                        cornerRadius = corner,
                                        style = glyphStyle,
                                    )
                                }
                            }
                            // 设置与关于：SF gearshape（经典 Apple 8 齿圆润齿轮）
                            else -> {
                                gearOuterPath?.let { drawPath(it, tint, style = glyphStyle) }
                                if (sheet) drawCircle(
                                    color = tint,
                                    radius = w * 0.135f,
                                    center = center,
                                    style = glyphStyle,
                                )
                            }
                        }
                    }
                },
        )
    }
}

internal fun Modifier.grooves(spec: LiquidGlassSpec) = drawBehind {
    repeat(10) { drawCircle(spec.foregroundInk.copy(.04f), (14 + it * 5).dp.toPx(),
        Offset(size.width - 34.dp.toPx(), 22.dp.toPx()), style = androidx.compose.ui.graphics.drawscope.Stroke(.75.dp.toPx())) }
}

@Composable
internal fun IndexHeading(number: Int?, title: String, spec: LiquidGlassSpec, count: String = "") {
    Row(Modifier.fillMaxWidth().padding(horizontal = 12.dp), verticalAlignment = Alignment.CenterVertically) {
        if (number != null) {
            Text(number.toString().padStart(2, '0'), Modifier.clearAndSetSemantics {}, fontFamily = FontFamily.Monospace,
                fontSize = 12.sp, letterSpacing = .6.sp, color = spec.indexMuted)
            Spacer(Modifier.width(10.dp))
        }
        Text(title, Modifier.weight(1f), color = spec.foregroundInk,
            fontSize = 14.sp, fontWeight = FontWeight.Medium)
        if (count.isNotEmpty() && LocalDensity.current.fontScale <= 1.2f)
            Text(count, fontSize = 11.sp, fontFamily = FontFamily.Monospace, color = spec.indexMuted)
    }
}

@Composable
internal fun IndexToggle(label: String, value: Boolean, spec: LiquidGlassSpec, enabled: Boolean = true,
    change: (Boolean) -> Unit) {
    val q = animateFloatAsState(if (value) 1f else 0f, tween(if (LocalMotion.current) 160 else 0, easing = indexEase))
    Row(Modifier.fillMaxWidth().heightIn(min = 48.dp).alpha(if (enabled) 1f else .55f)
        .toggleable(value = value, enabled = enabled, role = Role.Switch, onValueChange = change), verticalAlignment = Alignment.CenterVertically) {
        Text(label, Modifier.weight(1f).padding(end = 10.dp), color = spec.foregroundInk, fontSize = 15.sp,
            maxLines = 2, overflow = TextOverflow.Ellipsis)
        Box(Modifier.size(46.dp, 28.dp).drawBehind {
            val off = if (spec.isLight) Color(0xFFCED0D6) else Color(0xFF484950)
            drawRoundRect(lerp(off, spec.platformAccent, q.value), cornerRadius = androidx.compose.ui.geometry.CornerRadius(size.height / 2))
        }.padding(2.dp)) {
            Box(Modifier.offset { IntOffset((18.dp.toPx() * q.value).toInt(), 0) }.size(24.dp)
                .shadow(2.dp, CircleShape).background(Brush.verticalGradient(0f to Color.White,
                    .58f to Color(0xFFFBFBFD), 1f to Color(0xFFD8DAE0))).drawBehind {
                    drawCircle(Color(0xFFB3B6BF), 1.55.dp.toPx())
                })
        }
    }
}

@Composable
internal fun IndexSegments(labels: List<String>, selected: Int, spec: LiquidGlassSpec, modifier: Modifier = Modifier,
    numeric: Boolean = false, select: (Int) -> Unit) {
    if (labels.isEmpty()) return
    val slot = selected.coerceIn(labels.indices)
    val pos = animateFloatAsState(slot.toFloat(), tween(if (LocalMotion.current) 180 else 0, easing = indexEase))
    BoxWithConstraints(modifier.heightIn(min = 48.dp), contentAlignment = Alignment.CenterStart) {
        val fontScale = LocalDensity.current.fontScale
        val width = maxWidth / labels.size
        if (labels.size > 4 || width < (if (numeric) 71.dp else 54.dp) * fontScale || fontScale > 1.65f) {
            var open by remember { mutableStateOf(false) }
            Row(Modifier.fillMaxWidth().heightIn(min = 48.dp).iosTactileClickable { open = true },
                verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.End) {
                Text(labels[slot], color = spec.foregroundInk, fontSize = 14.sp)
                CodaSfIcon(CodaSfGlyph.ChevronDown, spec.indexMuted, 12.dp)
            }
            DropdownMenu(open, { open = false }, shape = IosSquircleShape(16.dp), containerColor = spec.groupPaper) {
                labels.forEachIndexed { i, label ->
                    DropdownMenuItem(text = { Text(label, color = spec.foregroundInk) }, trailingIcon = {
                        if (slot == i) Text("✓", color = spec.platformAccent)
                    }, onClick = { open = false; select(i) })
                }
            }
        } else {
            val inset = IndexRadii.SegmentInset
            val trackShape = remember { IosSquircleShape(IndexRadii.SegmentTrack) }
            val thumbShape = remember { IosSquircleShape(IndexRadii.SegmentThumb) }
            val step = (maxWidth - inset * 2) / labels.size
            val motionMs = if (LocalMotion.current) 180 else 0
            val trackColor by animateColorAsState(segmentTrackFill(spec.isLight), tween(motionMs, easing = indexEase), label = "segTrack")
            val thumbColor by animateColorAsState(segmentThumbFill(spec.isLight), tween(motionMs, easing = indexEase), label = "segThumb")
            val topHighlight = segmentThumbTopHighlight(spec.isLight)
            Box(Modifier.fillMaxWidth().height(if (numeric) 38.dp else 42.dp).clip(trackShape)
                .background(trackColor).drawBehind {
                    val innerStart = inset.toPx()
                    val innerWidth = size.width - innerStart * 2f
                    if (numeric) for (i in 1 until labels.size) {
                        val x = innerStart + innerWidth * i / labels.size
                        for (y in listOf(0f, size.height - 2.dp.toPx()))
                            drawLine(spec.foregroundInk.copy(.24f), Offset(x, y), Offset(x, y + 2.dp.toPx()), .8.dp.toPx())
                    }
                }.padding(inset)) {
                Box(Modifier.offset { IntOffset((step.toPx() * pos.value).roundToInt(), 0) }.width(step).fillMaxHeight()
                    .shadow(
                        elevation = if (spec.isLight) 2.dp else 1.5.dp,
                        shape = thumbShape,
                        clip = false,
                        ambientColor = Color.Black.copy(alpha = if (spec.isLight) 0.10f else 0.28f),
                        spotColor = Color.Black.copy(alpha = if (spec.isLight) 0.14f else 0.34f),
                    )
                    .clip(thumbShape)
                    .background(thumbColor, thumbShape)
                    .drawWithContent {
                        drawContent()
                        // 仅在顶缘保留极柔和 0.5dp 微高光，绝不绘制刺眼全周白边。
                        val edgeInset = IndexRadii.SegmentThumb.toPx().coerceAtMost(size.width * 0.32f)
                        val stroke = 0.5.dp.toPx()
                        drawLine(
                            color = topHighlight,
                            start = Offset(edgeInset, stroke * 0.5f),
                            end = Offset(size.width - edgeInset, stroke * 0.5f),
                            strokeWidth = stroke,
                            cap = StrokeCap.Round,
                        )
                    })
            }
            Row(Modifier.fillMaxWidth().padding(horizontal = inset).selectableGroup()) {
                labels.forEachIndexed { i, label ->
                    Row(Modifier.weight(1f).heightIn(min = 48.dp).tactileSelectable(i == slot, Role.Tab) { select(i) }
                        .padding(horizontal = 4.dp),
                        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.Center) {
                        if (numeric && i == slot) {
                            Box(Modifier.size(4.25.dp).background(spec.platformAccent, CircleShape))
                            Spacer(Modifier.width(4.dp))
                        }
                        Text(label, fontSize = if (numeric) 13.sp else 14.sp, color = if (i == slot) spec.foregroundInk else spec.indexMuted,
                            fontWeight = if (i == slot) FontWeight.SemiBold else FontWeight.Normal,
                            maxLines = 1, softWrap = false, overflow = TextOverflow.Ellipsis)
                    }
                }
            }
        }
    }
}

@Composable
internal fun UsageScale(bytes: Long, limitMb: Int, spec: LiquidGlassSpec, modifier: Modifier) {
    if (bytes < 0 || limitMb <= 0 || LocalDensity.current.fontScale > 1.2f) { Spacer(modifier); return }
    Canvas(modifier.height(14.dp)) {
        if (size.width < 66.dp.toPx()) return@Canvas
        val fraction = (bytes / (limitMb * 1048576f)).coerceIn(0f, 1f)
        for (i in 0..30) {
            val x = i * size.width / 30
            val dy = if (i % 5 == 0) 5.dp.toPx() else 2.75.dp.toPx()
            drawLine(spec.foregroundInk.copy(if (i <= fraction * 30) .54f else .18f),
                Offset(x, center.y - dy), Offset(x, center.y + dy), 1.dp.toPx())
        }
        val x = size.width * fraction
        drawLine(spec.platformAccent, Offset(x, 0f), Offset(x, size.height), 2.5.dp.toPx())
    }
}
