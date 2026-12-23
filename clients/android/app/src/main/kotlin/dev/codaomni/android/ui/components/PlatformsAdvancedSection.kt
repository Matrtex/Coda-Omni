// Android 平台页折叠式高级扩展实验室区：自托管 Bridge 地址、跨端快照同步、手动插件 URL 与洛雪脚本导入。

package dev.codaomni.android.ui.components

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonColors
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextFieldColors
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.codaomni.shared.PluginSummaryModel

@OptIn(ExperimentalLayoutApi::class)
@Composable
fun PlatformsAdvancedSection(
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
    onPushSync: () -> Unit,
    onPullSync: () -> Unit,
    onInstallPluginUrl: (String) -> Unit,
    onInstallLxScript: (String) -> Unit,
    onTogglePluginMode: (PluginSummaryModel) -> Unit,
) {
    Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            OutlinedTextField(
                value = bridgeUrlInput,
                onValueChange = onBridgeUrlChange,
                placeholder = { Text("可选：局域网/自托管 Bridge 地址（留空即端上沙盒运行）") },
                modifier = Modifier.weight(1f),
                singleLine = true,
                shape = IosSquircleShape(14.dp),
                colors = fieldColors,
            )
            Button(
                onClick = onConnectBridge,
                shape = IosSquircleShape(99.dp),
                colors = primaryBtnColors,
                contentPadding = PaddingValues(horizontal = 14.dp, vertical = 0.dp),
                modifier = Modifier.height(36.dp),
            ) { Text("连接", fontWeight = FontWeight.SemiBold, fontSize = 12.sp, maxLines = 1, softWrap = false) }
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
            Text("开放跨端同步（需连接 Bridge）", color = spec.foregroundInk, fontWeight = FontWeight.SemiBold, fontSize = 14.sp)
            if (syncStatus.isNotEmpty()) {
                Text(syncStatus, color = spec.secondaryInk, fontSize = 11.5.sp)
            }
            Spacer(modifier = Modifier.height(8.dp))
            FlowRow(
                horizontalArrangement = Arrangement.spacedBy(8.dp),
                verticalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                Button(
                    onClick = onPushSync,
                    shape = IosSquircleShape(99.dp),
                    colors = primaryBtnColors,
                    contentPadding = PaddingValues(horizontal = 14.dp, vertical = 0.dp),
                    modifier = Modifier.height(34.dp),
                ) { Text("推送喜欢 ($likedCount)", fontSize = 12.sp, fontWeight = FontWeight.SemiBold, maxLines = 1, softWrap = false) }
                Button(
                    onClick = onPullSync,
                    shape = IosSquircleShape(99.dp),
                    colors = secondaryBtnColors,
                    contentPadding = PaddingValues(horizontal = 14.dp, vertical = 0.dp),
                    modifier = Modifier.height(34.dp),
                ) { Text("拉取合并快照", fontSize = 12.sp, maxLines = 1, softWrap = false) }
            }
        }

        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            OutlinedTextField(
                value = pluginUrlInput,
                onValueChange = onPluginUrlChange,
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
                        onPluginUrlChange("")
                    }
                },
                shape = IosSquircleShape(99.dp),
                colors = secondaryBtnColors,
                contentPadding = PaddingValues(horizontal = 14.dp, vertical = 0.dp),
                modifier = Modifier.height(36.dp),
            ) { Text("装包", fontSize = 12.sp, maxLines = 1, softWrap = false) }
        }

        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            OutlinedTextField(
                value = lxScriptInput,
                onValueChange = onLxScriptChange,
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
                        onLxScriptChange("")
                    }
                },
                shape = IosSquircleShape(99.dp),
                colors = secondaryBtnColors,
                contentPadding = PaddingValues(horizontal = 14.dp, vertical = 0.dp),
                modifier = Modifier.height(36.dp),
            ) { Text("导入LX", fontSize = 12.sp, maxLines = 1, softWrap = false) }
        }

        plugins.forEach { p ->
            val itemShape = IosSquircleShape(14.dp)
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .clip(itemShape)
                    .background(spec.surfaceCardBg)
                    .then(if (!spec.isLight) Modifier.border(0.75.dp, spec.surfaceBorder, itemShape) else Modifier)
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
                    contentPadding = PaddingValues(horizontal = 12.dp, vertical = 0.dp),
                    modifier = Modifier.height(34.dp),
                ) {
                    Text(if (p.mode == "enabled") "仅换源" else "全启用", fontSize = 11.5.sp, maxLines = 1, softWrap = false)
                }
            }
        }
    }
}
