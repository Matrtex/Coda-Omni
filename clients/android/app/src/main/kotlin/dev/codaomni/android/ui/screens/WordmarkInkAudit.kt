// 比较独立的原字形和成品字芯掩模，保护封闭字腔并逐字检查笔画与对比度。
package dev.codaomni.android.ui.screens

import android.graphics.Bitmap
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.toArgb
import kotlin.math.ceil
import kotlin.math.floor
import kotlin.math.min

internal fun verifyGlyphMasks(
    decoration: Bitmap,
    core: Bitmap,
    mask: Bitmap,
    glyphs: List<Glyph>,
    dx: Float,
    dy: Float,
    substrate: (Glyph) -> Color,
): Float {
    val maxArea = glyphs.maxOf { (it.bounds.width().toInt() + 3) * (it.bounds.height().toInt() + 3) }
    val original = IntArray(maxArea)
    val final = IntArray(maxArea)
    val queue = IntArray(maxArea)
    val ratios = HashMap<Int, Float>()
    var worst = 1f
    for (glyph in glyphs) {
        val rect = glyph.bounds
        val left = floor(rect.left + dx).toInt()
        val top = floor(rect.top + dy).toInt()
        val width = ceil(rect.right + dx).toInt() - left
        val height = ceil(rect.bottom + dy).toInt() - top
        val size = width * height
        mask.getPixels(original, 0, width, left, top, width, height)
        core.getPixels(final, 0, width, left, top, width, height)
        val base = substrate(glyph)
        ratios.clear()
        var area = 0
        var retained = 0
        var readable = 0
        for (i in 0 until size) {
            if (original[i] ushr 24 < 224) continue
            area++
            val pixel = final[i]
            if (pixel ushr 24 >= 224) retained++
            if (ratios.getOrPut(pixel) { computeContrastRatio(Color(pixel), base) } >= 3f) readable++
        }
        if (area < 4) return 0f
        if (readable < .95f * area) return -1f
        worst = min(worst, retained.toFloat() / area)

        // 四连通空白中不触边的区域为字腔。将其后面的装饰恢复成真实底色。
        val underlay = IntArray(size)
        decoration.getPixels(underlay, 0, width, left, top, width, height)
        var changed = false
        for (start in 0 until size) {
            if (original[start] ushr 24 >= 128) continue
            var tail = 0
            fun visit(i: Int) {
                if (original[i] ushr 24 >= 128) return
                original[i] = -1
                queue[tail++] = i
            }
            visit(start)
            var head = 0
            var edge = false
            var open = 0
            while (head < tail) {
                val i = queue[head++]
                if (final[i] ushr 24 < 128) open++
                if (i % width > 0) visit(i - 1) else edge = true
                if (i % width < width - 1) visit(i + 1) else edge = true
                if (i >= width) visit(i - width) else edge = true
                if (i + width < size) visit(i + width) else edge = true
            }
            if (edge || tail < 4) continue
            if (open < .60f * tail) return 0f
            changed = true
            for (i in 0 until tail) underlay[queue[i]] = base.toArgb()
        }
        if (changed) decoration.setPixels(underlay, 0, width, left, top, width, height)
    }
    return worst
}
