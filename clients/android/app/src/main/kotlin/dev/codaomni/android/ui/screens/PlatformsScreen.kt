// Android「我的」个人与音乐平台中心视图：整合听歌概览、我喜欢的音乐/最近播放/本地无损入口、社区插件按需下载、账号同步与设置子页。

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
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.rememberLazyListState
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
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.codaomni.android.playback.OemMediaCompat
import dev.codaomni.android.ui.components.CodaSfGlyph
import dev.codaomni.android.ui.components.CodaSfIcon
import dev.codaomni.android.ui.components.IosSquircleShape
import dev.codaomni.android.ui.components.LiquidGlassSpec
import dev.codaomni.android.ui.components.PlatformAccountCard
import dev.codaomni.android.ui.components.PlatformAuthDialog
import dev.codaomni.android.ui.components.PlatformsAdvancedSection
import dev.codaomni.android.ui.components.PluginHubCatalogCard
import dev.codaomni.android.ui.components.ProfileHeaderHubCard
import dev.codaomni.android.ui.components.ProfilePersonalAssetCard
import dev.codaomni.android.ui.components.ProfileSubpage
import dev.codaomni.android.ui.components.ProfileTrackCollectionSubpage
import dev.codaomni.android.ui.components.SyncLiquidGlassScroll
import dev.codaomni.android.ui.components.iosLiquidGlass
import dev.codaomni.android.ui.components.rememberPageScrollPadding
import dev.codaomni.android.ui.components.rememberPageTopInset
import dev.codaomni.shared.BootstrapCatalogModel
import dev.codaomni.shared.BridgeApiClient
import dev.codaomni.shared.ListeningRecordModel
import dev.codaomni.shared.ListeningReportModel
import dev.codaomni.shared.PlatformAccountModel
import dev.codaomni.shared.PluginSummaryModel
import dev.codaomni.shared.SongModel
import dev.codaomni.shared.connectBootstrapPlatforms
import dev.codaomni.shared.fetchAuthSummary
import dev.codaomni.shared.fetchBootstrap
import dev.codaomni.shared.fetchSourceLibraryLikedSongs
import dev.codaomni.shared.logoutAuth
import dev.codaomni.shared.setBootstrapConfig
import dev.codaomni.shared.uninstallPlugin
import kotlinx.coroutines.launch

@Composable
fun PlatformsScreen(
    bridge: BridgeApiClient,
    bridgeUrlInput: String,
    onBridgeUrlChange: (String) -> Unit,
    onConnectBridge: () -> Unit,
    plugins: List<PluginSummaryModel>,
    records: List<ListeningRecordModel>,
    localTracks: List<SongModel>,
    likedTracks: List<SongModel>,
    activeSongKey: String?,
    isPlaying: Boolean,
    syncStatus: String,
    loggedInAccount: PlatformAccountModel?,
    headerAvatarBmp: ImageBitmap?,
    isLight: Boolean,
    onPlayTracks: (List<SongModel>, Int, String?) -> Unit,
    onEnqueueNext: (SongModel) -> Unit,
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
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val spec = LiquidGlassSpec.of(isLight)
    var activeSubpage by remember { mutableStateOf(ProfileSubpage.NONE) }
    var hubUrlInput by remember { mutableStateOf(bridge.pluginEngine.getHubUrl()) }
    var hubCatalog by remember { mutableStateOf(BootstrapCatalogModel(false)) }
    var busyPluginId by remember { mutableStateOf<String?>(null) }
    var pluginUrlInput by remember { mutableStateOf("") }
    var lxScriptInput by remember { mutableStateOf("") }
    var platforms by remember { mutableStateOf<List<PlatformAccountModel>>(emptyList()) }
    var loginTarget by remember { mutableStateOf<PlatformAccountModel?>(null) }
    var showAdvanced by remember { mutableStateOf(false) }
    val oemProfile = remember { OemMediaCompat.detectOemProfile() }
    val notifGranted = OemMediaCompat.hasNotificationPermission(context)
    val batteryOk = OemMediaCompat.isIgnoringBatteryOptimizations(context)
    val report = remember(records) { ListeningReportModel.build(records) }
    val recentSongs = remember(records) {
        val seen = HashSet<String>()
        buildList {
            for (r in records.asReversed()) {
                val song = r.song
                if (song.id.isNotBlank() && seen.add(song.songKey)) add(song)
                if (size >= 40) break
            }
        }
    }

    BackHandler(enabled = activeSubpage != ProfileSubpage.NONE) {
        activeSubpage = ProfileSubpage.NONE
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
        platforms = bridge.fetchAuthSummary()
        hubCatalog = bridge.fetchBootstrap()
        if (hubCatalog.repoUrl.isNotBlank() && hubUrlInput.isBlank()) {
            hubUrlInput = hubCatalog.repoUrl
        }
    }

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
                    Row(
                        modifier = Modifier.clip(IosSquircleShape(99.dp)).background(spec.surfaceCardBg).clickable { activeSubpage = ProfileSubpage.NONE }.padding(horizontal = 12.dp, vertical = 7.dp),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(6.dp),
                    ) {
                        CodaSfIcon(glyph = CodaSfGlyph.ChevronLeft, tint = spec.foregroundInk, size = 14.dp, contentDescription = "返回我的")
                        Text("设置与关于", color = spec.foregroundInk, fontSize = 13.5.sp, fontWeight = FontWeight.SemiBold)
                    }
                    SettingsScreen(bridge = bridge, isLight = isLight, onRefreshBridge = onRefreshAll)
                }
                return@AnimatedContent
            }
            ProfileSubpage.LIKED -> {
                ProfileTrackCollectionSubpage(
                    title = "我喜欢的音乐", emptyTitle = "还没有收藏的曲目", emptyHint = "在正在播放页点击红心，或在下方登录平台账号后同步喜爱歌单。",
                    tracks = likedTracks, activeSongKey = activeSongKey, isPlaying = isPlaying, isLight = isLight,
                    onBack = { activeSubpage = ProfileSubpage.NONE }, onPlayTracks = onPlayTracks, onEnqueueNext = onEnqueueNext,
                )
                return@AnimatedContent
            }
            ProfileSubpage.RECENT -> {
                ProfileTrackCollectionSubpage(
                    title = "最近播放", emptyTitle = "暂无播放历史", emptyHint = "播放任意曲目后，听歌历史与统计将自动汇聚于此。",
                    tracks = recentSongs, activeSongKey = activeSongKey, isPlaying = isPlaying, isLight = isLight,
                    onBack = { activeSubpage = ProfileSubpage.NONE }, onPlayTracks = onPlayTracks, onEnqueueNext = onEnqueueNext,
                )
                return@AnimatedContent
            }
            ProfileSubpage.LOCAL -> {
                ProfileTrackCollectionSubpage(
                    title = "本地无损", emptyTitle = "暂未导入本地音频", emptyHint = "支持 FLAC / WAV / ALAC / MP3 / M4A 等本机无损离线音频。",
                    tracks = localTracks, activeSongKey = activeSongKey, isPlaying = isPlaying, isLight = isLight, showImportAction = true,
                    onBack = { activeSubpage = ProfileSubpage.NONE }, onImportLocalAudio = onImportLocalAudio, onPlayTracks = onPlayTracks, onEnqueueNext = onEnqueueNext,
                )
                return@AnimatedContent
            }
            ProfileSubpage.NONE -> Unit
        }

        val loggedInCount = platforms.count { it.loggedIn }
        val listState = rememberLazyListState()
        SyncLiquidGlassScroll(listState)
        val scrollPadding = rememberPageScrollPadding()

        LazyColumn(
            state = listState,
            modifier = Modifier.fillMaxSize(),
            contentPadding = scrollPadding,
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            item(key = "mobile-hub-card") {
                ProfileHeaderHubCard(
                    loggedInAccount = loggedInAccount,
                    headerAvatarBmp = headerAvatarBmp,
                    loggedInCount = loggedInCount,
                    installedPlatformCount = platforms.size,
                    likedCount = likedTracks.size,
                    romName = oemProfile.romName,
                    notifGranted = notifGranted,
                    batteryOk = batteryOk,
                    isLight = isLight,
                    spec = spec,
                    primaryBtnColors = primaryBtnColors,
                    secondaryBtnColors = secondaryBtnColors,
                    onImportLocalAudio = onImportLocalAudio,
                    onRefreshAll = {
                        onRefreshAll()
                        onStatusMessage("已刷新全平台推荐与歌单数据")
                    },
                    onOpenSettings = { activeSubpage = ProfileSubpage.SETTINGS },
                    onOpenNotificationSettings = { OemMediaCompat.openNotificationSettings(context) },
                    onOpenBatterySettings = { OemMediaCompat.openBatteryOptimizationSettings(context) },
                )
            }

            item(key = "personal-assets") {
                ProfilePersonalAssetCard(
                    report = report,
                    likedCount = likedTracks.size,
                    recentCount = recentSongs.size,
                    localCount = localTracks.size,
                    isLight = isLight,
                    spec = spec,
                    onOpenSubpage = { activeSubpage = it },
                )
            }

            item(key = "plugin-hub-catalog") {
                PluginHubCatalogCard(
                    hubUrlInput = hubUrlInput,
                    onHubUrlChange = { hubUrlInput = it },
                    catalog = hubCatalog,
                    busyPluginId = busyPluginId,
                    isLight = isLight,
                    spec = spec,
                    fieldColors = fieldColors,
                    primaryBtnColors = primaryBtnColors,
                    secondaryBtnColors = secondaryBtnColors,
                    onRefreshDiscovery = {
                        scope.launch {
                            busyPluginId = "__refresh__"
                            hubCatalog = bridge.fetchBootstrap(refresh = true)
                            onStatusMessage("已刷新「${hubCatalog.catalogName}」，发现 ${hubCatalog.items.size} 个扩展")
                            busyPluginId = null
                        }
                    },
                    onConnectHub = {
                        scope.launch {
                            busyPluginId = "__hub__"
                            runCatching { bridge.setBootstrapConfig(hubUrlInput.trim()) }
                                .onSuccess { res ->
                                    hubCatalog = res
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
                                    hubCatalog = res
                                    hubUrlInput = ""
                                    onStatusMessage("已恢复社区自动发现，发现 ${res.items.size} 个扩展")
                                }
                                .onFailure { onStatusMessage("恢复自动发现失败：${it.message}") }
                            busyPluginId = null
                        }
                    },
                    onDownloadAll = {
                        val pending = hubCatalog.items.filter { !it.installed || it.updateAvailable }
                        if (pending.isEmpty()) return@PluginHubCatalogCard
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
                                hubCatalog = bridge.fetchBootstrap()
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
                                hubCatalog = bridge.fetchBootstrap()
                                onAuthChanged()
                                onRefreshAll()
                                onStatusMessage("「${entry.name}」已下载并在本机沙盒激活")
                            }.onFailure { onStatusMessage("下载「${entry.name}」失败：${it.message}") }
                            busyPluginId = null
                        }
                    },
                    onUninstallOne = { entry ->
                        scope.launch {
                            busyPluginId = entry.id
                            if (bridge.uninstallPlugin(entry.id)) {
                                platforms = bridge.fetchAuthSummary()
                                hubCatalog = bridge.fetchBootstrap()
                                onAuthChanged()
                                onRefreshAll()
                                onStatusMessage("已卸载「${entry.name}」")
                            }
                            busyPluginId = null
                        }
                    },
                )
            }

            if (platforms.isNotEmpty()) {
                item(key = "platforms") {
                    Column(
                        modifier = Modifier
                            .fillMaxWidth()
                            .iosLiquidGlass(
                                cornerRadius = 18.dp,
                                tintAlpha = if (isLight) 0.80f else 0.36f,
                                elevation = if (isLight) 8.dp else 6.dp,
                                isLight = isLight,
                            )
                            .padding(14.dp),
                        verticalArrangement = Arrangement.spacedBy(10.dp),
                    ) {
                        Text(
                            text = "已下载的音乐平台与账号 (${platforms.size})",
                            color = spec.foregroundInk,
                            fontWeight = FontWeight.Bold,
                            fontSize = 14.5.sp,
                        )
                        Text(
                            text = "免登录即可浏览与播放公开音源，登录后同步个人歌单与权限内音质，可随时卸载。",
                            color = spec.secondaryInk,
                            fontSize = 11.5.sp,
                        )
                        platforms.forEach { pf ->
                            PlatformAccountCard(
                                pf = pf,
                                spec = spec,
                                primaryBtnColors = primaryBtnColors,
                                secondaryBtnColors = secondaryBtnColors,
                                onLoginClick = { loginTarget = pf },
                                onSyncLikedClick = {
                                    scope.launch {
                                        val liked = bridge.fetchSourceLibraryLikedSongs(pf.sourceId)
                                        onImportLikedSongs(liked)
                                        onStatusMessage("已同步「${pf.name}」喜欢曲目 ${liked.size} 首")
                                    }
                                },
                                onLogoutClick = {
                                    scope.launch {
                                        bridge.logoutAuth(pf.sourceId)
                                        platforms = bridge.fetchAuthSummary()
                                        onAuthChanged()
                                        onStatusMessage("已退出「${pf.name}」账号")
                                    }
                                },
                                onUninstallClick = {
                                    scope.launch {
                                        if (bridge.uninstallPlugin(pf.pluginId)) {
                                            platforms = bridge.fetchAuthSummary()
                                            hubCatalog = bridge.fetchBootstrap()
                                            onAuthChanged()
                                            onRefreshAll()
                                            onStatusMessage("已卸载「${pf.name}」")
                                        }
                                    }
                                },
                            )
                        }
                    }
                }
            }

            item(key = "advanced-toggle") {
                Button(
                    onClick = { showAdvanced = !showAdvanced },
                    shape = IosSquircleShape(99.dp),
                    colors = secondaryBtnColors,
                ) {
                    Text(if (showAdvanced) "收起高级扩展与跨端同步 ▴" else "高级扩展与跨端同步（可选） ▾", fontSize = 12.sp)
                }
            }

            if (showAdvanced) {
                item(key = "advanced-bridge") {
                    PlatformsAdvancedSection(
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
                        onPushSync = onPushSync,
                        onPullSync = onPullSync,
                        onInstallPluginUrl = onInstallPluginUrl,
                        onInstallLxScript = onInstallLxScript,
                        onTogglePluginMode = onTogglePluginMode,
                    )
                }
            }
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
