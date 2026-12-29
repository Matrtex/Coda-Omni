// 主页平台选择条按收起后的坐标对齐，采用全胶囊高对比激活态与平滑色彩过渡，展开与滚动共用动画时间。

package dev.codaomni.android.ui.screens

import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.FastOutSlowInEasing
import androidx.compose.animation.core.animate
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.waitForUpOrCancellation
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.graphics.BlendMode
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.CompositingStrategy
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.layout
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.codaomni.android.ui.components.CodaIcon
import dev.codaomni.android.ui.components.CodaIconKind
import dev.codaomni.android.ui.components.IosSquircleShape
import dev.codaomni.android.ui.components.LiquidGlassSpec
import dev.codaomni.android.ui.components.LocalScrollPositionRegistry
import dev.codaomni.android.ui.components.PlatformLogoIcon
import kotlin.math.roundToInt

internal data class PlatformRailSpec(
    val id: String,
    val label: String,
    val iconUrl: String? = null,
    val brandColor: String? = null,
    val glyph: String? = null,
)

private const val DURATION_MS = 260

internal fun platformScrollTarget(index: Int, count: Int, stride: Int, extra: Int, viewport: Int): Int {
    // 两侧各 4dp 的留白合起来等于一个间距。尾部按最终总宽度截断，避免滚过头再回退。
    val last = (count * stride + extra - viewport).coerceAtLeast(0)
    return (index * stride).coerceIn(0, last)
}

@Composable
internal fun HomePlatformRail(
    railSpecs: List<PlatformRailSpec>,
    selectedSourceId: String,
    spec: LiquidGlassSpec,
    onSelect: (String) -> Unit,
) {
    if (railSpecs.isEmpty()) return
    val registry = LocalScrollPositionRegistry.current
    val ids = railSpecs.map { it.id }
    val activeIndex = ids.indexOf(selectedSourceId).coerceAtLeast(0)
    val density = LocalDensity.current
    val collapsed = with(density) { 38.dp.roundToPx() }
    val edge = with(density) { 4.dp.roundToPx() }
    val gap = with(density) { 8.dp.roundToPx() }
    val stride = collapsed + gap
    val saved = remember { registry?.get("home:rail") }
    val scroll = rememberScrollState(if (saved?.first == activeIndex) saved.second else activeIndex * stride)
    val fractions = remember(ids) { List(ids.size) { mutableFloatStateOf(if (it == activeIndex) 1f else 0f) } }
    val extras = remember(ids, density) { IntArray(ids.size) }
    val reservedWidth = remember(ids, density) { mutableIntStateOf(0) }
    val pressed = remember(scroll) { mutableStateOf(false) }
    DisposableEffect(scroll, activeIndex, registry) {
        onDispose { registry?.save("home:rail", activeIndex, scroll.value) }
    }

    LaunchedEffect(ids, activeIndex, density, pressed.value) {
        if (pressed.value) return@LaunchedEffect
        val start = fractions.map { it.floatValue }
        if (start[activeIndex] == 1f) return@LaunchedEffect
        val initial = scroll.value
        val target = platformScrollTarget(
            activeIndex, ids.size, stride, extras[activeIndex] + 2 * edge - gap, scroll.viewportSize,
        )
        // animateScrollTo 会让滚动容器在按下时立即拦截拖动，吞掉动画期间的下一次点击。
        // 在同一个帧回调中同步宽度和绝对位置；检测到手动滚动后只继续标签动画。
        var previous = initial
        var manual = scroll.isScrollInProgress
        reservedWidth.intValue = target + scroll.viewportSize
        try {
            animate(0f, 1f, animationSpec = tween(DURATION_MS, easing = FastOutSlowInEasing)) { progress, _ ->
                if (pressed.value) return@animate
                fractions.forEachIndexed { i, value ->
                    val end = if (i == activeIndex) 1f else 0f
                    value.floatValue = start[i] + (end - start[i]) * progress
                }
                manual = manual || scroll.isScrollInProgress || scroll.value != previous
                if (!manual) {
                    val desired = initial + ((target - initial) * progress).roundToInt()
                    scroll.dispatchRawDelta((desired - scroll.value).toFloat())
                    previous = scroll.value
                }
            }
        } finally {
            reservedWidth.intValue = 0
        }
    }

    val fade = remember {
        Brush.horizontalGradient(
            0.0f to Color.Transparent, 0.03f to Color.Black, 1.0f to Color.Black,
        )
    }
    val inactiveFill = if (spec.isLight) Color(0x0B141518) else Color(0x14FFFFFF)
    val inactiveBorder = if (spec.isLight) Color(0x12141518) else Color(0x18FFFFFF)
    val pillShape = IosSquircleShape(99.dp)

    Row(
        horizontalArrangement = Arrangement.spacedBy(8.dp),
        modifier = Modifier
            .fillMaxWidth()
            .graphicsLayer(compositingStrategy = CompositingStrategy.Offscreen)
            .drawWithContent {
                drawContent()
                drawRect(brush = fade, blendMode = BlendMode.DstIn)
            }
            .pointerInput(scroll) {
                // 按下时保留当前帧，避免手指抬起前目标从指下滑走。事件仍交给点击与原生拖动处理。
                awaitEachGesture {
                    awaitFirstDown(requireUnconsumed = false, pass = PointerEventPass.Initial)
                    pressed.value = true
                    try {
                        waitForUpOrCancellation(pass = PointerEventPass.Initial)
                    } finally {
                        pressed.value = false
                    }
                }
            }
            .horizontalScroll(scroll)
            .layout { measurable, constraints ->
                // 尾项展开时提前预留最终所需范围，避免滚动被上一帧的最大值截断。
                val row = measurable.measure(constraints)
                layout(maxOf(row.width, reservedWidth.intValue), row.height) { row.placeRelative(0, 0) }
            }
            .padding(horizontal = 4.dp),
    ) {
        railSpecs.forEachIndexed { index, item ->
            key(item.id, spec.isLight) {
                val active = index == activeIndex
                val expansion = fractions[index]
                val pillBg by animateColorAsState(
                    targetValue = if (active) spec.primaryCtaBg else inactiveFill,
                    animationSpec = tween(220, easing = FastOutSlowInEasing),
                    label = "platformPillBg",
                )
                val pillFg by animateColorAsState(
                    targetValue = if (active) spec.primaryCtaFg else spec.secondaryInk,
                    animationSpec = tween(220, easing = FastOutSlowInEasing),
                    label = "platformPillFg",
                )
                val pillBorder by animateColorAsState(
                    targetValue = if (active) Color.Transparent else inactiveBorder,
                    animationSpec = tween(220, easing = FastOutSlowInEasing),
                    label = "platformPillBorder",
                )
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(6.dp),
                    modifier = Modifier
                        .height(36.dp)
                        .clip(pillShape)
                        .background(pillBg)
                        .border(0.5.dp, pillBorder, pillShape)
                        .selectable(selected = active, role = Role.Tab) { if (!active) onSelect(item.id) }
                        .layout { measurable, constraints ->
                            // 始终以完整文字的宽度测量；动画只改可见宽度，不反复移除或排版文字。
                            val child = measurable.measure(constraints)
                            val extra = (child.width - collapsed).coerceAtLeast(0)
                            extras[index] = extra
                            val progress = expansion.floatValue
                            layout(collapsed + (extra * progress).roundToInt(), child.height) {
                                child.placeRelative(-(2.dp.toPx() * (1f - progress)).roundToInt(), 0)
                            }
                        }
                        .padding(horizontal = 12.dp),
                ) {
                    Box(Modifier.size(18.dp), contentAlignment = Alignment.Center) {
                        if (item.id == "aggregate") {
                            CodaIcon(
                                kind = CodaIconKind.AllPlatforms,
                                tint = pillFg,
                                size = 16.dp,
                                active = active,
                            )
                        } else {
                            PlatformLogoIcon(
                                sourceId = item.id,
                                name = item.label,
                                size = 18.dp,
                                radius = 5.dp,
                                iconUrl = item.iconUrl,
                                brandColorHex = item.brandColor,
                                glyph = item.glyph,
                            )
                        }
                    }
                    Text(
                        text = item.label,
                        color = pillFg,
                        fontSize = 13.sp,
                        fontWeight = FontWeight.SemiBold,
                        letterSpacing = (-0.15).sp,
                        maxLines = 1,
                        softWrap = false,
                        overflow = TextOverflow.Ellipsis,
                        modifier = Modifier
                            .widthIn(max = 112.dp)
                            .graphicsLayer {
                                alpha = ((expansion.floatValue - 0.16f) / 0.84f).coerceIn(0f, 1f)
                            },
                    )
                }
            }
        }
    }
}
