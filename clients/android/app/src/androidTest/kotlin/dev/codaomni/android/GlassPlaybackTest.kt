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
import dev.codaomni.android.ui.components.CodaTheme
import dev.codaomni.android.ui.components.LiquidGlassSpec
import dev.codaomni.android.ui.components.LocalGlassSpec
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
        // 曲目菜单独立成窗，整屏截取才能同时检查遮罩与底下的专辑页。
        val bitmap = if (name.startsWith("album-long-") || name.startsWith("menu-")) {
            InstrumentationRegistry.getInstrumentation().uiAutomation.takeScreenshot()
        } else rule.onRoot().captureToImage().asAndroidBitmap()
        dir.resolve("stage-$name.png").outputStream().use {
            bitmap.compress(Bitmap.CompressFormat.PNG, 100, it)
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

    @Test fun longAlbum() = stage(true, true, longTitle = true)
    @Test fun menuLight() = stage(true, true, longTitle = true, menu = true)
    @Test fun menuDark() = stage(false, true, longTitle = true, menu = true)
    @Test fun menuLongSong() = stage(false, true, longTitle = true, menu = true, longSong = true)
    @Test fun titleActionsAndRapidTrackReversal() = stage(false, false, true)

    private fun stage(light: Boolean, album: Boolean, actions: Boolean = false, longTitle: Boolean = false,
                      menu: Boolean = false, longSong: Boolean = false) {
        val albumName = if (longTitle) "山野札记与沿河步行观察报告".repeat(4) else "山野札记"
        val name = if (menu) "menu-" + (if (longSong) "long" else if (light) "light" else "dark")
            else if (longTitle) "album-long" else (if (album) "album" else "player") + if (light) "-light" else "-dark"
        val url = cover(light)
        val (art, palette) = runBlocking { ArtworkCache.loadBitmapAndPalette(url, name, size = 512) }
        val alternate = if (actions) runBlocking { ArtworkCache.loadBitmapAndPalette(cover(true), "alt", size = 512) }
            else art to palette
        var other by mutableStateOf(false)
        var liked by mutableStateOf(false)
        val songs = List(10) {
            val title = if (it == 0 && longSong) "延伸到河口的观测点".repeat(8) else "记录点 " + (it + 1)
            SongModel("id-$it", "sample", title, "山谷研究所", "山野札记", 194000, url)
        }
        var taps = 0
        var played = 0
        var exported: SongModel? = null
        lateinit var libraryActions: LibraryActions
        var playing by mutableStateOf(!light)
        rule.mainClock.autoAdvance = false
        rule.setContent {
            CodaTheme(light) {
                CompositionLocalProvider(LocalMotion provides true, LocalGlassSpec provides LiquidGlassSpec.of(light)) {
                    WindowContent(emptyList()) {
                        if (album) {
                            val scope = rememberCoroutineScope()
                            val context = androidx.compose.ui.platform.LocalContext.current
                            val local = remember {
                                LibraryActions(DetailNavigation(), AccountLibraryState(null, emptyList()) {},
                                    PlaylistStore(context, scope) {}) { emptyList() }
                            }
                            SideEffect { libraryActions = local }
                            CompositionLocalProvider(LocalActions provides local) {
                                AlbumDetailScreen(
                                    albumName, "山谷研究所", url,
                                    AlbumDetailModel("study", "sample", albumName, "山谷研究所", coverUrl = url,
                                        publishDate = "2026-12-01", tracks = songs),
                                    false, null, false, light, { taps++ }, {}, { _, _, _ -> }, { _, _ -> played++ },
                                    { taps++ }, {}, 10, null, {},
                                )
                                SongActions(local) { exported = it }
                            }
                        } else {
                            NowPlayingScreen(
                                if (other) songs[1].copy(title = "混色样本与一段需要截断的超长标题".repeat(3)) else songs.first(),
                                if (other) alternate.first else art, if (other) alternate.second else palette,
                                playing, liked, LyricStatus.READY, 72000, 194000, "", "无损",
                                lyrics = emptyList(), cursor = LyricCursorModel(-1, -1, 0f), lyricOffsetMs = 0,
                                queue = songs, currentQueueIndex = 0, loopModeLabel = "顺序", comments = CommentState(total = 23),
                                onMoreComments = {}, sleepMinutesLeft = 0, onDismiss = {},
                                onTogglePlay = { playing = !playing; taps++ }, onToggleLike = { liked = !liked },
                                onCycleLoopMode = {}, onCycleSleepTimer = {}, onSelectQuality = {},
                                onCommentsVisibilityChanged = {}, onSwitchCommentSort = {}, onPostComment = {},
                                onAdjustLyricOffset = {}, onSelectQueueIndex = {}, onMoveQueueIndex = { _, _ -> },
                                onRemoveQueueIndex = {}, onClearQueue = {}, onPrev = { other = false }, onNext = { other = true }, onSeek = {},
                            )
                        }
                    }
                }
            }
        }
        rule.mainClock.advanceTimeBy(800)
        rule.waitForIdle()
        if (menu) {
            val more = rule.onAllNodesWithContentDescription("曲目操作")[0]
            val close = rule.onNodeWithText("关闭")
            val local = rule.onNodeWithText("加入本机收藏")
            fun sequence(event: String, count: Int) {
                repeat(count) {
                    rule.mainClock.advanceTimeBy(32)
                    if (!longSong) frame("$name-$event-$it")
                }
            }
            more.performScrollTo().performTouchInput { down(center); cancel() }
            rule.mainClock.advanceTimeBy(300)
            close.assertDoesNotExist()
            more.performTouchInput { click() }
            sequence("open", 9)
            local.assertIsDisplayed()
            if (capture) InstrumentationRegistry.getInstrumentation().uiAutomation.waitForIdle(240, 3000)
            frame(name)
            close.assertIsDisplayed().performTouchInput { click() }
            sequence("close", 8)
            close.assertDoesNotExist()
            more.performClick()
            sequence("reverse", 2)
            close.performClick()
            sequence("back", 8)
            close.assertDoesNotExist()
            assertEquals(0, played)
            more.performClick()
            rule.mainClock.advanceTimeBy(400)
            local.performClick()
            rule.mainClock.advanceTimeBy(400)
            assertEquals(songs.first().songKey, libraryActions.library.local.single().songKey)
            more.performClick()
            rule.mainClock.advanceTimeBy(400)
            rule.onNodeWithText("取消本机收藏").performClick()
            rule.mainClock.advanceTimeBy(400)
            assertEquals(0, libraryActions.library.local.size)
            more.performClick()
            rule.mainClock.advanceTimeBy(400)
            rule.onNodeWithText("导出单曲 JSON").performClick()
            rule.mainClock.advanceTimeBy(300)
            assertEquals(songs.first(), exported)
            more.performClick()
            rule.mainClock.advanceTimeBy(400)
            rule.onNodeWithText("加入自建歌单").performClick()
            rule.mainClock.advanceTimeBy(300)
            assertEquals(songs.first(), libraryActions.store.adding)
            rule.onNodeWithText(songs.first().title, useUnmergedTree = true).performTouchInput { click() }
            rule.mainClock.advanceTimeBy(300)
            assertEquals(1, played)
            rule.onRoot().performTouchInput { swipeUp() }
            rule.mainClock.advanceTimeBy(1200)
            rule.onNodeWithText(songs.last().title).assertIsDisplayed()
            return
        }
        if (actions) {
            val heart = rule.onNodeWithContentDescription("喜欢")
            val more = rule.onNodeWithContentDescription("更多选项")
            fun frames(event: String, count: Int) {
                repeat(count) {
                    rule.mainClock.advanceTimeBy(32)
                    frame("title-$event-$it")
                }
            }
            heart.performTouchInput { down(center) }
            frames("press", 4)
            heart.performTouchInput { cancel() }
            frames("cancel", 4)
            heart.assertIsNotSelected().performClick()
            frames("liked", 3)
            heart.assertIsSelected()
            rule.onNodeWithContentDescription("下一首").performClick()
            frames("next", 3)
            more.assertIsDisplayed()
            heart.assertIsDisplayed()
            rule.onNodeWithContentDescription("上一首").performClick()
            frames("reverse", 3)
            assertEquals(false, other)
            heart.performClick()
            frames("unliked", 3)
            heart.assertIsNotSelected()
            more.performTouchInput { down(center); cancel() }
            rule.mainClock.advanceTimeBy(300)
            rule.onNodeWithText("顺序").assertDoesNotExist()
            more.performClick()
            frames("menu", 10)
            rule.onNodeWithText("顺序").assertExists()
            rule.onRoot().performTouchInput { click(topLeft + androidx.compose.ui.geometry.Offset(44f, 160f)) }
            frames("close", 10)
            rule.onNodeWithText("顺序").assertDoesNotExist()
            return
        }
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
            rule.onNodeWithContentDescription("专辑介绍").performClick()
            repeat(12) {
                rule.mainClock.advanceTimeBy(32)
                if (!light) frame("$name-expand-$it")
            }
            rule.onNodeWithText("专辑简介").assertExists()
            rule.onNodeWithContentDescription("专辑更多信息").performClick()
            repeat(12) {
                rule.mainClock.advanceTimeBy(32)
                if (!light) frame("$name-fold-$it")
            }
            rule.onAllNodesWithContentDescription("曲目操作")[0].performClick()
            repeat(12) {
                rule.mainClock.advanceTimeBy(32)
                if (longTitle) frame("$name-menu-$it")
            }
            rule.onNodeWithText("加入本机收藏").assertExists()
            rule.onNodeWithText("关闭").performClick()
            repeat(12) {
                rule.mainClock.advanceTimeBy(32)
                if (longTitle) frame("$name-close-$it")
            }
            rule.onNodeWithText("加入本机收藏").assertDoesNotExist()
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
