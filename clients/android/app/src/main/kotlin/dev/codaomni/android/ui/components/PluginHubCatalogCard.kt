// Android 统一音乐平台与社区扩展卡片：将社区按需下载与已安装平台账号登录/同步/卸载合二为一，彻底消除双版块冗余。

package dev.codaomni.android.ui.components

import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonColors
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TextFieldColors
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import dev.codaomni.android.storage.AndroidLocalStore
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.codaomni.shared.BootstrapCatalogModel
import dev.codaomni.shared.PlatformAccountModel
import dev.codaomni.shared.PluginRepoEntryModel

private data class UnifiedPlatformEntry(
    val id: String,
    val name: String,
    val version: String,
    val description: String,
    val iconUrl: String?,
    val brandColor: String,
    val glyph: String,
    val repoEntry: PluginRepoEntryModel?,
    val account: PlatformAccountModel?,
) {
    val installed: Boolean get() = account != null || (repoEntry?.installed == true)
    val updateAvailable: Boolean get() = repoEntry?.updateAvailable == true
}

@Composable
fun PluginHubCatalogCard(
    hubUrlInput: String,
    onHubUrlChange: (String) -> Unit,
    catalog: BootstrapCatalogModel,
    installedAccounts: List<PlatformAccountModel>,
    busyPluginId: String?,
    isLight: Boolean,
    spec: LiquidGlassSpec,
    fieldColors: TextFieldColors,
    primaryBtnColors: ButtonColors,
    secondaryBtnColors: ButtonColors,
    onRefreshDiscovery: () -> Unit,
    onConnectHub: () -> Unit,
    onResetDiscovery: () -> Unit,
    onDownloadAll: () -> Unit,
    onDownloadOne: (PluginRepoEntryModel) -> Unit,
    onLoginAccount: (PlatformAccountModel) -> Unit,
    onSyncLikedAccount: (PlatformAccountModel) -> Unit,
    onLogoutAccount: (PlatformAccountModel) -> Unit,
    onUninstallById: (pluginId: String, name: String) -> Unit,
) {
    var showCustomSource by remember { mutableStateOf(false) }
    var pendingDownloadAction by remember { mutableStateOf<(() -> Unit)?>(null) }
    val hasDownloadable = catalog.items.any { !it.installed || it.updateAvailable }
    val isCustom = catalog.discoveryMode == "custom"

    // 合并社区扩展目录与本机已安装平台账号，避免同一平台在页面中重复出现两遍
    val unifiedItems = remember(catalog.items, installedAccounts) {
        val accByPlugin = installedAccounts.associateBy { it.pluginId.lowercase() }
        val accBySource = installedAccounts.associateBy { it.sourceId.lowercase() }
        val consumedAccKeys = HashSet<String>()
        val merged = mutableListOf<UnifiedPlatformEntry>()

        for (entry in catalog.items) {
            val key = entry.id.lowercase()
            val acc = accByPlugin[key] ?: accBySource[key]
            if (acc != null) consumedAccKeys.add(acc.sourceId.lowercase())
            merged.add(
                UnifiedPlatformEntry(
                    id = entry.id,
                    name = acc?.name?.ifBlank { entry.name } ?: entry.name,
                    version = entry.version,
                    description = entry.description,
                    iconUrl = acc?.iconUrl?.ifBlank { entry.iconUrl } ?: entry.iconUrl,
                    brandColor = acc?.brandColor?.ifBlank { entry.brandColor } ?: entry.brandColor,
                    glyph = acc?.glyph?.ifBlank { entry.glyph } ?: entry.glyph,
                    repoEntry = entry,
                    account = acc,
                ),
            )
        }
        for (acc in installedAccounts) {
            if (acc.sourceId.lowercase() in consumedAccKeys) continue
            merged.add(
                UnifiedPlatformEntry(
                    id = acc.pluginId,
                    name = acc.name,
                    version = "",
                    description = acc.description,
                    iconUrl = acc.iconUrl,
                    brandColor = acc.brandColor,
                    glyph = acc.glyph,
                    repoEntry = null,
                    account = acc,
                ),
            )
        }
        merged
    }

    fun runWithDisclaimer(action: () -> Unit) {
        if (catalog.disclaimerAccepted) action() else pendingDownloadAction = action
    }

    Column(
        modifier = Modifier.fillMaxWidth(),
        verticalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        Row(
            modifier = Modifier.fillMaxWidth().padding(horizontal = 2.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.SpaceBetween,
        ) {
            Text(
                text = if (isCustom) "自定义平台源 (${unifiedItems.size})" else "社区平台 (${unifiedItems.size})",
                color = spec.secondaryInk,
                fontWeight = FontWeight.Medium,
                fontSize = 12.5.sp,
                maxLines = 1,
                softWrap = false,
                overflow = TextOverflow.Ellipsis,
                modifier = Modifier.weight(1f),
            )
            Row(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalAlignment = Alignment.CenterVertically) {
                Button(
                    onClick = onRefreshDiscovery,
                    enabled = busyPluginId == null,
                    shape = IosSquircleShape(99.dp),
                    colors = secondaryBtnColors,
                    contentPadding = PaddingValues(horizontal = 12.dp, vertical = 0.dp),
                    modifier = Modifier.height(32.dp),
                ) {
                    Text(if (busyPluginId == "__refresh__") "刷新中" else "刷新", fontSize = 11.5.sp, maxLines = 1, softWrap = false)
                }
                if (hasDownloadable) {
                    Button(
                        onClick = { runWithDisclaimer(onDownloadAll) },
                        enabled = busyPluginId == null,
                        shape = IosSquircleShape(99.dp),
                        colors = primaryBtnColors,
                        contentPadding = PaddingValues(horizontal = 12.dp, vertical = 0.dp),
                        modifier = Modifier.height(32.dp),
                    ) {
                        Text(
                            text = if (busyPluginId == "__all__") "下载中…" else "全部下载",
                            fontSize = 11.5.sp,
                            fontWeight = FontWeight.SemiBold,
                            maxLines = 1,
                            softWrap = false,
                        )
                    }
                }
            }
        }

        if (unifiedItems.isEmpty()) {
            Text(
                text = "正在自动发现社区扩展目录；若暂未加载，请检查网络后点击「刷新」，或展开下方自定义扩展源。",
                color = spec.mutedInk,
                fontSize = 11.5.sp,
            )
        } else {
            unifiedItems.forEach { item ->
                UnifiedPlatformItemCard(
                    item = item,
                    busyPluginId = busyPluginId,
                    isLight = isLight,
                    spec = spec,
                    primaryBtnColors = primaryBtnColors,
                    secondaryBtnColors = secondaryBtnColors,
                    onDownload = { entry -> runWithDisclaimer { onDownloadOne(entry) } },
                    onLogin = onLoginAccount,
                    onSyncLiked = onSyncLikedAccount,
                    onLogout = onLogoutAccount,
                    onUninstall = { onUninstallById(item.account?.pluginId ?: item.id, item.name) },
                )
            }
        }

        Text(
            text = if (showCustomSource) "收起自定义扩展源 / 深链 ▴" else "自定义扩展源 / 深链 ▾",
            color = spec.mutedInk,
            fontSize = 11.5.sp,
            modifier = Modifier
                .clip(IosSquircleShape(8.dp))
                .clickable { showCustomSource = !showCustomSource }
                .padding(vertical = 4.dp, horizontal = 2.dp),
        )

        if (showCustomSource) {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                OutlinedTextField(
                    value = hubUrlInput,
                    onValueChange = onHubUrlChange,
                    placeholder = { Text("可选：自定义 catalog.json 或 codaomni://hub?url=...") },
                    modifier = Modifier.weight(1f),
                    singleLine = true,
                    shape = IosSquircleShape(14.dp),
                    colors = fieldColors,
                )
                Button(
                    onClick = onConnectHub,
                    enabled = busyPluginId == null && hubUrlInput.isNotBlank(),
                    shape = IosSquircleShape(99.dp),
                    colors = primaryBtnColors,
                ) {
                    Text(if (busyPluginId == "__hub__") "连接中" else "应用", fontSize = 12.sp, fontWeight = FontWeight.SemiBold)
                }
            }
            if (isCustom) {
                Button(
                    onClick = onResetDiscovery,
                    enabled = busyPluginId == null,
                    shape = IosSquircleShape(99.dp),
                    colors = secondaryBtnColors,
                ) {
                    Text("恢复社区自动发现", fontSize = 11.5.sp)
                }
            }
        }
    }

    pendingDownloadAction?.let { action ->
        AlertDialog(
            onDismissRequest = { pendingDownloadAction = null },
            title = { Text("第三方社区扩展确认") },
            text = {
                Text(
                    "以下音乐平台扩展由第三方开源社区提供，下载后仅在您本机隔离沙盒中运行。" +
                        "Coda-Omni 本体不内置商业曲库，也不代理或留存任何账号凭据。请遵守各平台用户协议与版权规范。",
                )
            },
            confirmButton = {
                TextButton(onClick = { pendingDownloadAction = null; action() }) { Text("同意并下载") }
            },
            dismissButton = {
                TextButton(onClick = { pendingDownloadAction = null }) { Text("取消") }
            },
        )
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun UnifiedPlatformItemCard(
    item: UnifiedPlatformEntry,
    busyPluginId: String?,
    isLight: Boolean,
    spec: LiquidGlassSpec,
    primaryBtnColors: ButtonColors,
    secondaryBtnColors: ButtonColors,
    onDownload: (PluginRepoEntryModel) -> Unit,
    onLogin: (PlatformAccountModel) -> Unit,
    onSyncLiked: (PlatformAccountModel) -> Unit,
    onLogout: (PlatformAccountModel) -> Unit,
    onUninstall: () -> Unit,
) {
    val acc = item.account
    var userAvatarBmp by remember(acc?.avatarUrl, acc?.loggedIn) { mutableStateOf<ImageBitmap?>(null) }
    LaunchedEffect(acc?.avatarUrl, acc?.loggedIn) {
        if (acc != null && acc.loggedIn && !acc.avatarUrl.isNullOrBlank()) {
            userAvatarBmp = ArtworkCache.loadBitmapAndPalette(acc.avatarUrl, "pf-${acc.sourceId}").first
        } else {
            userAvatarBmp = null
        }
    }

    val itemShape = IosSquircleShape(14.dp)
    val isBusy = busyPluginId == item.id
    val accentGreen = if (isLight) Color(0xFF15803D) else Color(0xFF4ADE80)

    Column(
        modifier = Modifier
            .fillMaxWidth()
            .clip(itemShape)
            .background(spec.surfaceCardBg)
            .then(if (!spec.isLight) Modifier.border(0.75.dp, spec.surfaceBorder, itemShape) else Modifier)
            .padding(11.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(10.dp),
        ) {
            PlatformLogoIcon(
                sourceId = acc?.sourceId ?: item.id,
                name = item.name,
                size = 38.dp,
                radius = 10.dp,
                iconUrl = item.iconUrl,
                brandColorHex = item.brandColor,
                glyph = item.glyph,
            )
            Column(modifier = Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(6.dp),
                ) {
                    Text(
                        text = item.name,
                        color = spec.foregroundInk,
                        fontWeight = FontWeight.SemiBold,
                        fontSize = 14.sp,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                        modifier = Modifier.weight(1f, fill = false),
                    )
                    if (item.installed) {
                        Text(
                            text = if (acc?.loggedIn == true) "已登录" else "已安装",
                            color = accentGreen,
                            fontSize = 10.5.sp,
                            fontWeight = FontWeight.SemiBold,
                            maxLines = 1,
                            softWrap = false,
                        )
                    } else if (item.version.isNotBlank()) {
                        Text(
                            text = "v${item.version}",
                            color = spec.mutedInk,
                            fontSize = 10.5.sp,
                            maxLines = 1,
                            softWrap = false,
                        )
                    }
                }
                val subtitle = when {
                    acc != null && acc.loggedIn -> {
                        val badge = if (acc.membershipLabel.isNotBlank()) " · ${acc.membershipLabel}" else ""
                        "${acc.nickname.ifBlank { "已认证听友" }}$badge"
                    }
                    item.installed -> "访客音源已就绪 · 无需登录即可浏览与播放"
                    else -> item.description.ifBlank { "按需下载至本机 QuickJS 沙盒运行" }
                }
                Text(
                    text = subtitle,
                    color = if (acc?.loggedIn == true) accentGreen else spec.secondaryInk,
                    fontSize = 11.5.sp,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }

            if (acc != null && acc.loggedIn) {
                Box(
                    modifier = Modifier
                        .size(34.dp)
                        .clip(CircleShape)
                        .background(spec.activePillBg),
                    contentAlignment = Alignment.Center,
                ) {
                    if (userAvatarBmp != null) {
                        Image(
                            bitmap = userAvatarBmp!!,
                            contentDescription = acc.nickname,
                            contentScale = ContentScale.Crop,
                            modifier = Modifier.fillMaxSize(),
                        )
                    } else {
                        Text(
                            text = acc.nickname.take(1).uppercase().ifEmpty { "友" },
                            color = spec.foregroundInk,
                            fontSize = 13.sp,
                            fontWeight = FontWeight.Bold,
                        )
                    }
                }
            } else if (!item.installed && item.repoEntry != null) {
                Button(
                    onClick = { onDownload(item.repoEntry) },
                    enabled = busyPluginId == null,
                    shape = IosSquircleShape(99.dp),
                    colors = primaryBtnColors,
                    contentPadding = PaddingValues(horizontal = 14.dp, vertical = 0.dp),
                    modifier = Modifier.height(34.dp),
                ) {
                    Text(
                        text = if (isBusy) "下载中…" else "下载",
                        fontSize = 12.sp,
                        fontWeight = FontWeight.SemiBold,
                    )
                }
            }
        }

        if (item.installed) {
            FlowRow(
                horizontalArrangement = Arrangement.spacedBy(8.dp),
                verticalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                if (acc != null && acc.enabled && !acc.qualityCatalog?.menuQualities.isNullOrEmpty()) {
                    PlatformQualityMenu(acc)
                }
                if (acc != null && acc.supported && !acc.loggedIn) {
                    Button(
                        onClick = { onLogin(acc) },
                        enabled = busyPluginId == null,
                        shape = IosSquircleShape(99.dp),
                        colors = primaryBtnColors,
                        contentPadding = PaddingValues(horizontal = 14.dp, vertical = 0.dp),
                        modifier = Modifier.height(34.dp),
                    ) {
                        Text(
                            text = resolvePlatformLoginLabel(acc),
                            fontSize = 11.5.sp,
                            fontWeight = FontWeight.SemiBold,
                            maxLines = 1,
                            softWrap = false,
                        )
                    }
                }
                if (acc != null && acc.loggedIn && acc.hasLibrary) {
                    Button(
                        onClick = { onSyncLiked(acc) },
                        enabled = busyPluginId == null,
                        shape = IosSquircleShape(99.dp),
                        colors = secondaryBtnColors,
                        contentPadding = PaddingValues(horizontal = 12.dp, vertical = 0.dp),
                        modifier = Modifier.height(34.dp),
                    ) {
                        Text("同步喜欢", fontSize = 11.5.sp, maxLines = 1, softWrap = false)
                    }
                }
                if (acc != null && acc.loggedIn) {
                    Button(
                        onClick = { onLogout(acc) },
                        enabled = busyPluginId == null,
                        shape = IosSquircleShape(99.dp),
                        colors = secondaryBtnColors,
                        contentPadding = PaddingValues(horizontal = 12.dp, vertical = 0.dp),
                        modifier = Modifier.height(34.dp),
                    ) {
                        Text("退出", fontSize = 11.5.sp, maxLines = 1, softWrap = false)
                    }
                }
                if (item.updateAvailable && item.repoEntry != null) {
                    Button(
                        onClick = { onDownload(item.repoEntry) },
                        enabled = busyPluginId == null,
                        shape = IosSquircleShape(99.dp),
                        colors = primaryBtnColors,
                        contentPadding = PaddingValues(horizontal = 12.dp, vertical = 0.dp),
                        modifier = Modifier.height(34.dp),
                    ) {
                        Text(if (isBusy) "更新中…" else "更新", fontSize = 11.5.sp, maxLines = 1, softWrap = false)
                    }
                }
                Button(
                    onClick = onUninstall,
                    enabled = busyPluginId == null,
                    shape = IosSquircleShape(99.dp),
                    colors = secondaryBtnColors,
                    contentPadding = PaddingValues(horizontal = 12.dp, vertical = 0.dp),
                    modifier = Modifier.height(34.dp),
                ) {
                    Text(if (isBusy) "处理中…" else "卸载", fontSize = 11.5.sp, maxLines = 1, softWrap = false)
                }
            }
        }
    }
}

@Composable
fun QuickToolTile(
    label: String,
    spec: LiquidGlassSpec,
    modifier: Modifier = Modifier,
    onClick: () -> Unit,
    icon: @Composable () -> Unit,
) {
    Row(
        modifier = modifier
            .clip(IosSquircleShape(14.dp))
            .background(spec.surfaceCardBg)
            .clickable(onClick = onClick)
            .padding(horizontal = 12.dp, vertical = 11.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        icon()
        Text(
            text = label,
            color = spec.foregroundInk,
            fontSize = 12.5.sp,
            fontWeight = FontWeight.SemiBold,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
    }
}

@Composable
private fun PlatformQualityMenu(account: PlatformAccountModel) {
    val context = LocalContext.current
    val store = remember(context) { AndroidLocalStore(context) }
    val source = account.sourceId
    val tiers = account.qualityCatalog?.menuQualities.orEmpty()
    var expanded by remember(source) { mutableStateOf(false) }
    var preferred by remember(source) { mutableStateOf(store.loadPreferredQuality(source)) }
    fun choose(id: String) {
        store.savePreferredQuality(source, id)
        preferred = id
        expanded = false
    }
    Box {
        TextButton(onClick = {
            preferred = store.loadPreferredQuality(source)
            expanded = true
        }) {
            val label = tiers.firstOrNull { it.id == preferred }?.label ?: "自动"
            Text("播放音质 · $label")
        }
        DropdownMenu(expanded, onDismissRequest = { expanded = false }) {
            DropdownMenuItem(text = { Text("自动 · 最高可用") }, onClick = { choose("") })
            tiers.forEach { tier ->
                DropdownMenuItem(
                    text = { Text(listOf(tier.label, tier.tag).filter(String::isNotBlank).joinToString(" · ")) },
                    enabled = tier.available && tier.selectable,
                    onClick = { choose(tier.id) },
                )
            }
        }
    }
}
