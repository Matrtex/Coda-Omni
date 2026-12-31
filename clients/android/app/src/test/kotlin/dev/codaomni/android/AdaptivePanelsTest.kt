// 验证低高度播放舞台、登录和确认弹窗、搜索键盘与评论输入。
package dev.codaomni.android

import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.material3.OutlinedTextFieldDefaults
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.test.*
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.IntRect
import androidx.compose.ui.unit.dp
import dev.codaomni.android.playback.CommentState
import dev.codaomni.android.storage.AndroidLocalStore
import dev.codaomni.android.ui.components.*
import dev.codaomni.android.ui.nowplaying.NowPlayingCommentsPanel
import dev.codaomni.android.ui.nowplaying.NowPlayingScreen
import dev.codaomni.android.ui.screens.DiscoverScreen
import dev.codaomni.android.ui.screens.HomeScreen
import dev.codaomni.android.ui.screens.SearchScreen
import dev.codaomni.shared.*
import org.junit.Assert.*
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [34], qualifiers = "w1080dp-h1440dp-mdpi")
class AdaptivePanelsTest {
    @get:Rule val rule = adaptiveComposeRule()
    private val longText = "测试🎧LongName".repeat(30)

    @Test
    fun menuStaysInOnePaneAndScrollsOnShortFoldAtDoubleFont() {
        var hinges by mutableStateOf(listOf(IntRect(300, 0, 340, 520)))
        val safe = WindowInsets(top = 44, bottom = 20)
        rule.setContent {
            CompositionLocalProvider(LocalDensity provides Density(1f, 2f)) {
                Box(Modifier.size(640.dp, 520.dp)) {
                    WindowContent(hinges, safe) {
                        HomeMenuHost(LiquidGlassSpec.Light, null, HomeMenu(), {}, safeInsets = safe) {
                            open, _ -> TextButton(onClick = open) { Text("打开") }
                        }
                    }
                }
            }
        }
        rule.onNodeWithText("打开").performClick()
        val close = rule.onNodeWithContentDescription("关闭菜单")
        val first = close.assertIsDisplayed().fetchSemanticsNode().boundsInRoot
        assertTrue(first.toString(), first.top >= 44 && first.right <= 300 && first.width >= 48 && first.height >= 48)
        val last = rule.onNodeWithText("设置与关于")
        last.performScrollTo().assertIsDisplayed()
        rule.runOnIdle { hinges = listOf(IntRect(0, 222, 640, 254)) }
        val pane = last.performScrollTo().assertIsDisplayed().fetchSemanticsNode().boundsInRoot
        assertTrue(pane.toString(), pane.top >= 254 && pane.bottom <= 500 && pane.height >= 48)
        close.performScrollTo().assertIsDisplayed().performClick()
        rule.onNodeWithText("打开").assertIsDisplayed()
    }

    @Test
    fun scrollToConfirmInHalfOpenDialog() {
        var confirmed = false
        rule.setContent {
            CompositionLocalProvider(LocalDensity provides Density(1f, 2f)) {
                WindowContent(listOf(IntRect(0, 320, 1080, 360), IntRect(0, 720, 1080, 740), IntRect(0, 1080, 1080, 1100))) {
                    PaneAlertDialog({}, { Text("第三方社区扩展确认") }, { Text(longText) }, {
                        TextButton(onClick = { confirmed = true }) { Text("同意并下载") }
                    })
                }
            }
        }
        val button = rule.onNodeWithText("同意并下载").performScrollTo().assertIsDisplayed()
        val bounds = button.fetchSemanticsNode().boundsInRoot
        assertTrue(bounds.toString(), bounds.top >= 360 && bounds.bottom <= 720)
        button.performClick()
        assertTrue(confirmed)
    }

    @Test
    fun narrowLoginAndCommentsRetainEditableArea() {
        var sent = ""
        var showComments by mutableStateOf(false)
        rule.setContent {
            CompositionLocalProvider(LocalDensity provides Density(1f, 2f), LocalMotion provides false) {
                if (showComments) {
                    Column(Modifier.size(280.dp, 128.dp)) {
                        NowPlayingCommentsPanel(longText, songKey = "local", comments = CommentState(total = 999999, canPostComment = true),
                            onMore = {}, onSwitchSort = {}, onPostComment = { sent = it }, onClose = {})
                    }
                } else {
                    Box(Modifier.size(232.dp, 480.dp)) {
                        SmsLoginTabContent("13800000000", {}, "", {}, 0, false, LiquidGlassSpec.Dark,
                            OutlinedTextFieldDefaults.colors(), { showComments = true }, {})
                    }
                }
            }
        }
        val fields = rule.onAllNodes(hasSetTextAction()).fetchSemanticsNodes()
        assertEquals(2, fields.size)
        assertTrue(fields.all { it.boundsInRoot.width >= 200f })
        rule.onNodeWithText("获取验证码").assertIsDisplayed().assertIsEnabled().performClick()
        rule.runOnIdle { assertTrue(showComments) }
        rule.onNode(hasSetTextAction()).performTextInput(longText)
        rule.onNodeWithContentDescription("发送评论").assertIsDisplayed().performClick()
        assertEquals(longText, sent)
    }

    @Test
    fun searchFiltersClearTheDockAndHideBelowKeyboardThreshold() {
        var height by mutableStateOf(268)
        var opened = false
        rule.setContent {
            val context = LocalContext.current
            val feed = remember { AppFeedState(AndroidLocalStore(context)).apply { home.unavailable() } }
            val bridge = remember { BridgeApiClient() }
            val session = remember { SearchSession() }
            CompositionLocalProvider(LocalDensity provides Density(1f, 2f), LocalMotion provides false) {
                Box(Modifier.size(480.dp, height.dp)) {
                    WindowContent(emptyList(), WindowInsets(0)) {
                        CompositionLocalProvider(LocalPageDockHeight provides if (height == 268) 61.dp else 0.dp) {
                            SearchScreen(bridge, feed, keyword = longText, onKeywordChange = {}, selectedSourceId = "library",
                                onSelectSourceId = {}, session = session, activeSongKey = null, activePlaylistKey = null,
                                isPlaying = false, isLight = false, onSearch = {}, onShowToast = {}, onClearSearch = {},
                                onPlayList = { _, _, _ -> }, onEnqueueNext = {})
                            if (height == 268) Box(Modifier.fillMaxSize()) {
                                LiquidGlassDock(true, "search", {}, Modifier.align(Alignment.BottomCenter),
                                    safeInsets = WindowInsets(0)) {
                                    TextButton(onClick = { opened = true }) { Text("打开播放台") }
                                }
                            }
                        }
                    }
                }
            }
        }
        val filter = rule.onNodeWithText("你的资料库").assertIsDisplayed().fetchSemanticsNode().boundsInRoot
        val player = rule.onNodeWithText("打开播放台").assertIsDisplayed()
        assertTrue(filter.bottom <= player.fetchSemanticsNode().boundsInRoot.top)
        player.performClick()
        assertTrue(opened)
        rule.runOnIdle { height = 106 }
        rule.onNodeWithText("你的资料库").assertDoesNotExist()
        val input = rule.onNode(hasSetTextAction()).assertIsDisplayed().fetchSemanticsNode().boundsInRoot
        assertTrue(input.toString(), input.height >= 48f)
    }

    @Test
    fun emptyPagesCanScrollToTheirActionsWithLargeText() {
        var page by mutableStateOf(0)
        rule.setContent {
            val context = LocalContext.current
            val feed = remember { AppFeedState(AndroidLocalStore(context)).apply { home.unavailable() } }
            val bridge = remember { BridgeApiClient() }
            CompositionLocalProvider(
                LocalDensity provides Density(1f, 2f),
                LocalMotion provides false,
                LocalPageDockHeight provides 64.dp,
            ) {
                Box(Modifier.size(320.dp, 290.dp)) {
                    WindowContent(emptyList()) {
                        when (page) {
                            0 -> HomeScreen(feed, rememberLazyListState(), emptyList(), emptyList(),
                                null, null, false, false, {}, { _, _, _ -> }, {}, {}, { page++ }, {})
                            1 -> DiscoverScreen(bridge, feed, rememberLazyListState(), emptyList(),
                                null, null, false, false, { _, _, _ -> }, {}, { page++ })
                            2 -> ProfileTrackCollectionSubpage("本地音乐", "暂无音乐", longText,
                                emptyList(), null, false, false, LiquidGlassSpec.Dark, {}, {}, {}, { page++ })
                        }
                    }
                }
            }
        }
        rule.onNodeWithText("导入本地").assertDoesNotExist()
        for (label in listOf("本地音乐", "前往平台中心", "选择本机音频文件")) {
            if (page < 2) {
                val vertical = SemanticsMatcher.keyIsDefined(androidx.compose.ui.semantics.SemanticsProperties.VerticalScrollAxisRange)
                rule.onNode(hasScrollToIndexAction() and vertical).performScrollToNode(hasText(label))
            }
            rule.onNodeWithText(label).performScrollTo().assertIsDisplayed().performClick()
        }
        rule.runOnIdle { assertEquals(3, page) }
    }

    @Test
    fun queueActionsRemainSeparateOnNarrowWindows() {
        val song = SongModel(id = "row", title = longText, artistText = longText, durationMs = 360000)
        var removed = -1
        rule.setContent {
            CompositionLocalProvider(LocalDensity provides Density(1f, 2f), LocalMotion provides false) {
                Box(Modifier.size(320.dp, 360.dp)) {
                    WindowContent(emptyList()) {
                        PlayQueueSheet(true, listOf(song), 0, false, "列表循环", false, {}, {}, {}, {},
                            onRemoveIndex = { removed = it }, onGoHome = {})
                    }
                }
            }
        }
        val drag = rule.onNodeWithContentDescription("拖动排序", useUnmergedTree = true).assertIsDisplayed().fetchSemanticsNode().boundsInRoot
        val remove = rule.onNodeWithContentDescription("从队列移除").assertIsDisplayed()
        val bounds = remove.fetchSemanticsNode().boundsInRoot
        assertTrue("$drag $bounds", drag.width >= 48f && drag.right <= bounds.left && bounds.width >= 40f)
        remove.performClick()
        assertEquals(0, removed)
    }

    @Test
    fun playbackAndLyricsFollowTheUsablePane() {
        val song = SongModel(id = "demo", title = longText, artistText = longText)
        val lyrics = List(25) { LyricLineModel(it * 1000L, (it + 1) * 1000L, "第 ${it + 1} 行") }
        var width by mutableStateOf(320)
        var height by mutableStateOf(360)
        var folds by mutableStateOf(emptyList<IntRect>())
        var playing by mutableStateOf(false)
        rule.setContent {
            CompositionLocalProvider(LocalDensity provides Density(1f, 1.6f), LocalMotion provides false) {
                Box(Modifier.size(width.dp, height.dp)) {
                    WindowContent(folds, WindowInsets(0)) {
                        NowPlayingScreen(
                            song, null, FluidColors.seeded("test"), playing, false, LyricStatus.READY,
                            2000, 25000, "", longText, lyrics = lyrics, cursor = LyricCursorModel(2, 0, 0f),
                            lyricOffsetMs = 0, queue = listOf(song), currentQueueIndex = 0, loopModeLabel = "列表循环",
                            comments = CommentState(), onMoreComments = {}, sleepMinutesLeft = 0,
                            onDismiss = {}, onTogglePlay = { playing = !playing }, onToggleLike = {},
                            onCycleLoopMode = {}, onCycleSleepTimer = {}, onSelectQuality = {},
                            onCommentsVisibilityChanged = {}, onSwitchCommentSort = {}, onPostComment = {},
                            onAdjustLyricOffset = {}, onSelectQueueIndex = {}, onMoveQueueIndex = { _, _ -> },
                            onRemoveQueueIndex = {}, onClearQueue = {}, onPrev = {}, onNext = {}, onSeek = {},
                        )
                    }
                }
            }
        }
        rule.onNodeWithContentDescription("播放").performClick()
        rule.runOnIdle { assertTrue(playing) }
        rule.onNodeWithContentDescription("更多").performClick()
        rule.onNodeWithText("歌词").performScrollTo().performClick()
        // 纯歌词态隐藏全部底部播控菜单，右上角仅保留三点菜单并可连续分裂至三级环形黏球菜单
        rule.onNodeWithContentDescription("上一首").assertDoesNotExist()
        for ((w, h) in listOf(320 to 360, 890 to 626, 466 to 678, 640 to 240, 800 to 660, 320 to 480)) {
            rule.runOnIdle {
                width = w
                height = h
                folds = if (w == 800) listOf(IntRect(380, 0, 420, h)) else emptyList()
            }
            if (w == 890 || w == 640) {
                val play = rule.onNodeWithContentDescription("暂停").assertIsDisplayed().fetchSemanticsNode().boundsInRoot
                val heading = rule.onNodeWithText("歌词").assertIsDisplayed().fetchSemanticsNode().boundsInRoot
                assertTrue("$play $heading", play.right < heading.left && play.bottom <= h)
                rule.onNodeWithContentDescription("打开待播队列").performClick()
                val close = rule.onNodeWithContentDescription("收起队列").assertIsDisplayed()
                assertTrue(close.fetchSemanticsNode().boundsInRoot.left > play.right)
                rule.onNodeWithContentDescription("暂停").assertIsDisplayed()
                close.performClick()
                continue
            }
            val trigger = rule.onNodeWithContentDescription("歌词更多菜单").assertIsDisplayed().fetchSemanticsNode().boundsInRoot
            assertTrue("$w x $h $trigger", trigger.right <= if (w == 800) 380f else w.toFloat())
        }
        rule.onNodeWithContentDescription("歌词更多菜单").performClick()
        rule.onNodeWithContentDescription("下一首").assertIsDisplayed()
        rule.onNodeWithContentDescription("歌词").assertIsDisplayed().performClick()
        rule.onNodeWithContentDescription("+0.5s").assertIsDisplayed()
    }
}
