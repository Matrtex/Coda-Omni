// Android「我的」极简个人中心主视图：清爽身份条、三宫格个人音乐资产（喜欢/最近/本地）与歌单优先展示，平台与设置收敛至右上角小图标跳转屏。

package dev.codaomni.android.ui.screens

import androidx.activity.compose.BackHandler
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInHorizontally
import androidx.compose.animation.slideOutHorizontally
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.shape.CircleShape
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
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.codaomni.android.AppFeedState
import dev.codaomni.android.ui.components.CodaSfGlyph
import dev.codaomni.android.ui.components.CodaSfIcon
import dev.codaomni.android.ui.components.IosSquircleShape
import dev.codaomni.android.ui.components.LiquidGlassSpec
import dev.codaomni.android.ui.components.PlatformAuthDialog
import dev.codaomni.android.ui.components.PlaylistGroupFilterBar
import dev.codaomni.android.ui.components.ProfileIdentityStrip
import dev.codaomni.android.ui.components.ProfilePlaylistListRow
import dev.codaomni.android.ui.components.ProfileQuickAssetStrip
import dev.codaomni.android.ui.components.ProfileSubpage
import dev.codaomni.android.ui.components.ProfileSubpageHeader
import dev.codaomni.android.ui.components.ProfileTrackCollectionSubpage
import dev.codaomni.android.ui.components.SyncLiquidGlassScroll
import dev.codaomni.android.ui.components.rememberPageScrollPadding
import dev.codaomni.android.ui.components.rememberPersistentLazyListState
import dev.codaomni.shared.BridgeApiClient
import dev.codaomni.shared.PlatformAccountModel
import dev.codaomni.shared.PlaylistItemModel
import dev.codaomni.shared.PluginSummaryModel
import dev.codaomni.shared.SongModel
import dev.codaomni.shared.connectBootstrapPlatforms
import dev.codaomni.shared.fetchBootstrap
import dev.codaomni.shared.fetchAccountLibrary
import dev.codaomni.shared.groupUserPlaylistsByPlatform
import dev.codaomni.shared.logoutAuth
import dev.codaomni.shared.setBootstrapConfig
import dev.codaomni.shared.uninstallPlugin
import kotlinx.coroutines.Job
import kotlinx.coroutines.launch

@Composable
fun PlatformsScreen(
    bridge: BridgeApiClient,
    feedState: AppFeedState,
    initialPlatforms: List<PlatformAccountModel>,
    activeSubpage: ProfileSubpage,
    onChangeSubpage: (ProfileSubpage) -> Unit,
    bridgeUrlInput: String,
    onBridgeUrlChange: (String) -> Unit,
    onConnectBridge: () -> Unit,
    plugins: List<PluginSummaryModel>,
    localTracks: List<SongModel>,
    recentTracks: List<SongModel>,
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
    onAuthChanged: (String?) -> Unit,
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
    var hubUrlInput by remember { mutableStateOf(bridge.pluginEngine.getHubUrl()) }
    var busyPluginId by remember { mutableStateOf<String?>(null) }
    var pluginUrlInput by remember { mutableStateOf("") }
    var lxScriptInput by remember { mutableStateOf("") }
    val platforms = initialPlatforms
    val library = feedState.library
    val likedTracks = library.likes
    var loginTarget by remember { mutableStateOf<PlatformAccountModel?>(null) }
    var showAdvanced by remember { mutableStateOf(false) }
    var selectedGroupKey by remember { mutableStateOf("all") }
    var openedPlaylist by remember { mutableStateOf<PlaylistItemModel?>(null) }
    var detailTracks by remember { mutableStateOf<List<SongModel>>(emptyList()) }
    var detailLoading by remember { mutableStateOf(false) }
    var pendingPlayJob by remember { mutableStateOf<Job?>(null) }

    val hubCatalog = feedState.hubCatalog
    val userPlaylists = library.playlists
    val playlistGroups = remember(userPlaylists) { groupUserPlaylistsByPlatform(userPlaylists) }
    val loggedInPlatforms = remember(platforms) { platforms.filter { it.enabled && it.loggedIn } }

    LaunchedEffect(feedState.accountRevision) {
        openedPlaylist = null
        detailTracks = emptyList()
        pendingPlayJob?.cancel()
    }
    LaunchedEffect(playlistGroups) {
        if (selectedGroupKey != "all" && playlistGroups.none { it.key == selectedGroupKey }) selectedGroupKey = "all"
    }

    BackHandler(enabled = openedPlaylist != null || activeSubpage != ProfileSubpage.NONE) {
        if (openedPlaylist != null) openedPlaylist = null else onChangeSubpage(ProfileSubpage.NONE)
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
    val primaryBtnColors = ButtonDefaults.buttonColors(containerColor = spec.primaryCtaBg, contentColor = spec.primaryCtaFg)
    val secondaryBtnColors = ButtonDefaults.buttonColors(containerColor = spec.secondaryCtaBg, contentColor = spec.secondaryCtaFg)

    LaunchedEffect(plugins.size, bridge.baseUrl) {
        val cat = bridge.fetchBootstrap()
        if (cat.items.isNotEmpty() || !feedState.hubCatalogInitialized) {
            feedState.hubCatalog = cat
            feedState.hubCatalogInitialized = true
        }
        if (cat.repoUrl.isNotBlank() && hubUrlInput.isBlank()) hubUrlInput = cat.repoUrl
    }

    fun openPlaylistDetail(playlist: PlaylistItemModel) {
        openedPlaylist = playlist
        val cached = feedState.getCachedPlaylistDetail(playlist.sourceId, playlist.id)
        detailTracks = cached.orEmpty()
        if (cached != null) { detailLoading = false; return }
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
        if (activePlaylistKey == playlist.playlistKey) { onTogglePlayPause(); return }
        pendingPlayJob?.cancel()
        onStatusMessage("正在加载歌单「${playlist.name}」…")
        pendingPlayJob = scope.launch {
            val loaded = feedState.fetchPlaylistDetailCached(bridge, playlist.sourceId, playlist.id, playlist.name)
            if (loaded.isEmpty()) onStatusMessage("暂未获取到「${playlist.name}」的曲目")
            else onPlayTracks(loaded, 0, playlist.playlistKey)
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
                    Column(modifier = Modifier.fillMaxSize()) {
                        ProfileSubpageHeader(title = "设置与关于", isLight = isLight, spec = spec, onBack = { onChangeSubpage(ProfileSubpage.NONE) })
                        SettingsScreen(bridge = bridge, isLight = isLight, onRefreshBridge = onRefreshAll)
                    }
                    return@AnimatedContent
                }

                ProfileSubpage.LIKED -> {
                    ProfileTrackCollectionSubpage(
                        title = "我喜欢的",
                        emptyTitle = "还没有收藏的歌曲",
                        emptyHint = "在播放页点亮红心，或登录音乐平台同步喜爱曲目",
                        tracks = likedTracks,
                        activeSongKey = activeSongKey,
                        isPlaying = isPlaying,
                        isLight = isLight,
                        spec = spec,
                        onBack = { onChangeSubpage(ProfileSubpage.NONE) },
                        onPlayTrack = { idx -> onPlayTracks(likedTracks, idx, null) },
                        headerContent = { LikedLibraryHeader(library, spec) },
                        onEnqueueNext = onEnqueueNext,
                    )
                    return@AnimatedContent
                }

                ProfileSubpage.RECENT -> {
                    ProfileTrackCollectionSubpage(
                        title = "最近播放",
                        emptyTitle = "暂无播放记录",
                        emptyHint = "收听任意歌曲后，你的播放足迹会保存在这里",
                        tracks = recentTracks,
                        activeSongKey = activeSongKey,
                        isPlaying = isPlaying,
                        isLight = isLight,
                        spec = spec,
                        onBack = { onChangeSubpage(ProfileSubpage.NONE) },
                        onPlayTrack = { idx -> onPlayTracks(recentTracks, idx, null) },
                        onEnqueueNext = onEnqueueNext,
                    )
                    return@AnimatedContent
                }

                ProfileSubpage.LOCAL -> {
                    ProfileTrackCollectionSubpage(
                        title = "本地音乐",
                        emptyTitle = "暂未导入本机音频",
                        emptyHint = "支持 FLAC / WAV / ALAC / MP3 / M4A 等离线音轨",
                        tracks = localTracks,
                        activeSongKey = activeSongKey,
                        isPlaying = isPlaying,
                        isLight = isLight,
                        spec = spec,
                        onBack = { onChangeSubpage(ProfileSubpage.NONE) },
                        onPlayTrack = { idx -> onPlayTracks(localTracks, idx, null) },
                        onEnqueueNext = onEnqueueNext,
                        onImportLocal = onImportLocalAudio,
                    )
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
                        likedCount = library.local.size,
                        syncing = library.syncing,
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
                        onBack = { onChangeSubpage(ProfileSubpage.NONE) },
                        onRefreshDiscovery = {
                            scope.launch {
                                busyPluginId = "__refresh__"
                                val res = bridge.fetchBootstrap(refresh = true)
                                feedState.hubCatalog = res
                                feedState.hubCatalogInitialized = true
                                onRefreshAll()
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
                                    onAuthChanged(null)
                                    feedState.hubCatalog = bridge.fetchBootstrap()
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
                                    onAuthChanged(null)
                                    feedState.hubCatalog = bridge.fetchBootstrap()
                                    onStatusMessage("「${entry.name}」已下载并在本机沙盒激活")
                                }.onFailure { onStatusMessage("下载「${entry.name}」失败：${it.message}") }
                                busyPluginId = null
                            }
                        },
                        onLoginAccount = { pf -> loginTarget = pf },
                        onSyncLikedAccount = { pf ->
                            if (!library.syncing) scope.launch {
                                val ticket = library.beginSync()
                                library.sync(ticket, platforms, pf.sourceId, load = bridge::fetchAccountLibrary)
                                if (library.isCurrent(ticket)) {
                                    onStatusMessage(if (library.failed) "喜欢列表同步失败" else "已同步「${pf.name}」喜欢列表")
                                }
                            }
                        },
                        onLogoutAccount = { pf ->
                            scope.launch {
                                busyPluginId = pf.pluginId
                                if (bridge.logoutAuth(pf.sourceId)) {
                                    onAuthChanged(pf.sourceId)
                                    onStatusMessage("已退出「${pf.name}」账号")
                                } else {
                                    onStatusMessage("退出失败，请重试")
                                }
                                busyPluginId = null
                            }
                        },
                        onUninstallById = { pluginId, name ->
                            scope.launch {
                                busyPluginId = pluginId
                                if (bridge.uninstallPlugin(pluginId)) {
                                    onAuthChanged(null)
                                    feedState.hubCatalog = bridge.fetchBootstrap()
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
                verticalArrangement = Arrangement.spacedBy(16.dp),
            ) {
                item(key = "profile-identity-strip") {
                    ProfileIdentityStrip(
                        loggedInAccount = loggedInAccount,
                        loggedInPlatforms = loggedInPlatforms,
                        headerAvatarBmp = headerAvatarBmp,
                        playlistCount = userPlaylists.size,
                        installedPlatformCount = platforms.size,
                        spec = spec,
                        onOpenPlatformManager = { onChangeSubpage(ProfileSubpage.PLATFORM_MANAGER) },
                    )
                }

                item(key = "profile-quick-assets") {
                    ProfileQuickAssetStrip(
                        likedCount = likedTracks.size,
                        recentCount = recentTracks.size,
                        localCount = localTracks.size,
                        isLight = isLight,
                        spec = spec,
                        onOpenLiked = { onChangeSubpage(ProfileSubpage.LIKED) },
                        onOpenRecent = { onChangeSubpage(ProfileSubpage.RECENT) },
                        onOpenLocal = { onChangeSubpage(ProfileSubpage.LOCAL) },
                    )
                }

                item(key = "profile-playlists-header") {
                    Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                        Row(
                            modifier = Modifier.fillMaxWidth(),
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.SpaceBetween,
                        ) {
                            Row(
                                verticalAlignment = Alignment.CenterVertically,
                                horizontalArrangement = Arrangement.spacedBy(7.dp),
                            ) {
                                Text(
                                    text = "我的歌单",
                                    color = spec.foregroundInk,
                                    fontSize = 19.sp,
                                    fontWeight = FontWeight.Bold,
                                    maxLines = 1,
                                    softWrap = false,
                                )
                                if (userPlaylists.isNotEmpty()) {
                                    Text(
                                        text = userPlaylists.size.toString(),
                                        color = spec.mutedInk,
                                        fontSize = 13.5.sp,
                                        fontWeight = FontWeight.Medium,
                                        maxLines = 1,
                                        softWrap = false,
                                    )
                                }
                            }

                            Box(
                                modifier = Modifier
                                    .size(30.dp)
                                    .clip(CircleShape)
                                    .background(spec.surfaceCardBg)
                                    .semantics { contentDescription = "刷新歌单" }
                                    .clickable {
                                        onRefreshAll()
                                    },
                                contentAlignment = Alignment.Center,
                            ) {
                                CodaSfIcon(glyph = CodaSfGlyph.Refresh, tint = spec.secondaryInk, size = 14.dp)
                            }
                        }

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

                if (library.syncing || library.failed) {
                    item(key = "profile-library-sync") { LibrarySyncStatus(library.syncing, spec) }
                }
                if (visiblePlaylists.isEmpty() && !library.syncing && !library.failed && loggedInPlatforms.any { it.hasLibrary }) {
                    item(key = "profile-playlists-zero") {
                        Text("暂无已同步的云端歌单，可点击右上角刷新重试", color = spec.secondaryInk, fontSize = 12.5.sp, modifier = Modifier.padding(vertical = 12.dp))
                    }
                }
                if (visiblePlaylists.isEmpty() && !library.syncing && loggedInPlatforms.none { it.hasLibrary }) {
                    item(key = "profile-playlists-empty") {
                        Row(
                            modifier = Modifier
                                .fillMaxWidth()
                                .clip(IosSquircleShape(16.dp))
                                .background(spec.surfaceCardBg)
                                .clickable { onChangeSubpage(ProfileSubpage.PLATFORM_MANAGER) }
                                .padding(horizontal = 16.dp, vertical = 16.dp),
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.SpaceBetween,
                        ) {
                            Column(modifier = Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                                Text("同步你的云端歌单", color = spec.foregroundInk, fontSize = 14.5.sp, fontWeight = FontWeight.SemiBold)
                                Text("登录音乐平台账号后自动展示", color = spec.secondaryInk, fontSize = 12.sp)
                            }
                            Spacer(modifier = Modifier.width(12.dp))
                            Box(
                                modifier = Modifier
                                    .clip(IosSquircleShape(99.dp))
                                    .background(spec.primaryCtaBg)
                                    .padding(horizontal = 13.dp, vertical = 7.dp),
                            ) {
                                Text("去登录", color = spec.primaryCtaFg, fontSize = 12.sp, fontWeight = FontWeight.SemiBold, maxLines = 1, softWrap = false)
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
                onAuthChanged(target.sourceId)
            },
        )
    }
}
