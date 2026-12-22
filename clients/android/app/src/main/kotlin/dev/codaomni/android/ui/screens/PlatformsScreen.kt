// Android「我的」个人中心视图：主屏聚焦个人歌单与本地音频，将音乐平台管理与设置收敛至顶部二级深入页面，不打扰日常听歌。

package dev.codaomni.android.ui.screens

import androidx.activity.compose.BackHandler
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInHorizontally
import androidx.compose.animation.slideOutHorizontally
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.OutlinedTextFieldDefaults
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.codaomni.android.AppFeedState
import dev.codaomni.android.playback.OemMediaCompat
import dev.codaomni.android.ui.components.HomeSectionHeader
import dev.codaomni.android.ui.components.IosSquircleShape
import dev.codaomni.android.ui.components.LiquidGlassSpec
import dev.codaomni.android.ui.components.PlatformAuthDialog
import dev.codaomni.android.ui.components.PlaylistGroupFilterBar
import dev.codaomni.android.ui.components.ProfileHeaderHubCard
import dev.codaomni.android.ui.components.ProfilePlaylistListRow
import dev.codaomni.android.ui.components.ProfileSubpage
import dev.codaomni.android.ui.components.SyncLiquidGlassScroll
import dev.codaomni.android.ui.components.TrackItemRow
import dev.codaomni.android.ui.components.iosLiquidGlass
import dev.codaomni.android.ui.components.rememberPageScrollPadding
import dev.codaomni.android.ui.components.rememberPageTopInset
import dev.codaomni.android.ui.components.rememberPersistentLazyListState
import dev.codaomni.shared.BridgeApiClient
import dev.codaomni.shared.PlatformAccountModel
import dev.codaomni.shared.PlaylistItemModel
import dev.codaomni.shared.PluginSummaryModel
import dev.codaomni.shared.SongModel
import dev.codaomni.shared.connectBootstrapPlatforms
import dev.codaomni.shared.fetchAuthSummary
import dev.codaomni.shared.fetchBootstrap
import dev.codaomni.shared.fetchSourceLibraryLikedSongs
import dev.codaomni.shared.groupUserPlaylistsByPlatform
import dev.codaomni.shared.logoutAuth
import dev.codaomni.shared.setBootstrapConfig
import dev.codaomni.shared.uninstallPlugin
import kotlinx.coroutines.Job
import kotlinx.coroutines.async
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.launch

@Composable
fun PlatformsScreen(
    bridge: BridgeApiClient,
    feedState: AppFeedState,
    initialPlatforms: List<PlatformAccountModel>,
    bridgeUrlInput: String,
    onBridgeUrlChange: (String) -> Unit,
    onConnectBridge: () -> Unit,
    plugins: List<PluginSummaryModel>,
    localTracks: List<SongModel>,
    likedTracks: List<SongModel>,
    activeSongKey: String?,
    activePlaylistKey: String?,
    isPlaying: Boolean,
    syncStatus: String,
    loggedInAccount: PlatformAccountModel?,
    headerAvatarBmp: ImageBitmap?,
    isLight: Boolean,
    onPlayTracks: (List<SongModel>, Int, String?) -> Unit,
    onTogglePlayPause: () -> Unit,
    onEnqueueNext: (SongModel) -> Unit,
    onAddToQueue: (SongModel) -> Unit,
    onStatusMessage: (String) -> Unit,
    onAuthChanged: () -> Unit,
    onImportLikedSongs: (List<SongModel>) -> Unit,
    onImportLocalAudio: () -> Unit,
    onRefreshAll: () -> Unit,
    onPushSync: () -> Unit,
    onPullSync: () -> Unit,
    onInstallPluginUrl: (String) -> Unit,
    onInstallLxScript: (String) -> Unit,
    onTogglePluginMode: (PluginSummaryModel) -> Unit,
) {
    val scope = rememberCoroutineScope()
    val spec = LiquidGlassSpec.of(isLight)
    var activeSubpage by remember { mutableStateOf(ProfileSubpage.NONE) }
    var hubUrlInput by remember { mutableStateOf(bridge.pluginEngine.getHubUrl()) }
    var busyPluginId by remember { mutableStateOf<String?>(null) }
    var pluginUrlInput by remember { mutableStateOf("") }
    var lxScriptInput by remember { mutableStateOf("") }
    var platforms by remember { mutableStateOf(initialPlatforms) }
    var loginTarget by remember { mutableStateOf<PlatformAccountModel?>(null) }
    var showAdvanced by remember { mutableStateOf(false) }
    var selectedGroupKey by remember { mutableStateOf("all") }
    var openedPlaylist by remember { mutableStateOf<PlaylistItemModel?>(null) }
    var detailTracks by remember { mutableStateOf<List<SongModel>>(emptyList()) }
    var detailLoading by remember { mutableStateOf(false) }
    var pendingPlayJob by remember { mutableStateOf<Job?>(null) }

    val oemProfile = remember { OemMediaCompat.detectOemProfile() }
    val hubCatalog = feedState.hubCatalog
    val userPlaylists = feedState.homeUserPlaylists
    val playlistGroups = remember(userPlaylists) { groupUserPlaylistsByPlatform(userPlaylists) }

    LaunchedEffect(initialPlatforms) {
        if (initialPlatforms.isNotEmpty() || platforms.isEmpty()) {
            platforms = initialPlatforms
        }
    }

    LaunchedEffect(playlistGroups) {
        if (selectedGroupKey != "all" && playlistGroups.none { it.key == selectedGroupKey }) {
            selectedGroupKey = "all"
        }
    }

    BackHandler(enabled = openedPlaylist != null || activeSubpage != ProfileSubpage.NONE) {
        if (openedPlaylist != null) {
            openedPlaylist = null
        } else {
            activeSubpage = ProfileSubpage.NONE
        }
    }

    val fieldColors = OutlinedTextFieldDefaults.colors(
        focusedTextColor = spec.foregroundInk,
        unfocusedTextColor = spec.foregroundInk,
        focusedContainerColor = spec.inputBg,
        unfocusedContainerColor = spec.inputBg,
        focusedBorderColor = spec.inputFocusBorder,
        unfocusedBorderColor = spec.inputBorder,
        cursorColor = spec.foregroundInk,
        focusedPlaceholderColor = spec.mutedInk,
        unfocusedPlaceholderColor = spec.mutedInk,
    )
    val primaryBtnColors = ButtonDefaults.buttonColors(
        containerColor = spec.primaryCtaBg,
        contentColor = spec.primaryCtaFg,
    )
    val secondaryBtnColors = ButtonDefaults.buttonColors(
        containerColor = spec.secondaryCtaBg,
        contentColor = spec.secondaryCtaFg,
    )

    LaunchedEffect(plugins.size, bridgeUrlInput) {
        coroutineScope {
            val accDef = async { bridge.fetchAuthSummary() }
            val catDef = async { bridge.fetchBootstrap() }
            platforms = accDef.await()
            val cat = catDef.await()
            if (cat.items.isNotEmpty() || !feedState.hubCatalogInitialized) {
                feedState.hubCatalog = cat
                feedState.hubCatalogInitialized = true
            }
            if (cat.repoUrl.isNotBlank() && hubUrlInput.isBlank()) {
                hubUrlInput = cat.repoUrl
            }
        }
    }

    fun openPlaylistDetail(playlist: PlaylistItemModel) {
        openedPlaylist = playlist
        val cached = feedState.getCachedPlaylistDetail(playlist.sourceId, playlist.id)
        detailTracks = cached.orEmpty()
        if (cached != null) {
            detailLoading = false
            return
        }
        detailLoading = true
        scope.launch {
            val loaded = feedState.fetchPlaylistDetailCached(bridge, playlist.sourceId, playlist.id, playlist.name)
            if (openedPlaylist?.playlistKey == playlist.playlistKey) {
                detailTracks = loaded
                detailLoading = false
            }
        }
    }

    fun playPlaylistDirectly(playlist: PlaylistItemModel) {
        if (activePlaylistKey == playlist.playlistKey) {
            onTogglePlayPause()
            return
        }
        pendingPlayJob?.cancel()
        onStatusMessage("正在加载歌单「${playlist.name}」…")
        pendingPlayJob = scope.launch {
            val loaded = feedState.fetchPlaylistDetailCached(bridge, playlist.sourceId, playlist.id, playlist.name)
            if (loaded.isEmpty()) {
                onStatusMessage("暂未获取到「${playlist.name}」的曲目")
            } else {
                onPlayTracks(loaded, 0, playlist.playlistKey)
            }
        }
    }

    Box(modifier = Modifier.fillMaxSize()) {
        AnimatedContent(
            targetState = activeSubpage,
            transitionSpec = {
                if (targetState != ProfileSubpage.NONE) {
                    (slideInHorizontally(tween(240)) { it / 3 } + fadeIn(tween(200))) togetherWith
                        (slideOutHorizontally(tween(200)) { -it / 5 } + fadeOut(tween(150)))
                } else {
                    (slideInHorizontally(tween(220)) { -it / 4 } + fadeIn(tween(180))) togetherWith
                        (slideOutHorizontally(tween(220)) { it / 3 } + fadeOut(tween(160)))
                }
            },
            label = "profileSubpageNav",
        ) { subpage ->
            when (subpage) {
                ProfileSubpage.SETTINGS -> {
                    val topInset = rememberPageTopInset()
                    Column(modifier = Modifier.fillMaxSize().padding(top = topInset), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                        ProfileSubpageBackPill(title = "设置与关于", spec = spec) { activeSubpage = ProfileSubpage.NONE }
                        SettingsScreen(bridge = bridge, isLight = isLight, onRefreshBridge = onRefreshAll)
                    }
                    return@AnimatedContent
                }

                ProfileSubpage.PLATFORM_MANAGER -> {
                    PlatformManagerSubpage(
                        hubUrlInput = hubUrlInput,
                        onHubUrlChange = { hubUrlInput = it },
                        hubCatalog = hubCatalog,
                        platforms = platforms,
                        busyPluginId = busyPluginId,
                        showAdvanced = showAdvanced,
                        onToggleAdvanced = { showAdvanced = !showAdvanced },
                        bridgeUrlInput = bridgeUrlInput,
                        onBridgeUrlChange = onBridgeUrlChange,
                        onConnectBridge = onConnectBridge,
                        likedCount = likedTracks.size,
                        syncStatus = syncStatus,
                        pluginUrlInput = pluginUrlInput,
                        onPluginUrlChange = { pluginUrlInput = it },
                        lxScriptInput = lxScriptInput,
                        onLxScriptChange = { lxScriptInput = it },
                        plugins = plugins,
                        isLight = isLight,
                        spec = spec,
                        fieldColors = fieldColors,
                        primaryBtnColors = primaryBtnColors,
                        secondaryBtnColors = secondaryBtnColors,
                        onBack = { activeSubpage = ProfileSubpage.NONE },
                        onRefreshDiscovery = {
                            scope.launch {
                                busyPluginId = "__refresh__"
                                val res = bridge.fetchBootstrap(refresh = true)
                                feedState.hubCatalog = res
                                feedState.hubCatalogInitialized = true
                                platforms = bridge.fetchAuthSummary()
                                onStatusMessage("已刷新「${res.catalogName}」，发现 ${res.items.size} 个扩展")
                                busyPluginId = null
                            }
                        },
                        onConnectHub = {
                            scope.launch {
                                busyPluginId = "__hub__"
                                runCatching { bridge.setBootstrapConfig(hubUrlInput.trim()) }
                                    .onSuccess { res ->
                                        feedState.hubCatalog = res
                                        feedState.hubCatalogInitialized = true
                                        if (res.repoUrl.isNotBlank()) hubUrlInput = res.repoUrl
                                        onStatusMessage("已切换「${res.catalogName}」，发现 ${res.items.size} 个扩展")
                                    }
                                    .onFailure { onStatusMessage("连接自定义源失败：${it.message ?: "请检查网络与地址"}") }
                                busyPluginId = null
                            }
                        },
                        onResetDiscovery = {
                            scope.launch {
                                busyPluginId = "__hub__"
                                runCatching { bridge.setBootstrapConfig("", reset = true) }
                                    .onSuccess { res ->
                                        feedState.hubCatalog = res
                                        feedState.hubCatalogInitialized = true
                                        hubUrlInput = ""
                                        onStatusMessage("已恢复社区自动发现，发现 ${res.items.size} 个扩展")
                                    }
                                    .onFailure { onStatusMessage("恢复自动发现失败：${it.message}") }
                                busyPluginId = null
                            }
                        },
                        onDownloadAll = {
                            val pending = hubCatalog.items.filter { !it.installed || it.updateAvailable }
                            if (pending.isEmpty()) return@PlatformManagerSubpage
                            scope.launch {
                                busyPluginId = "__all__"
                                runCatching {
                                    bridge.connectBootstrapPlatforms(
                                        pending.map { it.id },
                                        force = pending.any { it.updateAvailable },
                                        acceptDisclaimer = true,
                                    )
                                }.onSuccess { cnt ->
                                    platforms = bridge.fetchAuthSummary()
                                    feedState.hubCatalog = bridge.fetchBootstrap()
                                    onAuthChanged()
                                    onRefreshAll()
                                    onStatusMessage("已完成 $cnt 个平台插件的本地沙盒安装")
                                }.onFailure { onStatusMessage("批量下载失败：${it.message}") }
                                busyPluginId = null
                            }
                        },
                        onDownloadOne = { entry ->
                            scope.launch {
                                busyPluginId = entry.id
                                runCatching {
                                    bridge.connectBootstrapPlatforms(listOf(entry.id), force = entry.updateAvailable, acceptDisclaimer = true)
                                }.onSuccess {
                                    platforms = bridge.fetchAuthSummary()
                                    feedState.hubCatalog = bridge.fetchBootstrap()
                                    onAuthChanged()
                                    onRefreshAll()
                                    onStatusMessage("「${entry.name}」已下载并在本机沙盒激活")
                                }.onFailure { onStatusMessage("下载「${entry.name}」失败：${it.message}") }
                                busyPluginId = null
                            }
                        },
                        onLoginAccount = { pf -> loginTarget = pf },
                        onSyncLikedAccount = { pf ->
                            scope.launch {
                                val liked = bridge.fetchSourceLibraryLikedSongs(pf.sourceId)
                                onImportLikedSongs(liked)
                                onStatusMessage("已同步「${pf.name}」喜欢曲目 ${liked.size} 首")
                            }
                        },
                        onLogoutAccount = { pf ->
                            scope.launch {
                                busyPluginId = pf.pluginId
                                bridge.logoutAuth(pf.sourceId)
                                platforms = bridge.fetchAuthSummary()
                                onAuthChanged()
                                onStatusMessage("已退出「${pf.name}」账号")
                                busyPluginId = null
                            }
                        },
                        onUninstallById = { pluginId, name ->
                            scope.launch {
                                busyPluginId = pluginId
                                if (bridge.uninstallPlugin(pluginId)) {
                                    platforms = bridge.fetchAuthSummary()
                                    feedState.hubCatalog = bridge.fetchBootstrap()
                                    onAuthChanged()
                                    onRefreshAll()
                                    onStatusMessage("已卸载「$name」")
                                }
                                busyPluginId = null
                            }
                        },
                        onPushSync = onPushSync,
                        onPullSync = onPullSync,
                        onInstallPluginUrl = onInstallPluginUrl,
                        onInstallLxScript = onInstallLxScript,
                        onTogglePluginMode = onTogglePluginMode,
                    )
                    return@AnimatedContent
                }

                ProfileSubpage.NONE -> Unit
            }

            val loggedInCount = platforms.count { it.loggedIn }
            val visiblePlaylists = remember(userPlaylists, playlistGroups, selectedGroupKey) {
                if (selectedGroupKey == "all") userPlaylists
                else playlistGroups.firstOrNull { it.key == selectedGroupKey }?.playlists ?: userPlaylists
            }
            val listState = rememberPersistentLazyListState("profile:main")
            SyncLiquidGlassScroll(listState)
            val scrollPadding = rememberPageScrollPadding()

            LazyColumn(
                state = listState,
                modifier = Modifier.fillMaxSize(),
                contentPadding = scrollPadding,
                verticalArrangement = Arrangement.spacedBy(14.dp),
            ) {
                item(key = "mobile-hub-card") {
                    ProfileHeaderHubCard(
                        loggedInAccount = loggedInAccount,
                        headerAvatarBmp = headerAvatarBmp,
                        loggedInCount = loggedInCount,
                        installedPlatformCount = platforms.size,
                        romName = oemProfile.romName,
                        isLight = isLight,
                        spec = spec,
                        onImportLocalAudio = onImportLocalAudio,
                        onRefreshAll = {
                            onRefreshAll()
                            onStatusMessage("已刷新全平台推荐与歌单数据")
                        },
                        onOpenPlatformManager = { activeSubpage = ProfileSubpage.PLATFORM_MANAGER },
                        onOpenSettings = { activeSubpage = ProfileSubpage.SETTINGS },
                    )
                }

                if (localTracks.isNotEmpty()) {
                    item(key = "profile-local-header") {
                        HomeSectionHeader("本地音频", localTracks.size.toString(), spec, onClick = null)
                    }
                    itemsIndexed(localTracks, key = { idx, song -> "prof-loc-${song.songKey}-$idx" }) { idx, song ->
                        TrackItemRow(
                            song = song,
                            isActive = activeSongKey == song.songKey,
                            isPlaying = isPlaying,
                            isLight = isLight,
                            onPlay = { onPlayTracks(localTracks, idx, null) },
                            onEnqueueNext = { onEnqueueNext(song) },
                            showDivider = idx + 1 < localTracks.size,
                        )
                    }
                }

                item(key = "profile-playlists-header") {
                    Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                        HomeSectionHeader(
                            title = "我的歌单",
                            countBadge = if (userPlaylists.isNotEmpty()) userPlaylists.size.toString() else null,
                            spec = spec,
                            onClick = null,
                        )
                        if (playlistGroups.isNotEmpty()) {
                            PlaylistGroupFilterBar(
                                groups = playlistGroups,
                                totalCount = userPlaylists.size,
                                selectedGroupKey = selectedGroupKey,
                                spec = spec,
                                onSelectGroup = { selectedGroupKey = it },
                                persistKey = "profile:playlists:groups",
                            )
                        }
                    }
                }

                if (visiblePlaylists.isEmpty()) {
                    item(key = "profile-playlists-empty") {
                        Column(
                            modifier = Modifier
                                .fillMaxWidth()
                                .iosLiquidGlass(
                                    cornerRadius = 18.dp,
                                    tintAlpha = if (isLight) 0.80f else 0.36f,
                                    elevation = if (isLight) 8.dp else 6.dp,
                                    isLight = isLight,
                                )
                                .padding(horizontal = 16.dp, vertical = 18.dp),
                            verticalArrangement = Arrangement.spacedBy(10.dp),
                        ) {
                            Text(
                                text = "登录后自动同步你的个人歌单",
                                color = spec.foregroundInk,
                                fontSize = 14.5.sp,
                                fontWeight = FontWeight.SemiBold,
                            )
                            Text(
                                text = "在「音乐平台与账号管理」中登录任意音乐平台，你创建与收藏的歌单就会直接展示在这里，方便日常快速收听。",
                                color = spec.secondaryInk,
                                fontSize = 12.sp,
                                lineHeight = 18.sp,
                            )
                            Button(
                                onClick = { activeSubpage = ProfileSubpage.PLATFORM_MANAGER },
                                shape = IosSquircleShape(99.dp),
                                colors = primaryBtnColors,
                            ) {
                                Text("管理平台与登录", fontSize = 12.sp, fontWeight = FontWeight.SemiBold)
                            }
                        }
                    }
                } else {
                    itemsIndexed(visiblePlaylists, key = { idx, pl -> "prof-pl-${pl.playlistKey}-$idx" }) { idx, pl ->
                        ProfilePlaylistListRow(
                            playlist = pl,
                            isActive = activePlaylistKey == pl.playlistKey,
                            isPlaying = isPlaying,
                            isLight = isLight,
                            spec = spec,
                            onOpen = { openPlaylistDetail(pl) },
                            onPlay = { playPlaylistDirectly(pl) },
                            showDivider = idx + 1 < visiblePlaylists.size,
                        )
                    }
                }
            }
        }

        openedPlaylist?.let { activePl ->
            HomePlaylistDetail(
                playlist = activePl,
                tracks = detailTracks,
                loading = detailLoading,
                activeSongKey = activeSongKey,
                isPlaying = isPlaying,
                isLight = isLight,
                backLabel = "返回我的",
                onBack = { openedPlaylist = null },
                onPlayAll = { onPlayTracks(detailTracks, 0, activePl.playlistKey) },
                onAddAllToQueue = {
                    detailTracks.forEach { onAddToQueue(it) }
                    onStatusMessage("已将 ${detailTracks.size} 首歌曲加入播放列表")
                },
                onPlayTrackIndex = { idx -> onPlayTracks(detailTracks, idx, activePl.playlistKey) },
                onEnqueueNext = onEnqueueNext,
            )
        }
    }

    loginTarget?.let { target ->
        PlatformAuthDialog(
            bridge = bridge,
            platform = target,
            isLight = isLight,
            onDismiss = { loginTarget = null },
            onLoggedIn = { nick ->
                loginTarget = null
                onStatusMessage("已登录「${target.name}」（$nick）")
                scope.launch {
                    platforms = bridge.fetchAuthSummary()
                    onAuthChanged()
                    onRefreshAll()
                }
            },
        )
    }
}
