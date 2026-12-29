// 按实际行高预览音源换位，手柄松开才提交，取消手势不改变优先级。
package dev.codaomni.android.ui.components

import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.spring
import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.detectVerticalDragGestures
import androidx.compose.foundation.gestures.scrollBy
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.semantics.CustomAccessibilityAction
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.customActions
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import androidx.compose.ui.zIndex

internal class SourceDrag(val heights: IntArray) {
    var from by mutableIntStateOf(-1)
        private set
    var to by mutableIntStateOf(-1)
        private set
    var offset by mutableFloatStateOf(0f)
        private set
    private var start = 0
    private var end = 0

    fun begin(index: Int) {
        from = index
        to = index
        offset = 0f
        start = heights.take(index).sum()
        end = heights.sum() - heights[index] - start
    }

    fun move(delta: Float): Boolean {
        if (from < 0) return false
        offset = (offset + delta).coerceIn(-start.toFloat(), end.toFloat())
        var next = from
        var remaining = kotlin.math.abs(offset)
        val step = if (offset > 0) 1 else -1
        while (next + step in heights.indices) {
            val height = heights[next + step]
            if (remaining < height / 2f) break
            next += step
            remaining -= height
        }
        if (next == to) return false
        to = next
        return true
    }

    fun displacement(index: Int): Float = when {
        index > from && index <= to -> -heights[from].toFloat()
        index < from && index >= to -> heights[from].toFloat()
        else -> 0f
    }

    fun scrollSpeed(top: Int, bottom: Int, edge: Float): Float {
        val y = start + offset
        return when {
            offset < 0 && y > 0 -> ((y - top - edge) / edge).coerceIn(-1f, 0f)
            offset > 0 && offset < end -> ((y + heights[from] - bottom + edge) / edge).coerceIn(0f, 1f)
            else -> 0f
        }
    }

    // 提交后行的基准位置已改变，只需把剩余的手指偏移弹回零点。
    fun releaseOffset(): Float {
        var distance = offset
        if (from < to) for (i in from + 1..to) distance -= heights[i]
        if (from > to) for (i in to until from) distance += heights[i]
        return distance
    }

    fun finish(): Int? {
        val position = to.takeIf { it != from }
        from = -1
        to = -1
        offset = 0f
        return position
    }
}

@Composable
internal fun SourceList(
    sources: List<InstalledSource>,
    list: LazyListState,
    spec: LiquidGlassSpec,
    idle: Boolean,
    move: (String, Int) -> Unit,
    row: @Composable (Int, InstalledSource) -> Unit,
) {
    // 仅有安装包而尚无音源的条目排在末尾，不参与优先级排序。
    val ids = sources.mapNotNull { it.account?.sourceId }
    val sizes = remember { mutableMapOf<String, Int>() }
    val drag = remember(ids, idle) { SourceDrag(IntArray(ids.size) { sizes[ids[it]] ?: 0 }) }
    val commit by rememberUpdatedState(move)
    val haptic = LocalHapticFeedback.current
    fun shift(delta: Float) {
        if (drag.move(delta)) haptic.performHapticFeedback(HapticFeedbackType.TextHandleMove)
    }
    val edge = with(LocalDensity.current) { 42.dp.toPx() }
    LaunchedEffect(drag, drag.from, edge) {
        if (drag.from < 0) return@LaunchedEffect
        var last = withFrameNanos { it }
        while (drag.from >= 0) {
            val now = withFrameNanos { it }
            if (drag.from < 0) break
            val layout = list.layoutInfo
            val origin = layout.visibleItemsInfo.firstOrNull { it.key == "installed" }?.offset ?: break
            val speed = drag.scrollSpeed(-origin, layout.viewportSize.height - layout.afterContentPadding - origin, edge)
            // 只补偿列表实际滚动的距离，避免手指停在边缘时拖动行滑走。
            if (speed != 0f) shift(list.scrollBy(speed * edge * 10f * minOf((now - last) / 1e9f, 0.04f)))
            last = now
        }
    }
    Column(Modifier.fillMaxWidth().background(spec.groupPaper, IosSquircleShape(IndexRadii.GroupCard))) {
        sources.forEachIndexed { index, source ->
            val id = source.account?.sourceId
            key(id, source.id) {
                val active = index == drag.from
                var landing by remember { mutableStateOf(Animatable(0f)) }
                LaunchedEffect(landing) {
                    if (landing.value != 0f) landing.animateTo(0f, spring(0.92f, 580f))
                }
                val shiftY = key(drag) {
                    animateFloatAsState(drag.displacement(index), spring(0.88f, 540f), label = "sourceShift")
                }
                Row(
                    Modifier.fillMaxWidth()
                        .then(if (id != null) Modifier.onSizeChanged {
                            sizes[id] = it.height
                            drag.heights[index] = it.height
                        } else Modifier)
                        .zIndex(if (active) 1f else 0f)
                        .graphicsLayer {
                            translationY = if (active) drag.offset else shiftY.value + landing.value
                        }
                        .then(if (active) Modifier.platformGlass(spec, 16.dp, 6.dp)
                            .background(spec.platformAccent.copy(alpha = 0.08f)) else Modifier)
                        .drawBehind {
                            if (index > 0 && !active) drawLine(spec.rule,
                                Offset(70.dp.toPx(), 0f), Offset(size.width, 0f), 0.5.dp.toPx())
                        },
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Box(Modifier.weight(1f)) { row(index, source) }
                    if (id != null && ids.size > 1) {
                        val handle = if (!idle) Modifier else Modifier
                            .semantics {
                                contentDescription = "拖动排序，${source.name}"
                                customActions = buildList {
                                    if (index > 0) add(CustomAccessibilityAction("向前一位") { commit(id, index - 1); true })
                                    if (index < ids.lastIndex) add(CustomAccessibilityAction("向后一位") { commit(id, index + 1); true })
                                }
                            }
                            .pointerInput(drag, id) {
                                detectVerticalDragGestures(
                                    onDragStart = {
                                        drag.begin(index)
                                        haptic.performHapticFeedback(HapticFeedbackType.LongPress)
                                    },
                                    onVerticalDrag = { change, dy -> change.consume(); shift(dy) },
                                    onDragEnd = {
                                        landing = Animatable(drag.releaseOffset())
                                        drag.finish()?.let { commit(id, it) }
                                    },
                                    onDragCancel = {
                                        landing = Animatable(drag.offset)
                                        drag.finish()
                                    },
                                )
                            }
                        Box(handle.size(48.dp), contentAlignment = Alignment.Center) {
                            CodaSfIcon(CodaSfGlyph.DragHandle, if (active) spec.platformAccent else spec.mutedInk, 20.dp)
                        }
                    }
                }
            }
        }
    }
}
