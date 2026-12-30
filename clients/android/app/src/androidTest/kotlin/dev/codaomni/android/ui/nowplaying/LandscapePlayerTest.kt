// 横屏设备以本地测试数据验证歌词与待播队列切换时左栏持续可操作。
package dev.codaomni.android.ui.nowplaying

import android.content.res.Configuration
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.LinearGradient
import android.graphics.Paint
import android.graphics.Shader
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.mutableStateOf
import androidx.compose.ui.graphics.asAndroidBitmap
import androidx.compose.ui.test.assertIsSelected
import androidx.compose.ui.test.assertIsNotSelected
import androidx.compose.ui.test.captureToImage
import androidx.compose.ui.test.onRoot
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.performClick
import androidx.test.platform.app.InstrumentationRegistry
import dev.codaomni.android.WindowContent
import dev.codaomni.android.playback.CommentState
import dev.codaomni.android.ui.components.FluidColors
import dev.codaomni.android.ui.components.LocalMotion
import dev.codaomni.shared.LyricCursorModel
import dev.codaomni.shared.LyricLineModel
import dev.codaomni.shared.LyricStatus
import dev.codaomni.shared.SongModel
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import dev.codaomni.android.ui.components.CodaTheme
import org.junit.Rule
import org.junit.Test

class LandscapePlayerTest {
    @get:Rule val rule = createComposeRule()

    @Test
    fun queueAndLyricsShareRightPane() {
        val device = InstrumentationRegistry.getInstrumentation()
        assumeTrue(device.targetContext.resources.configuration.orientation == Configuration.ORIENTATION_LANDSCAPE)
        val songs = listOf("潮汐观测站", "沿岸灯塔", "风从海面来", "归航", "候鸟").mapIndexed { i, title ->
            SongModel(id = "fixture-$i", title = title, artistText = "Coda Studio", durationMs = 210000L)
        }
        val lines = listOf("潮声沿着堤岸", "一盏灯在远处醒来", "风掠过空旷的站台", "我们等天色慢慢亮开", "再听一遍海").mapIndexed { i, text ->
            LyricLineModel(i * 8000L, (i + 1) * 8000L, text)
        }
        val cover = Bitmap.createBitmap(512, 512, Bitmap.Config.ARGB_8888)
        val paint = Paint(Paint.ANTI_ALIAS_FLAG)
        Canvas(cover).apply {
            paint.shader = LinearGradient(0f, 0f, 55f, 385f, 0xff142e52.toInt(), 0xffff996f.toInt(), Shader.TileMode.CLAMP)
            drawPaint(paint)
            paint.shader = null
            paint.color = 0xffffe4bc.toInt()
            drawCircle(314f, 246f, 83f, paint)
            paint.color = 0xff172e4b.toInt()
            drawRect(0f, 318f, 512f, 512f, paint)
            paint.color = 0xffefae94.toInt()
            for (i in 0..18) drawLine(236f + 3 * i, 321f + 7 * i, 392f - 3 * i, 321f + 7 * i, paint)
        }
        val artwork = cover.asImageBitmap()
        val colors = FluidColors.seeded("sea")
        val liked = mutableStateOf(false)
        rule.setContent {
            CodaTheme(isLight = false) {
                CompositionLocalProvider(LocalMotion provides true) {
                    WindowContent(emptyList()) {
                        NowPlayingScreen(
                            songs.first(), artwork, colors, false, liked.value, LyricStatus.READY, 16000, 210000, "", "原声",
                            lyrics = lines, cursor = LyricCursorModel(2, 0, 0f), lyricOffsetMs = 0, queue = songs,
                            currentQueueIndex = 0, loopModeLabel = "列表循环", comments = CommentState(),
                            onMoreComments = {}, sleepMinutesLeft = 0, onDismiss = {}, onTogglePlay = {}, onToggleLike = { liked.value = !liked.value },
                            onCycleLoopMode = {}, onCycleSleepTimer = {}, onSelectQuality = {}, onCommentsVisibilityChanged = {},
                            onSwitchCommentSort = {}, onPostComment = {}, onAdjustLyricOffset = {}, onSelectQueueIndex = {},
                            onMoveQueueIndex = { _, _ -> }, onRemoveQueueIndex = {}, onClearQueue = {}, onPrev = {}, onNext = {}, onSeek = {},
                        )
                    }
                }
            }
        }
        val play = rule.onNodeWithContentDescription("播放").assertIsDisplayed()
        val queue = rule.onNodeWithContentDescription("打开待播队列").assertIsDisplayed()
        assertTrue(play.fetchSemanticsNode().boundsInRoot.right < queue.fetchSemanticsNode().boundsInRoot.left)
        fun capture(name: String) {
            if (InstrumentationRegistry.getArguments().getString("capture") != "true") return
            rule.mainClock.advanceTimeBy(800)
            rule.waitForIdle()
            device.targetContext.cacheDir.resolve("$name.png").outputStream().use {
                rule.onRoot().captureToImage().asAndroidBitmap().compress(Bitmap.CompressFormat.PNG, 100, it)
            }
        }
        capture("lyrics")
        val heart = rule.onNodeWithContentDescription("喜欢")
        heart.assertIsNotSelected().performClick()
        heart.assertIsSelected()
        capture("liked")
        heart.performClick()
        heart.assertIsNotSelected()
        queue.performClick()
        val close = rule.onNodeWithContentDescription("收起队列").assertIsDisplayed()
        assertTrue(play.assertIsDisplayed().fetchSemanticsNode().boundsInRoot.right < close.fetchSemanticsNode().boundsInRoot.left)
        capture("queue")
        close.performClick()
        queue.assertIsDisplayed()
    }
}
