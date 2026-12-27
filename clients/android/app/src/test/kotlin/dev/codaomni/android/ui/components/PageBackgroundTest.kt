// 验证银盐纹理的确定性、亮度范围、颜色中性和拼接边界。
package dev.codaomni.android.ui.components

import androidx.compose.ui.graphics.toArgb
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import kotlin.math.abs

class PageBackgroundTest {
    @Test
    fun grainIsStaticNeutralAndSeamlessInBothThemes() {
        for (spec in listOf(LiquidGlassSpec.Dark, LiquidGlassSpec.Light)) {
            val pixels = spec.pagePixels()
            assertArrayEquals(pixels, spec.pagePixels())
            val base = spec.pageCanvas.toArgb()
            val levels = pixels.map { pixel ->
                val delta = (pixel and 255) - (base and 255)
                assertTrue(abs(delta) <= 5)
                assertEquals(base + delta * 0x010101, pixel)
                delta
            }
            assertEquals(0.0, levels.average(), 0.05)
            assertTrue(levels.map { it * it }.average() in 1.0..5.0)

            // 跨图块的亮度变化应和块内相邻像素一致。
            val step = levels.zipWithNext { a, b -> abs(a - b) }.average()
            val indices = 0 until GRAIN_SIZE
            val horizontal = indices.map { it * GRAIN_SIZE }.map { abs(levels[it] - levels[it + GRAIN_SIZE - 1]) }
            val vertical = indices.map { abs(levels[it] - levels[levels.size - GRAIN_SIZE + it]) }
            assertEquals(step, horizontal.average(), 0.35)
            assertEquals(step, vertical.average(), 0.35)
        }
    }
}
