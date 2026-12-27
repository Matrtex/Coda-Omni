// 在页面、顶栏和底栏共用同一张按屏幕像素对齐的静态银盐底纹。
package dev.codaomni.android.ui.components

import android.graphics.Bitmap
import android.graphics.BitmapShader
import android.graphics.ComposeShader
import android.graphics.LinearGradient
import android.graphics.Matrix
import android.graphics.PorterDuff
import android.graphics.Shader
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.CacheDrawScope
import androidx.compose.ui.draw.drawWithCache
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.ShaderBrush
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.positionInRoot
import kotlin.math.roundToInt

internal const val GRAIN_SIZE = 256

internal fun LiquidGlassSpec.pagePixels(): IntArray {
    // 沿用 Windows poster_grain 的种子与双采样三角分布。对三通道等量扰动，保持底色均值。
    var state = if (isLight) 0x7e4b219f else 0x5a17c93d
    fun next(): Int {
        state = state xor (state shl 13)
        state = state xor (state ushr 17)
        state = state xor (state shl 5)
        return state and 255
    }
    val base = pageCanvas.toArgb()
    val channels = intArrayOf(base shr 16 and 255, base shr 8 and 255, base and 255)
    val amplitude = minOf(if (isLight) 4 else 5, channels.min(), 255 - channels.max())
    return IntArray(GRAIN_SIZE * GRAIN_SIZE) {
        val delta = ((next() + next() - 255) * amplitude / 255f).roundToInt()
        base + delta * 0x010101
    }
}

internal fun LiquidGlassSpec.createPageTile(): Bitmap =
    Bitmap.createBitmap(pagePixels(), GRAIN_SIZE, GRAIN_SIZE, Bitmap.Config.ARGB_8888)

internal fun verticalMask(start: Float, end: Float, vararg stops: Pair<Float, Float>): Shader =
    LinearGradient(
        0f, start, 0f, end,
        IntArray(stops.size) { (stops[it].second * 255).roundToInt() shl 24 },
        FloatArray(stops.size) { stops[it].first },
        Shader.TileMode.CLAMP,
    )

@Composable
internal fun Modifier.pageBackground(
    spec: LiquidGlassSpec,
    mask: (CacheDrawScope.() -> Shader)? = null,
): Modifier {
    var origin by remember { mutableStateOf(Offset.Zero) }
    return onGloballyPositioned { origin = it.positionInRoot() }
        .drawWithCache {
            val repeat = Shader.TileMode.REPEAT
            val grain = BitmapShader(spec.pageTile, repeat, repeat).apply {
                setLocalMatrix(Matrix().apply { setTranslate(-origin.x, -origin.y) })
            }
            // 在着色器内调制透明度，避免全屏离屏合成，文字、封面和按钮始终在底纹上方。
            val brush = ShaderBrush(
                if (mask == null) grain else ComposeShader(grain, mask(), PorterDuff.Mode.DST_IN),
            )
            onDrawBehind { drawRect(brush) }
        }
}
