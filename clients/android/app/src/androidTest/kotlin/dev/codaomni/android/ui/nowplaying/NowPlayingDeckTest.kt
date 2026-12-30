// 在大字号窄屏下验证菜单可达、手势松开只提交一次和取消不提交。
package dev.codaomni.android.ui.nowplaying

import android.graphics.Bitmap
import androidx.compose.foundation.background
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.asAndroidBitmap
import androidx.compose.ui.test.assertIsSelected
import androidx.compose.ui.test.captureToImage
import androidx.compose.ui.test.onRoot
import androidx.test.platform.app.InstrumentationRegistry
import dev.codaomni.android.ui.components.FluidColors
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.width
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.test.swipeRight
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.dp
import dev.codaomni.shared.LyricParser
import dev.codaomni.shared.LyricStatus
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import dev.codaomni.android.ui.components.CodaTheme
import org.junit.Rule
import org.junit.Test

class NowPlayingDeckTest {
    @get:Rule val rule = createComposeRule()

    @Test
    fun deckUsesMonochromeIconsAndRetainsSelectionAndActions() {
        var light by mutableStateOf(false)
        var selected by mutableStateOf(false)
        var clicks = 0
        val action = { clicks += 1 }
        rule.setContent {
            CodaTheme(isLight = light) {
                val colors = FluidColors.seeded("fixture").copy(
                    luminance = if (light) 1f else 0.1f, quaternary = if (light) Color.White else Color.Black,
                )
                val palette = deriveNowPlayingPalette(colors)
                assertEquals(if (light) Color.Black else Color.White, palette.deckInk)
                Box(Modifier.width(300.dp).background(if (light) Color(0xffe4edf0) else Color(0xff1d3042))) {
                    NowPlayingDeck(
                        0.25f, 30000, 90000, "样本音质", light, false, action, {}, {}, {}, action, action, action, action,
                        palette, { selected = !selected }, selected, action, action, "23",
                    )
                }
            }
        }
        for (bright in listOf(false, true)) {
            rule.runOnIdle { light = bright; selected = !bright }
            val quality = rule.onNodeWithContentDescription("音质切换")
            quality.performClick()
            if (bright) quality.assertIsSelected()
            rule.onNodeWithText("样本音质").performClick()
            for (label in listOf("上一首", if (bright) "暂停" else "播放", "下一首", "评论", "播放队列", "更多")) {
                rule.onNodeWithContentDescription(label).assertIsDisplayed().performClick()
            }
            if (InstrumentationRegistry.getArguments().getString("capture") == "true") {
                val dir = InstrumentationRegistry.getInstrumentation().targetContext.cacheDir
                dir.resolve("deck-$bright.png").outputStream().use {
                    rule.onRoot().captureToImage().asAndroidBitmap().compress(Bitmap.CompressFormat.PNG, 95, it)
                }
            }
        }
        rule.runOnIdle { assertEquals(14, clicks) }
    }

    @Test
    fun toolsAreReachableAndShowActualValues() {
        var selected = false
        rule.setContent {
            var opened by remember { mutableStateOf(false) }
            CompositionLocalProvider(LocalDensity provides Density(LocalDensity.current.density, 1.6f)) {
                Box(Modifier.width(272.dp)) {
                    NowPlayingDeck(0.1f, 1000, 9000, "原声", false, true, null, {}, {}, {}, {}, {}, {}, { opened = true })
                }
                Box {
                    PlaybackToolsOverlay(
                        opened, false, "随机播放", 12, "原声", false, "10万+", 8, {}, {}, {}, {},
                        { selected = true; opened = false }, {}, { opened = false },
                    )
                }
            }
        }
        rule.onNodeWithText("评论").assertDoesNotExist()
        for (name in listOf("上一首", "播放", "下一首", "更多")) {
            rule.onNodeWithContentDescription(name).assertIsDisplayed()
        }
        rule.onNodeWithContentDescription("更多").performClick()
        for (name in listOf("随机播放", "12 分钟", "播放音质", "歌词", "10万+", "播放队列")) {
            rule.onNodeWithText(name).performScrollTo().assertIsDisplayed()
        }
        rule.onNodeWithText("评论").performScrollTo().performClick()
        rule.runOnIdle { assertTrue(selected) }
    }

    @Test
    fun commitOnceAndCancelWithoutSeeking() {
        var moves = 0
        var commits = 0
        var cancels = 0
        rule.setContent {
            FluidThinScrubber(0f, onScrubStartOrMove = { moves++ }, onScrubEnd = { commits++ }, onCancel = { cancels++ })
        }
        val bar = rule.onNodeWithContentDescription("播放进度")
        bar.performTouchInput { swipeRight() }
        bar.performTouchInput { down(center); cancel() }
        rule.runOnIdle {
            assertTrue(moves > 1)
            assertEquals(1, commits)
            assertEquals(1, cancels)
        }
    }

    @Test
    fun parsesAndRendersTimedXmlWithTranslationOnDevice() {
        val xml = """<tt><p begin="1s" ttm:agent="v2"><span begin="1s">甲</span> <span begin="2s">B&amp;C😀</span><span ttm:role="x-translation">译</span></p></tt>"""
        val lyrics = LyricParser.parseTtml(xml)
        assertEquals("甲 B&C😀", lyrics.single().text)
        rule.setContent {
            NowPlayingLyricsPanel(
                lyrics, LyricStatus.READY, LyricParser.findCursor(lyrics, 1200L), false, 0L, 1200L,
                onAdjustLyricOffset = {}, onSeek = {},
            )
        }
        rule.onNodeWithText("甲 B&C😀").assertIsDisplayed()
        rule.onNodeWithText("译").assertIsDisplayed()
        rule.onNodeWithContentDescription("切换歌词翻译").performClick()
        rule.onNodeWithText("译").assertDoesNotExist()
    }
}
