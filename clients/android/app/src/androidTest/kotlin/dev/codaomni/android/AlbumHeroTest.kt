// 以合成色块检验小封面边界、非方图取景、底部渐变和标题位置。
package dev.codaomni.android

import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Paint
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.width
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.asAndroidBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.test.*
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.unit.dp
import androidx.test.platform.app.InstrumentationRegistry
import dev.codaomni.android.ui.screens.*
import org.junit.Assert.*
import dev.codaomni.android.ui.components.CodaTheme
import org.junit.Rule
import org.junit.Test

class AlbumHeroTest {
    @get:Rule val rule = createComposeRule()

    @Test
    fun fitsRealImageAndOnlyDissolvesLastFifteenPercent() {
        var wide by mutableStateOf(false)
        var plays = 0
        val paper = 0xfff1b864.toInt()
        val signal = 0xff116a80.toInt()
        rule.setContent {
            CodaTheme(isLight = wide) {
                val image = remember(wide) {
                    val height = if (wide) 200 else 320
                    val bitmap = Bitmap.createBitmap(320, height, Bitmap.Config.ARGB_8888)
                    Canvas(bitmap).apply {
                        drawColor(paper)
                        val paint = Paint().apply { color = signal }
                        drawRect(0f, 0f, 24f, height.toFloat(), paint)
                        drawRect(296f, 0f, 320f, height.toFloat(), paint)
                        drawCircle(160f, height * 0.4f, 52f, paint)
                    }
                    bitmap.asImageBitmap()
                }
                val tone = rememberDetailTonePalette(null, wide)
                Box(Modifier.width(if (wide) 300.dp else 380.dp).background(tone.canvasTop)) {
                    AlbumHero("日照样本", image, tone, true, false, "测试乐团", {}, "2026 · 10 首曲目",
                        {}, {}, { plays++ }, {})
                }
            }
        }
        for (landscape in listOf(false, true)) {
            rule.runOnIdle { wide = landscape }
            val node = rule.onNodeWithContentDescription("专辑封面")
            val bounds = node.fetchSemanticsNode().boundsInRoot
            val pixels = node.captureToImage().asAndroidBitmap()
            assertEquals(if (wide) 1.6f else 1f, bounds.width / bounds.height, 0.02f)
            assertTrue(bounds.width < rule.onRoot().fetchSemanticsNode().boundsInRoot.width / 2)
            assertTrue(bounds.bottom < rule.onNodeWithText("日照样本").fetchSemanticsNode().boundsInRoot.top)
            assertEquals(signal, pixels.getPixel(4, 4))
            assertEquals(signal, pixels.getPixel(pixels.width - 5, 4))
            assertEquals(paper, pixels.getPixel(pixels.width / 2, (pixels.height * 0.84f).toInt()))
            assertNotEquals(paper, pixels.getPixel(pixels.width / 2, (pixels.height * 0.94f).toInt()))
            rule.onNodeWithContentDescription("播放专辑").performClick()
            if (InstrumentationRegistry.getArguments().getString("capture") == "true") {
                val dir = InstrumentationRegistry.getInstrumentation().targetContext.cacheDir
                dir.resolve("album-$landscape.png").outputStream().use {
                    rule.onRoot().captureToImage().asAndroidBitmap().compress(Bitmap.CompressFormat.PNG, 95, it)
                }
            }
        }
        assertEquals(2, plays)
    }
}
