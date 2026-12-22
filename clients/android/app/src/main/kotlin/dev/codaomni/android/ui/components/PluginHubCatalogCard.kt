// Android 社区扩展按需下载卡片组件：基于开放标签自动发现，隐藏地址输入栏，支持首次免责确认与折叠自定义源兜底。

package dev.codaomni.android.ui.components

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonColors
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TextFieldColors
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.codaomni.shared.BootstrapCatalogModel
import dev.codaomni.shared.PluginRepoEntryModel

@Composable
fun PluginHubCatalogCard(
    hubUrlInput: String,
    onHubUrlChange: (String) -> Unit,
    catalog: BootstrapCatalogModel,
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
    onUninstallOne: (PluginRepoEntryModel) -> Unit,
) {
    var showCustomSource by remember { mutableStateOf(false) }
    var pendingDownloadAction by remember { mutableStateOf<(() -> Unit)?>(null) }
    val hasDownloadable = catalog.items.any { !it.installed || it.updateAvailable }
    val isCustom = catalog.discoveryMode == "custom"

    fun runWithDisclaimer(action: () -> Unit) {
        if (catalog.disclaimerAccepted) {
            action()
        } else {
            pendingDownloadAction = action
        }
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
        verticalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.SpaceBetween,
        ) {
            Column(modifier = Modifier.weight(1f)) {
                Text(
                    text = catalog.catalogName.ifBlank { "可下载的音乐平台（社区扩展）" },
                    color = spec.foregroundInk,
                    fontWeight = FontWeight.Bold,
                    fontSize = 14.5.sp,
                )
                Text(
                    text = if (isCustom) {
                        "当前使用自定义扩展源；点击下方「点击下载」即可装入本机 QuickJS 沙盒运行。"
                    } else {
                        "自动发现开放社区扩展；按需点击下载至本机 QuickJS 沙盒运行，零配置即装即用。"
                    },
                    color = spec.secondaryInk,
                    fontSize = 11.5.sp,
                )
            }
            Row(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalAlignment = Alignment.CenterVertically) {
                Button(
                    onClick = onRefreshDiscovery,
                    enabled = busyPluginId == null,
                    shape = IosSquircleShape(99.dp),
                    colors = secondaryBtnColors,
                ) {
                    Text(if (busyPluginId == "__refresh__") "刷新中" else "刷新", fontSize = 11.sp)
                }
                if (hasDownloadable) {
                    Button(
                        onClick = { runWithDisclaimer(onDownloadAll) },
                        enabled = busyPluginId == null,
                        shape = IosSquircleShape(99.dp),
                        colors = primaryBtnColors,
                    ) {
                        Text(
                            text = if (busyPluginId == "__all__") "下载中…" else "全部下载",
                            fontSize = 11.5.sp,
                            fontWeight = FontWeight.SemiBold,
                        )
                    }
                }
            }
        }

        if (catalog.items.isEmpty()) {
            Text(
                text = "正在通过开放社区协议自动发现扩展目录；若暂未加载，请检查网络或代理后点击「刷新」，或展开下方自定义扩展源。",
                color = spec.mutedInk,
                fontSize = 11.5.sp,
            )
        } else {
            catalog.items.forEach { entry ->
                val itemShape = IosSquircleShape(14.dp)
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .clip(itemShape)
                        .background(spec.surfaceCardBg)
                        .then(if (!spec.isLight) Modifier.border(0.75.dp, spec.surfaceBorder, itemShape) else Modifier)
                        .padding(11.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(10.dp),
                ) {
                    PlatformLogoIcon(
                        sourceId = entry.id,
                        name = entry.name,
                        size = 36.dp,
                        radius = 9.dp,
                        iconUrl = entry.iconUrl,
                        brandColorHex = entry.brandColor,
                        glyph = entry.glyph,
                    )
                    Column(modifier = Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                        Text(
                            text = "${entry.name}  v${entry.version}",
                            color = spec.foregroundInk,
                            fontWeight = FontWeight.SemiBold,
                            fontSize = 13.5.sp,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                        Text(
                            text = entry.description.ifBlank { "按需下载至本机沙盒运行" },
                            color = spec.secondaryInk,
                            fontSize = 11.sp,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                    }
                    if (!entry.installed || entry.updateAvailable) {
                        Button(
                            onClick = { runWithDisclaimer { onDownloadOne(entry) } },
                            enabled = busyPluginId == null,
                            shape = IosSquircleShape(99.dp),
                            colors = primaryBtnColors,
                        ) {
                            Text(
                                text = when {
                                    busyPluginId == entry.id -> "下载中…"
                                    entry.updateAvailable -> "更新"
                                    else -> "点击下载"
                                },
                                fontSize = 11.5.sp,
                                fontWeight = FontWeight.SemiBold,
                            )
                        }
                    } else {
                        Text(
                            text = "已下载",
                            color = if (isLight) Color(0xFF15803D) else Color(0xFF4ADE80),
                            fontSize = 11.5.sp,
                            fontWeight = FontWeight.SemiBold,
                        )
                    }
                    if (entry.installed) {
                        Button(
                            onClick = { onUninstallOne(entry) },
                            enabled = busyPluginId == null,
                            shape = IosSquircleShape(99.dp),
                            colors = secondaryBtnColors,
                        ) {
                            Text("卸载", fontSize = 11.sp)
                        }
                    }
                }
            }
        }

        Text(
            text = if (showCustomSource) "收起自定义扩展源 / 深链 ▴" else "高级：自定义扩展源 / 深链 ▾",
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
                TextButton(
                    onClick = {
                        pendingDownloadAction = null
                        action()
                    },
                ) { Text("同意并下载") }
            },
            dismissButton = {
                TextButton(onClick = { pendingDownloadAction = null }) { Text("取消") }
            },
        )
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
