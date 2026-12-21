// Android 原生客户端主 Activity 外壳：深浅唯一液态玻璃规范、真实用户头像顶栏、全局队列抽屉、悬浮播放岛与居中轻提示。

package dev.codaomni.android

import android.Manifest
import android.app.Activity
import android.os.Build
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.compose.setContent
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.CubicBezierEasing
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutVertically
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Surface
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.unit.dp
import androidx.core.view.WindowCompat
import dev.codaomni.android.playback.OemMediaCompat
import dev.codaomni.android.playback.rememberPlaybackCoordinator
import dev.codaomni.android.ui.components.ArtworkCache
import dev.codaomni.android.ui.components.CenterLiquidToast
import dev.codaomni.android.ui.components.CodaIconKind
import dev.codaomni.android.ui.components.FloatingMiniPlayer
import dev.codaomni.android.ui.components.LiquidDockItem
import dev.codaomni.android.ui.components.LiquidGlassFloatingDock
import dev.codaomni.android.ui.components.LiquidGlassSpec
import dev.codaomni.android.ui.components.MainHeaderBar
import dev.codaomni.android.ui.components.PlayQueueSheet
import dev.codaomni.android.ui.components.ThemeWaveRippleOverlay
import dev.codaomni.android.ui.nowplaying.NowPlayingScreen
import dev.codaomni.android.ui.screens.HomeScreen
import dev.codaomni.android.ui.screens.LibraryScreen
import dev.codaomni.android.ui.screens.PlatformsScreen
import dev.codaomni.android.ui.screens.SearchScreen
import dev.codaomni.android.ui.screens.SettingsScreen
import dev.codaomni.shared.BridgeApiClient
import dev.codaomni.shared.LyricParser
import dev.codaomni.shared.PlatformAccountModel
import dev.codaomni.shared.PluginSummaryModel
import dev.codaomni.shared.SongModel
import dev.codaomni.shared.fetchAuthSummary
import kotlinx.coroutines.launch

class MainActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        setContent {
            Surface(modifier = Modifier.fillMaxSize(), color = LiquidGlassSpec.Dark.pageCanvas) {
                CodaOmniAndroidApp()
            }
        }
    }
}

@Composable
private fun CodaOmniAndroidApp() {
    val context = LocalContext.current
    val view = LocalView.current
    val scope = rememberCoroutineScope()
    val bridge = remember { BridgeApiClient() }
    val playback = rememberPlaybackCoordinator(context, bridge)

    var activeTab by remember { mutableStateOf("home") }
    var nowPlayingOpen by remember { mutableStateOf(false) }
    var queueSheetOpen by remember { mutableStateOf(false) }
    var isDarkTheme by remember { mutableStateOf(true) }
    var themeWaveTriggerId by remember { mutableIntStateOf(0) }
    var themeBtnCenter by remember { mutableStateOf(Offset.Unspecified) }
    var bridgeOnline by remember { mutableStateOf(false) }
    var bridgeUrlInput by remember { mutableStateOf(bridge.baseUrl) }
    var syncStatus by remember { mutableStateOf("") }
    var searchKeyword by remember { mutableStateOf("") }
    var authPlatforms by remember { mutableStateOf<List<PlatformAccountModel>>(emptyList()) }
    var headerAvatarBmp by remember { mutableStateOf<ImageBitmap?>(null) }

    val localTracks = remember { mutableStateListOf<SongModel>() }
    val recommendTracks = remember { mutableStateListOf<SongModel>() }
    val likedTracks = remember { mutableStateListOf<SongModel>() }
    val searchResults = remember { mutableStateListOf<SongModel>() }
    val plugins = remember { mutableStateListOf<PluginSummaryModel>() }

    val isLight = !isDarkTheme
    val spec = LiquidGlassSpec.of(isLight)
    val loggedInAccount = remember(authPlatforms) { authPlatforms.firstOrNull { it.loggedIn } }

    // 同步系统状态栏与导航栏背景及明暗图标（正在播放页全屏暗场时自动切换亮色状态栏图标）
    SideEffect {
        val act = context as? Activity ?: return@SideEffect
        val useLightBars = isLight && !nowPlayingOpen
        val barColor = if (nowPlayingOpen) LiquidGlassSpec.Dark.pageCanvas else spec.pageCanvas
        runCatching {
            @Suppress("DEPRECATION")
            act.window.statusBarColor = barColor.toArgb()
            @Suppress("DEPRECATION")
            act.window.navigationBarColor = barColor.toArgb()
            val ctrl = WindowCompat.getInsetsController(act.window, view)
            ctrl.isAppearanceLightStatusBars = useLightBars
            ctrl.isAppearanceLightNavigationBars = useLightBars
        }
    }

    LaunchedEffect(loggedInAccount?.avatarUrl, loggedInAccount?.sourceId) {
        val url = loggedInAccount?.avatarUrl
        headerAvatarBmp = if (!url.isNullOrBlank()) {
            ArtworkCache.loadBitmapAndPalette(url, "header-avatar-${loggedInAccount.sourceId}").first
        } else {
            null
        }
    }

    suspend fun refreshBridgeData() {
        bridgeOnline = bridge.checkHealth()
        plugins.clear()
        recommendTracks.clear()
        if (bridgeOnline) {
            plugins.addAll(bridge.listPlugins())
            recommendTracks.addAll(bridge.fetchRecommend())
            authPlatforms = bridge.fetchAuthSummary()
        } else {
            authPlatforms = emptyList()
        }
    }

    val notificationPermLauncher = rememberLauncherForActivityResult(
        ActivityResultContracts.RequestPermission(),
    ) { }

    LaunchedEffect(Unit) {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU && !OemMediaCompat.hasNotificationPermission(context)) {
            notificationPermLauncher.launch(Manifest.permission.POST_NOTIFICATIONS)
        }
        refreshBridgeData()
    }

    val audioPicker = rememberLauncherForActivityResult(ActivityResultContracts.OpenMultipleDocuments()) { uris ->
        uris.forEachIndexed { idx, uri ->
            val name = uri.lastPathSegment?.substringAfterLast('/') ?: "本地音轨 ${idx + 1}"
            localTracks.add(
                0,
                SongModel(
                    id = "android-${System.currentTimeMillis()}-$idx",
                    sourceId = "local",
                    title = name.substringBeforeLast('.'),
                    artistText = "本机音频",
                    localUri = uri.toString(),
                ),
            )
        }
        if (uris.isNotEmpty()) {
            playback.showToast("已导入 ${uris.size} 首本机音频")
        }
    }

    val navTabs = remember {
        listOf(
            LiquidDockItem("home", "主页", CodaIconKind.Home),
            LiquidDockItem("library", "音乐库", CodaIconKind.Library),
            LiquidDockItem("plugins", "平台", CodaIconKind.Platforms),
        )
    }

    Box(modifier = Modifier.fillMaxSize().background(spec.pageCanvas)) {
        Box(
            modifier = Modifier
                .fillMaxSize()
                .padding(start = 20.dp, end = 20.dp, top = 70.dp, bottom = 148.dp),
        ) {
            when (activeTab) {
                "search" -> SearchScreen(
                    bridge = bridge,
                    bridgeOnline = bridgeOnline,
                    keyword = searchKeyword,
                    onKeywordChange = { searchKeyword = it },
                    results = searchResults,
                    activeSongKey = playback.currentSong?.songKey,
                    isPlaying = playback.isPlaying,
                    isLight = isLight,
                    onSearch = {
                        scope.launch {
                            searchResults.clear()
                            val kw = searchKeyword.trim()
                            if (kw.isNotEmpty()) {
                                searchResults.addAll(
                                    localTracks.filter {
                                        it.title.contains(kw, ignoreCase = true) ||
                                            it.artistText.contains(kw, ignoreCase = true)
                                    },
                                )
                                if (bridgeOnline) searchResults.addAll(bridge.aggregateSearchSongs(kw))
                            }
                        }
                    },
                    onPlayIndex = { idx -> playback.playSongList(searchResults, idx) },
                    onEnqueueNext = { song -> playback.enqueueNext(song) },
                )

                "library" -> LibraryScreen(
                    records = playback.records,
                    likedTracks = likedTracks,
                    activeSongKey = playback.currentSong?.songKey,
                    isPlaying = playback.isPlaying,
                    isLight = isLight,
                    onPlayLikedIndex = { idx -> playback.playSongList(likedTracks, idx) },
                    onEnqueueNext = { song -> playback.enqueueNext(song) },
                )

                "plugins" -> PlatformsScreen(
                    bridge = bridge,
                    bridgeUrlInput = bridgeUrlInput,
                    onBridgeUrlChange = { bridgeUrlInput = it },
                    onConnectBridge = {
                        bridge.baseUrl = bridgeUrlInput
                        scope.launch { refreshBridgeData() }
                    },
                    plugins = plugins,
                    likedCount = likedTracks.size,
                    syncStatus = syncStatus,
                    isLight = isLight,
                    onStatusMessage = { msg ->
                        syncStatus = msg
                        playback.showToast(msg)
                    },
                    onAuthChanged = { scope.launch { authPlatforms = bridge.fetchAuthSummary() } },
                    onImportLikedSongs = { incoming ->
                        val existing = likedTracks.map { it.songKey }.toSet()
                        likedTracks.addAll(0, incoming.filter { it.songKey !in existing })
                    },
                    onRefreshAll = { scope.launch { refreshBridgeData() } },
                    onPushSync = {
                        scope.launch {
                            val msg = if (bridge.pushSyncSnapshot(likedTracks)) {
                                "已推送 ${likedTracks.size} 首喜爱曲目"
                            } else {
                                "推送失败"
                            }
                            syncStatus = msg
                            playback.showToast(msg)
                        }
                    },
                    onPullSync = {
                        scope.launch {
                            val pulled = bridge.pullSyncLikedSongs()
                            val existing = likedTracks.map { it.songKey }.toSet()
                            val added = pulled.filter { it.songKey !in existing }
                            likedTracks.addAll(0, added)
                            val msg = "已从云端合并 ${added.size} 首喜爱曲目"
                            syncStatus = msg
                            playback.showToast(msg)
                        }
                    },
                    onInstallPluginUrl = { url -> scope.launch { if (bridge.installPluginFromUrl(url)) refreshBridgeData() } },
                    onInstallLxScript = { code ->
                        scope.launch {
                            if (bridge.installLxScript(code)) {
                                syncStatus = "已安装洛雪自定义音源"
                                playback.showToast("已安装洛雪自定义音源")
                            }
                        }
                    },
                    onTogglePluginMode = { p ->
                        val nextMode = if (p.mode == "enabled") "match-only" else "enabled"
                        scope.launch { if (bridge.setPluginMode(p.id, nextMode)) refreshBridgeData() }
                    },
                )

                "settings" -> SettingsScreen(
                    bridgeBaseUrl = bridge.baseUrl,
                    isLight = isLight,
                    onRefreshBridge = { scope.launch { refreshBridgeData() } },
                )

                else -> HomeScreen(
                    bridge = bridge,
                    bridgeOnline = bridgeOnline,
                    authPlatforms = authPlatforms,
                    localTracks = localTracks,
                    recommendTracks = recommendTracks,
                    activeSongKey = playback.currentSong?.songKey,
                    activePlaylistKey = playback.activePlaylistKey,
                    isPlaying = playback.isPlaying,
                    isLight = isLight,
                    onPlayTracks = { list, idx, plKey -> playback.playSongList(list, idx, playlistKey = plKey) },
                    onTogglePlayPause = { playback.togglePlayPause() },
                    onEnqueueNext = { song -> playback.enqueueNext(song) },
                    onAddToQueue = { song -> playback.addToQueue(song) },
                    onShowToast = { msg -> playback.showToast(msg) },
                    onOpenPlatforms = { activeTab = "plugins" },
                    onImportLocalAudio = { audioPicker.launch(arrayOf("audio/*")) },
                )
            }
        }

        MainHeaderBar(
            activeTab = activeTab,
            isDarkTheme = isDarkTheme,
            isLight = isLight,
            bridgeOnline = bridgeOnline,
            loggedInAccount = loggedInAccount,
            headerAvatarBmp = headerAvatarBmp,
            onOpenPlatforms = { activeTab = "plugins" },
            onToggleSettings = { activeTab = if (activeTab == "settings") "home" else "settings" },
            onThemeButtonPositioned = { themeBtnCenter = it },
            onToggleTheme = {
                isDarkTheme = !isDarkTheme
                themeWaveTriggerId += 1
            },
            onImportLocalAudio = { audioPicker.launch(arrayOf("audio/*")) },
            onRefreshBridge = {
                scope.launch {
                    refreshBridgeData()
                    playback.showToast(if (bridgeOnline) "已刷新平台与推荐数据" else "当前处于离线本地模式")
                }
            },
            modifier = Modifier.align(Alignment.TopCenter),
        )

        Column(
            modifier = Modifier
                .align(Alignment.BottomCenter)
                .fillMaxWidth()
                .padding(horizontal = 14.dp, vertical = 12.dp),
            verticalArrangement = Arrangement.spacedBy(10.dp),
        ) {
            FloatingMiniPlayer(
                song = playback.currentSong,
                artwork = playback.currentArtwork,
                isPlaying = playback.isPlaying,
                isLight = isLight,
                onOpenNowPlaying = {
                    if (playback.currentSong != null) {
                        nowPlayingOpen = true
                    } else {
                        playback.showToast("当前暂无正在播放的曲目，请先选择歌曲")
                    }
                },
                onTogglePlay = { playback.togglePlayPause() },
                onNext = { playback.playNext(manual = true) },
                onOpenQueue = { queueSheetOpen = true },
            )

            LiquidGlassFloatingDock(
                items = navTabs,
                activeTab = activeTab,
                onSelectTab = { activeTab = it },
                isLight = isLight,
            )
        }

        PlayQueueSheet(
            visible = queueSheetOpen,
            queue = playback.allQueueTracks,
            currentQueueIndex = playback.currentQueueIndex,
            isPlaying = playback.isPlaying,
            loopModeLabel = playback.loopModeLabel(),
            isLight = isLight,
            onDismiss = { queueSheetOpen = false },
            onCycleLoopMode = { playback.cycleLoopMode() },
            onClearQueue = { playback.clearQueue() },
            onSelectIndex = { idx -> playback.selectQueueIndex(idx) },
            onRemoveIndex = { idx -> playback.removeFromQueue(idx) },
            onGoHome = { activeTab = "home" },
        )

        AnimatedVisibility(
            visible = nowPlayingOpen && playback.currentSong != null,
            enter = slideInVertically(
                animationSpec = spring(dampingRatio = 0.78f, stiffness = 360f),
                initialOffsetY = { it / 4 },
            ) + fadeIn(tween(240)),
            exit = slideOutVertically(
                animationSpec = tween(250, easing = CubicBezierEasing(0.4f, 0f, 1f, 1f)),
                targetOffsetY = { it / 4 },
            ) + fadeOut(tween(200)),
        ) {
            playback.currentSong?.let { song ->
                val cursor = LyricParser.findCursor(playback.lyrics, playback.positionMs, playback.lyricOffsetMs)
                NowPlayingScreen(
                    song = song,
                    artwork = playback.currentArtwork,
                    fluidColors = playback.fluidColors,
                    isPlaying = playback.isPlaying,
                    isLiked = likedTracks.any { it.songKey == song.songKey },
                    loopMode = playback.loopMode,
                    positionMs = playback.positionMs,
                    durationMs = playback.durationMs,
                    preferredQuality = playback.preferredQuality,
                    qualityLabel = playback.qualityLabel,
                    lyrics = playback.lyrics,
                    cursor = cursor,
                    lyricOffsetMs = playback.lyricOffsetMs,
                    queue = playback.allQueueTracks,
                    currentQueueIndex = playback.currentQueueIndex,
                    comments = playback.comments,
                    commentTotalCount = playback.commentTotalCount,
                    commentSort = playback.commentSort,
                    commentsLoading = playback.commentsLoading,
                    sleepMinutesLeft = playback.sleepMinutesLeft,
                    onDismiss = { nowPlayingOpen = false },
                    onTogglePlay = { playback.togglePlayPause() },
                    onToggleLike = {
                        val idx = likedTracks.indexOfFirst { it.songKey == song.songKey }
                        if (idx >= 0) {
                            likedTracks.removeAt(idx)
                            playback.showToast("已取消喜欢")
                        } else {
                            likedTracks.add(0, song)
                            playback.showToast("已加入我喜欢的音乐")
                        }
                    },
                    onCycleLoopMode = { playback.cycleLoopMode() },
                    onCycleSleepTimer = { playback.cycleSleepTimer() },
                    onSelectQuality = { qualityId -> playback.switchQuality(qualityId) },
                    onSwitchCommentSort = { sort -> playback.switchCommentSort(sort) },
                    onSubmitCommentNote = { note -> playback.submitLocalCommentNote(note) },
                    onAdjustLyricOffset = { playback.adjustLyricOffset(it) },
                    onSelectQueueIndex = { playback.selectQueueIndex(it) },
                    onRemoveQueueIndex = { playback.removeFromQueue(it) },
                    onPrev = { playback.playPrevious() },
                    onNext = { playback.playNext(manual = true) },
                    onSeek = { playback.seekTo(it) },
                )
            }
        }

        CenterLiquidToast(
            message = playback.toastMessage,
            toastId = playback.toastId,
            isLight = if (nowPlayingOpen) false else isLight,
            modifier = Modifier.align(Alignment.Center),
        )

        ThemeWaveRippleOverlay(
            triggerId = themeWaveTriggerId,
            origin = themeBtnCenter,
            toLight = !isDarkTheme,
        )
    }
}
