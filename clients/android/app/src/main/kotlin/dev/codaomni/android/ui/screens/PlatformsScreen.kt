// Android 平台与个人中心视图：统一聚合账号头像、插件中心按需下载、本地导入、全源刷新、已下载平台登录与设置子页。

package dev.codaomni.android.ui.screens

import androidx.activity.compose.BackHandler
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInHorizontally
import androidx.compose.animation.slideOutHorizontally
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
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
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.ArrowBack
import androidx.compose.material.icons.automirrored.rounded.KeyboardArrowRight
import androidx.compose.material.icons.rounded.Refresh
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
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
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.codaomni.android.playback.OemMediaCompat
import dev.codaomni.android.ui.components.CodaIcon
import dev.codaomni.android.ui.components.CodaIconKind
import dev.codaomni.android.ui.components.IosSquircleShape
import dev.codaomni.android.ui.components.LiquidGlassSpec
import dev.codaomni.android.ui.components.PlatformAccountCard
import dev.codaomni.android.ui.components.PlatformAuthDialog
import dev.codaomni.android.ui.components.PlatformsAdvancedSection
import dev.codaomni.android.ui.components.PluginHubCatalogCard
import dev.codaomni.android.ui.components.QuickToolTile
import dev.codaomni.android.ui.components.SyncLiquidGlassScroll
import dev.codaomni.android.ui.components.iosLiquidGlass
import dev.codaomni.android.ui.components.rememberPageScrollPadding
import dev.codaomni.android.ui.components.rememberPageTopInset
import dev.codaomni.shared.BootstrapCatalogModel
import dev.codaomni.shared.BridgeApiClient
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
    likedCount: Int,
    syncStatus: String,
    loggedInAccount: PlatformAccountModel?,
    headerAvatarBmp: ImageBitmap?,
    isLight: Boolean,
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
    var settingsOpen by remember { mutableStateOf(false) }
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

    BackHandler(enabled = settingsOpen) {
        settingsOpen = false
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
        targetState = settingsOpen,
        transitionSpec = {
            if (targetState) {
                (slideInHorizontally(tween(240)) { it / 3 } + fadeIn(tween(200))) togetherWith
                    (slideOutHorizontally(tween(200)) { -it / 5 } + fadeOut(tween(150)))
            } else {
                (slideInHorizontally(tween(220)) { -it / 4 } + fadeIn(tween(180))) togetherWith
                    (slideOutHorizontally(tween(220)) { it / 3 } + fadeOut(tween(160)))
            }
        },
        label = "platformsSettingsNav",
    ) { inSettings ->
        if (inSettings) {
            val topInset = rememberPageTopInset()
            Column(
                modifier = Modifier.fillMaxSize().padding(top = topInset),
                verticalArrangement = Arrangement.spacedBy(12.dp),
            ) {
                Row(
                    modifier = Modifier
                        .clip(IosSquircleShape(99.dp))
                        .background(spec.surfaceCardBg)
                        .clickable { settingsOpen = false }
                        .padding(horizontal = 12.dp, vertical = 7.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(6.dp),
                ) {
                    Icon(
                        imageVector = Icons.AutoMirrored.Rounded.ArrowBack,
                        contentDescription = "返回平台",
                        tint = spec.foregroundInk,
                        modifier = Modifier.size(16.dp),
                    )
                    Text(
                        text = "设置与关于",
                        color = spec.foregroundInk,
                        fontSize = 13.5.sp,
                        fontWeight = FontWeight.SemiBold,
                    )
                }
                SettingsScreen(
                    bridge = bridge,
                    isLight = isLight,
                    onRefreshBridge = onRefreshAll,
                )
            }
            return@AnimatedContent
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
                Column(
                    modifier = Modifier
                        .fillMaxWidth()
                        .iosLiquidGlass(
                            cornerRadius = 20.dp,
                            tintAlpha = if (isLight) 0.84f else 0.40f,
                            elevation = if (isLight) 10.dp else 8.dp,
                            isLight = isLight,
                        )
                        .padding(14.dp),
                    verticalArrangement = Arrangement.spacedBy(12.dp),
                ) {
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(12.dp),
                    ) {
                        Box(
                            modifier = Modifier
                                .size(46.dp)
                                .clip(CircleShape)
                                .background(spec.inputBg),
                            contentAlignment = Alignment.Center,
                        ) {
                            if (headerAvatarBmp != null) {
                                Image(
                                    bitmap = headerAvatarBmp,
                                    contentDescription = loggedInAccount?.nickname ?: "账号",
                                    contentScale = ContentScale.Crop,
                                    modifier = Modifier.fillMaxSize(),
                                )
                            } else if (loggedInAccount != null) {
                                Text(
                                    text = loggedInAccount.nickname.take(1).uppercase().ifEmpty { "乐" },
                                    color = spec.foregroundInk,
                                    fontSize = 18.sp,
                                    fontWeight = FontWeight.Bold,
                                )
                            } else {
                                CodaIcon(kind = CodaIconKind.Platforms, tint = spec.secondaryInk, size = 22.dp)
                            }
                        }
                        Column(modifier = Modifier.weight(1f)) {
                            Text(
                                text = loggedInAccount?.nickname?.ifBlank { "已登录听友" } ?: "访客畅听模式",
                                color = spec.foregroundInk,
                                fontSize = 16.sp,
                                fontWeight = FontWeight.Bold,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                            )
                            Text(
                                text = if (loggedInCount > 0) {
                                    "已连接 $loggedInCount 个音乐平台 · 喜爱 $likedCount 首"
                                } else if (platforms.isNotEmpty()) {
                                    "已下载 ${platforms.size} 个平台插件 · 登录可同步个人歌单"
                                } else {
                                    "纯净播放器 · 在下方插件中心按需点击下载平台"
                                },
                                color = spec.secondaryInk,
                                fontSize = 12.sp,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                            )
                        }
                    }

                    HorizontalDivider(color = spec.dividerColor, thickness = 0.7.dp)

                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                    ) {
                        QuickToolTile(
                            label = "导入本地音频",
                            spec = spec,
                            modifier = Modifier.weight(1f),
                            onClick = onImportLocalAudio,
                        ) {
                            CodaIcon(kind = CodaIconKind.LocalMusic, tint = spec.foregroundInk, size = 18.dp)
                        }
                        QuickToolTile(
                            label = "刷新全源",
                            spec = spec,
                            modifier = Modifier.weight(1f),
                            onClick = {
                                onRefreshAll()
                                onStatusMessage("已刷新全平台推荐与歌单数据")
                            },
                        ) {
                            Icon(
                                imageVector = Icons.Rounded.Refresh,
                                contentDescription = "刷新",
                                tint = if (isLight) Color(0xFF15803D) else Color(0xFF4ADE80),
                                modifier = Modifier.size(18.dp),
                            )
                        }
                    }

                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .clip(IosSquircleShape(14.dp))
                            .background(spec.surfaceCardBg)
                            .clickable { settingsOpen = true }
                            .padding(horizontal = 12.dp, vertical = 11.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        CodaIcon(kind = CodaIconKind.Settings, tint = spec.foregroundInk, size = 18.dp)
                        Spacer(modifier = Modifier.width(10.dp))
                        Column(modifier = Modifier.weight(1f)) {
                            Text(
                                text = "设置与关于",
                                color = spec.foregroundInk,
                                fontSize = 13.5.sp,
                                fontWeight = FontWeight.SemiBold,
                            )
                            Text(
                                text = "${oemProfile.romName} · 版本检查与系统播控适配",
                                color = spec.secondaryInk,
                                fontSize = 11.sp,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                            )
                        }
                        Icon(
                            imageVector = Icons.AutoMirrored.Rounded.KeyboardArrowRight,
                            contentDescription = "进入设置",
                            tint = spec.mutedInk,
                            modifier = Modifier.size(18.dp),
                        )
                    }

                    if (!notifGranted || !batteryOk) {
                        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                            if (!notifGranted) {
                                Button(
                                    onClick = { OemMediaCompat.openNotificationSettings(context) },
                                    shape = IosSquircleShape(99.dp),
                                    colors = primaryBtnColors,
                                ) { Text("开启通知/灵动岛", fontSize = 11.5.sp, fontWeight = FontWeight.SemiBold) }
                            }
                            if (!batteryOk) {
                                Button(
                                    onClick = { OemMediaCompat.openBatteryOptimizationSettings(context) },
                                    shape = IosSquircleShape(99.dp),
                                    colors = secondaryBtnColors,
                                ) { Text("后台防杀白名单", fontSize = 11.5.sp) }
                            }
                        }
                    }
                }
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
                        likedCount = likedCount,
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
