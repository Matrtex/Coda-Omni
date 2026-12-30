// 使用本地绘制的深浅封面，复测全屏播放器、专辑四键的按下、取消和滚动。
package dev.codaomni.android

import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Paint
import android.net.Uri
import androidx.compose.runtime.*
import androidx.compose.ui.graphics.asAndroidBitmap
import androidx.compose.ui.test.*
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.test.platform.app.InstrumentationRegistry
import dev.codaomni.android.playback.CommentState
import dev.codaomni.android.ui.components.ArtworkCache
import dev.codaomni.android.ui.components.LocalMotion
import dev.codaomni.android.ui.nowplaying.NowPlayingScreen
import dev.codaomni.android.ui.screens.AlbumDetailScreen
import dev.codaomni.shared.*
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test

class GlassPlaybackTest {
    @get:Rule val rule = createComposeRule()
    private val dir = InstrumentationRegistry.getInstrumentation().targetContext.cacheDir
    private val capture = InstrumentationRegistry.getArguments().getString("capture") == "true"

    private fun frame(name: String) {
        if (!capture) return
        rule.waitForIdle()
        dir.resolve("stage-$name.png").outputStream().use {
            rule.onRoot().captureToImage().asAndroidBitmap().compress(Bitmap.CompressFormat.PNG, 100, it)
        }
    }

    private fun cover(light: Boolean): String {
        val image = Bitmap.createBitmap(500, 500, Bitmap.Config.ARGB_8888)
        val paint = Paint(Paint.ANTI_ALIAS_FLAG)
        Canvas(image).apply {
            drawColor(if (light) 0xffffefdc.toInt() else 0xff1d2536.toInt())
            paint.color = if (light) 0xffedae83.toInt() else 0xffc64f35.toInt()
            drawCircle(300f, 186f, 128f, paint)
            paint.color = if (light) 0xffbbe7df.toInt() else 0xff346064.toInt()
            drawCircle(85f, 570f, 322f, paint)
            paint.color = if (light) 0xff629eae.toInt() else 0xff173842.toInt()
            drawCircle(420f, 590f, 285f, paint)
            paint.color = if (light) 0xff1a4157.toInt() else 0xffffe6bc.toInt()
            paint.textSize = 30f
            drawText("FIELD STUDY", 32f, 62f, paint)
            for (i in 0..6) drawRect(32f, 413f + i * 7, 230f - i * 11, 415f + i * 7, paint)
        }
        val file = dir.resolve("field-$light.png")
        file.outputStream().use { image.compress(Bitmap.CompressFormat.PNG, 100, it) }
        return Uri.fromFile(file).toString()
    }

    @Test fun darkPlayer() = stage(false, false)
    @Test fun lightPlayer() = stage(true, false)
    @Test fun darkAlbum() = stage(false, true)
    @Test fun lightAlbum() = stage(true, true)

    private fun stage(light: Boolean, album: Boolean) {
        val name = (if (album) "album" else "player") + if (light) "-light" else "-dark"
        val url = cover(light)
        val (art, palette) = runBlocking { ArtworkCache.loadBitmapAndPalette(url, name, size = 512) }
        val songs = List(10) { SongModel("id-$it", "sample", "记录点 " + (it + 1), "山谷研究所", "山野札记", 194000, url) }
        var taps = 0
        var playing by mutableStateOf(!light)
        rule.mainClock.autoAdvance = false
        rule.setContent {
            CompositionLocalProvider(LocalMotion provides true) {
                WindowContent(emptyList()) {
                    if (album) {
                        AlbumDetailScreen(
                            "山野札记", "山谷研究所", url,
                            AlbumDetailModel("study", "sample", "山野札记", "山谷研究所", coverUrl = url,
                                publishDate = "2026-12-01", tracks = songs),
                            false, null, false, light, { taps++ }, {}, { _, _, _ -> }, { _, _ -> },
                            { taps++ }, {}, 10, null, {},
                        )
                    } else {
                        NowPlayingScreen(
                            songs.first(), art, palette, playing, false, LyricStatus.READY, 72000, 194000, "", "无损",
                            lyrics = emptyList(), cursor = LyricCursorModel(-1, -1, 0f), lyricOffsetMs = 0,
                            queue = songs, currentQueueIndex = 0, loopModeLabel = "顺序", comments = CommentState(total = 23),
                            onMoreComments = {}, sleepMinutesLeft = 0, onDismiss = {},
                            onTogglePlay = { playing = !playing; taps++ }, onToggleLike = {},
                            onCycleLoopMode = {}, onCycleSleepTimer = {}, onSelectQuality = {},
                            onCommentsVisibilityChanged = {}, onSwitchCommentSort = {}, onPostComment = {},
                            onAdjustLyricOffset = {}, onSelectQueueIndex = {}, onMoveQueueIndex = { _, _ -> },
                            onRemoveQueueIndex = {}, onClearQueue = {}, onPrev = {}, onNext = {}, onSeek = {},
                        )
                    }
                }
            }
        }
        rule.mainClock.advanceTimeBy(800)
        rule.waitForIdle()
        frame(name)
        val button = rule.onNodeWithContentDescription(if (album) "加入播放队列" else if (playing) "暂停" else "播放")
        button.assertIsDisplayed().performTouchInput { down(center) }
        repeat(10) {
            rule.mainClock.advanceTimeBy(16)
            if (!light) frame("$name-$it")
        }
        button.performTouchInput { cancel() }
        repeat(10) {
            rule.mainClock.advanceTimeBy(16)
            if (!light) frame("$name-" + (it + 10))
        }
        assertEquals(0, taps)
        button.performTouchInput { click(); click() }
        rule.mainClock.advanceTimeBy(420)
        assertEquals(2, taps)
        if (album) {
            rule.onRoot().performTouchInput { swipeUp() }
            rule.mainClock.advanceTimeBy(1000)
            frame("$name-scroll")
            rule.onRoot().performTouchInput { swipeDown() }
            rule.mainClock.advanceTimeBy(1200)
            rule.onNodeWithContentDescription("返回").assertIsDisplayed()
            frame("$name-return")
        }
    }
}
