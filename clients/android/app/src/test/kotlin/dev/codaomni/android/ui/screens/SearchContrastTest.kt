// 验证深浅主题下半透明搜索控件在极亮、极暗封面上都能清楚显示文字。

package dev.codaomni.android.ui.screens

import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.compositeOver
import androidx.compose.ui.graphics.luminance
import dev.codaomni.android.ui.components.LiquidGlassSpec
import org.junit.Assert.assertTrue
import org.junit.Test

class SearchContrastTest {
    @Test
    fun albumCoverRemainsVisibleBehindReadableSearchControls() {
        for (light in listOf(true, false)) {
            val spec = LiquidGlassSpec.of(light).overAlbumWall()
            val colors = listOf(
                spec.inputBg to spec.mutedInk,
                spec.surfaceCardBg to spec.secondaryInk,
                spec.surfaceCardBg to spec.foregroundInk,
            )
            for ((surface, ink) in colors) {
                assertTrue("搜索控件应能透出封面", surface.alpha < 1f)
                for (cover in listOf(Color.White, Color.Black)) {
                    val background = surface.compositeOver(cover)
                    val text = ink.compositeOver(background).luminance()
                    val base = background.luminance()
                    val contrast = (maxOf(text, base) + 0.05f) / (minOf(text, base) + 0.05f)
                    assertTrue("浅色=$light 封面=$cover 文字对比度=$contrast", contrast >= 4.5f)
                }
            }
        }
    }
}
