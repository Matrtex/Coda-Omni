// Android「我的」二级音乐平台与账号管理页：采用清爽单顶栏与分组列表承载平台扩展下载、账号登录与折叠高级选项。

package dev.codaomni.android.ui.screens

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.material3.ButtonColors
import androidx.compose.material3.Text
import androidx.compose.material3.TextFieldColors
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.codaomni.android.ui.components.CodaSfGlyph
import dev.codaomni.android.ui.components.CodaSfIcon
import dev.codaomni.android.ui.components.IosSquircleShape
import dev.codaomni.android.ui.components.LiquidGlassSpec
import dev.codaomni.android.ui.components.PlatformsAdvancedSection
import dev.codaomni.android.ui.components.PluginHubCatalogCard
import dev.codaomni.android.ui.components.ProfileSubpageHeader
import dev.codaomni.android.ui.components.SyncLiquidGlassScroll
import dev.codaomni.android.ui.components.rememberPageBottomInset
import dev.codaomni.shared.BootstrapCatalogModel
import dev.codaomni.shared.PlatformAccountModel
import dev.codaomni.shared.PluginRepoEntryModel
import dev.codaomni.shared.PluginSummaryModel

@Composable
internal fun PlatformManagerSubpage(
    hubUrlInput: String,
    onHubUrlChange: (String) -> Unit,
    hubCatalog: BootstrapCatalogModel,
    platforms: List<PlatformAccountModel>,
    busyPluginId: String?,
    showAdvanced: Boolean,
    onToggleAdvanced: () -> Unit,
    bridgeUrlInput: String,
    onBridgeUrlChange: (String) -> Unit,
    onConnectBridge: () -> Unit,
    likedCount: Int,
    syncing: Boolean,
    syncStatus: String,
    pluginUrlInput: String,
    onPluginUrlChange: (String) -> Unit,
    lxScriptInput: String,
    onLxScriptChange: (String) -> Unit,
    plugins: List<PluginSummaryModel>,
    isLight: Boolean,
    spec: LiquidGlassSpec,
    fieldColors: TextFieldColors,
    primaryBtnColors: ButtonColors,
    secondaryBtnColors: ButtonColors,
    onBack: () -> Unit,
    onRefreshDiscovery: () -> Unit,
    onConnectHub: () -> Unit,
    onResetDiscovery: () -> Unit,
    onDownloadAll: () -> Unit,
    onDownloadOne: (PluginRepoEntryModel) -> Unit,
    onLoginAccount: (PlatformAccountModel) -> Unit,
    onSyncLikedAccount: (PlatformAccountModel) -> Unit,
    onLogoutAccount: (PlatformAccountModel) -> Unit,
    onUninstallById: (pluginId: String, name: String) -> Unit,
    onPushSync: () -> Unit,
    onPullSync: () -> Unit,
    onInstallPluginUrl: (String) -> Unit,
    bridge: dev.codaomni.shared.BridgeApiClient,
    progress: dev.codaomni.shared.PackageProgress?,
    messages: Map<String, String>,
    onMove: (String, Int) -> Unit,
    onToggle: (PlatformAccountModel) -> Unit,
    onRetry: () -> Unit,
    onTogglePluginMode: (PluginSummaryModel) -> Unit,
) {
    val listState = rememberLazyListState()
    SyncLiquidGlassScroll(listState)
    val bottomPad = rememberPageBottomInset()

    Column(modifier = Modifier.fillMaxSize()) {
        ProfileSubpageHeader(
            title = "音乐平台与账号",
            isLight = isLight,
            spec = spec,
            onBack = onBack,
        )
        if (syncing) LibrarySyncStatus(true, spec)
        LazyColumn(
            state = listState,
            modifier = Modifier.fillMaxSize(),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            item(key = "unified-platforms-card") {
                PluginHubCatalogCard(
                    hubUrlInput = hubUrlInput,
                    onHubUrlChange = onHubUrlChange,
                    catalog = hubCatalog,
                    installedAccounts = platforms,
                    preferences = bridge.pluginEngine.preferences,
                    progress = progress,
                    messages = messages,
                    onMove = onMove,
                    onToggle = onToggle,
                    onRetry = onRetry,
                    busyPluginId = busyPluginId,
                    isLight = isLight,
                    spec = spec,
                    fieldColors = fieldColors,
                    primaryBtnColors = primaryBtnColors,
                    secondaryBtnColors = secondaryBtnColors,
                    onRefreshDiscovery = onRefreshDiscovery,
                    onConnectHub = onConnectHub,
                    onResetDiscovery = onResetDiscovery,
                    onDownloadAll = onDownloadAll,
                    onDownloadOne = onDownloadOne,
                    onLoginAccount = onLoginAccount,
                    onSyncLikedAccount = onSyncLikedAccount,
                    onLogoutAccount = onLogoutAccount,
                    onUninstallById = onUninstallById,
                )
            }

            item(key = "advanced-toggle") {
                val shape = IosSquircleShape(14.dp)
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .clip(shape)
                        .background(spec.surfaceCardBg)
                        .then(if (!spec.isLight) Modifier.border(0.7.dp, spec.surfaceBorder, shape) else Modifier)
                        .clickable(onClick = onToggleAdvanced)
                        .padding(horizontal = 14.dp, vertical = 12.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.SpaceBetween,
                ) {
                    Text(
                        text = "高级扩展与跨端同步",
                        color = spec.secondaryInk,
                        fontSize = 13.sp,
                        fontWeight = FontWeight.Medium,
                        maxLines = 1,
                        softWrap = false,
                    )
                    CodaSfIcon(
                        glyph = if (showAdvanced) CodaSfGlyph.ChevronDown else CodaSfGlyph.ChevronRight,
                        tint = spec.mutedInk,
                        size = 12.dp,
                    )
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
                        onPluginUrlChange = onPluginUrlChange,
                        lxScriptInput = lxScriptInput,
                        onLxScriptChange = onLxScriptChange,
                        plugins = plugins,
                        isLight = isLight,
                        spec = spec,
                        fieldColors = fieldColors,
                        primaryBtnColors = primaryBtnColors,
                        secondaryBtnColors = secondaryBtnColors,
                        onPushSync = onPushSync,
                        onPullSync = onPullSync,
                        onInstallPluginUrl = onInstallPluginUrl,
                        bridge = bridge,
                        onTogglePluginMode = onTogglePluginMode,
                    )
                }
            }

            item(key = "mgr-bottom-pad") {
                Spacer(modifier = Modifier.height(bottomPad + 24.dp))
            }
        }
    }
}
