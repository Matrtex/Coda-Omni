// 管理应用状态、页面路由和浮层。
package dev.codaomni.android

import android.Manifest
import android.app.Activity
import android.net.Uri
import android.os.Build
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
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
import com.kyant.backdrop.backdrops.layerBackdrop
import com.kyant.backdrop.backdrops.rememberLayerBackdrop
import dev.codaomni.android.playback.OemMediaCompat
import dev.codaomni.android.playback.PlayedAudioCache
import dev.codaomni.android.playback.rememberPlaybackCoordinator
import dev.codaomni.android.storage.AndroidLocalStore
import dev.codaomni.android.ui.components.*
import dev.codaomni.android.ui.screens.*
import dev.codaomni.shared.*
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.launch

@Composable
internal fun CodaOmniAndroidApp(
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
    val navState = rememberMainNavigationState()
    val activeTab = navState.activeTab
    var nowPlayingOpen by remember { mutableStateOf(false) }
    val playback = rememberPlaybackCoordinator(context, bridge, localStore, foreground, eco, nowPlayingOpen)
    var queueSheetOpen by remember { mutableStateOf(false) }
    var miniPlayerExpanded by rememberSaveable { mutableStateOf(true) }
    var navPopoverOpen by remember { mutableStateOf(false) }
    val dockMerge = rememberDockMergeController()
    val themeWaveController = rememberThemeWaveController()
    val rootCaptureLayer = rememberGraphicsLayer()
    val pageBackdropLayer = rememberGraphicsLayer()
    val backdropHost = remember(pageBackdropLayer) { LiquidGlassBackdropHost(pageBackdropLayer) }
    val pageCanvasState = rememberUpdatedState(LiquidGlassSpec.of(!isDarkTheme).pageCanvas)
    val kyantBackdrop = rememberLayerBackdrop { drawRect(pageCanvasState.value); drawContent() }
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
    val feedState = remember { AppFeedState(localStore) }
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
    val playlistHost = rememberPlaylistEditorHost(actions)
    val homeListState = rememberLazyListState()
    val profileListState = rememberLazyListState()
    val collection = remember { mutableStateOf<HomeCollectionSection?>(null) }
    val discoverListState = rememberLazyListState()
    val isLight = !isDarkTheme
    val spec = LiquidGlassSpec.of(isLight)
    var artistHeader by remember { mutableStateOf(ArtistHeader.Hidden) }
    val immersiveHeroActive = artistHeader != ArtistHeader.Hidden
    val localDetailOpen = actions.store.selected != null && actions.store.lists.any { it.id == actions.store.selected }
    val loggedInAccount = remember(authPlatforms) { authPlatforms.firstOrNull { it.enabled && it.loggedIn } }
    LaunchedEffect(activeTab, navState.activeSubpage, navigation.stack.size, localDetailOpen) {
        if (activeTab != TAB_SEARCH) search.cancel()
        // 切入搜索页或收起态通过左球浮层切页时不强制展开底栏；仅进入子页或详情页时重置融合态
        if (navState.hasSubpage || navigation.stack.isNotEmpty() || localDetailOpen) dockMerge.reset() else dockMerge.onTabChanged()
        if (navigation.stack.isEmpty() && !localDetailOpen) artistHeader = ArtistHeader.Hidden
    }
    LaunchedEffect(miniPlayerExpanded) { dockMerge.onPlayerExpandedChanged(miniPlayerExpanded) }

    // 浅色评论面板或歌手亮色主调背景时，系统状态栏图标同步自适应反色；退出详情瞬间即刻恢复，避免延时一帧闪跳。
    val effectiveArtistHeader = if (localDetailOpen || navigation.stack.isNotEmpty()) artistHeader else ArtistHeader.Hidden
    val lightSurface = isLight && (!nowPlayingOpen || playback.commentFeed.opened)
    val lightStatusBar = when {
        nowPlayingOpen -> lightSurface
        effectiveArtistHeader == ArtistHeader.PortraitLight || effectiveArtistHeader == ArtistHeader.CanvasLight -> true
        effectiveArtistHeader == ArtistHeader.PortraitDark || effectiveArtistHeader == ArtistHeader.CanvasDark -> false
        else -> lightSurface
    }
    LaunchedEffect(lightStatusBar, lightSurface) {
        val act = context as? Activity ?: return@LaunchedEffect
        runCatching {
            val ctrl = WindowCompat.getInsetsController(act.window, view)
            ctrl.isAppearanceLightStatusBars = lightStatusBar
            ctrl.isAppearanceLightNavigationBars = lightSurface
        }
    }

    val headerAvatarBmp = rememberCachedArtwork(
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
            if (forceRefresh && bridge.pluginEngine.recoveryRequired &&
                !bridge.pluginEngine.retryPluginRecovery() && !bridge.hasConfiguredBridge
            ) playback.showToast("本地插件待恢复，存储可用后请在设置中点「立即刷新」重试")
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
            authPlatforms = bridge.pluginEngine.preferences.orderedAccounts(nextPlatforms)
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

    ForegroundCatalogChecks(bridge, feedState, authPlatforms.isNotEmpty()) {
        refreshEngineData(forceRefresh = true)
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
        val song = SongModel(id = "ext-${System.currentTimeMillis()}", sourceId = "local", title = title, artistText = "本机音频", localUri = uri.toString())
        localTracks.add(0, song)
        playback.playSongList(listOf(song), 0)
        onConsumeExternalAudio()
    }
    val importLocalAudio = rememberAudioImport(playback) { rows, folder -> localStore.importAudio(rows, localTracks, folder) }
    val recentTracks by remember(playback) { derivedStateOf { playback.records.map { it.song }.distinctBy { it.songKey } } }
    val openPlatformManager = { actions.store.closePlaylist(); navigation.closeDetails(); navState.openSubpage(ProfileSubpage.PLATFORM_MANAGER) }
    BackHandler(!nowPlayingOpen && !queueSheetOpen && !navState.hasSubpage && activeTab != TAB_HOME) { navState.handleBack() }
    LaunchedEffect(activeTab, navState.activeSubpage, isLight, immersiveHeroActive, refreshNonce, authPlatforms.size, feedState.homeBundle.tracks.size) { backdropHost.notifyChanged() }
    LaunchedEffect(dockMerge.merged, miniPlayerExpanded, nowPlayingOpen, queueSheetOpen) {
        if (!dockMerge.merged || !miniPlayerExpanded || nowPlayingOpen || queueSheetOpen) navPopoverOpen = false
    }
    BackHandler(enabled = navPopoverOpen) { navPopoverOpen = false }

    val homeRoot = activeTab == TAB_HOME && navigation.stack.isEmpty() && !navState.hasSubpage && !localDetailOpen && collection.value == null
    fun goTo(tab: String) {
        collection.value = null
        actions.store.closePlaylist()
        navigation.closeDetails()
        navPopoverOpen = false
        navState.selectTab(tab)
    }
    fun toggleThemeWithWave(nextDark: Boolean, origin: Offset = themeBtnCenter) {
        if (nextDark == isDarkTheme) return
        scope.launch {
            themeWaveController.toggleWithWave(rootCaptureLayer, origin, !nextDark, eco) { onThemeChange(nextDark) }
        }
    }
    fun applyThemeImmediate(nextDark: Boolean) {
        if (nextDark == isDarkTheme) return
        val fromCanvas = spec.pageCanvas
        onThemeChange(nextDark)
        themeWaveController.transitionInstant(fromCanvas, eco)
    }
    val primaryPlatform = authPlatforms.firstOrNull { it.enabled } ?: authPlatforms.firstOrNull()
    val primaryQualityId = primaryPlatform?.let { bridge.pluginEngine.preferences.quality(it.sourceId) }.orEmpty()
    val primaryQualityLabel = if (primaryQualityId.isBlank()) "自动最高" else {
        primaryPlatform?.let { pf ->
            (pf.qualityCatalog?.menuQualities ?: pf.qualities).firstOrNull { it.id == primaryQualityId }?.label
        } ?: dev.codaomni.shared.MusicFormatters.qualityName(primaryQualityId)
    }
    HomeMenuHost(
        spec = spec, backdrop = backdropHost.takeIf { foreground && !eco },
        menu = HomeMenu(signedIn = authPlatforms.count { it.loggedIn },
            local = localTracks.size, quality = primaryQualityLabel,
            theme = { toggleThemeWithWave(it) },
            themeFrom = { nextDark, origin -> toggleThemeWithWave(nextDark, origin) },
            themeImmediate = ::applyThemeImmediate,
            available = feedState.hubCatalog.items.takeIf { it.isNotEmpty() }?.count { !it.installed }),
        home = homeRoot, foreground = foreground, motion = !eco,
        onNavigate = { destination -> actions.store.closePlaylist(); navigation.closeDetails(); navState.openSubpage(destination) },
    ) { openDrawer, drawerVisible ->
        // 菜单打开时暂停底层页面动画，浮层从静止页面取景。
        val pageGlass = foreground && !eco && !nowPlayingOpen && !queueSheetOpen
        val pageMotion = pageGlass && !drawerVisible
        val density = LocalDensity.current
        val pane = LocalPane.current
        val keyboard = WindowInsets.ime.getBottom(density) > 0
        var dockHeightPx by remember { mutableIntStateOf(0) }
        val safeSides = WindowInsets.safeDrawing.only(WindowInsetsSides.Horizontal)
        val pageFrame = Modifier.windowInsetsPadding(safeSides)
            .padding(start = if (keyboard) 0.dp else pane.railSpace)
            .wrapContentWidth().widthIn(max = pane.pageWidth)
        val bottomSpace = pageBottomSpace(keyboard, dockHeightPx)
        val contentFrame = Modifier.fillMaxSize().then(pageFrame).imePadding()
        val wall = pane.landscape && activeTab == "search"
        val inlineHeader = pane.landscape && activeTab != "plugins"
        val header: PageHeader = { inline ->
            MainHeaderBar(
                collapseProgress = if (homeRoot && !pane.landscape) rememberHomeHeaderCollapse(homeListState) else 1f,
                platformOptions = if (homeRoot) rememberHeaderPlatformOptions(authPlatforms) else emptyList(),
                selectedSourceId = feedState.homeSourceId,
                onSelectSource = if (homeRoot) { sid -> scope.launch { feedState.loadHome(bridge, authPlatforms, sid) } } else null,
                onTitleClick = if (homeRoot) { { scope.launch { homeListState.animateScrollToItem(0) } } } else null,
                activeTab = activeTab,
                isDarkTheme = isDarkTheme,
                isLight = isLight,
                onThemeButtonPositioned = { themeBtnCenter = it },
                onOpenPlatformManager = { navState.openSubpage(ProfileSubpage.PLATFORM_MANAGER) },
                onOpenSettings = { navState.openSubpage(ProfileSubpage.SETTINGS) },
                onOpenDrawer = openDrawer,
                homeAccount = homeAvatarAccount(authPlatforms),
                onOpenLocal = { navState.openSubpage(ProfileSubpage.LOCAL) },
                onToggleTheme = { toggleThemeWithWave(!isDarkTheme, themeBtnCenter) },
                modifier = if (inlineHeader) Modifier else pageFrame,
                innerFrame = if (wall) pageFrame else Modifier,
                inlineContent = inline,
            )
        }
        Box(modifier = Modifier.fillMaxSize().background(spec.pageCanvas)) {
            CompositionLocalProvider(LocalActions provides actions, LocalForeground provides foreground, LocalMotion provides pageMotion) {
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
                            .then(if (eco) Modifier else Modifier.layerBackdrop(kyantBackdrop))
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
                            LocalDockScrollReporter provides if (pane.useRail) null else remember(activeTab, miniPlayerExpanded) {
                                { event: DockScrollEvent -> dockMerge.onScroll(event, miniPlayerExpanded) }
                            },
                            LocalImmersiveHeroSetter provides { artistHeader = it },
                            LocalScrollPositionRegistry provides feedState.scrollRegistry,
                            LocalLandscapeHeader provides if (inlineHeader) header else null,
                            LocalPageDockHeight provides bottomSpace,
                        ) {
                            Box(
                                modifier = if (wall) Modifier.fillMaxSize().imePadding() else contentFrame
                                    .padding(horizontal = if (activeTab == "search" || activeTab == "home") 0.dp else 18.dp),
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
                                        onOpenPlatforms = openPlatformManager,
                                    )

                                    "search" -> SearchScreen(
                                        innerFrame = if (wall) pageFrame else Modifier,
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
                                        feedState = feedState,
                                        initialPlatforms = authPlatforms, listState = profileListState,
                                        onOpenSubpage = navState::openSubpage,
                                        localTracks = localTracks,
                                        recentTracks = recentTracks,
                                        activePlaylistKey = playback.activePlaylistKey,
                                        isPlaying = playback.isPlaying,
                                        loggedInAccount = loggedInAccount,
                                        headerAvatarBmp = headerAvatarBmp,
                                        isLight = isLight,
                                        onRefreshAll = { scope.launch { refreshEngineData(forceRefresh = true) } },
                                        deckCallbacks = rememberProfileDeckCallbacks(
                                            bridge, feedState, authPlatforms, isLight, scope,
                                            onRefresh = { src, reset -> scope.launch { refreshEngineData(true, changedSource = src, resetAccounts = reset) } },
                                            onOrderChanged = { authPlatforms = bridge.pluginEngine.preferences.orderedAccounts(authPlatforms) },
                                            onStatusMessage = { msg -> syncStatus = msg; playback.showToast(msg) },
                                        ),
                                    )

                                    else -> HomeScreen(
                                        feedState = feedState,
                                        homeListState = homeListState, recentTracks = recentTracks,
                                        authPlatforms = authPlatforms,
                                        localTracks = localTracks,
                                        activeSongKey = playback.currentSong?.songKey,
                                        activePlaylistKey = playback.activePlaylistKey,
                                        isPlaying = playback.isPlaying,
                                        isLight = isLight,
                                        collection = collection,
                                        onRetry = { scope.launch { refreshEngineData(forceRefresh = true) } },
                                        onPlayTracks = { list, idx, plKey -> playback.playSongList(list, idx, playlistKey = plKey) },
                                        onEnqueueNext = { song -> playback.enqueueNext(song) },
                                        onOpenPlatforms = openPlatformManager,
                                        onNavigate = navState::openSubpage, onProfile = { goTo(TAB_PROFILE) },
                                    )
                                }
                            }
                            Box(contentFrame) {
                                ProfileSubpageHost(
                                    bridge = bridge,
                                    feedState = feedState,
                                    platforms = authPlatforms,
                                    activeSubpage = navState.activeSubpage,
                                    onClose = { navState.closeSubpage() },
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
                                            playback.showToast(
                                                when {
                                                    bridgeOnline -> "已连接自托管 Bridge"
                                                    bridge.hasConfiguredBridge -> "Bridge 不可达，当前使用端上直连"
                                                    else -> "已切换回端上直连模式"
                                                },
                                            )
                                        }
                                    },
                                    plugins = plugins,
                                    localTracks = localTracks,
                                    recentTracks = recentTracks,
                                    listeningRecords = playback.records,
                                    activeSongKey = playback.currentSong?.songKey,
                                    isPlaying = playback.isPlaying,
                                    syncStatus = syncStatus,
                                    isLight = isLight,
                                    onPlayTracks = { list, idx, plKey -> playback.playSongList(list, idx, playlistKey = plKey) },
                                    onEnqueueNext = { song -> playback.enqueueNext(song) },
                                    onStatusMessage = { msg -> syncStatus = msg; playback.showToast(msg) },
                                    onAuthChanged = { source ->
                                        scope.launch { refreshEngineData(true, changedSource = source, resetAccounts = source == null) }
                                    },
                                    onImportLocalAudio = importLocalAudio,
                                    onRefreshAll = { scope.launch { refreshEngineData(forceRefresh = true) } },
                                    onOrderChanged = {
                                        authPlatforms = bridge.pluginEngine.preferences.orderedAccounts(authPlatforms)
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
                                )
                            }
                            LocalPlaylistDetailHost(actions, playlistHost, isLight, contentFrame)
                            DetailHost(navigation, isLight, contentFrame)
                        }
                    }

                    CompositionLocalProvider(
                        LocalLiquidGlassBackdrop provides backdropHost.takeIf { pageGlass },
                        LocalKyantBackdrop provides kyantBackdrop.takeIf { pageGlass },
                    ) {
                        val showMainHeader = collection.value == null && !hidePageHeader() && !navState.hasSubpage && !localDetailOpen && navigation.stack.lastOrNull()?.expanded != false && effectiveArtistHeader == ArtistHeader.Hidden
                        val headerVisible = showMainHeader && !inlineHeader && (!pane.landscape || navigation.stack.isEmpty())
                        AnimatedVisibility(
                            visible = headerVisible,
                            enter = fadeIn(tween(if (pageMotion) 180 else 0, easing = AppPageMotion.Ease)),
                            exit = fadeOut(tween(if (pageMotion) 110 else 0, easing = AppPageMotion.Ease)),
                        ) {
                            header(null)
                        }

                        LaunchedEffect(keyboard, drawerVisible, pane.useRail) {
                            if (keyboard || drawerVisible || pane.useRail) navPopoverOpen = false
                        }

                        if (!keyboard) LiquidGlassDock(
                            onCompactPlayer = { if (playback.currentSong != null) nowPlayingOpen = true else queueSheetOpen = true },
                            playerExpanded = miniPlayerExpanded,
                            dockMerged = dockMerge.merged,
                            navPopoverOpen = navPopoverOpen,
                            onExpandDockNav = { navPopoverOpen = !navPopoverOpen },
                            activeTab = activeTab,
                            onSelectTab = ::goTo,
                            spec = spec,
                            modifier = Modifier.align(Alignment.BottomCenter).onSizeChanged { if (!pane.useRail) dockHeightPx = it.height },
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

                        if (!pane.useRail && !keyboard && !drawerVisible) {
                            CollapsedNavPopoverOverlay(
                                visible = navPopoverOpen && dockMerge.merged && miniPlayerExpanded,
                                activeTab = activeTab,
                                spec = spec,
                                onSelectTab = ::goTo,
                                onDismiss = { navPopoverOpen = false },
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
                            onGoHome = { actions.store.closePlaylist(); navigation.closeDetails(); navState.selectTab(TAB_HOME) },
                        )
                    }
                    CenterLiquidToast(
                        message = playback.toastMessage,
                        toastId = playback.toastId,
                        isLight = isLight,
                        modifier = Modifier.align(Alignment.Center),
                    )
                    PluginForceUpdateBanner(
                        status = feedState.forceUpdateStatus,
                        isLight = isLight,
                        onRetry = {
                            scope.launch {
                                feedState.retryForceUpdate(bridge) { refreshEngineData(forceRefresh = true) }
                            }
                        },
                        modifier = Modifier
                            .align(Alignment.TopCenter)
                            .windowInsetsPadding(WindowInsets.safeDrawing.only(WindowInsetsSides.Top + WindowInsetsSides.Horizontal)),
                    )
                }

                ThemeWaveTransitionOverlay(controller = themeWaveController)
                PlaylistEditor(actions, playlistHost)
            }
        }
    }
}
