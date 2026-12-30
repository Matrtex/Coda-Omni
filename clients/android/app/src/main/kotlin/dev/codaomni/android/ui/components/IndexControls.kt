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
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.*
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

internal val LiquidGlassSpec.groupPaper get() = if (isLight) Color(0xFFF0F0F3) else Color(0xFF1B1C20)
internal val LiquidGlassSpec.indexMuted get() = if (isLight) Color(0xFF646773) else Color(0xFFB1B3BC)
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

/** 复用 Coda-Omni 官方自带「02 · 破界飞跃双音」品牌 Logo，克制融入目录与页眉。 */
@Composable
internal fun IndexMark(spec: LiquidGlassSpec, size: Dp = 20.dp) {
    val badgeShape = remember(size) { IosSquircleShape(size * 0.27f) }
    val bgTop = if (spec.isLight) Color(0xFFF9FAFB) else Color(0xFF1C1C21)
    val bgBottom = if (spec.isLight) Color(0xFFECECF0) else Color(0xFF0B0C0E)
    val rim = if (spec.isLight) Color.Black.copy(alpha = 0.08f) else Color.White.copy(alpha = 0.12f)
    val resId = if (spec.isLight) R.drawable.ic_coda_brand_mark_light else R.drawable.ic_coda_brand_mark_dark
    Box(
        modifier = Modifier
            .size(size)
            .clip(badgeShape)
            .background(Brush.linearGradient(listOf(bgTop, bgBottom)), badgeShape)
            .border(0.5.dp, rim, badgeShape),
        contentAlignment = Alignment.Center,
    ) {
        Image(
            painter = painterResource(resId),
            contentDescription = null,
            modifier = Modifier.fillMaxSize().padding(size * 0.06f),
        )
    }
}

/** 唱片目录五项统一线宽极简线性图标，与 SF Symbols 几何比例一致。 */
@Composable
internal fun IndexSlotIcon(slot: Int, spec: LiquidGlassSpec) {
    val tint = spec.foregroundInk.copy(alpha = if (spec.isLight) 0.60f else 0.72f)
    Canvas(Modifier.size(18.dp)) {
        val strokePx = 1.5.dp.toPx()
        val stroke = Stroke(width = strokePx, cap = StrokeCap.Round, join = StrokeJoin.Round)
        val w = size.width
        val h = size.height
        when (slot) {
            // 音乐平台与插件：四宫格圆角扩展图标
            0 -> {
                val pad = w * 0.12f
                val gap = w * 0.12f
                val cell = (w - pad * 2f - gap) / 2f
                val r = CornerRadius(cell * 0.30f, cell * 0.30f)
                for (row in 0..1) for (col in 0..1) {
                    drawRoundRect(
                        color = tint,
                        topLeft = Offset(pad + col * (cell + gap), pad + row * (cell + gap)),
                        size = Size(cell, cell),
                        cornerRadius = r,
                        style = stroke,
                    )
                }
            }
            // 外观模式：浅色态为太阳，深色态为新月
            1 -> if (spec.isLight) {
                val r = w * 0.21f
                drawCircle(tint, radius = r, center = center, style = stroke)
                val inner = w * 0.33f
                val outer = w * 0.44f
                for (i in 0 until 8) {
                    val rad = i * kotlin.math.PI / 4.0
                    val dx = kotlin.math.cos(rad).toFloat()
                    val dy = kotlin.math.sin(rad).toFloat()
                    drawLine(tint, Offset(center.x + dx * inner, center.y + dy * inner),
                        Offset(center.x + dx * outer, center.y + dy * outer), strokePx, StrokeCap.Round)
                }
            } else {
                val path = Path().apply {
                    moveTo(w * 0.62f, h * 0.16f)
                    cubicTo(w * 0.34f, h * 0.18f, w * 0.15f, h * 0.42f, w * 0.20f, h * 0.68f)
                    cubicTo(w * 0.25f, h * 0.88f, w * 0.50f, h * 0.94f, w * 0.72f, h * 0.82f)
                    cubicTo(w * 0.80f, h * 0.77f, w * 0.85f, h * 0.70f, w * 0.86f, h * 0.64f)
                    cubicTo(w * 0.66f, h * 0.70f, w * 0.46f, h * 0.55f, w * 0.48f, h * 0.34f)
                    cubicTo(w * 0.49f, h * 0.26f, w * 0.54f, h * 0.20f, w * 0.62f, h * 0.16f)
                    close()
                }
                drawPath(path, tint, style = stroke)
            }
            // 音质与缓存：双轨高保真滑杆
            2 -> {
                val x0 = w * 0.12f
                val x1 = w * 0.88f
                val kr = w * 0.11f
                val yTop = h * 0.32f
                val kxTop = w * 0.62f
                drawLine(tint, Offset(x0, yTop), Offset(kxTop - kr, yTop), strokePx, StrokeCap.Round)
                drawLine(tint, Offset(kxTop + kr, yTop), Offset(x1, yTop), strokePx, StrokeCap.Round)
                drawCircle(tint, kr, Offset(kxTop, yTop), style = stroke)
                val yBot = h * 0.68f
                val kxBot = w * 0.38f
                drawLine(tint, Offset(x0, yBot), Offset(kxBot - kr, yBot), strokePx, StrokeCap.Round)
                drawLine(tint, Offset(kxBot + kr, yBot), Offset(x1, yBot), strokePx, StrokeCap.Round)
                drawCircle(tint, kr, Offset(kxBot, yBot), style = stroke)
            }
            // 听歌报告：三列柱状趋势
            3 -> {
                val baseY = h * 0.84f
                drawLine(tint, Offset(w * 0.12f, baseY), Offset(w * 0.88f, baseY), strokePx, StrokeCap.Round)
                val cols = listOf(0.26f to 0.52f, 0.50f to 0.22f, 0.74f to 0.38f)
                cols.forEach { (fx, topF) ->
                    drawLine(tint, Offset(w * fx, baseY), Offset(w * fx, h * topF), strokePx * 1.15f, StrokeCap.Round)
                }
            }
            // 设置与关于：六齿极简齿轮
            else -> {
                drawCircle(tint, radius = w * 0.14f, center = center, style = stroke)
                drawCircle(tint, radius = w * 0.32f, center = center, style = stroke)
                val rIn = w * 0.33f
                val rOut = w * 0.44f
                for (i in 0 until 6) {
                    val rad = i * kotlin.math.PI / 3.0
                    val dx = kotlin.math.cos(rad).toFloat()
                    val dy = kotlin.math.sin(rad).toFloat()
                    drawLine(tint, Offset(center.x + dx * rIn, center.y + dy * rIn),
                        Offset(center.x + dx * rOut, center.y + dy * rOut), strokePx, StrokeCap.Round)
                }
            }
        }
    }
}

internal fun Modifier.grooves(spec: LiquidGlassSpec) = drawBehind {
    repeat(10) { drawCircle(spec.foregroundInk.copy(.04f), (14 + it * 5).dp.toPx(),
        Offset(size.width - 34.dp.toPx(), 22.dp.toPx()), style = androidx.compose.ui.graphics.drawscope.Stroke(.75.dp.toPx())) }
}

@Composable
internal fun IndexHeading(number: Int, title: String, spec: LiquidGlassSpec, count: String = "") {
    Row(Modifier.fillMaxWidth().padding(horizontal = 12.dp), verticalAlignment = Alignment.CenterVertically) {
        Text(number.toString().padStart(2, '0'), Modifier.clearAndSetSemantics {}, fontFamily = FontFamily.Monospace,
            fontSize = 12.sp, letterSpacing = .6.sp, color = spec.indexMuted)
        Text(title, Modifier.weight(1f).padding(start = 10.dp), color = spec.foregroundInk,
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
        .toggleable(value, enabled, Role.Switch, change), verticalAlignment = Alignment.CenterVertically) {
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
