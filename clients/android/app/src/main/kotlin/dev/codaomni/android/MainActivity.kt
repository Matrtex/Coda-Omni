// Android 原生客户端主 Activity 外壳：全面屏安全区适配、端上 7 平台开箱即用、主题与喜欢持久化、全局队列抽屉与沉浸播放舞台。

package dev.codaomni.android

import android.Manifest
import android.app.Activity
import android.content.Intent
import android.net.Uri
import android.os.Build
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.material3.Surface
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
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
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.layer.drawLayer
import androidx.compose.ui.graphics.rememberGraphicsLayer
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.positionInRoot
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.unit.dp
import androidx.core.view.WindowCompat
import dev.codaomni.android.playback.OemMediaCompat
import dev.codaomni.android.playback.rememberPlaybackCoordinator
import dev.codaomni.android.storage.AndroidLocalStore
import dev.codaomni.android.ui.components.ArtworkCache
import dev.codaomni.android.ui.components.CenterLiquidToast
import dev.codaomni.android.ui.components.CodaIconKind
import dev.codaomni.android.ui.components.FloatingMiniPlayer
import dev.codaomni.android.ui.components.LiquidDockItem
import dev.codaomni.android.ui.components.LiquidGlassBackdropHost
import dev.codaomni.android.ui.components.LiquidGlassFloatingDock
import dev.codaomni.android.ui.components.LiquidGlassSpec
import dev.codaomni.android.ui.components.LocalBackdropScrollNotifier
import dev.codaomni.android.ui.components.LocalImmersiveHeroSetter
import dev.codaomni.android.ui.components.LocalLiquidGlassBackdrop
import dev.codaomni.android.ui.components.LocalScrollPositionRegistry
import dev.codaomni.android.ui.components.MainHeaderBar
import dev.codaomni.android.ui.components.ProfileSubpage
import dev.codaomni.android.ui.components.ThemeWaveTransitionOverlay
import dev.codaomni.android.ui.components.rememberThemeWaveController
import dev.codaomni.android.ui.screens.DiscoverScreen
import dev.codaomni.android.ui.screens.HomeScreen
import dev.codaomni.android.ui.screens.PlatformsScreen
import dev.codaomni.android.ui.screens.SearchScreen
import dev.codaomni.shared.AlbumItemModel
import dev.codaomni.shared.ArtistItemModel
import dev.codaomni.shared.BridgeApiClient
import dev.codaomni.shared.PlatformAccountModel
import dev.codaomni.shared.PluginSummaryModel
import dev.codaomni.shared.SongModel
import dev.codaomni.shared.aggregateSearchBundleStreaming
import dev.codaomni.shared.fetchAuthSummary
import dev.codaomni.shared.fetchBootstrap
import dev.codaomni.shared.fetchSourceLibraryLikedSongs
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

class MainActivity : ComponentActivity() {
    private val pendingExternalAudio = mutableStateOf<Uri?>(null)

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        captureAudioIntent(intent)
        setContent {
            Surface(modifier = Modifier.fillMaxSize(), color = LiquidGlassSpec.Dark.pageCanvas) {
                CodaOmniAndroidApp(
                    externalAudioUri = pendingExternalAudio.value,
                    onConsumeExternalAudio = { pendingExternalAudio.value = null },
                )
            }
        }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        setIntent(intent)
        captureAudioIntent(intent)
    }

    private fun captureAudioIntent(intent: Intent?) {
        if (intent?.action == Intent.ACTION_VIEW && intent.data != null) {
            pendingExternalAudio.value = intent.data
        }
    }
}

@Composable
private fun CodaOmniAndroidApp(
    externalAudioUri: Uri? = null,
    onConsumeExternalAudio: () -> Unit = {},
) {
    val context = LocalContext.current
    val view = LocalView.current
    val scope = rememberCoroutineScope()
    val localStore = remember { AndroidLocalStore(context) }
    val bridge = remember { BridgeApiClient(initialBaseUrl = localStore.loadBridgeUrl(), storage = localStore) }
    val playback = rememberPlaybackCoordinator(context, bridge, localStore)

    var activeTab by remember { mutableStateOf("home") }
    var profileSubpage by remember { mutableStateOf(ProfileSubpage.NONE) }
    var nowPlayingOpen by remember { mutableStateOf(false) }
    var queueSheetOpen by remember { mutableStateOf(false) }
    var miniPlayerExpanded by remember { mutableStateOf(true) }
    var isDarkTheme by remember { mutableStateOf(localStore.loadDarkTheme(true)) }
    val themeWaveController = rememberThemeWaveController()
    val rootCaptureLayer = rememberGraphicsLayer()
    val pageBackdropLayer = rememberGraphicsLayer()
    val backdropHost = remember(pageBackdropLayer) { LiquidGlassBackdropHost(pageBackdropLayer) }
    var themeBtnCenter by remember { mutableStateOf(Offset.Unspecified) }
    var bridgeOnline by remember { mutableStateOf(false) }
    var bridgeUrlInput by remember { mutableStateOf(bridge.baseUrl) }
    var syncStatus by remember { mutableStateOf("") }
    var searchKeyword by remember { mutableStateOf("") }
    var searchSourceId by remember { mutableStateOf("aggregate") }
    var isSearching by remember { mutableStateOf(false) }
    var isStreamingSearch by remember { mutableStateOf(false) }
    var searchJob by remember { mutableStateOf<Job?>(null) }
    var refreshNonce by remember { mutableIntStateOf(0) }
    var authPlatforms by remember { mutableStateOf<List<PlatformAccountModel>>(emptyList()) }
    var headerAvatarBmp by remember { mutableStateOf<ImageBitmap?>(null) }

    val localTracks = remember { mutableStateListOf<SongModel>() }
    val likedTracks = remember { mutableStateListOf<SongModel>().apply { addAll(localStore.loadLikedSongs()) } }
    val searchResults = remember { mutableStateListOf<SongModel>() }
    val searchArtistResults = remember { mutableStateListOf<ArtistItemModel>() }
    val searchAlbumResults = remember { mutableStateListOf<AlbumItemModel>() }
    val plugins = remember { mutableStateListOf<PluginSummaryModel>() }
    val feedState = remember {
        AppFeedState().apply { seedHomeFromDiskSnapshot(localStore.loadHomeSnapshot()) }
    }
    val homeListState = rememberLazyListState()
    val discoverListState = rememberLazyListState()

    val isLight = !isDarkTheme
    val spec = LiquidGlassSpec.of(isLight)
    var immersiveHeroActive by remember { mutableStateOf(false) }
    val loggedInAccount = remember(authPlatforms) { authPlatforms.firstOrNull { it.loggedIn } }

    LaunchedEffect(activeTab) {
        immersiveHeroActive = false
        if (activeTab != "plugins") profileSubpage = ProfileSubpage.NONE
    }

    // 同步状态栏与导航栏明暗图标（正在播放页与通顶歌手大屏时状态栏自动切换亮色图标）
    SideEffect {
        val act = context as? Activity ?: return@SideEffect
        runCatching {
            val ctrl = WindowCompat.getInsetsController(act.window, view)
            ctrl.isAppearanceLightStatusBars = isLight && !nowPlayingOpen && !immersiveHeroActive
            ctrl.isAppearanceLightNavigationBars = isLight && !nowPlayingOpen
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

    suspend fun refreshEngineData(forceRefresh: Boolean = false) {
        val refreshId = ++refreshNonce
        val online = bridge.checkHealth()
        val nextPlugins = if (online) bridge.listPlugins() else emptyList()
        val nextPlatforms = bridge.fetchAuthSummary()
        if (refreshId != refreshNonce) return
        bridgeOnline = online
        plugins.clear()
        plugins.addAll(nextPlugins)
        authPlatforms = nextPlatforms
        val firstLib = nextPlatforms.firstOrNull { it.enabled && it.loggedIn && it.hasLibrary }
        // 原子并发刷新主页推荐与全部已登录平台云端歌单，并持久化首屏快照供下次冷启动秒显
        val homeLikes = feedState.loadHomeAtomically(
            bridge = bridge,
            authPlatforms = nextPlatforms,
            forceRefresh = forceRefresh,
            likedSourceId = firstLib?.sourceId?.takeIf { likedTracks.isEmpty() },
            onSnapshotReady = { localStore.saveHomeSnapshot(it) },
        )
        if (refreshId != refreshNonce) return
        // 后台低优先级预热社区目录并同步最新平台权重，不阻塞首屏交互
        scope.launch {
            if (!feedState.hubCatalogInitialized) {
                val cat = runCatching { bridge.fetchBootstrap() }.getOrNull()
                if (refreshId != refreshNonce) return@launch
                if (cat != null) {
                    feedState.hubCatalog = cat
                    feedState.hubCatalogInitialized = true
                    val synced = bridge.fetchAuthSummary()
                    if (refreshId != refreshNonce) return@launch
                    if (synced.map { it.sourceId to it.order } != authPlatforms.map { it.sourceId to it.order }) {
                        authPlatforms = synced
                    }
                }
            }
            if (likedTracks.isEmpty() && firstLib != null) {
                val cloudLiked = homeLikes ?: runCatching {
                    bridge.fetchSourceLibraryLikedSongs(firstLib.sourceId)
                }.getOrDefault(emptyList())
                if (refreshId == refreshNonce && likedTracks.isEmpty() && cloudLiked.isNotEmpty()) {
                    likedTracks.addAll(cloudLiked)
                    localStore.saveLikedSongs(likedTracks)
                }
            }
        }
    }

    val notificationPermLauncher = rememberLauncherForActivityResult(
        ActivityResultContracts.RequestPermission(),
    ) { }

    LaunchedEffect(Unit) {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU && !OemMediaCompat.hasNotificationPermission(context)) {
            notificationPermLauncher.launch(Manifest.permission.POST_NOTIFICATIONS)
        }
        refreshEngineData()
    }

    LaunchedEffect(externalAudioUri) {
        val uri = externalAudioUri ?: return@LaunchedEffect
        val title = uri.lastPathSegment?.substringAfterLast('/')?.substringBeforeLast('.').orEmpty().ifBlank { "外部音频文件" }
        val song = SongModel(
            id = "ext-${System.currentTimeMillis()}",
            sourceId = "local",
            title = title,
            artistText = "本机音频",
            localUri = uri.toString(),
        )
        localTracks.add(0, song)
        playback.playSongList(listOf(song), 0)
        onConsumeExternalAudio()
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
            LiquidDockItem("discover", "新发现", CodaIconKind.Explore),
            LiquidDockItem("plugins", "我的", CodaIconKind.Platforms),
        )
    }

    BackHandler(enabled = queueSheetOpen || (!nowPlayingOpen && activeTab != "home")) {
        if (queueSheetOpen) {
            queueSheetOpen = false
        } else if (activeTab != "home") {
            activeTab = "home"
        }
    }

    LaunchedEffect(activeTab, isLight, immersiveHeroActive, refreshNonce, authPlatforms.size, feedState.homeBundle.tracks.size) {
        backdropHost.notifyChanged()
    }

    Box(modifier = Modifier.fillMaxSize().background(spec.pageCanvas)) {
        Box(
            modifier = Modifier
                .fillMaxSize()
                .drawWithContent {
                    rootCaptureLayer.record { this@drawWithContent.drawContent() }
                    drawLayer(rootCaptureLayer)
                },
        ) {
            // 全屏通顶通底页面内容层：移除底部 148dp 硬裁切，让所有卡片与曲目自然穿行于悬浮液态玻璃胶囊之下
            Box(
                modifier = Modifier
                    .fillMaxSize()
                    .background(spec.pageCanvas)
                    .onGloballyPositioned { coords ->
                        backdropHost.originInRoot = coords.positionInRoot()
                        backdropHost.sizePx = coords.size
                    }
                    .drawWithContent {
                        pageBackdropLayer.record { this@drawWithContent.drawContent() }
                        drawLayer(pageBackdropLayer)
                    },
            ) {
                CompositionLocalProvider(
                    LocalBackdropScrollNotifier provides { backdropHost.notifyChanged() },
                    LocalImmersiveHeroSetter provides { immersiveHeroActive = it },
                    LocalScrollPositionRegistry provides feedState.scrollRegistry,
                ) {
                    Box(
                        modifier = Modifier
                            .fillMaxSize()
                            .padding(horizontal = if (immersiveHeroActive || activeTab == "search") 0.dp else 18.dp),
                    ) {
            when (activeTab) {
                "discover" -> DiscoverScreen(
                    bridge = bridge,
                    feedState = feedState,
                    listState = discoverListState,
                    authPlatforms = authPlatforms,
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
                )

                "search" -> SearchScreen(
                    bridge = bridge,
                    feedState = feedState,
                    authPlatforms = authPlatforms,
                    localTracks = localTracks,
                    keyword = searchKeyword,
                    onKeywordChange = { searchKeyword = it },
                    selectedSourceId = searchSourceId,
                    onSelectSourceId = { searchSourceId = it },
                    results = searchResults,
                    artistResults = searchArtistResults,
                    albumResults = searchAlbumResults,
                    searching = isSearching,
                    streamingMore = isStreamingSearch,
                    activeSongKey = playback.currentSong?.songKey,
                    activePlaylistKey = playback.activePlaylistKey,
                    isPlaying = playback.isPlaying,
                    isLight = isLight,
                    onSearch = { targetSource ->
                        searchJob?.cancel()
                        val kw = searchKeyword.trim()
                        feedState.scrollRegistry.clearPrefix("search:shelf:")
                        feedState.scrollRegistry.clearPrefix("search:main")
                        searchResults.clear(); searchArtistResults.clear(); searchAlbumResults.clear()
                        if (kw.isEmpty()) {
                            isSearching = false; isStreamingSearch = false
                            return@SearchScreen
                        }
                        val localMatched = localTracks.filter { it.title.contains(kw, true) || it.artistText.contains(kw, true) }
                        if (localMatched.isNotEmpty()) searchResults.addAll(localMatched)
                        isSearching = localMatched.isEmpty(); isStreamingSearch = true
                        fun applySnap(songs: List<SongModel>, artists: List<ArtistItemModel>, albums: List<AlbumItemModel>) {
                            searchResults.clear(); searchResults.addAll(localMatched); searchResults.addAll(songs)
                            searchArtistResults.clear(); searchArtistResults.addAll(artists)
                            searchAlbumResults.clear(); searchAlbumResults.addAll(albums)
                            if (searchResults.isNotEmpty() || searchArtistResults.isNotEmpty() || searchAlbumResults.isNotEmpty()) isSearching = false
                        }
                        searchJob = scope.launch {
                            try {
                                val res = bridge.aggregateSearchBundleStreaming(kw, targetSource) { p ->
                                    withContext(Dispatchers.Main) { applySnap(p.songs, p.artists, p.albums) }
                                }
                                applySnap(res.songs, res.artists, res.albums)
                            } finally {
                                isSearching = false; isStreamingSearch = false
                            }
                        }
                    },
                    onClearSearch = {
                        searchJob?.cancel(); searchKeyword = ""
                        searchResults.clear(); searchArtistResults.clear(); searchAlbumResults.clear()
                        isSearching = false; isStreamingSearch = false
                    },
                    onPlayList = { list, idx, plKey -> playback.playSongList(list, idx, playlistKey = plKey) },
                    onTogglePlayPause = { playback.togglePlayPause() },
                    onEnqueueNext = { song -> playback.enqueueNext(song) },
                    onAddToQueue = { song -> playback.addToQueue(song) },
                    onShowToast = { msg -> playback.showToast(msg) },
                )

                "plugins" -> PlatformsScreen(
                    bridge = bridge,
                    feedState = feedState,
                    initialPlatforms = authPlatforms,
                    activeSubpage = profileSubpage,
                    onChangeSubpage = { profileSubpage = it },
                    bridgeUrlInput = bridgeUrlInput,
                    onBridgeUrlChange = { bridgeUrlInput = it },
                    onConnectBridge = {
                        bridge.baseUrl = bridgeUrlInput; localStore.saveBridgeUrl(bridgeUrlInput)
                        scope.launch {
                            refreshEngineData(forceRefresh = true)
                            playback.showToast(if (bridgeOnline) "已连接自托管 Bridge" else "已切换回端上直连模式")
                        }
                    },
                    plugins = plugins,
                    localTracks = localTracks,
                    likedTracks = likedTracks,
                    recentTracks = remember(playback.records.size) { playback.records.map { it.song }.distinctBy { it.songKey } },
                    activeSongKey = playback.currentSong?.songKey,
                    activePlaylistKey = playback.activePlaylistKey,
                    isPlaying = playback.isPlaying,
                    syncStatus = syncStatus,
                    loggedInAccount = loggedInAccount,
                    headerAvatarBmp = headerAvatarBmp,
                    isLight = isLight,
                    onPlayTracks = { list, idx, plKey -> playback.playSongList(list, idx, playlistKey = plKey) },
                    onTogglePlayPause = { playback.togglePlayPause() },
                    onEnqueueNext = { song -> playback.enqueueNext(song) },
                    onAddToQueue = { song -> playback.addToQueue(song) },
                    onStatusMessage = { msg -> syncStatus = msg; playback.showToast(msg) },
                    onAuthChanged = { scope.launch { refreshEngineData(forceRefresh = true) } },
                    onImportLikedSongs = { incoming ->
                        val existing = likedTracks.map { it.songKey }.toSet()
                        likedTracks.addAll(0, incoming.filter { it.songKey !in existing })
                        localStore.saveLikedSongs(likedTracks)
                    },
                    onImportLocalAudio = { audioPicker.launch(arrayOf("audio/*")) },
                    onRefreshAll = { scope.launch { refreshEngineData(forceRefresh = true) } },
                    onPushSync = {
                        scope.launch {
                            val msg = if (bridge.pushSyncSnapshot(likedTracks)) "已推送 ${likedTracks.size} 首喜爱曲目" else "需先连接自托管 Bridge 服务才可跨端同步"
                            syncStatus = msg; playback.showToast(msg)
                        }
                    },
                    onPullSync = {
                        scope.launch {
                            val existing = likedTracks.map { it.songKey }.toSet()
                            val added = bridge.pullSyncLikedSongs().filter { it.songKey !in existing }
                            likedTracks.addAll(0, added); localStore.saveLikedSongs(likedTracks)
                            val msg = "已从云端合并 ${added.size} 首喜爱曲目"; syncStatus = msg; playback.showToast(msg)
                        }
                    },
                    onInstallPluginUrl = { url -> scope.launch { if (bridge.installPluginFromUrl(url)) refreshEngineData(forceRefresh = true) } },
                    onInstallLxScript = { code ->
                        scope.launch {
                            if (bridge.installLxScript(code)) { syncStatus = "已安装洛雪自定义音源"; playback.showToast("已安装洛雪自定义音源") }
                        }
                    },
                    onTogglePluginMode = { p ->
                        val nextMode = if (p.mode == "enabled") "match-only" else "enabled"
                        scope.launch { if (bridge.setPluginMode(p.id, nextMode)) refreshEngineData(forceRefresh = true) }
                    },
                )

                else -> HomeScreen(
                    bridge = bridge,
                    feedState = feedState,
                    homeListState = homeListState,
                    authPlatforms = authPlatforms,
                    localTracks = localTracks,
                    activeSongKey = playback.currentSong?.songKey,
                    activePlaylistKey = playback.activePlaylistKey,
                    isPlaying = playback.isPlaying,
                    isLight = isLight,
                    onSelectSource = { sid ->
                        scope.launch { feedState.loadHomeAtomically(bridge, authPlatforms, sid) }
                    },
                    onRetry = { scope.launch { refreshEngineData(forceRefresh = true) } },
                    onPlayTracks = { list, idx, plKey -> playback.playSongList(list, idx, playlistKey = plKey) },
                    onTogglePlayPause = { playback.togglePlayPause() },
                    onEnqueueNext = { song -> playback.enqueueNext(song) },
                    onAddToQueue = { song -> playback.addToQueue(song) },
                    onShowToast = { msg -> playback.showToast(msg) },
                    onOpenPlatforms = { activeTab = "plugins"; profileSubpage = ProfileSubpage.PLATFORM_MANAGER },
                    onImportLocalAudio = { audioPicker.launch(arrayOf("audio/*")) },
                )
            }
                    }
                }
            }

            CompositionLocalProvider(LocalLiquidGlassBackdrop provides backdropHost) {
                val showMainHeader = !immersiveHeroActive && !(activeTab == "plugins" && profileSubpage != ProfileSubpage.NONE)
                if (showMainHeader) {
                    MainHeaderBar(
                        activeTab = activeTab,
                        isDarkTheme = isDarkTheme,
                        isLight = isLight,
                        onThemeButtonPositioned = { themeBtnCenter = it },
                        onOpenPlatformManager = { profileSubpage = ProfileSubpage.PLATFORM_MANAGER },
                        onOpenSettings = { profileSubpage = ProfileSubpage.SETTINGS },
                        onToggleTheme = {
                            val nextDark = !isDarkTheme
                            scope.launch {
                                themeWaveController.toggleWithWave(
                                    captureLayer = rootCaptureLayer,
                                    origin = themeBtnCenter,
                                    toLight = !nextDark,
                                ) {
                                    isDarkTheme = nextDark; localStore.saveDarkTheme(nextDark)
                                }
                            }
                        },
                        modifier = Modifier.align(Alignment.TopCenter),
                    )
                }

                Column(
                    modifier = Modifier
                        .align(Alignment.BottomCenter)
                        .fillMaxWidth()
                        .navigationBarsPadding()
                        .padding(horizontal = 14.dp, vertical = 10.dp),
                    verticalArrangement = Arrangement.spacedBy(10.dp),
                ) {
                    FloatingMiniPlayer(
                        song = playback.currentSong,
                        artwork = playback.currentArtwork,
                        isPlaying = playback.isPlaying,
                        isLoading = playback.isResolvingTrack,
                        expanded = miniPlayerExpanded,
                        onToggleExpanded = { miniPlayerExpanded = !miniPlayerExpanded },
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
            }

            AppPlaybackOverlays(
                playback = playback,
                localStore = localStore,
                likedTracks = likedTracks,
                queueSheetOpen = queueSheetOpen,
                nowPlayingOpen = nowPlayingOpen,
                isLight = isLight,
                onDismissQueue = { queueSheetOpen = false },
                onDismissNowPlaying = { nowPlayingOpen = false },
                onGoHome = { activeTab = "home" },
            )

            CenterLiquidToast(
            message = playback.toastMessage,
            toastId = playback.toastId,
            isLight = if (nowPlayingOpen) false else isLight,
            modifier = Modifier.align(Alignment.Center),
        )
        }

        ThemeWaveTransitionOverlay(controller = themeWaveController)
    }
}
