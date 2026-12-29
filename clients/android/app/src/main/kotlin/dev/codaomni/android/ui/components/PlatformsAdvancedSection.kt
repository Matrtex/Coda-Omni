// Android 平台页折叠式高级扩展实验室区：自托管 Bridge 地址、跨端快照同步、手动插件 URL 与洛雪脚本导入。

package dev.codaomni.android.ui.components

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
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
    spec: LiquidGlassSpec,
    onPushSync: () -> Unit,
    onPullSync: () -> Unit,
    onInstallPluginUrl: (String) -> Unit,
    bridge: dev.codaomni.shared.BridgeApiClient,
    onTogglePluginMode: (PluginSummaryModel) -> Unit,
) {
    Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
        Column(Modifier.fillMaxWidth().platformGlass(spec).padding(14.dp),
            verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Text("跨端同步", color = spec.foregroundInk, fontWeight = FontWeight.SemiBold, fontSize = 16.sp)
            Text("连接自托管 Bridge 后可同步收藏，留空使用本机沙盒。", color = spec.secondaryInk, fontSize = 13.sp)
            PlatformField(bridgeUrlInput, onBridgeUrlChange, "Bridge 地址", spec)
            if (syncStatus.isNotBlank()) Text(syncStatus, color = spec.secondaryInk, fontSize = 13.sp)
            FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                PlatformPill("连接", spec, onClick = onConnectBridge)
                PlatformPill("推送喜欢 ($likedCount)", spec, accent = false, onClick = onPushSync)
                PlatformPill("拉取合并快照", spec, accent = false, onClick = onPullSync)
            }
        }
        Column(Modifier.fillMaxWidth().platformGlass(spec).padding(14.dp),
            verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Text("手动安装", color = spec.foregroundInk, fontWeight = FontWeight.SemiBold, fontSize = 16.sp)
            PlatformField(pluginUrlInput, onPluginUrlChange, ".codaplugin 下载链接", spec)
            PlatformPill("安装插件", spec, pluginUrlInput.isNotBlank()) {
                onInstallPluginUrl(pluginUrlInput.trim())
                onPluginUrlChange("")
            }
            LxScriptSection(bridge, lxScriptInput, onLxScriptChange, spec)
        }
        plugins.forEach { plugin ->
            Row(
                Modifier.fillMaxWidth().platformGlass(spec).padding(14.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                Column(Modifier.weight(1f)) {
                    Text("${plugin.name} v${plugin.version}", color = spec.foregroundInk,
                        fontWeight = FontWeight.SemiBold, fontSize = 14.sp)
                    Text("${plugin.mode} · ${if (plugin.active) "运行中" else "未激活"}",
                        color = spec.secondaryInk, fontSize = 13.sp)
                }
                PlatformPill(if (plugin.mode == "enabled") "仅换源" else "全启用", spec) { onTogglePluginMode(plugin) }
            }
        }
    }
}
