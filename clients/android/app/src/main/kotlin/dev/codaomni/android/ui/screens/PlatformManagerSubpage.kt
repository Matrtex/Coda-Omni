// Android「我的」二级深入管理页：集中承载音乐平台扩展下载、账号登录/卸载与高级跨端同步，与日常歌单听歌彻底解耦。

package dev.codaomni.android.ui.screens

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.material3.Button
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
import dev.codaomni.android.ui.components.SyncLiquidGlassScroll
import dev.codaomni.android.ui.components.rememberPageScrollPadding
import dev.codaomni.android.ui.components.rememberPageTopInset
import dev.codaomni.shared.BootstrapCatalogModel
import dev.codaomni.shared.PlatformAccountModel
import dev.codaomni.shared.PluginRepoEntryModel
import dev.codaomni.shared.PluginSummaryModel

@Composable
internal fun ProfileSubpageBackPill(
    title: String,
    spec: LiquidGlassSpec,
    onBack: () -> Unit,
) {
    Row(
        modifier = Modifier
            .clip(IosSquircleShape(99.dp))
            .background(spec.surfaceCardBg)
            .clickable(onClick = onBack)
            .padding(horizontal = 12.dp, vertical = 7.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        CodaSfIcon(glyph = CodaSfGlyph.ChevronLeft, tint = spec.foregroundInk, size = 14.dp, contentDescription = "返回我的")
        Text(title, color = spec.foregroundInk, fontSize = 13.5.sp, fontWeight = FontWeight.SemiBold)
    }
}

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
    onInstallLxScript: (String) -> Unit,
    onTogglePluginMode: (PluginSummaryModel) -> Unit,
) {
    val topInset = rememberPageTopInset()
    val listState = rememberLazyListState()
    SyncLiquidGlassScroll(listState)
    val bottomPad = rememberPageScrollPadding().calculateBottomPadding()

    Column(
        modifier = Modifier.fillMaxSize().padding(top = topInset),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        ProfileSubpageBackPill(title = "音乐平台与账号管理", spec = spec, onBack = onBack)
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
                Button(
                    onClick = onToggleAdvanced,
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
                        onInstallLxScript = onInstallLxScript,
                        onTogglePluginMode = onTogglePluginMode,
                    )
                }
            }

            item(key = "mgr-bottom-pad") {
                Spacer(modifier = Modifier.height(bottomPad))
            }
        }
    }
}
