// 对黑白封面叠加静态回退和实时模糊蒙层，验证正文与次级正文均达到 4.5:1。
package dev.codaomni.android.ui.components

import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.compositeOver
import androidx.compose.ui.graphics.luminance
import org.junit.Assert.assertTrue
import org.junit.Test

class GlassContrastTest {
    private fun assertReadable(ink: Color, ground: Color) {
        val a = ink.compositeOver(ground).luminance()
        val b = ground.luminance()
        val ratio = (maxOf(a, b) + 0.05f) / (minOf(a, b) + 0.05f)
        assertTrue("ink=$ink ground=$ground ratio=$ratio", ratio >= 4.5f)
    }

    @Test
    fun dockAndPlayerRemainReadableOnPageAndGlass() {
        for (spec in listOf(LiquidGlassSpec.Light, LiquidGlassSpec.Dark)) {
            val veil = spec.pageCanvas.copy(alpha = 0.78f)
            val blur = if (spec.isLight) Color(0xC2F6F8FC) else Color(0xD80E1016)
            for (cover in listOf(Color.Black, Color.White)) {
                for (fill in listOf(spec.fallbackFillTop, spec.fallbackFillBottom, veil, blur, spec.pageCanvas)) {
                    val glass = fill.compositeOver(cover)
                    for (ink in listOf(spec.activeAccent, spec.mutedInk, spec.foregroundInk, spec.secondaryInk)) {
                        assertReadable(ink, glass)
                    }
                }
            }
        }
    }

    @Test
    fun lightGlassPreservesTintRangeAndTextContrast() {
        val optics = LiquidGlassOpticalParams
        val spec = LiquidGlassSpec.Light
        val minimum = optics.tintAlpha(true, 0f)
        assertTrue(minimum < optics.tintAlpha(true, 0.68f))
        assertTrue(optics.blurRadiusDp(true) < optics.blurRadiusDp(false))
        val overBlack = Color(0.960f, 0.968f, 0.980f, minimum + 0.18f).compositeOver(Color.Black)
        for (ink in listOf(spec.foregroundInk, spec.secondaryInk, spec.mutedInk)) {
            assertReadable(ink, overBlack)
        }
    }

    @Test
    fun bothThemesRemainReadableOnExtremeCovers() {
        for (spec in listOf(LiquidGlassSpec.Light, LiquidGlassSpec.Dark)) {
            val veil = spec.pageCanvas.copy(alpha = 0.78f)
            for (fill in listOf(spec.fallbackFillTop, spec.fallbackFillBottom, veil)) {
                for (cover in listOf(Color.White, Color.Black)) {
                    val ground = fill.compositeOver(cover)
                    for (ink in listOf(spec.foregroundInk, spec.secondaryInk, spec.mutedInk)) {
                        assertReadable(ink, ground)
                    }
                }
            }
        }
    }
}
