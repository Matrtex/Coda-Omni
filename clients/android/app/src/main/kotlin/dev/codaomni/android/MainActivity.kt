// Android 原生客户端主 Activity 外壳：全面屏安全区适配、端上 7 平台开箱即用、主题与喜欢持久化、全局队列抽屉与沉浸播放舞台。

package dev.codaomni.android

import android.Manifest
import android.app.Activity
import android.content.Intent
import android.net.Uri
import android.os.Build
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.SystemBarStyle
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.WindowInsetsSides
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.ime
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.lazy.rememberLazyListState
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
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.layer.drawLayer
import androidx.compose.ui.graphics.rememberGraphicsLayer
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.layout.positionInRoot
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.unit.dp
import androidx.core.view.WindowCompat
import dev.codaomni.android.playback.OemMediaCompat
import dev.codaomni.android.playback.PlayedAudioCache
import dev.codaomni.android.playback.rememberPlaybackCoordinator
import dev.codaomni.android.storage.AndroidLocalStore
import dev.codaomni.android.ui.components.AppNavigationDrawer
import dev.codaomni.android.ui.components.ArtistHeader
import dev.codaomni.android.ui.components.ArtworkCache
import dev.codaomni.android.ui.components.CenterLiquidToast
import dev.codaomni.android.ui.components.CodaTheme
import dev.codaomni.android.ui.components.DockCapsuleEmbed
import dev.codaomni.android.ui.components.FloatingMiniPlayer
import dev.codaomni.android.ui.components.LiquidGlassBackdropHost
import dev.codaomni.android.ui.components.LiquidGlassDock
import dev.codaomni.android.ui.components.LiquidGlassSpec
import dev.codaomni.android.ui.components.LocalBackdropScrollNotifier
import dev.codaomni.android.ui.components.LocalForeground
import dev.codaomni.android.ui.components.LocalGlassSpec
import dev.codaomni.android.ui.components.LocalImmersiveHeroSetter
import dev.codaomni.android.ui.components.LocalLiquidGlassBackdrop
import dev.codaomni.android.ui.components.LocalMotion
import dev.codaomni.android.ui.components.LocalPageDockHeight
import dev.codaomni.android.ui.components.LocalScrollPositionRegistry
import dev.codaomni.android.ui.components.MainHeaderBar
import dev.codaomni.android.ui.components.ProfileSubpage
import dev.codaomni.android.ui.components.ThemeWaveTransitionOverlay
import dev.codaomni.android.ui.components.pageBackground
import dev.codaomni.android.ui.components.rememberThemeWaveController
import dev.codaomni.android.ui.components.rememberVisualPolicy
import dev.codaomni.android.ui.screens.DiscoverScreen
import dev.codaomni.android.ui.screens.HomeScreen
import dev.codaomni.android.ui.screens.PlatformsScreen
import dev.codaomni.android.ui.screens.SearchScreen
import dev.codaomni.shared.BridgeApiClient
import dev.codaomni.shared.DiagnosticEvent
import dev.codaomni.shared.LocalDiagnostics
import dev.codaomni.shared.PlatformAccountModel
import dev.codaomni.shared.PluginSummaryModel
import dev.codaomni.shared.SongModel
import dev.codaomni.shared.fetchAuthSummaryOrNull
import dev.codaomni.shared.fetchPlaylistSummary
import dev.codaomni.shared.isDeviceAudio
import dev.codaomni.shared.withLibraryLoader
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.launch

class MainActivity : ComponentActivity() {
    private val pendingExternalAudio = mutableStateOf<Uri?>(null)

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        // 旧版 Android 默认在导航栏上加遮罩，图标明暗由应用主题同步控制。
        val transparent = android.graphics.Color.TRANSPARENT
        enableEdgeToEdge(navigationBarStyle = SystemBarStyle.auto(transparent, transparent))
        if (Build.VERSION.SDK_INT >= 29) window.isNavigationBarContrastEnforced = false
        ArtworkCache.initialize(cacheDir)
        PlayedAudioCache.initialize(this)
        if (savedInstanceState == null) captureAudioIntent(intent)
        setContent {
            ActivityWindow(this) {
                val store = remember { AndroidLocalStore(this) }
                var dark by remember { mutableStateOf(store.loadDarkTheme(true)) }
                CodaTheme(isLight = !dark) {
                    CodaOmniAndroidApp(store, dark, { dark = it; store.saveDarkTheme(it) }, pendingExternalAudio.value) {
                        pendingExternalAudio.value = null
                    }
                }
            }
        }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        setIntent(intent)
        captureAudioIntent(intent)
    }

    private fun captureAudioIntent(intent: Intent?) {
        if (intent?.action == Intent.ACTION_VIEW && intent.data?.scheme in listOf("file", "content")) {
            pendingExternalAudio.value = intent.data
        }
    }
}

@Composable
private fun CodaOmniAndroidApp(
    localStore: AndroidLocalStore,
    isDarkTheme: Boolean,
    onThemeChange: (Boolean) -> Unit,
    externalAudioUri: Uri?,
    onConsumeExternalAudio: () -> Unit,
) {
    val context = LocalContext.current
    val view = LocalView.current
    val scope = rememberCoroutineScope()
    val bridge = remember { BridgeApiClient(initialBaseUrl = localStore.loadBridgeUrl(), storage = localStore) }
    val (foreground, eco) = rememberVisualPolicy()

    var activeTab by rememberSaveable { mutableStateOf("home") }
    var profileSubpage by rememberSaveable { mutableStateOf(ProfileSubpage.NONE) }
    var nowPlayingOpen by remember { mutableStateOf(false) }
    val playback = rememberPlaybackCoordinator(context, bridge, localStore, foreground, eco, nowPlayingOpen)
    var queueSheetOpen by remember { mutableStateOf(false) }
    var miniPlayerExpanded by rememberSaveable { mutableStateOf(true) }
    val themeWaveController = rememberThemeWaveController()
    val rootCaptureLayer = rememberGraphicsLayer()
    val pageBackdropLayer = rememberGraphicsLayer()
    val backdropHost = remember(pageBackdropLayer) { LiquidGlassBackdropHost(pageBackdropLayer) }
    var themeBtnCenter by remember { mutableStateOf(Offset.Unspecified) }
    var bridgeOnline by remember { mutableStateOf(false) }
    var bridgeUrlInput by remember { mutableStateOf(bridge.baseUrl) }
    var syncStatus by remember { mutableStateOf("") }
    var searchKeyword by rememberSaveable { mutableStateOf("") }
    var searchSourceId by rememberSaveable { mutableStateOf("aggregate") }
    val search = remember { SearchSession() }
    var refreshNonce by remember { mutableIntStateOf(0) }
    var authPlatforms by remember { mutableStateOf<List<PlatformAccountModel>>(emptyList()) }

    val localTracks = remember {
        mutableStateListOf<SongModel>().apply {
            addAll(localStore.loadImportedTracks().filter { it.isDeviceAudio() })
        }
    }
    val plugins = remember { mutableStateListOf<PluginSummaryModel>() }
    val feedState = remember {
        AppFeedState(localStore)
    }
    val library = feedState.library
    val navigation = feedState.details
    val actions = remember {
        navigation.bridge = bridge
        navigation.playback = playback
        navigation.scope = scope
        navigation.dismissPlayer = { nowPlayingOpen = false }
        val playlists = PlaylistStore(context, scope) { message ->
            android.widget.Toast.makeText(context, message, android.widget.Toast.LENGTH_SHORT).show()
        }
        LibraryActions(navigation, library, playlists) { authPlatforms }
    }
    val homeListState = rememberLazyListState()
    val discoverListState = rememberLazyListState()

    val isLight = !isDarkTheme
    val spec = LiquidGlassSpec.of(isLight)
    var artistHeader by remember { mutableStateOf(ArtistHeader.Hidden) }
    val immersiveHeroActive = artistHeader != ArtistHeader.Hidden
    val loggedInAccount = remember(authPlatforms) { authPlatforms.firstOrNull { it.enabled && it.loggedIn } }

    LaunchedEffect(activeTab) {
        if (activeTab != "search") search.cancel()
        artistHeader = ArtistHeader.Hidden
        if (activeTab != "plugins") profileSubpage = ProfileSubpage.NONE
    }

    // 浅色评论面板覆盖深色播放页时，系统图标也要同步切换。
    val lightSurface = isLight && (!nowPlayingOpen || playback.commentFeed.opened)
    SideEffect {
        val act = context as? Activity ?: return@SideEffect
        runCatching {
            val ctrl = WindowCompat.getInsetsController(act.window, view)
            ctrl.isAppearanceLightStatusBars = lightSurface && (nowPlayingOpen || artistHeader != ArtistHeader.Portrait)
            ctrl.isAppearanceLightNavigationBars = lightSurface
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
            search.reset()
            authPlatforms = emptyList()
        }
        try {
            val online = bridge.checkHealth()
            if (refreshId != refreshNonce) return
            if (!online && bridge.hasConfiguredBridge && authPlatforms.any { it.authorizationBridgeUrl != null }) {
                bridgeOnline = false
                feedState.home.unavailable()
                return
            }
            val started = System.nanoTime()
            val nextPlatforms = bridge.fetchAuthSummaryOrNull()
            LocalDiagnostics.record(DiagnosticEvent.AUTH_SUMMARY, online, started)
            if (refreshId != refreshNonce) return
            if (nextPlatforms == null) {
                feedState.home.unavailable()
                return
            }
            if (authPlatforms.isNotEmpty() &&
                !sameHomeAccounts(authPlatforms, nextPlatforms)
            ) {
                PlayedAudioCache.invalidate()
                feedState.clearAccountCaches()
                search.reset()
            }
            bridgeOnline = online
            if (nextPlatforms.any { it.loggedIn }) LocalDiagnostics.record(DiagnosticEvent.LOGIN_SUCCESS, online)
            authPlatforms = nextPlatforms
            coroutineScope {
                launch {
                    val nextPlugins = bridge.listPlugins()
                    nextPlugins.forEach { LocalDiagnostics.record(DiagnosticEvent.PLUGIN, online, version = it.version) }
                    if (refreshId == refreshNonce) {
                        plugins.clear()
                        plugins.addAll(nextPlugins)
                    }
                }
                launch {
                    bridge.withLibraryLoader(nextPlatforms, { id, lists -> library.publishLists(ticket, id, lists) }) { load ->
                        library.sync(ticket, nextPlatforms, summary = if (online) null else bridge::fetchPlaylistSummary, load = load)
                    }
                }
                feedState.loadHome(bridge, nextPlatforms, forceRefresh = forceRefresh)
            }
        } finally {
            library.finish(ticket)
        }
    }

    ForegroundCatalogChecks(bridge, feedState, authPlatforms.isNotEmpty())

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

    val importLocalAudio = rememberAudioImport(playback) { rows, folder -> localStore.importAudio(rows, localTracks, folder) }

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
            navigation.stack.clear()
            activeTab = "plugins"
            profileSubpage = destination
        },
    ) { openDrawer, drawerVisible ->
        // 抽屉打开时暂停页面动画，右侧露出的播放器仍从静止页面取景。
        val pageGlass = foreground && !eco && !nowPlayingOpen && !queueSheetOpen
        val pageMotion = pageGlass && !drawerVisible
        val density = LocalDensity.current
        val dockOverlap = if (LocalPane.current.short) 0.dp else DockCapsuleEmbed
        val keyboard = WindowInsets.ime.getBottom(density) > 0
        var dockHeightPx by remember { mutableIntStateOf(0) }
        val safeSides = WindowInsets.safeDrawing.only(WindowInsetsSides.Horizontal)
        Box(modifier = Modifier.fillMaxSize().background(spec.pageCanvas)) {
            CompositionLocalProvider(LocalActions provides actions, LocalForeground provides foreground, LocalGlassSpec provides spec, LocalMotion provides pageMotion) {
                Box(
                    modifier = Modifier
                        .fillMaxSize()
                        .drawWithContent {
                            if (eco) return@drawWithContent drawContent()
                            rootCaptureLayer.record { this@drawWithContent.drawContent() }
                            drawLayer(rootCaptureLayer)
                        },
                ) {
                    // 页面可滚动至玻璃栏后方，横屏侧边避让系统触区。
                    Box(
                        modifier = Modifier
                            .fillMaxSize()
                            .pageBackground(spec)
                            .onGloballyPositioned { coords ->
                                backdropHost.originInRoot = coords.positionInRoot()
                                backdropHost.sizePx = coords.size
                            }
                            .drawWithContent {
                                if (eco) return@drawWithContent drawContent()
                                pageBackdropLayer.record { this@drawWithContent.drawContent() }
                                drawLayer(pageBackdropLayer)
                            },
                    ) {
                        CompositionLocalProvider(
                            LocalBackdropScrollNotifier provides if (pageMotion) backdropHost::notifyChanged else null,
                            LocalImmersiveHeroSetter provides { artistHeader = it },
                            LocalScrollPositionRegistry provides feedState.scrollRegistry,
                            LocalPageDockHeight provides if (keyboard) 0.dp else with(density) { (dockHeightPx - dockOverlap.roundToPx()).coerceAtLeast(0).toDp() },
                        ) {
                            Box(
                                modifier = Modifier
                                    .fillMaxSize()
                                    .windowInsetsPadding(safeSides).imePadding()
                                    .padding(horizontal = if (immersiveHeroActive || activeTab == "search" || activeTab == "home") 0.dp else 18.dp),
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
                                        onEnqueueNext = { song -> playback.enqueueNext(song) },
                                        onOpenPlatforms = { activeTab = "plugins" },
                                    )

                                    "search" -> SearchScreen(
                                        bridge = bridge,
                                        feedState = feedState,
                                        authPlatforms = authPlatforms,
                                        localTracks = localTracks,
                                        keyword = searchKeyword,
                                        onKeywordChange = {
                                            if (it != searchKeyword) search.reset()
                                            searchKeyword = it
                                        },
                                        selectedSourceId = searchSourceId,
                                        onSelectSourceId = {
                                            if (it != searchSourceId) search.reset()
                                            searchSourceId = it
                                        },
                                        session = search,
                                        activeSongKey = playback.currentSong?.songKey,
                                        activePlaylistKey = playback.activePlaylistKey,
                                        isPlaying = playback.isPlaying,
                                        isLight = isLight,
                                        onShowToast = playback::showToast,
                                        onSearch = { targetSource ->
                                            search.search(searchKeyword, targetSource, localTracks, scope,
                                                bridge, feedState, authPlatforms, actions.store.lists)
                                        },
                                        onClearSearch = { search.reset(); searchKeyword = "" },
                                        onPlayList = { list, idx, plKey -> playback.playSongList(list, idx, playlistKey = plKey) },
                                        onEnqueueNext = { song -> playback.enqueueNext(song) },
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
                                            feedState.catalogRevision++
                                            feedState.hubCatalog = dev.codaomni.shared.BootstrapCatalogModel(false)
                                            feedState.download = null
                                            bridge.baseUrl = bridgeUrlInput
                                            localStore.saveBridgeUrl(bridgeUrlInput)
                                            scope.launch {
                                                refreshEngineData(forceRefresh = true, resetAccounts = true)
                                                playback.showToast(when {
                                                    bridgeOnline -> "已连接自托管 Bridge"
                                                    bridge.hasConfiguredBridge -> "Bridge 不可达，当前使用端上直连"
                                                    else -> "已切换回端上直连模式"
                                                })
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
                                        onEnqueueNext = { song -> playback.enqueueNext(song) },
                                        onStatusMessage = { msg -> syncStatus = msg; playback.showToast(msg) },
                                        onAuthChanged = { source ->
                                            scope.launch { refreshEngineData(true, changedSource = source, resetAccounts = source == null) }
                                        },
                                        onImportLocalAudio = importLocalAudio,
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
                                        onTogglePluginMode = { p ->
                                            val nextMode = if (p.mode == "enabled") "match-only" else "enabled"
                                            scope.launch { if (bridge.setPluginMode(p.id, nextMode)) refreshEngineData(true, resetAccounts = true) }
                                        },
                                    )

                                    else -> HomeScreen(
                                        feedState = feedState,
                                        homeListState = homeListState,
                                        authPlatforms = authPlatforms,
                                        localTracks = localTracks,
                                        activeSongKey = playback.currentSong?.songKey,
                                        activePlaylistKey = playback.activePlaylistKey,
                                        isPlaying = playback.isPlaying,
                                        isLight = isLight,
                                        onSelectSource = { sid ->
                                            scope.launch { feedState.loadHome(bridge, authPlatforms, sid) }
                                        },
                                        onRetry = { scope.launch { refreshEngineData(forceRefresh = true) } },
                                        onPlayTracks = { list, idx, plKey -> playback.playSongList(list, idx, playlistKey = plKey) },
                                        onEnqueueNext = { song -> playback.enqueueNext(song) },
                                        onOpenPlatforms = { activeTab = "plugins"; profileSubpage = ProfileSubpage.PLATFORM_MANAGER },
                                        onImportLocalAudio = importLocalAudio,
                                    )
                                }
                            }
                            Box(Modifier.fillMaxSize().windowInsetsPadding(safeSides).imePadding()) {
                                dev.codaomni.android.ui.screens.DetailHost(navigation, isLight)
                            }
                        }
                    }

                    CompositionLocalProvider(LocalLiquidGlassBackdrop provides backdropHost.takeIf { pageGlass }) {
                        val showMainHeader = !hidePageHeader() && !immersiveHeroActive && !(activeTab == "plugins" && profileSubpage != ProfileSubpage.NONE)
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
                                            reducedEffects = eco,
                                        ) {
                                            onThemeChange(nextDark)
                                        }
                                    }
                                },
                                modifier = Modifier.align(Alignment.TopCenter).windowInsetsPadding(safeSides),
                            )
                        }

                        if (!keyboard) LiquidGlassDock(
                            onCompactPlayer = { if (playback.currentSong != null) nowPlayingOpen = true else queueSheetOpen = true },
                            playerExpanded = miniPlayerExpanded,
                            activeTab = activeTab,
                            onSelectTab = { navigation.stack.clear(); activeTab = it },
                            spec = spec,
                            modifier = Modifier.align(Alignment.BottomCenter).onSizeChanged { dockHeightPx = it.height },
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
                            actions = actions,
                            queueSheetOpen = queueSheetOpen,
                            nowPlayingOpen = nowPlayingOpen,
                            isLight = isLight,
                            onDismissQueue = { queueSheetOpen = false },
                            onDismissNowPlaying = { nowPlayingOpen = false },
                            onGoHome = { navigation.stack.clear(); activeTab = "home" },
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
                PlaylistEditor(actions)
            }
        }
    }
}
