// 缓存播放舞台的银盐颗粒纹理。
package dev.codaomni.android.ui.nowplaying

import android.graphics.Bitmap
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.getValue
import androidx.compose.runtime.setValue
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import kotlin.math.roundToInt

/** 一次生成并缓存的 256×256 三角分布纯银盐胶片颗粒纹理（与 Windows FilmGrainHelper.CreateStageGrainBrush 算法 1:1 对齐）。 */
internal val AndroidFilmGrainTile: ImageBitmap by lazy {
    val size = 256
    val pixels = IntArray(size * size)
    var state = 0x5A17C93D
    for (i in pixels.indices) {
        state = state xor (state shl 13)
        state = state xor (state ushr 17)
        state = state xor (state shl 5)
        val r1 = state and 0xFF
        state = state xor (state shl 13)
        state = state xor (state ushr 17)
        state = state xor (state shl 5)
        val r2 = state and 0xFF
        val centered = ((r1 + r2) shr 1) - 128
        val lum: Int
        val alpha: Int
        if (centered >= 0) {
            lum = 246
            alpha = (centered * 1.25f).roundToInt().coerceIn(0, 175)
        } else {
            lum = 10
            alpha = (-centered * 1.10f).roundToInt().coerceIn(0, 145)
        }
        pixels[i] = (alpha shl 24) or (lum shl 16) or (lum shl 8) or lum
    }
    Bitmap.createBitmap(pixels, size, size, Bitmap.Config.ARGB_8888).asImageBitmap()
}
