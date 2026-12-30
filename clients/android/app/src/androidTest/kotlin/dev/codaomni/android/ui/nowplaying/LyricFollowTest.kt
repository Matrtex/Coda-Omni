// 在可控帧时钟下检查变高行中心、快速换句、反向接管、取消及暂停浏览。
package dev.codaomni.android.ui.nowplaying

import android.graphics.Bitmap
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.asAndroidBitmap
import androidx.compose.ui.test.*
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.test.platform.app.InstrumentationRegistry
import dev.codaomni.android.ui.components.CodaTheme
import dev.codaomni.android.ui.components.LocalMotion
import dev.codaomni.shared.LyricLineModel
import dev.codaomni.shared.LyricParser
import dev.codaomni.shared.LyricStatus
import org.junit.Assert.*
import org.junit.Rule
import org.junit.Test

class LyricFollowTest {
    @get:Rule val rule = createComposeRule()

    @Test
    fun followsVariableRowsAndReturnsToLatestLine() {
        val lines = List(22) { i ->
            LyricLineModel(i * 1000L, i * 1000L + 1000, if (i == 4) "折行样本 四号观测点正在记录不同高度的云层" else "观测记录  $i")
        }
        val viewport = LyricViewport()
        var position by mutableLongStateOf(3000L)
        var playing by mutableStateOf(true)
        var sought = -1L
        rule.mainClock.autoAdvance = false
        rule.setContent {
            CodaTheme(isLight = false) {
                CompositionLocalProvider(LocalMotion provides true, LocalLyricViewport provides viewport) {
                    Box(Modifier.fillMaxSize().background(Color(0xff253347))) {
                        NowPlayingLyricsPanel(
                            lines, LyricStatus.READY, LyricParser.findCursor(lines, position), playing,
                            0, position, {}, { sought = it; position = it }, showInlineTools = false,
                        )
                    }
                }
            }
        }
        val root = rule.onRoot()
        fun advance(ms: Long) {
            rule.mainClock.advanceTimeBy(ms)
            rule.waitForIdle()
        }
        fun centered(index: Int) {
            val row = rule.onNodeWithText(lines[index].text).fetchSemanticsNode().boundsInRoot
            val bounds = root.fetchSemanticsNode().boundsInRoot
            assertEquals(bounds.top + bounds.height * 0.42f, row.center.y, 3f)
        }
        advance(64)
        centered(3)
        val state = checkNotNull(viewport.motion)
        position = 4000
        val capture = InstrumentationRegistry.getArguments().getString("capture") == "true"
        val dir = InstrumentationRegistry.getInstrumentation().targetContext.cacheDir
        val trace = StringBuilder()
        repeat(62) { frame ->
            advance(16)
            trace.appendLine("$frame," + state.offset)
            if (capture && frame <= 30) {
                dir.resolve("follow-$frame.png").outputStream().use {
                    root.captureToImage().asAndroidBitmap().compress(Bitmap.CompressFormat.PNG, 95, it)
                }
            }
        }
        if (capture) dir.resolve("follow.csv").writeText(trace.toString())
        centered(4)
        position = 9000
        advance(160)
        assertTrue(state.offset > 4 * LYRIC_STEP)
        position = 2000
        advance(96)
        root.performTouchInput { down(center); moveTo(topCenter); cancel() }
        advance(96)
        assertTrue(state.manual && !state.dragging)
        playing = false
        advance(3200)
        assertTrue(state.manual)
        position = 6000
        playing = true
        advance(1400)
        centered(6)
        root.performTouchInput { swipeUp(durationMillis = 450) }
        advance(64)
        assertTrue(state.manual)
        advance(2300)
        assertTrue(state.manual)
        advance(1600)
        centered(6)
        rule.onNodeWithText(lines[7].text).performClick()
        advance(96)
        assertEquals(7000L, sought)
        centered(7)
    }
}
