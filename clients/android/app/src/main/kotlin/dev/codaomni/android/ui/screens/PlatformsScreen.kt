// Android 平台账号中心、网关设置、洛雪脚本导入与开放跨端同步面板（全面适配深浅液态玻璃）。

package dev.codaomni.android.ui.screens

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Checkbox
import androidx.compose.material3.CheckboxDefaults
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.OutlinedTextFieldDefaults
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.codaomni.android.playback.OemMediaCompat
import dev.codaomni.android.ui.components.IosSquircleShape
import dev.codaomni.android.ui.components.LiquidGlassSpec
import dev.codaomni.android.ui.components.PlatformAccountCard
import dev.codaomni.android.ui.components.PlatformAuthDialog
import dev.codaomni.android.ui.components.iosLiquidGlass
import dev.codaomni.shared.BridgeApiClient
import dev.codaomni.shared.PlatformAccountModel
import dev.codaomni.shared.PluginRepoEntryModel
import dev.codaomni.shared.PluginSummaryModel
import dev.codaomni.shared.SongModel
import dev.codaomni.shared.connectBootstrapPlatforms
import dev.codaomni.shared.fetchAuthSummary
import dev.codaomni.shared.fetchBootstrap
import dev.codaomni.shared.fetchSourceLibraryLikedSongs
import dev.codaomni.shared.logoutAuth
import dev.codaomni.shared.setBootstrapConfig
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
    isLight: Boolean,
    onStatusMessage: (String) -> Unit,
    onAuthChanged: () -> Unit,
    onImportLikedSongs: (List<SongModel>) -> Unit,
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
    var pluginUrlInput by remember { mutableStateOf("") }
    var repoUrlInput by remember { mutableStateOf("") }
    var lxScriptInput by remember { mutableStateOf("") }
    var platforms by remember { mutableStateOf<List<PlatformAccountModel>>(emptyList()) }
    var loginTarget by remember { mutableStateOf<PlatformAccountModel?>(null) }
    var catalogName by remember { mutableStateOf("云端音乐平台") }
    var repoItems by remember { mutableStateOf<List<PluginRepoEntryModel>>(emptyList()) }
    var showAdvanced by remember { mutableStateOf(false) }
    val selectedRepoIds = remember { mutableStateListOf<String>() }
    val oemProfile = remember { OemMediaCompat.detectOemProfile() }
    val osBadge = remember { OemMediaCompat.systemOsBadge() }
    val notifGranted = OemMediaCompat.hasNotificationPermission(context)
    val batteryOk = OemMediaCompat.isIgnoringBatteryOptimizations(context)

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
        val boot = bridge.fetchBootstrap()
        if (boot.catalogName.isNotBlank()) catalogName = boot.catalogName
        if (boot.items.isNotEmpty()) {
            repoItems = boot.items
            if (selectedRepoIds.isEmpty()) selectedRepoIds.addAll(boot.items.map { it.id })
        }
    }

    LazyColumn(
        modifier = Modifier.fillMaxSize(),
        contentPadding = PaddingValues(top = 4.dp, bottom = 18.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        item(key = "oem-status") {
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .iosLiquidGlass(
                        cornerRadius = 18.dp,
                        tintAlpha = if (isLight) 0.80f else 0.36f,
                        elevation = if (isLight) 8.dp else 6.dp,
                        isLight = isLight,
                    )
                    .padding(horizontal = 14.dp, vertical = 12.dp),
                verticalArrangement = Arrangement.spacedBy(6.dp),
            ) {
                Text(osBadge, color = spec.foregroundInk, fontWeight = FontWeight.SemiBold, fontSize = 12.5.sp)
                Text(
                    text = if (notifGranted && batteryOk) {
                        "系统原生播控、锁屏大封面与灵动岛/原子岛已全部就绪"
                    } else {
                        oemProfile.keepAliveHint
                    },
                    color = if (notifGranted && batteryOk) {
                        if (isLight) Color(0xFF15803D) else Color(0xFF4ADE80)
                    } else {
                        if (isLight) Color(0xFFB45309) else Color(0xFFFBBF24)
                    },
                    fontSize = 11.5.sp,
                )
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
                        text = "已接入平台与账号 (${platforms.size})",
                        color = spec.foregroundInk,
                        fontWeight = FontWeight.Bold,
                        fontSize = 14.5.sp,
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
                        )
                    }
                }
            }
        }

        item(key = "catalog") {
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
                verticalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                Text(
                    text = if (repoItems.isEmpty()) "选择想听的音乐平台" else "可接入的音乐平台 · $catalogName",
                    color = spec.foregroundInk,
                    fontWeight = FontWeight.SemiBold,
                    fontSize = 14.sp,
                )
                if (repoItems.isEmpty()) {
                    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        OutlinedTextField(
                            value = repoUrlInput,
                            onValueChange = { repoUrlInput = it },
                            placeholder = { Text("默认云端平台目录地址（绑定一次自动热更新）") },
                            modifier = Modifier.weight(1f),
                            singleLine = true,
                            shape = IosSquircleShape(14.dp),
                            colors = fieldColors,
                        )
                        Button(
                            onClick = {
                                val url = repoUrlInput.trim()
                                if (url.isNotEmpty()) {
                                    scope.launch {
                                        val res = bridge.setBootstrapConfig(url)
                                        if (res != null) {
                                            catalogName = res.catalogName
                                            repoItems = res.items
                                            repoUrlInput = ""
                                            selectedRepoIds.clear()
                                            selectedRepoIds.addAll(res.items.map { it.id })
                                            onStatusMessage("已同步「${res.catalogName}」共 ${res.items.size} 个平台")
                                        }
                                    }
                                }
                            },
                            shape = IosSquircleShape(99.dp),
                            colors = primaryBtnColors,
                        ) { Text("同步", fontSize = 12.sp, fontWeight = FontWeight.SemiBold) }
                    }
                } else {
                    repoItems.forEach { entry ->
                        val checked = entry.installed || entry.id in selectedRepoIds
                        Row(verticalAlignment = Alignment.CenterVertically) {
                            Checkbox(
                                checked = checked,
                                onCheckedChange = {
                                    if (it && entry.id !in selectedRepoIds) selectedRepoIds.add(entry.id)
                                    else selectedRepoIds.remove(entry.id)
                                },
                                colors = CheckboxDefaults.colors(
                                    checkedColor = spec.primaryCtaBg,
                                    checkmarkColor = spec.primaryCtaFg,
                                    uncheckedColor = spec.mutedInk,
                                ),
                            )
                            Column {
                                Text(entry.name, color = spec.foregroundInk, fontSize = 13.sp, fontWeight = FontWeight.Medium)
                                Text(
                                    if (entry.installed) "已接入 · 访客音源就绪" else entry.description,
                                    color = spec.secondaryInk,
                                    fontSize = 11.sp,
                                )
                            }
                        }
                    }
                    Button(
                        onClick = {
                            scope.launch {
                                val cnt = bridge.connectBootstrapPlatforms(selectedRepoIds.toList())
                                onRefreshAll()
                                platforms = bridge.fetchAuthSummary()
                                onAuthChanged()
                                val boot = bridge.fetchBootstrap()
                                if (boot.items.isNotEmpty()) repoItems = boot.items
                                onStatusMessage("已接入 $cnt 个音乐平台，访客音源已就绪")
                            }
                        },
                        shape = IosSquircleShape(99.dp),
                        colors = primaryBtnColors,
                    ) { Text("开始听歌（接入所选 ${selectedRepoIds.size} 个平台）", fontSize = 12.sp, fontWeight = FontWeight.SemiBold) }
                }
            }
        }

        item(key = "advanced-toggle") {
            Button(
                onClick = { showAdvanced = !showAdvanced },
                shape = IosSquircleShape(99.dp),
                colors = secondaryBtnColors,
            ) {
                Text(if (showAdvanced) "收起高级扩展与手动配置 ▴" else "高级扩展与手动配置 ▾", fontSize = 12.sp)
            }
        }

        if (showAdvanced) {
            item(key = "advanced-bridge") {
                Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        OutlinedTextField(
                            value = bridgeUrlInput,
                            onValueChange = onBridgeUrlChange,
                            placeholder = { Text("自托管 Bridge 地址") },
                            modifier = Modifier.weight(1f),
                            singleLine = true,
                            shape = IosSquircleShape(14.dp),
                            colors = fieldColors,
                        )
                        Button(
                            onClick = onConnectBridge,
                            shape = IosSquircleShape(99.dp),
                            colors = primaryBtnColors,
                        ) { Text("连接", fontWeight = FontWeight.SemiBold) }
                    }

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
                    ) {
                        Text("开放跨端同步", color = spec.foregroundInk, fontWeight = FontWeight.SemiBold, fontSize = 14.sp)
                        if (syncStatus.isNotEmpty()) {
                            Text(syncStatus, color = spec.secondaryInk, fontSize = 11.5.sp)
                        }
                        Spacer(modifier = Modifier.height(8.dp))
                        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                            Button(
                                onClick = onPushSync,
                                shape = IosSquircleShape(99.dp),
                                colors = primaryBtnColors,
                            ) { Text("推送喜欢 ($likedCount)", fontSize = 12.sp, fontWeight = FontWeight.SemiBold) }
                            Button(
                                onClick = onPullSync,
                                shape = IosSquircleShape(99.dp),
                                colors = secondaryBtnColors,
                            ) { Text("拉取合并快照", fontSize = 12.sp) }
                        }
                    }

                    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        OutlinedTextField(
                            value = pluginUrlInput,
                            onValueChange = { pluginUrlInput = it },
                            placeholder = { Text(".codaplugin 下载链接...") },
                            modifier = Modifier.weight(1f),
                            singleLine = true,
                            shape = IosSquircleShape(14.dp),
                            colors = fieldColors,
                        )
                        Button(
                            onClick = {
                                if (pluginUrlInput.isNotBlank()) {
                                    onInstallPluginUrl(pluginUrlInput.trim())
                                    pluginUrlInput = ""
                                }
                            },
                            shape = IosSquircleShape(99.dp),
                            colors = secondaryBtnColors,
                        ) { Text("装包", fontSize = 12.sp) }
                    }

                    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        OutlinedTextField(
                            value = lxScriptInput,
                            onValueChange = { lxScriptInput = it },
                            placeholder = { Text("粘贴洛雪 globalThis.lx JS 脚本...") },
                            modifier = Modifier.weight(1f),
                            singleLine = true,
                            shape = IosSquircleShape(14.dp),
                            colors = fieldColors,
                        )
                        Button(
                            onClick = {
                                if (lxScriptInput.isNotBlank()) {
                                    onInstallLxScript(lxScriptInput.trim())
                                    lxScriptInput = ""
                                }
                            },
                            shape = IosSquircleShape(99.dp),
                            colors = secondaryBtnColors,
                        ) { Text("导入LX", fontSize = 12.sp) }
                    }

                    Text(
                        text = "内置主流音乐平台已自动就绪；已加载自定义扩展 ${plugins.size} 个：",
                        color = spec.secondaryInk,
                        fontSize = 12.sp,
                    )
                }
            }

            itemsIndexed(plugins, key = { _, p -> p.id }) { _, p ->
                val itemShape = IosSquircleShape(14.dp)
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .clip(itemShape)
                        .background(spec.surfaceCardBg)
                        .then(
                            if (!spec.isLight) Modifier.border(0.75.dp, spec.surfaceBorder, itemShape) else Modifier,
                        )
                        .padding(12.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.SpaceBetween,
                ) {
                    Column(modifier = Modifier.weight(1f)) {
                        Text("${p.name} v${p.version}", color = spec.foregroundInk, fontWeight = FontWeight.SemiBold, fontSize = 13.5.sp)
                        Text("模式：${p.mode} · ${if (p.active) "运行中" else "未激活"}", color = spec.secondaryInk, fontSize = 11.5.sp)
                    }
                    Button(
                        onClick = { onTogglePluginMode(p) },
                        shape = IosSquircleShape(99.dp),
                        colors = secondaryBtnColors,
                    ) {
                        Text(if (p.mode == "enabled") "仅换源" else "全启用", fontSize = 11.5.sp)
                    }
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
