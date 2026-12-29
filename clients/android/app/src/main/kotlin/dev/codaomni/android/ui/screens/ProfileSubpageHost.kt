// 独立于底部标签的二级子页宿主：承载抽屉与「我的」入口页，按返回直接恢复来源标签。

package dev.codaomni.android.ui.screens

import androidx.activity.compose.BackHandler
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInHorizontally
import androidx.compose.animation.slideOutHorizontally
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import dev.codaomni.android.ui.components.ProfileSubpageHeader
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import dev.codaomni.android.AppFeedState
import dev.codaomni.android.ui.components.LiquidGlassSpec
import dev.codaomni.android.ui.components.PlatformAuthContent
import dev.codaomni.android.ui.components.LocalHomeMenu
import androidx.compose.runtime.CompositionLocalProvider
import dev.codaomni.android.ui.components.ProfileSubpage
import dev.codaomni.android.ui.components.ProfileTrackCollectionSubpage
import dev.codaomni.android.ui.components.pageBackground
import dev.codaomni.shared.BridgeApiClient
import dev.codaomni.shared.ListeningRecordModel
import dev.codaomni.shared.PlatformAccountModel
import dev.codaomni.shared.PluginRepoEntryModel
import dev.codaomni.shared.PluginSummaryModel
import dev.codaomni.shared.SongModel
import dev.codaomni.shared.fetchAccountLibrary
import dev.codaomni.shared.logoutAuth
import dev.codaomni.shared.setBootstrapConfig
import dev.codaomni.shared.togglePlatform
import dev.codaomni.shared.uninstallPlugin
import kotlinx.coroutines.launch

@Composable
internal fun ProfileSubpageHost(
    bridge: BridgeApiClient,
    feedState: AppFeedState,
    platforms: List<PlatformAccountModel>,
    activeSubpage: ProfileSubpage,
    onClose: () -> Unit,
    bridgeUrlInput: String,
    onBridgeUrlChange: (String) -> Unit,
    onConnectBridge: () -> Unit,
    plugins: List<PluginSummaryModel>,
    localTracks: List<SongModel>,
    recentTracks: List<SongModel>,
    listeningRecords: List<ListeningRecordModel> = emptyList(),
    activeSongKey: String?,
    isPlaying: Boolean,
    syncStatus: String,
    isLight: Boolean,
    onPlayTracks: (List<SongModel>, Int, String?) -> Unit,
    onEnqueueNext: (SongModel) -> Unit,
    onStatusMessage: (String) -> Unit,
    onAuthChanged: (String?) -> Unit,
    onImportLocalAudio: () -> Unit,
    onRefreshAll: () -> Unit,
    onOrderChanged: () -> Unit,
    onPullSync: () -> Unit,
) {
    val scope = rememberCoroutineScope()
    val spec = LiquidGlassSpec.of(isLight)
    var hubUrlInput by remember(bridge.baseUrl) { mutableStateOf(if (bridge.remoteBridgeOnline) "" else bridge.pluginEngine.getHubUrl()) }
    var pluginUrlInput by remember { mutableStateOf("") }
    var lxScriptInput by remember { mutableStateOf("") }
    val library = feedState.library
    val listing = library.listing
    var showAdvanced by remember { mutableStateOf(false) }
    val hubCatalog = feedState.hubCatalog

    DisposableEffect(Unit) {
        onDispose { feedState.hubBusy = null }
    }

    var quality by remember(activeSubpage) { mutableStateOf(false) }
    val screen = if (quality) ProfileSubpage.PLATFORM_MANAGER else activeSubpage
    val back = { if (quality) quality = false else onClose() }
    BackHandler(enabled = activeSubpage != ProfileSubpage.NONE) { back() }

    LaunchedEffect(screen, bridge.baseUrl, bridge.remoteBridgeOnline) {
        if (screen != ProfileSubpage.PLATFORM_MANAGER) return@LaunchedEffect
        val cat = feedState.loadCatalog(bridge)
        if (cat.repoUrl.isNotBlank() && hubUrlInput.isBlank()) hubUrlInput = cat.repoUrl
    }

    fun download(entries: List<PluginRepoEntryModel>) {
        scope.launch {
            val result = feedState.installPackages(bridge, entries) ?: return@launch
            if (result.completed > 0) onAuthChanged(null)
            onStatusMessage("已完成 ${result.completed}/${result.total}，失败 ${result.failures.size}")
        }
    }

    AnimatedContent(
        targetState = screen,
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
        if (subpage == ProfileSubpage.NONE) return@AnimatedContent
        Box(
            modifier = Modifier
                .fillMaxSize()
                .pageBackground(spec)
                .clickable(
                    interactionSource = remember { MutableInteractionSource() },
                    indication = null,
                    onClick = {},
                )
                .padding(horizontal = 16.dp),
        ) {
            when (subpage) {
                ProfileSubpage.SETTINGS -> Column {
                    val menu = LocalHomeMenu.current
                    CompositionLocalProvider(LocalHomeMenu provides menu.copy(sources = { quality = true })) {
                        SettingsScreen(bridge, isLight, onRefreshAll, onClose)
                    }
                }

                ProfileSubpage.LIKED -> {
                    var count by remember(listing) { mutableStateOf(50) }
                    val visible = remember(listing, count) { listing.visible(count) }
                    key(library.sort) {
                        ProfileTrackCollectionSubpage(
                            title = "我喜欢的",
                            emptyTitle = "还没有收藏的歌曲",
                            emptyHint = "在播放页点亮红心，或登录音乐平台同步喜爱曲目",
                            tracks = visible,
                            activeSongKey = activeSongKey,
                            isPlaying = isPlaying,
                            isLight = isLight,
                            spec = spec,
                            onBack = back,
                            onPlayTrack = { idx -> onPlayTracks(listing.all, idx, null) },
                            onMore = if (visible.size < listing.total) ({ count += 50 }) else null,
                            headerContent = {
                                LikeControls(library, spec, visible.size, { onPlayTracks(listing.all, 0, null) }) { id ->
                                    scope.launch { library.sync(library.beginSync(), platforms, id, load = bridge::fetchAccountLibrary) }
                                }
                                LikedLibraryHeader(library, spec)
                            },
                            onEnqueueNext = onEnqueueNext,
                        )
                    }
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
                        onBack = back,
                        onPlayTrack = { idx -> onPlayTracks(recentTracks, idx, null) },
                        onEnqueueNext = onEnqueueNext,
                    )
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
                        onBack = back,
                        onPlayTrack = { idx -> onPlayTracks(localTracks, idx, null) },
                        onEnqueueNext = onEnqueueNext,
                        onImportLocal = onImportLocalAudio,
                    )
                }

                ProfileSubpage.REPORT -> {
                    ListeningReportSubpage(
                        records = listeningRecords,
                        recentTracks = recentTracks,
                        activeSongKey = activeSongKey,
                        isPlaying = isPlaying,
                        isLight = isLight,
                        spec = spec,
                        onBack = back,
                        onPlayTrack = { idx -> onPlayTracks(recentTracks, idx, null) },
                        onEnqueueNext = onEnqueueNext,
                    )
                }

                ProfileSubpage.PLATFORM_MANAGER -> {
                    PlatformManagerSubpage(
                        hubUrlInput = hubUrlInput,
                        onHubUrlChange = { hubUrlInput = it },
                        hubCatalog = hubCatalog,
                        platforms = platforms,
                        busyPluginId = feedState.hubBusy,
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
                        onBack = back,
                        onRefreshDiscovery = {
                            scope.launch {
                                feedState.hubBusy = "__refresh__"
                                try {
                                    onStatusMessage(feedState.loadCatalog(bridge, true).feedback)
                                } finally {
                                    feedState.hubBusy = null
                                }
                            }
                        },
                        onConnectHub = {
                            scope.launch {
                                feedState.hubBusy = "__hub__"
                                feedState.catalogRevision++
                                feedState.download = null
                                runCatching { bridge.setBootstrapConfig(hubUrlInput.trim()) }
                                    .onSuccess { res ->
                                        feedState.hubCatalog = res
                                        feedState.hubCatalogInitialized = true
                                        if (res.repoUrl.isNotBlank()) hubUrlInput = res.repoUrl
                                        onStatusMessage(res.feedback)
                                    }
                                    .onFailure { onStatusMessage("连接自定义源失败：${it.message ?: "请检查网络与地址"}") }
                                feedState.hubBusy = null
                            }
                        },
                        onResetDiscovery = {
                            scope.launch {
                                feedState.hubBusy = "__hub__"
                                feedState.catalogRevision++
                                feedState.download = null
                                runCatching { bridge.setBootstrapConfig("", reset = true) }
                                    .onSuccess { res ->
                                        feedState.hubCatalog = res
                                        feedState.hubCatalogInitialized = true
                                        hubUrlInput = ""
                                        onStatusMessage(res.feedback)
                                    }
                                    .onFailure { onStatusMessage("恢复自动发现失败：${it.message}") }
                                feedState.hubBusy = null
                            }
                        },
                        bridge = bridge,
                        progress = feedState.download,
                        messages = library.messages,
                        onMove = { id, index ->
                            bridge.pluginEngine.preferences.move(platforms.map { it.sourceId }, id, index)
                            onOrderChanged()
                        },
                        onToggle = { pf ->
                            scope.launch {
                                if (bridge.togglePlatform(pf.sourceId, !pf.enabled)) onAuthChanged(pf.sourceId)
                                else onStatusMessage("切换失败，请重试")
                            }
                        },
                        onDownloadAll = { download(hubCatalog.items.filter { !it.installed || it.updateAvailable }) },
                        onRetry = {
                            val failedIds = feedState.download?.failures.orEmpty().map { it.id }
                            download(hubCatalog.items.filter { it.id in failedIds && (!it.installed || it.updateAvailable) })
                        },
                        onDownloadOne = { download(listOf(it)) },
                        loginContent = { target, close ->
                            PlatformAuthContent(bridge, target, isLight) { nick ->
                                close()
                                onStatusMessage("已登录「${target.name}」（$nick）")
                                onAuthChanged(target.sourceId)
                            }
                        },
                        onSyncLikedAccount = { pf ->
                            if (!library.syncing) scope.launch {
                                val ticket = library.beginSync()
                                library.sync(ticket, platforms, pf.sourceId, load = bridge::fetchAccountLibrary)
                                if (library.isCurrent(ticket)) {
                                    onStatusMessage(library.messages[pf.sourceId] ?: "资料库同步失败")
                                }
                            }
                        },
                        onLogoutAccount = { pf ->
                            scope.launch {
                                feedState.hubBusy = pf.pluginId
                                if (bridge.logoutAuth(pf.sourceId)) {
                                    onAuthChanged(pf.sourceId)
                                    onStatusMessage("已退出「${pf.name}」账号")
                                } else {
                                    onStatusMessage("退出失败，请重试")
                                }
                                feedState.hubBusy = null
                            }
                        },
                        onUninstallById = { pluginId, name ->
                            scope.launch {
                                feedState.hubBusy = pluginId
                                if (bridge.uninstallPlugin(pluginId)) {
                                    onAuthChanged(null)
                                    feedState.loadCatalog(bridge)
                                    onStatusMessage("已卸载「$name」")
                                }
                                feedState.hubBusy = null
                            }
                        },
                        onPushSync = {
                            scope.launch {
                                val msg = if (bridge.pushSyncSnapshot(library.local)) "已推送 ${library.local.size} 首本机收藏" else "需先连接自托管 Bridge 服务才可跨端同步"
                                onStatusMessage(msg)
                            }
                        },
                        onPullSync = onPullSync,
                        onInstallPluginUrl = { url ->
                            scope.launch {
                                if (bridge.installPluginFromUrl(url)) onAuthChanged(null)
                            }
                        },
                        onTogglePluginMode = { p ->
                            val nextMode = if (p.mode == "enabled") "match-only" else "enabled"
                            scope.launch {
                                if (bridge.setPluginMode(p.id, nextMode)) onAuthChanged(null)
                            }
                        },
                    )
                }

                ProfileSubpage.NONE -> Unit
            }
        }
    }
}
