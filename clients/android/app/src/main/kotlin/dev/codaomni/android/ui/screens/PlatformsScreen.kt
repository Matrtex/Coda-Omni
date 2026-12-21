// Android 插件中心、网关设置、洛雪脚本导入与开放跨端同步面板。

package dev.codaomni.android.ui.screens

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Checkbox
import androidx.compose.material3.OutlinedTextField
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
    onStatusMessage: (String) -> Unit,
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
        verticalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        item(key = "oem-status") {
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .iosLiquidGlass(cornerRadius = 16.dp, tintAlpha = 0.16f, elevation = 6.dp)
                    .padding(horizontal = 14.dp, vertical = 12.dp),
                verticalArrangement = Arrangement.spacedBy(6.dp),
            ) {
                Text(osBadge, color = Color.White, fontWeight = FontWeight.SemiBold, fontSize = 12.5.sp)
                Text(
                    text = if (notifGranted && batteryOk) {
                        "系统原生播控、锁屏大封面与灵动岛/原子岛已全部就绪"
                    } else {
                        oemProfile.keepAliveHint
                    },
                    color = if (notifGranted && batteryOk) Color(0xFF4ADE80) else Color(0xFFFBBF24),
                    fontSize = 11.sp,
                )
                if (!notifGranted || !batteryOk) {
                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        if (!notifGranted) {
                            Button(
                                onClick = { OemMediaCompat.openNotificationSettings(context) },
                                colors = ButtonDefaults.buttonColors(containerColor = Color(0xFFFA2D48)),
                            ) { Text("开启通知/灵动岛", fontSize = 11.sp) }
                        }
                        if (!batteryOk) {
                            Button(
                                onClick = { OemMediaCompat.openBatteryOptimizationSettings(context) },
                                colors = ButtonDefaults.buttonColors(containerColor = Color(0xFF23283A)),
                            ) { Text("后台防杀白名单", fontSize = 11.sp) }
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
                        .iosLiquidGlass(cornerRadius = 16.dp, tintAlpha = 0.16f, elevation = 6.dp)
                        .padding(14.dp),
                    verticalArrangement = Arrangement.spacedBy(10.dp),
                ) {
                    Text("已接入平台与账号 (${platforms.size})", color = Color.White, fontWeight = FontWeight.Bold, fontSize = 14.sp)
                    platforms.forEach { pf ->
                        Column(
                            modifier = Modifier
                                .fillMaxWidth()
                                .clip(RoundedCornerShape(12.dp))
                                .background(Color.White.copy(alpha = 0.06f))
                                .padding(10.dp),
                            verticalArrangement = Arrangement.spacedBy(6.dp),
                        ) {
                            Text(pf.name, color = Color.White, fontWeight = FontWeight.SemiBold, fontSize = 13.5.sp)
                            Text(
                                text = if (pf.loggedIn) {
                                    "已登录：${pf.nickname.ifBlank { "已认证听友" }}"
                                } else {
                                    "访客音源已就绪 · 无需登录即可浏览与播放"
                                },
                                color = if (pf.loggedIn) Color(0xFF4ADE80) else Color.White.copy(alpha = 0.68f),
                                fontSize = 11.5.sp,
                            )
                            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                                if (pf.supported && !pf.loggedIn) {
                                    Button(
                                        onClick = { loginTarget = pf },
                                        colors = ButtonDefaults.buttonColors(containerColor = Color(0xFFFA2D48)),
                                    ) {
                                        Text(if (pf.supportsQr) "扫码/账号登录" else "登录账号", fontSize = 11.5.sp)
                                    }
                                }
                                if (pf.loggedIn && pf.hasLibrary) {
                                    Button(
                                        onClick = {
                                            scope.launch {
                                                val liked = bridge.fetchSourceLibraryLikedSongs(pf.sourceId)
                                                onImportLikedSongs(liked)
                                                onStatusMessage("已同步「${pf.name}」喜欢曲目 ${liked.size} 首")
                                            }
                                        },
                                        colors = ButtonDefaults.buttonColors(containerColor = Color(0xFF23283A)),
                                    ) { Text("同步喜欢", fontSize = 11.5.sp) }
                                }
                                if (pf.loggedIn) {
                                    Button(
                                        onClick = {
                                            scope.launch {
                                                bridge.logoutAuth(pf.sourceId)
                                                platforms = bridge.fetchAuthSummary()
                                                onStatusMessage("已退出「${pf.name}」账号")
                                            }
                                        },
                                        colors = ButtonDefaults.buttonColors(containerColor = Color(0xFF23283A)),
                                    ) { Text("退出", fontSize = 11.5.sp) }
                                }
                            }
                        }
                    }
                }
            }
        }

        item(key = "catalog") {
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .iosLiquidGlass(cornerRadius = 16.dp, tintAlpha = 0.16f, elevation = 6.dp)
                    .padding(14.dp),
                verticalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                Text(
                    text = if (repoItems.isEmpty()) "选择想听的音乐平台" else "可接入的音乐平台 · $catalogName",
                    color = Color.White,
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
                            colors = ButtonDefaults.buttonColors(containerColor = Color(0xFFFA2D48)),
                        ) { Text("同步", fontSize = 12.sp) }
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
                            )
                            Column {
                                Text(entry.name, color = Color.White, fontSize = 13.sp, fontWeight = FontWeight.Medium)
                                Text(
                                    if (entry.installed) "已接入 · 访客音源就绪" else entry.description,
                                    color = Color.White.copy(alpha = 0.6f),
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
                                val boot = bridge.fetchBootstrap()
                                if (boot.items.isNotEmpty()) repoItems = boot.items
                                onStatusMessage("已接入 $cnt 个音乐平台，访客音源已就绪")
                            }
                        },
                        colors = ButtonDefaults.buttonColors(containerColor = Color(0xFFFA2D48)),
                    ) { Text("开始听歌（接入所选 ${selectedRepoIds.size} 个平台）", fontSize = 12.sp) }
                }
            }
        }

        item(key = "advanced-toggle") {
            Button(
                onClick = { showAdvanced = !showAdvanced },
                colors = ButtonDefaults.buttonColors(containerColor = Color(0xFF23283A)),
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
                        )
                        Button(
                            onClick = onConnectBridge,
                            colors = ButtonDefaults.buttonColors(containerColor = Color(0xFFFA2D48)),
                        ) { Text("连接") }
                    }

                    Column(
                        modifier = Modifier
                            .fillMaxWidth()
                            .iosLiquidGlass(cornerRadius = 16.dp, tintAlpha = 0.16f, elevation = 6.dp)
                            .padding(14.dp),
                    ) {
                        Text("开放跨端同步", color = Color.White, fontWeight = FontWeight.SemiBold, fontSize = 14.sp)
                        if (syncStatus.isNotEmpty()) {
                            Text(syncStatus, color = Color.White.copy(alpha = 0.7f), fontSize = 11.5.sp)
                        }
                        Spacer(modifier = Modifier.height(8.dp))
                        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                            Button(
                                onClick = onPushSync,
                                colors = ButtonDefaults.buttonColors(containerColor = Color(0xFFFA2D48)),
                            ) { Text("推送喜欢 ($likedCount)", fontSize = 12.sp) }
                            Button(
                                onClick = onPullSync,
                                colors = ButtonDefaults.buttonColors(containerColor = Color(0xFF23283A)),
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
                        )
                        Button(
                            onClick = {
                                if (pluginUrlInput.isNotBlank()) {
                                    onInstallPluginUrl(pluginUrlInput.trim())
                                    pluginUrlInput = ""
                                }
                            },
                            colors = ButtonDefaults.buttonColors(containerColor = Color(0xFF23283A)),
                        ) { Text("装包", fontSize = 12.sp) }
                    }

                    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        OutlinedTextField(
                            value = lxScriptInput,
                            onValueChange = { lxScriptInput = it },
                            placeholder = { Text("粘贴洛雪 globalThis.lx JS 脚本...") },
                            modifier = Modifier.weight(1f),
                            singleLine = true,
                        )
                        Button(
                            onClick = {
                                if (lxScriptInput.isNotBlank()) {
                                    onInstallLxScript(lxScriptInput.trim())
                                    lxScriptInput = ""
                                }
                            },
                            colors = ButtonDefaults.buttonColors(containerColor = Color(0xFF23283A)),
                        ) { Text("导入LX", fontSize = 12.sp) }
                    }

                    Text(
                        text = "纯净宿主原则：不内置或发布第三方商业平台插件。已加载 ${plugins.size} 个：",
                        color = Color.White.copy(alpha = 0.72f),
                        fontSize = 12.sp,
                    )
                }
            }

            itemsIndexed(plugins, key = { _, p -> p.id }) { _, p ->
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .clip(RoundedCornerShape(14.dp))
                        .background(Color.White.copy(alpha = 0.08f))
                        .padding(12.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.SpaceBetween,
                ) {
                    Column(modifier = Modifier.weight(1f)) {
                        Text("${p.name} v${p.version}", color = Color.White, fontWeight = FontWeight.SemiBold, fontSize = 13.5.sp)
                        Text("模式：${p.mode} · ${if (p.active) "运行中" else "未激活"}", color = Color.White.copy(alpha = 0.65f), fontSize = 11.5.sp)
                    }
                    Button(
                        onClick = { onTogglePluginMode(p) },
                        colors = ButtonDefaults.buttonColors(containerColor = Color(0xFF23283A)),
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
            onDismiss = { loginTarget = null },
            onLoggedIn = { nick ->
                loginTarget = null
                onStatusMessage("已登录「${target.name}」（$nick）")
                scope.launch {
                    platforms = bridge.fetchAuthSummary()
                    onRefreshAll()
                }
            },
        )
    }
}
