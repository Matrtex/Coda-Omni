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
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.WindowInsetsSides
import androidx.compose.foundation.layout.ime
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.ui.platform.LocalDensity
import dev.codaomni.android.ui.components.LocalForeground
import dev.codaomni.android.ui.components.LocalMotion
import dev.codaomni.android.ui.components.LocalGlassSpec
import dev.codaomni.android.ui.components.rememberVisualPolicy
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
import androidx.compose.ui.graphics.layer.drawLayer
import androidx.compose.ui.graphics.rememberGraphicsLayer
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.positionInRoot
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.unit.dp
import androidx.core.view.WindowCompat
import dev.codaomni.android.playback.OemMediaCompat
import dev.codaomni.android.playback.PlayedAudioCache
import dev.codaomni.shared.LocalDiagnostics
import dev.codaomni.shared.DiagnosticEvent
import dev.codaomni.android.playback.rememberPlaybackCoordinator
import dev.codaomni.android.storage.AndroidLocalStore
import dev.codaomni.android.ui.components.AppNavigationDrawer
import dev.codaomni.android.ui.components.ArtworkCache
import dev.codaomni.android.ui.components.CenterLiquidToast
import dev.codaomni.android.ui.components.CodaIconKind
import dev.codaomni.android.ui.components.FloatingMiniPlayer
import dev.codaomni.android.ui.components.LiquidDockItem
import dev.codaomni.android.ui.components.LiquidGlassBackdropHost
import dev.codaomni.android.ui.components.LiquidGlassDock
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
import dev.codaomni.shared.BridgeApiClient
import dev.codaomni.shared.PlatformAccountModel
import dev.codaomni.shared.PluginSummaryModel
import dev.codaomni.shared.SongModel
import dev.codaomni.shared.fetchAuthSummary
import dev.codaomni.shared.fetchBootstrap
import dev.codaomni.shared.fetchAccountLibrary
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.launch

class MainActivity : ComponentActivity() {
    private val pendingExternalAudio = mutableStateOf<Uri?>(null)

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        if (Build.VERSION.SDK_INT >= 29) window.isNavigationBarContrastEnforced = false
        ArtworkCache.initialize(cacheDir)
        PlayedAudioCache.initialize(this)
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
    val (foreground, eco) = rememberVisualPolicy()

    var activeTab by remember { mutableStateOf("home") }
    var profileSubpage by remember { mutableStateOf(ProfileSubpage.NONE) }
    var nowPlayingOpen by remember { mutableStateOf(false) }
    val playback = rememberPlaybackCoordinator(context, bridge, localStore, foreground, eco, nowPlayingOpen)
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
    val search = remember { SearchState() }
    var refreshNonce by remember { mutableIntStateOf(0) }
    var authPlatforms by remember { mutableStateOf<List<PlatformAccountModel>>(emptyList()) }

    val localTracks = remember { mutableStateListOf<SongModel>() }
    val plugins = remember { mutableStateListOf<PluginSummaryModel>() }
    val feedState = remember {
        AppFeedState(localStore).apply { seedHomeFromDiskSnapshot(localStore.loadHomeSnapshot()) }
    }
    val library = feedState.library
    val homeListState = rememberLazyListState()
    val discoverListState = rememberLazyListState()

    val isLight = !isDarkTheme
    val spec = LiquidGlassSpec.of(isLight)
    var immersiveHeroActive by remember { mutableStateOf(false) }
    val loggedInAccount = remember(authPlatforms) { authPlatforms.firstOrNull { it.enabled && it.loggedIn } }

    LaunchedEffect(activeTab) {
        if (activeTab != "search") search.cancel()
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

    val headerAvatarBmp = dev.codaomni.android.ui.components.rememberCachedArtwork(
        loggedInAccount?.avatarUrl, "header-avatar-${loggedInAccount?.sourceId}", 48,
    )

    suspend fun refreshEngineData(
        forceRefresh: Boolean = false,
        changedSource: String? = null,
        resetAccounts: Boolean = false,
    ) {
        val refreshId = ++refreshNonce
        val ticket = library.beginSync(changedSource, resetAccounts)
        if (changedSource != null || resetAccounts) {
            PlayedAudioCache.invalidate()
            feedState.clearAccountCaches()
            localStore.remove("home_bundle_snapshot_v1")
        }
        try {
            val online = bridge.checkHealth()
            val nextPlugins = bridge.listPlugins()
            nextPlugins.forEach { LocalDiagnostics.record(DiagnosticEvent.PLUGIN, online, version = it.version) }
            val started = System.nanoTime()
            val nextPlatforms = bridge.fetchAuthSummary()
            LocalDiagnostics.record(DiagnosticEvent.AUTH_SUMMARY, online, started)
            if (nextPlatforms.any { it.loggedIn }) LocalDiagnostics.record(DiagnosticEvent.LOGIN_SUCCESS, online)
            if (refreshId != refreshNonce) return
            if (authPlatforms.isNotEmpty() && authPlatforms != nextPlatforms) feedState.clearAccountCaches()
            bridgeOnline = online
            plugins.clear()
            plugins.addAll(nextPlugins)
            authPlatforms = nextPlatforms
            coroutineScope {
                launch { library.sync(ticket, nextPlatforms, load = bridge::fetchAccountLibrary) }
                feedState.loadHomeAtomically(
                    bridge, nextPlatforms, forceRefresh = forceRefresh,
                    onSnapshotReady = { localStore.saveHomeSnapshot(it) },
                )
            }
        } finally {
            library.finish(ticket)
        }
        if (refreshId != refreshNonce || feedState.hubCatalogInitialized) return
        scope.launch {
            val cat = runCatching { bridge.fetchBootstrap() }.getOrNull() ?: return@launch
            if (refreshId != refreshNonce) return@launch
            feedState.hubCatalog = cat
            feedState.hubCatalogInitialized = true
            val synced = bridge.fetchAuthSummary()
            if (refreshId == refreshNonce && synced.map { it.sourceId to it.order } != authPlatforms.map { it.sourceId to it.order }) {
                authPlatforms = synced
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

    AppNavigationDrawer(
        spec = spec,
        backdrop = backdropHost.takeIf { foreground && !eco },
        bridge = bridge,
        onRefresh = { scope.launch { refreshEngineData(forceRefresh = true) } },
        onNavigate = { destination ->
            activeTab = "plugins"
            profileSubpage = destination
        },
    ) { openDrawer, drawerVisible ->
        val pageMotion = foreground && !eco && !nowPlayingOpen && !queueSheetOpen && !drawerVisible
        val keyboard = WindowInsets.ime.getBottom(LocalDensity.current) > 0
        val safeSides = WindowInsets.safeDrawing.only(WindowInsetsSides.Horizontal)
        Box(modifier = Modifier.fillMaxSize().background(spec.pageCanvas)) {
            CompositionLocalProvider(LocalForeground provides foreground, LocalGlassSpec provides spec, LocalMotion provides pageMotion) {
                Box(
                    modifier = Modifier
                        .fillMaxSize()
                        .drawWithContent {
                            rootCaptureLayer.record { this@drawWithContent.drawContent() }
                            drawLayer(rootCaptureLayer)
                        },
                ) {
                    // 页面可滚动至玻璃栏后方，横屏侧边避让系统触区。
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
                            LocalBackdropScrollNotifier provides if (pageMotion) backdropHost::notifyChanged else null,
                            LocalImmersiveHeroSetter provides { immersiveHeroActive = it },
                            LocalScrollPositionRegistry provides feedState.scrollRegistry,
                        ) {
                            Box(
                                modifier = Modifier
                                    .fillMaxSize()
                                    .windowInsetsPadding(safeSides).imePadding()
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
                                        results = search.results.songs,
                                        artistResults = search.results.artists,
                                        albumResults = search.results.albums,
                                        searching = search.busy && !search.results.hasContent,
                                        streamingMore = search.busy && search.results.hasContent,
                                        failed = search.failed,
                                        activeSongKey = playback.currentSong?.songKey,
                                        activePlaylistKey = playback.activePlaylistKey,
                                        isPlaying = playback.isPlaying,
                                        isLight = isLight,
                                        onSearch = { source -> search.search(searchKeyword, source, localTracks, scope, bridge, feedState) },
                                        onClearSearch = {
                                            search.cancel(clear = true)
                                            searchKeyword = ""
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
                                                refreshEngineData(forceRefresh = true, resetAccounts = true)
                                                playback.showToast(if (bridgeOnline) "已连接自托管 Bridge" else "已切换回端上直连模式")
                                            }
                                        },
                                        plugins = plugins,
                                        localTracks = localTracks,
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
                                        onAuthChanged = { source ->
                                            scope.launch { refreshEngineData(true, changedSource = source, resetAccounts = source == null) }
                                        },
                                        onImportLocalAudio = { audioPicker.launch(arrayOf("audio/*")) },
                                        onRefreshAll = { scope.launch { refreshEngineData(forceRefresh = true) } },
                                        onPushSync = {
                                            scope.launch {
                                                val msg = if (bridge.pushSyncSnapshot(library.local)) "已推送 ${library.local.size} 首本机收藏" else "需先连接自托管 Bridge 服务才可跨端同步"
                                                syncStatus = msg; playback.showToast(msg)
                                            }
                                        },
                                        onPullSync = {
                                            scope.launch {
                                                val refreshId = refreshNonce
                                                val pulled = bridge.pullSyncLikedSongs()
                                                if (refreshId != refreshNonce) return@launch
                                                val msg = "已合并 ${library.importLocal(pulled)} 首至本机收藏"
                                                syncStatus = msg; playback.showToast(msg)
                                            }
                                        },
                                        onInstallPluginUrl = { url -> scope.launch { if (bridge.installPluginFromUrl(url)) refreshEngineData(true, resetAccounts = true) } },
                                        onInstallLxScript = { code ->
                                            scope.launch {
                                                if (bridge.installLxScript(code)) { syncStatus = "已安装洛雪自定义音源"; playback.showToast("已安装洛雪自定义音源") }
                                            }
                                        },
                                        onTogglePluginMode = { p ->
                                            val nextMode = if (p.mode == "enabled") "match-only" else "enabled"
                                            scope.launch { if (bridge.setPluginMode(p.id, nextMode)) refreshEngineData(true, resetAccounts = true) }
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
                                onOpenDrawer = openDrawer,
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
                                modifier = Modifier.align(Alignment.TopCenter).windowInsetsPadding(safeSides),
                            )
                        }

                        if (!keyboard) LiquidGlassDock(
                            items = navTabs,
                            activeTab = activeTab,
                            onSelectTab = { activeTab = it },
                            isLight = isLight,
                            modifier = Modifier.align(Alignment.BottomCenter),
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
                        }
                    }

                    CompositionLocalProvider(LocalMotion provides (foreground && !eco && nowPlayingOpen)) {
                        AppPlaybackOverlays(
                            playback = playback,
                            library = library,
                            queueSheetOpen = queueSheetOpen,
                            nowPlayingOpen = nowPlayingOpen,
                            isLight = isLight,
                            onDismissQueue = { queueSheetOpen = false },
                            onDismissNowPlaying = { nowPlayingOpen = false },
                            onGoHome = { activeTab = "home" },
                        )
                    }
                    CenterLiquidToast(
                        message = playback.toastMessage,
                        toastId = playback.toastId,
                        isLight = isLight,
                        modifier = Modifier.align(Alignment.Center),
                    )
                }

                ThemeWaveTransitionOverlay(controller = themeWaveController)
            }
        }
    }
}
