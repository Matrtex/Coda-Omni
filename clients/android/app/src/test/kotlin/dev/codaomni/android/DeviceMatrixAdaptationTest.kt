// 多设备形态全适配回归测试：覆盖 360dp / 412dp / 680dp / 840dp / 1024dp 竖横屏断点与核心页面防溢出断言。
package dev.codaomni.android

import android.graphics.Bitmap
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.test.*
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.dp
import dev.codaomni.android.playback.CommentState
import dev.codaomni.android.playback.PlayedAudioCache
import dev.codaomni.android.storage.AndroidLocalStore
import dev.codaomni.android.ui.components.*
import dev.codaomni.android.ui.nowplaying.NowPlayingScreen
import dev.codaomni.android.ui.screens.*
import dev.codaomni.shared.*
import org.junit.Assert.*
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class DeviceBreakpointSpecTest {
    @Test
    fun fiveWidthTiersAndAdaptiveRulesMatchAllFormFactors() {
        val compact = WindowPane(360.dp, 780.dp, WindowInsets(0))
        assertEquals(WindowWidthTier.COMPACT_SMALL, compact.widthTier)
        assertTrue(compact.isCompactSmall && !compact.useRail && !compact.landscapePlayer && !compact.splitDetail)
        assertEquals(2, compact.playlistColumns)
        assertEquals(360.dp, compact.dockMaxWidth)

        val standard = WindowPane(412.dp, 915.dp, WindowInsets(0))
        assertEquals(WindowWidthTier.STANDARD, standard.widthTier)
        assertTrue(!standard.isCompactSmall && !standard.useRail && !standard.landscapePlayer && !standard.splitDetail)
        assertEquals(2, standard.playlistColumns)
        assertEquals(412.dp, standard.dockMaxWidth)

        val foldMedium = WindowPane(680.dp, 840.dp, WindowInsets(0))
        assertEquals(WindowWidthTier.FOLD_MEDIUM, foldMedium.widthTier)
        assertTrue(foldMedium.isExpandedWidth && !foldMedium.useRail && !foldMedium.splitDetail)
        assertEquals(3, foldMedium.playlistColumns)
        assertEquals(520.dp, foldMedium.dockMaxWidth)
        assertEquals(680.dp, foldMedium.readableWidth)

        val foldWide = WindowPane(768.dp, 1024.dp, WindowInsets(0))
        assertEquals(WindowWidthTier.FOLD_WIDE, foldWide.widthTier)
        assertTrue(foldWide.isExpandedWidth && !foldWide.useRail)
        assertEquals(4, foldWide.playlistColumns)
        assertEquals(520.dp, foldWide.dockMaxWidth)
        assertEquals(680.dp, foldWide.readableWidth)

        val tabletPortrait = WindowPane(840.dp, 1280.dp, WindowInsets(0))
        assertEquals(WindowWidthTier.LARGE_TABLET, tabletPortrait.widthTier)
        assertTrue(tabletPortrait.isLargeTablet && tabletPortrait.useRail && tabletPortrait.landscapePlayer && tabletPortrait.splitDetail)
        assertEquals(80.dp, tabletPortrait.railSpace)
        assertEquals(760.dp, tabletPortrait.pageWidth)
        assertEquals(680.dp, tabletPortrait.readableWidth)
        assertEquals(4, tabletPortrait.playlistColumns)

        val tabletLargePortrait = WindowPane(1024.dp, 1366.dp, WindowInsets(0))
        assertTrue(tabletLargePortrait.useRail && tabletLargePortrait.landscapePlayer && tabletLargePortrait.splitDetail)
        assertEquals(944.dp, tabletLargePortrait.pageWidth)
        assertEquals(5, tabletLargePortrait.playlistColumns)

        val tabletLandscape = WindowPane(1024.dp, 768.dp, WindowInsets(0))
        assertTrue(tabletLandscape.landscape && tabletLandscape.useRail && tabletLandscape.landscapePlayer && tabletLandscape.splitDetail)
        assertEquals(6, tabletLandscape.playlistColumns)
    }
}

@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [34], qualifiers = "w1440dp-h1440dp-mdpi")
class DeviceMatrixAdaptationTest {
    @get:Rule val rule = adaptiveComposeRule()

    private val sampleSongs = listOf(
        SongModel("s1", "src-a", "夜航星（完整版）", "不才", durationMs = 248_000L),
        SongModel("s2", "src-a", "海阔天空", "Beyond", durationMs = 326_000L),
        SongModel("s3", "src-b", "晴天", "周杰伦", durationMs = 269_000L),
        SongModel("s4", "local", "本地无损采样", "Local Artist", durationMs = 195_000L),
    )

    private val samplePlatforms = listOf(
        PlatformAccountModel(
            sourceId = "src-a", name = "云音乐测试源", shortName = "云音乐",
            enabled = true, supported = true, loggedIn = true,
            supportsQr = false, supportsSms = false, supportsCookie = false,
            nickname = "听友甲", hasLibrary = true,
        ),
        PlatformAccountModel(
            sourceId = "src-b", name = "蓝调音乐源", shortName = "蓝调",
            enabled = true, supported = true, loggedIn = false,
            supportsQr = false, supportsSms = false, supportsCookie = false,
            hasLibrary = false,
        ),
    )

    private val samplePlaylists = listOf(
        PlaylistItemModel("p1", "src-a", "云音乐", name = "深夜循环歌单", trackCount = 24, groupName = "创建的歌单", isSubscribed = false),
        PlaylistItemModel("p2", "src-a", "云音乐", name = "周末公路摇滚", trackCount = 18, groupName = "收藏的歌单", isSubscribed = true),
        PlaylistItemModel("p3", "src-a", "云音乐", name = "清晨咖啡爵士", trackCount = 31, groupName = "创建的歌单", isSubscribed = false),
        PlaylistItemModel("p4", "src-a", "云音乐", name = "工作专注纯音乐", trackCount = 42, groupName = "收藏的歌单", isSubscribed = true),
    )

    private val sampleAlbums = listOf(
        AlbumItemModel("a1", "src-a", "Midnight Echoes", "Luna Ensemble", publishDate = "2026-03-01", trackCount = 10),
        AlbumItemModel("a2", "src-a", "Velvet Horizon", "The Neon Quartet", publishDate = "2025-11-12", trackCount = 8),
        AlbumItemModel("a3", "src-b", "City Rain", "Aoi Tanaka", publishDate = "2025-07-19", trackCount = 12),
    )

    private fun solidArtwork(argb: Int = Color(0xFF28486B).toArgb()) =
        Bitmap.createBitmap(64, 64, Bitmap.Config.ARGB_8888).apply { eraseColor(argb) }.asImageBitmap()

    private fun dockTab(label: String) = rule.onNode(
        hasText(label) and SemanticsMatcher.expectValue(SemanticsProperties.Role, Role.Tab),
    )

    @Composable
    private fun SampleNowPlaying(art: ImageBitmap, lyrics: List<LyricLineModel>) {
        NowPlayingScreen(
            sampleSongs.first(), art, FluidColors.seeded("matrix"), true, false, LyricStatus.READY,
            4000L, 240_000L, "flac", "无损 FLAC", lyrics = lyrics, cursor = LyricCursorModel(1, 0, 0f),
            lyricOffsetMs = 0L, queue = sampleSongs, currentQueueIndex = 0, loopModeLabel = "列表循环",
            comments = CommentState(total = 128), onMoreComments = {}, sleepMinutesLeft = 0,
            onDismiss = {}, onTogglePlay = {}, onToggleLike = {}, onCycleLoopMode = {},
            onCycleSleepTimer = {}, onSelectQuality = {}, onCommentsVisibilityChanged = {},
            onSwitchCommentSort = {}, onPostComment = {}, onAdjustLyricOffset = {},
            onSelectQueueIndex = {}, onMoveQueueIndex = { _, _ -> }, onRemoveQueueIndex = {},
            onClearQueue = {}, onPrev = {}, onNext = {}, onSeek = {},
        )
    }

    @Composable
    private fun SampleLocalPlaylist(playlist: LocalPlaylist, isLight: Boolean) {
        LocalPlaylistDetailScreen(
            playlist, null, false, isLight, false,
            {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, { _, _ -> }, {}, {},
        )
    }

    @Test
    fun compact360dpPhoneCoversAllKeyScreensWithoutOverflowOrOverlap() {
        PlayedAudioCache.initialize(RuntimeEnvironment.getApplication())
        var stage by mutableStateOf("home_bside")
        val art = solidArtwork()
        val lyrics = List(12) { LyricLineModel(it * 2000L, (it + 1) * 2000L, "第 ${it + 1} 句测试歌词") }
        val localPlaylist = LocalPlaylist("深夜自建歌单", sampleSongs, id = "lp-360")
        var keyword by mutableStateOf("晴天")

        rule.setContent {
            val ctx = LocalContext.current
            val feed = remember {
                AppFeedState(AndroidLocalStore(ctx)).apply {
                    kotlinx.coroutines.runBlocking {
                        val ticket = library.beginSync()
                        library.sync(ticket, samplePlatforms) { AccountLibrary(samplePlaylists, sampleSongs) }
                        library.finish(ticket)
                    }
                }
            }
            val bridge = remember { BridgeApiClient() }
            val session = remember { SearchSession() }
            val spec = LiquidGlassSpec.Light

            CompositionLocalProvider(LocalDensity provides Density(1f, 1f), LocalMotion provides false, LocalGlassSpec provides spec) {
                Box(Modifier.size(360.dp, 780.dp).testTag("viewport")) {
                    WindowContent(emptyList(), WindowInsets(0)) {
                        when (stage) {
                            "home_bside" -> HomeMenuHost(spec, null, HomeMenu(signedIn = 1, quality = "无损"), {}, motion = false) { open, _ ->
                                val turn = LocalTurn.current!!
                                SideEffect { turn.candidate = "album" }
                                Column(Modifier.fillMaxSize().padding(horizontal = 20.dp)) {
                                    HomeMenuButton(spec, open)
                                    RecordSleeve(art, 268.dp, spec, turn)
                                }
                            }
                            "dock" -> Box(Modifier.fillMaxSize()) {
                                LiquidGlassDock(true, "home", {}, Modifier.align(Alignment.BottomCenter), spec, WindowInsets(0)) {
                                    FloatingMiniPlayer(sampleSongs.first(), art, true, expanded = true,
                                        onOpenNowPlaying = {}, onTogglePlay = {}, onNext = {}, onOpenQueue = {}, isLight = true)
                                }
                            }
                            "search" -> SearchScreen(
                                bridge, feed, samplePlatforms, sampleSongs, keyword, { keyword = it }, "aggregate", {},
                                session, null, null, false, true, {}, {}, { keyword = "" }, { _, _, _ -> }, {},
                            )
                            "profile" -> Box(Modifier.fillMaxSize().padding(horizontal = 18.dp)) {
                                PlatformsScreen(feed, samplePlatforms, rememberLazyListState(), {}, sampleSongs, sampleSongs,
                                    null, false, samplePlatforms.first(), art, true, {})
                            }
                            "settings" -> Box(Modifier.fillMaxSize().padding(horizontal = 16.dp)) {
                                SettingsScreen(bridge, isLight = true, onRefreshBridge = {}, onBack = {})
                            }
                            "local_playlist" -> SampleLocalPlaylist(localPlaylist, isLight = true)
                            "album" -> AlbumDetailScreen(
                                "Midnight Echoes", "Luna Ensemble", null,
                                AlbumDetailModel("a1", "src-a", "Midnight Echoes", "Luna Ensemble", "ar1", null, "2026-03-01", "Coda", "简介", sampleSongs),
                                false, null, false, true, {}, {}, { _, _, _ -> }, { _, _ -> }, {}, {}, sampleSongs.size, null, {},
                            )
                            "artist" -> ArtistDetailScreen(
                                "Luna Ensemble",
                                ArtistDetailModel("ar1", "src-a", "Luna Ensemble", briefDesc = "独立器乐组合", musicSize = 20, albumSize = 3, hotSongs = sampleSongs, albums = sampleAlbums),
                                false, null, false, true, {}, {}, {}, { _, _ -> }, {}, {}, {}, null, {}, {},
                                remember { ArtistTitleEntry() }, true, true, emptyList(), "",
                            )
                            "player" -> SampleNowPlaying(art, lyrics)
                        }
                    }
                }
            }
        }

        // 1. 360dp 唱片室 B 面五槽翻面无标题、无截断、无行重叠
        rule.onNodeWithContentDescription("打开目录").performClick()
        rule.waitForIdle()
        rule.onNodeWithText("INDEX").assertDoesNotExist()
        rule.onNodeWithText("目录").assertDoesNotExist()
        val slots = listOf("音乐平台与插件", "外观模式", "音质与缓存", "听歌报告", "设置与关于").map { label ->
            val node = rule.onNodeWithText(label)
            val bounds = node.fetchSemanticsNode().boundsInRoot
            assertTrue("B 面槽位 [$label] bounds=$bounds", bounds.width > 0f && bounds.height > 0f)
            node.assertIsDisplayed()
            bounds
        }
        assertTrue("B 面五槽应严格留在 360dp 视口内", slots.all { it.left >= 0f && it.right <= 360f })
        assertTrue("B 面五槽不应垂直挤压重叠", slots.zipWithNext().all { (a, b) -> a.bottom <= b.top + 1f })

        // 2. 360dp 底部悬浮播放胶囊 + 导航栏无挤压重叠
        rule.runOnIdle { stage = "dock" }
        val navTabs = listOf("主页", "新发现", "我的", "搜索").map { dockTab(it).assertIsDisplayed().fetchSemanticsNode().boundsInRoot }
        assertTrue(navTabs.all { it.left >= 0f && it.right <= 360f && it.bottom <= 780f })
        assertTrue(navTabs.zipWithNext().all { (a, b) -> a.right <= b.left + 1f })
        val btns = listOf("播放暂停", "下一首", "播放列表", "收起播放胶囊").map {
            rule.onNodeWithContentDescription(it).assertIsDisplayed().fetchSemanticsNode().boundsInRoot
        }
        assertTrue(btns.zipWithNext().all { (a, b) -> a.right <= b.left + 1f } && btns.last().right <= 360f)

        // 3. 360dp 搜索框与源筛选胶囊无裁切重叠
        rule.runOnIdle { stage = "search" }
        val searchBtn = rule.onNodeWithText("搜索").assertIsDisplayed().fetchSemanticsNode().boundsInRoot
        val clearBtn = rule.onNodeWithContentDescription("清空并返回唱片墙").assertIsDisplayed().fetchSemanticsNode().boundsInRoot
        assertTrue(clearBtn.right <= searchBtn.left && searchBtn.right <= 360f)
        rule.onNodeWithText("全部声源").assertIsDisplayed()

        // 4. 360dp 我的页三格快捷卡与分段器无重叠
        rule.runOnIdle { stage = "profile" }
        val quickTiles = listOf("我喜欢的", "最近播放", "本地音乐").map {
            rule.onNodeWithText(it).assertIsDisplayed().fetchSemanticsNode().boundsInRoot
        }
        assertTrue(quickTiles.zipWithNext().all { (a, b) -> a.right <= b.left + 1f })
        assertTrue(quickTiles.all { it.left >= 0f && it.right <= 360f })
        val segs = listOf("全部", "创建的歌单", "收藏的歌单").map {
            rule.onNodeWithText(it).assertIsDisplayed().fetchSemanticsNode().boundsInRoot
        }
        assertTrue(segs.zipWithNext().all { (a, b) -> a.right <= b.left + 1f })
        assertTrue(segs.all { it.left >= 0f && it.right <= 360f })

        // 5. 360dp 设置页开关与分段器不越界
        rule.runOnIdle { stage = "settings" }
        val lightOpt = rule.onNodeWithText("浅色").assertIsDisplayed().fetchSemanticsNode().boundsInRoot
        val darkOpt = rule.onNodeWithText("深色").assertIsDisplayed().fetchSemanticsNode().boundsInRoot
        assertTrue(lightOpt.right <= darkOpt.left + 1f && darkOpt.right <= 360f)
        val cacheSegs = listOf("256 MB", "512 MB", "1 GB", "2 GB").map {
            rule.onNodeWithText(it).assertIsDisplayed().fetchSemanticsNode().boundsInRoot
        }
        assertTrue(cacheSegs.zipWithNext().all { (a, b) -> a.right <= b.left + 1f } && cacheSegs.all { it.left >= 0f && it.right <= 360f })

        // 6. 360dp 自建歌单 / 专辑 / 歌手全屏详情页与播放大屏均正常展示不溢出
        rule.runOnIdle { stage = "local_playlist" }
        assertTrue(rule.onNodeWithContentDescription("播放全部").assertIsDisplayed().fetchSemanticsNode().boundsInRoot.right <= 360f)
        rule.runOnIdle { stage = "album" }
        assertTrue(rule.onNodeWithContentDescription("播放专辑").assertIsDisplayed().fetchSemanticsNode().boundsInRoot.right <= 360f)
        rule.runOnIdle { stage = "artist" }
        assertTrue(rule.onNodeWithContentDescription("播放热门单曲").assertIsDisplayed().fetchSemanticsNode().boundsInRoot.right <= 360f)
        rule.runOnIdle { stage = "player" }
        val controls = listOf("上一首", "暂停", "下一首").map {
            rule.onNodeWithContentDescription(it).assertIsDisplayed().fetchSemanticsNode().boundsInRoot
        }
        assertTrue(controls.zipWithNext().all { (a, b) -> a.right <= b.left + 1f } && controls.last().right <= 360f)
    }

    @Test
    fun fiveBreakpointsPortraitAndLandscapeAdaptRailPlayerDetailSettingsAndColumns() {
        PlayedAudioCache.initialize(RuntimeEnvironment.getApplication())
        // 覆盖 360dp / 412dp / 680dp / 840dp / 1024dp 竖屏与横屏完整矩阵。
        val matrix = listOf(
            360 to 780, 780 to 360,
            412 to 915, 915 to 412,
            680 to 840, 840 to 680,
            840 to 1280, 1280 to 840,
            1024 to 1366, 1024 to 768,
        )
        val keySizes = listOf(360 to 780, 412 to 915, 680 to 840, 840 to 1280, 1024 to 768)
        var size by mutableStateOf(matrix.first())
        var view by mutableStateOf("dock")
        val art = solidArtwork()
        val lyrics = List(8) { LyricLineModel(it * 2000L, (it + 1) * 2000L, "矩阵歌词第 ${it + 1} 行") }
        val localPlaylist = LocalPlaylist("矩阵歌单", sampleSongs, id = "lp-matrix")

        rule.setContent {
            val ctx = LocalContext.current
            val bridge = remember { BridgeApiClient() }
            val feed = remember {
                AppFeedState(AndroidLocalStore(ctx)).apply {
                    kotlinx.coroutines.runBlocking {
                        val ticket = library.beginSync()
                        library.sync(ticket, samplePlatforms) { AccountLibrary(samplePlaylists, sampleSongs) }
                        library.finish(ticket)
                    }
                }
            }
            val spec = LiquidGlassSpec.Dark
            val (w, h) = size
            CompositionLocalProvider(LocalDensity provides Density(1f, 1f), LocalMotion provides false, LocalGlassSpec provides spec) {
                Box(Modifier.size(w.dp, h.dp)) {
                    WindowContent(emptyList(), WindowInsets(0)) {
                        when (view) {
                            "dock" -> Box(Modifier.fillMaxSize()) {
                                LiquidGlassDock(true, "home", {}, Modifier.align(Alignment.BottomCenter), spec, WindowInsets(0)) {
                                    Box(Modifier.fillMaxSize().testTag("mini"))
                                }
                            }
                            "settings" -> SettingsScreen(bridge, isLight = false, onRefreshBridge = {}, onBack = {})
                            "player" -> SampleNowPlaying(art, lyrics)
                            "detail" -> SampleLocalPlaylist(localPlaylist, isLight = false)
                            "profile" -> PlatformsScreen(feed, samplePlatforms, rememberLazyListState(), {}, sampleSongs, sampleSongs,
                                null, false, samplePlatforms.first(), art, false, {})
                            "home" -> HomeShowcase(HomeLayout.G, feed, sampleSongs, sampleSongs, samplePlaylists, samplePlaylists,
                                spec, null, null, false, { _, _ -> }, {}, {}, {})
                        }
                    }
                }
            }
        }

        // 1. 导航栏 / 侧边栏与悬浮播放胶囊宽度断言
        for ((w, h) in matrix) {
            rule.runOnIdle { view = "dock"; size = w to h }
            val tabs = listOf("主页", "新发现", "我的", "搜索").map { dockTab(it).assertIsDisplayed().fetchSemanticsNode().boundsInRoot }
            val mini = rule.onNodeWithTag("mini").assertIsDisplayed().fetchSemanticsNode().boundsInRoot
            val expectRail = (w >= 480 && w > h) || w >= 840
            assertTrue("$w x $h tabs in bounds", tabs.all { it.left >= 0f && it.right <= w && it.top >= 0f && it.bottom <= h })
            assertTrue("$w x $h mini in bounds", mini.left >= 0f && mini.right <= w && mini.bottom <= h)
            if (expectRail) {
                assertTrue("$w x $h vertical rail", tabs.zipWithNext().all { (a, b) -> a.bottom <= b.top + 1f })
                assertTrue("$w x $h rail clears mini", tabs.all { it.right <= mini.left + 1f })
                assertTrue("$w x $h rail mini <= 412dp", mini.width <= 412f + 1f)
            } else {
                assertTrue("$w x $h bottom dock", tabs.zipWithNext().all { (a, b) -> a.right <= b.left + 1f })
                if (w >= 600) {
                    assertTrue("$w x $h foldable dock <= 520dp, got ${mini.width}", mini.width <= 520f + 1f)
                    assertTrue("$w x $h foldable dock centered", mini.left >= (w - 520f) * 0.5f - 2f)
                }
            }
        }

        // 2. 设置页舒适行宽居中断言（大屏平板不拉伸爆版）
        for ((w, h) in keySizes) {
            rule.runOnIdle { view = "settings"; size = w to h }
            val toggle = rule.onNodeWithText("播放页保持常亮").assertIsDisplayed().fetchSemanticsNode().boundsInRoot
            assertTrue("$w x $h settings in bounds", toggle.left >= 0f && toggle.right <= w)
            if (w >= 840) {
                assertTrue("$w x $h settings width <= 680dp, got ${toggle.width}", toggle.width <= 680f + 1f)
                assertTrue("$w x $h settings centered", toggle.left >= (w - 680f) * 0.5f - 24f)
            }
        }

        // 3. 播放大屏双栏与竖屏限宽断言
        for ((w, h) in keySizes) {
            rule.runOnIdle { view = "player"; size = w to h }
            val pause = rule.onNodeWithContentDescription("暂停").assertIsDisplayed().fetchSemanticsNode().boundsInRoot
            assertTrue("$w x $h pause in bounds", pause.left >= 0f && pause.right <= w && pause.bottom <= h)
            if (w >= 840) {
                val lyricsHdr = rule.onNodeWithText("歌词").assertIsDisplayed().fetchSemanticsNode().boundsInRoot
                assertTrue("$w x $h tablet player should be 2-pane", pause.right < lyricsHdr.left)
            }
        }

        // 4. 自建歌单详情页双栏与折叠屏居中限宽断言
        for ((w, h) in keySizes) {
            rule.runOnIdle { view = "detail"; size = w to h }
            val playAll = rule.onNodeWithContentDescription("播放全部").assertIsDisplayed().fetchSemanticsNode().boundsInRoot
            val track = rule.onNodeWithText("夜航星（完整版）").assertIsDisplayed().fetchSemanticsNode().boundsInRoot
            assertTrue("$w x $h detail in bounds", playAll.right <= w && track.right <= w)
            if (w >= 840) assertTrue("$w x $h tablet detail should be 2-pane", playAll.right < track.left)
        }

        // 5. 「我的」页标准机单列 vs 折叠/平板双列断言
        for ((w, h) in listOf(412 to 915, 680 to 840, 840 to 1280, 1024 to 768)) {
            rule.runOnIdle { view = "profile"; size = w to h }
            val account = rule.onNodeWithText("听友甲").assertIsDisplayed().fetchSemanticsNode().boundsInRoot
            val liked = rule.onNodeWithText("我喜欢的").assertIsDisplayed().fetchSemanticsNode().boundsInRoot
            if (w >= 680) assertTrue("$w x $h identity & assets side by side", account.right < liked.left)
            else assertTrue("$w x $h phone identity above assets", account.bottom <= liked.top + 1f)
        }

        // 6. 唱片室宽屏双栏拆分，避免封套拉成巨无霸
        for ((w, h) in keySizes) {
            rule.runOnIdle { view = "home"; size = w to h }
            val mainAlbum = rule.onNodeWithText("夜航星（完整版）").assertIsDisplayed().fetchSemanticsNode().boundsInRoot
            assertTrue("$w x $h vinyl title in bounds", mainAlbum.left >= 0f && mainAlbum.right <= w)
            if (w >= 680) {
                val arrivals = rule.onNodeWithText("为你精选").assertIsDisplayed().fetchSemanticsNode().boundsInRoot
                assertTrue("$w x $h showcase split side by side", mainAlbum.right <= arrivals.left + 20f)
            }
        }
    }
}
