// 平台管理页的导航、账号同步提示和低频高级设置。

package dev.codaomni.android.ui.screens

import dev.codaomni.android.ui.components.iosTactileClickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.codaomni.android.ui.components.CodaSfGlyph
import dev.codaomni.android.ui.components.CodaSfIcon
import dev.codaomni.android.ui.components.IndexRadii
import dev.codaomni.android.ui.components.LiquidGlassSpec
import dev.codaomni.android.ui.components.PlatformsAdvancedSection
import dev.codaomni.android.ui.components.PluginHubCatalogCard
import dev.codaomni.android.ui.components.ProfileSubpageHeader
import dev.codaomni.android.ui.components.platformGlass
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
    onBack: () -> Unit,
    onRefreshDiscovery: () -> Unit,
    onConnectHub: () -> Unit,
    onResetDiscovery: () -> Unit,
    onDownloadAll: () -> Unit,
    onDownloadOne: (PluginRepoEntryModel) -> Unit,
    loginContent: @Composable (PlatformAccountModel, () -> Unit) -> Unit,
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
    val maxWidth = minOf(dev.codaomni.android.LocalPane.current.pageWidth, 720.dp)
    Box(Modifier.fillMaxSize(), contentAlignment = Alignment.TopCenter) {
        Column(Modifier.fillMaxHeight().widthIn(max = maxWidth).fillMaxWidth()) {
            ProfileSubpageHeader("音乐平台与账号", isLight, spec, onBack)
        if (syncing) LibrarySyncStatus(true, spec)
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
            spec = spec,
            onRefreshDiscovery = onRefreshDiscovery,
            onConnectHub = onConnectHub,
            onResetDiscovery = onResetDiscovery,
            onDownloadAll = onDownloadAll,
            onDownloadOne = onDownloadOne,
            loginContent = loginContent,
            onSyncLikedAccount = onSyncLikedAccount,
            onLogoutAccount = onLogoutAccount,
            onUninstallById = onUninstallById,
        ) {
            Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
                Row(
                    Modifier.fillMaxWidth().platformGlass(spec, IndexRadii.GroupCard)
                        .iosTactileClickable(onClick = onToggleAdvanced).padding(15.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    Text("高级扩展与跨端同步", Modifier.weight(1f), color = spec.secondaryInk,
                        fontSize = 15.sp, fontWeight = FontWeight.Medium)
                    CodaSfIcon(if (showAdvanced) CodaSfGlyph.ChevronDown else CodaSfGlyph.ChevronRight,
                        tint = spec.mutedInk, size = 13.dp)
                }
                if (showAdvanced) {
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
                        spec = spec,
                        onPushSync = onPushSync,
                        onPullSync = onPullSync,
                        onInstallPluginUrl = onInstallPluginUrl,
                        bridge = bridge,
                        onTogglePluginMode = onTogglePluginMode,
                    )
                }
            }
        }
        }
    }
}
