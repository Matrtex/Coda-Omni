// 只测量焦点附近的歌词，按相邻两行实测中心距连续插值。
package dev.codaomni.android.ui.nowplaying

import android.graphics.RenderEffect
import android.graphics.Shader
import android.os.Build
import androidx.compose.foundation.gestures.Orientation
import androidx.compose.foundation.gestures.draggable
import androidx.compose.foundation.gestures.rememberDraggableState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.TransformOrigin
import androidx.compose.ui.graphics.asComposeRenderEffect
import androidx.compose.ui.layout.SubcomposeLayout
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.ScrollAxisRange
import androidx.compose.ui.semantics.scrollBy
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.verticalScrollAxisRange
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.TextUnit
import dev.codaomni.android.ui.components.LocalMotion
import kotlin.math.roundToInt

@Composable
internal fun LyricFlow(
    modifier: Modifier,
    state: LyricMotion,
    count: Int,
    target: Int,
    playing: Boolean,
    fontSize: TextUnit,
    centered: Boolean,
    active: (Int) -> Boolean,
    backing: (Int) -> Boolean,
    content: @Composable (Int) -> Unit,
) {
    val motion = LocalMotion.current
    val unit = with(LocalDensity.current) { fontSize.toPx() / 26.5f }
    DisposableEffect(state) { onDispose { state.release(0f) } }
    LaunchedEffect(state, target, playing, state.dragging, state.manual, motion) {
        if (!motion && !state.manual) state.seek(target)
        if (!state.moving(target, playing)) return@LaunchedEffect
        var previous = withFrameNanos { it }
        while (state.moving(target, playing)) {
            withFrameNanos { now ->
                state.tick((now - previous) / 1e9f, target, playing)
                previous = now
            }
        }
    }
    SubcomposeLayout(
        modifier.draggable(
            state = rememberDraggableState { state.drag(-it / unit) },
            orientation = Orientation.Vertical,
            onDragStopped = { state.release(if (motion) -it / unit else 0f) },
        ).semantics {
            verticalScrollAxisRange = ScrollAxisRange({ state.offset * unit }, { (count - 1) * LYRIC_STEP * unit })
            scrollBy { _, dy ->
                state.drag(dy / unit)
                state.release(0f)
                true
            }
        },
    ) { constraints ->
        val height = constraints.maxHeight
        val width = constraints.maxWidth
        val origin = height * LYRIC_ORIGIN
        val textWidth = (width / 1.14f).toInt()
        val bounds = Constraints.fixedWidth(textWidth)
        val position = (state.offset / LYRIC_STEP).coerceIn(0f, count - 1f)
        val first = position.toInt()
        fun measure(index: Int) = subcompose(index) { content(index) }.single().measure(bounds)
        val anchor = measure(first)
        val next = if (first + 1 < count) measure(first + 1) else null
        val center = origin - (position - first) * (anchor.height + (next?.height ?: 0)) / 2f
        val rows = mutableListOf(Triple(first, anchor, center))
        var top = center - anchor.height / 2f
        var bottom = top + anchor.height
        var index = first
        while (top > 0 && index > 0) {
            val row = measure(--index)
            top -= row.height
            rows.add(Triple(index, row, top + row.height / 2f))
        }
        index = first
        while (bottom < height && index < count - 1) {
            index++
            val row = if (index == first + 1) checkNotNull(next) else measure(index)
            rows.add(Triple(index, row, bottom + row.height / 2f))
            bottom += row.height
        }
        layout(width, height) {
            for ((i, row, y) in rows) {
                val x = if (centered) (width - textWidth) / 2 else 0
                row.placeWithLayer(x, (y - row.height / 2f).roundToInt()) {
                    val focus = lyricFocus((y - origin) / (LYRIC_STEP * unit), active(i), state.manual, state.clarity)
                    scaleX = focus.scale
                    scaleY = focus.scale
                    transformOrigin = TransformOrigin(if (centered) 0.5f else 0f, 0.5f)
                    alpha = focus.alpha * if (backing(i)) LYRIC_BACKING_BRIGHTNESS else 1f
                    if (motion && Build.VERSION.SDK_INT >= 31 && focus.blur > 0.08f) {
                        val radius = focus.blur * unit
                        renderEffect = RenderEffect.createBlurEffect(radius, radius, Shader.TileMode.DECAL).asComposeRenderEffect()
                    } else {
                        renderEffect = null
                    }
                }
            }
        }
    }
}
