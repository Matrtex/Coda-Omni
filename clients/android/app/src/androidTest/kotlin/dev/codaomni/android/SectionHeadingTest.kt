// 深浅主题下检查设置与统计分区的标题起点，并确保功能数字仍可读。
package dev.codaomni.android

import android.graphics.Bitmap
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.asAndroidBitmap
import androidx.compose.ui.test.*
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.unit.dp
import androidx.test.platform.app.InstrumentationRegistry
import dev.codaomni.android.playback.PlayedAudioCache
import dev.codaomni.android.ui.components.CodaTheme
import dev.codaomni.android.ui.components.IndexHeading
import dev.codaomni.android.ui.components.LiquidGlassSpec
import dev.codaomni.android.ui.screens.MediaSettings
import org.junit.Rule
import org.junit.Test

class SectionHeadingTest {
    @get:Rule val rule = createComposeRule()

    @Test fun light() = sections(true)
    @Test fun dark() = sections(false)

    private fun sections(light: Boolean) {
        val context = InstrumentationRegistry.getInstrumentation().targetContext
        PlayedAudioCache.initialize(context)
        rule.setContent {
            CodaTheme(light) {
                val spec = LiquidGlassSpec.of(light)
                Column(
                    Modifier.fillMaxSize().background(spec.pageCanvas)
                        .verticalScroll(rememberScrollState()).padding(16.dp),
                    verticalArrangement = Arrangement.spacedBy(16.dp),
                ) {
                    MediaSettings(spec)
                    IndexHeading("已安装", spec, "4 SOURCES")
                    IndexHeading("最近听过", spec, "10 TRACKS")
                }
            }
        }
        listOf("外观与播放", "音频缓存", "已安装", "最近听过").forEach {
            rule.onNodeWithText(it).assertLeftPositionInRootIsEqualTo(28.dp)
        }
        listOf("01", "02", "03").forEach { rule.onNodeWithText(it).assertDoesNotExist() }
        listOf("4 SOURCES", "10 TRACKS").forEach { rule.onNodeWithText(it).assertExists() }
        if (InstrumentationRegistry.getArguments().getString("capture") == "true") {
            context.cacheDir.resolve("section-$light.png").outputStream().use {
                rule.onRoot().captureToImage().asAndroidBitmap().compress(Bitmap.CompressFormat.PNG, 100, it)
            }
        }
    }
}
