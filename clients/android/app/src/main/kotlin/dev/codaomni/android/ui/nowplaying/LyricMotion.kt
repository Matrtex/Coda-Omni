// 全屏歌词用逻辑行坐标积分，实际像素位置由可见行排版决定。
package dev.codaomni.android.ui.nowplaying

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import kotlin.math.abs
import kotlin.math.exp
import kotlin.math.pow

internal const val LYRIC_ORIGIN = 0.42f
internal const val LYRIC_STEP = 69f
private const val OMEGA = 10.5f
private const val FRICTION = 4.6f

internal class LyricMotion(initial: Int, last: Int) {
    private val limit = last.coerceAtLeast(0) * LYRIC_STEP
    private var velocity = 0f
    private var remaining = 0f
    var offset by mutableFloatStateOf(initial.coerceAtLeast(0) * LYRIC_STEP)
        private set
    var clarity by mutableFloatStateOf(0f)
        private set
    var manual by mutableStateOf(false)
        private set
    var dragging by mutableStateOf(false)
        private set

    fun seek(index: Int) {
        manual = false
        dragging = false
        clarity = 0f
        velocity = 0f
        offset = (index * LYRIC_STEP).coerceIn(0f, limit)
    }

    fun drag(delta: Float) {
        dragging = true
        manual = true
        velocity = 0f
        offset = (offset + delta).coerceIn(0f, limit)
    }

    fun release(speed: Float) {
        if (!dragging) return
        dragging = false
        velocity = if (abs(speed) > 36f) speed.coerceIn(-3200f, 3200f) else 0f
        remaining = 2.6f
    }

    fun moving(target: Int, playing: Boolean): Boolean = if (manual) {
        clarity < 1f || !dragging && (velocity != 0f || remaining > 0f || playing)
    } else {
        clarity > 0f || velocity != 0f || offset != target * LYRIC_STEP
    }

    fun tick(seconds: Float, target: Int, playing: Boolean) {
        var dt = seconds
        if (manual) {
            val browse = if (dragging || !playing) dt else minOf(remaining, dt)
            fade(browse, 1f, 14f)
            if (dragging) return
            val decay = exp(-FRICTION * browse)
            offset = (offset + velocity * (1f - decay) / FRICTION).coerceIn(0f, limit)
            velocity *= decay
            if (abs(velocity) < 12f || offset == 0f || offset == limit) velocity = 0f
            remaining = (remaining - browse).coerceAtLeast(0f)
            if (!playing || remaining > 0f) return
            manual = false
            velocity = 0f
            dt -= browse
        }
        fade(dt, 0f, 6.5f)
        // NativeLab 的临界阻尼解析解，换句、反向重定向时继承当前速度。
        val destination = (target * LYRIC_STEP).coerceIn(0f, limit)
        val diff = destination - offset
        val decay = exp(-OMEGA * dt)
        val step = (velocity - OMEGA * diff) * dt
        offset = (destination + (step - diff) * decay).coerceIn(0f, limit)
        velocity = (velocity - OMEGA * step) * decay
        if (abs(destination - offset) < 0.35f && abs(velocity) < 4f) {
            offset = destination
            velocity = 0f
        }
    }

    private fun fade(dt: Float, goal: Float, rate: Float) {
        clarity = goal + (clarity - goal) * exp(-rate * dt)
        if (abs(clarity - goal) < 0.004f) clarity = goal
    }
}

internal data class LyricFocus(val scale: Float, val alpha: Float, val blur: Float)

internal fun lyricFocus(distance: Float, active: Boolean, manual: Boolean, clarity: Float): LyricFocus {
    val d = abs(distance)
    fun mix(a: Float, b: Float) = a + (b - a) * clarity
    val scale = mix(0.91f + 0.23f * exp(-d * 0.95f), 0.92f + 0.16f * exp(-d * 0.98f))
    if (active && !manual) return LyricFocus(scale, 1f, 0f)
    val weight = exp(-d * d * 1.45f)
    val falloff = exp(-d * 0.56f)
    val opacity = if (active) 0.76f + 0.24f * weight else 0.08f + 0.5f * falloff + 0.42f * weight
    val gain = if (active || d < 0.48f) 1f else 232f / 255f
    val alpha = mix(opacity, 0.14f + 0.46f * falloff + 0.38f * weight) * gain
    val blur = if (active) {
        ((d - 0.38f).coerceAtLeast(0f).pow(1.08f) * 1.55f).coerceAtMost(4.8f)
    } else {
        ((d - 0.12f).coerceAtLeast(0f).pow(1.08f) * 1.85f).coerceAtMost(7.6f)
    }
    val browse = ((d - 0.20f).coerceAtLeast(0f).pow(1.06f) * 1.52f).coerceAtMost(6.4f)
    return LyricFocus(scale, alpha, mix(blur, browse))
}
