// Android 插件中心、网关设置、洛雪脚本导入与开放跨端同步面板。

package dev.codaomni.android.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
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
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.codaomni.shared.PluginSummaryModel

@Composable
fun PluginsAndSyncTab(
    bridgeUrlInput: String,
    onBridgeUrlChange: (String) -> Unit,
    onConnectBridge: () -> Unit,
    plugins: List<PluginSummaryModel>,
    likedCount: Int,
    syncStatus: String,
    onPushSync: () -> Unit,
    onPullSync: () -> Unit,
    onInstallPluginUrl: (String) -> Unit,
    onInstallLxScript: (String) -> Unit,
    onTogglePluginMode: (PluginSummaryModel) -> Unit,
) {
    var pluginUrlInput by remember { mutableStateOf("") }
    var lxScriptInput by remember { mutableStateOf("") }

    Column {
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
                colors = ButtonDefaults.buttonColors(containerColor = Color(0xFFFC3C44)),
            ) {
                Text("连接")
            }
        }
        Spacer(modifier = Modifier.height(10.dp))

        // 开放跨端同步（替代 iCloud）
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .clip(RoundedCornerShape(14.dp))
                .background(Color.White.copy(alpha = 0.06f))
                .padding(12.dp),
        ) {
            Text("开放跨端同步", color = Color.White, fontWeight = FontWeight.SemiBold, fontSize = 14.sp)
            if (syncStatus.isNotEmpty()) {
                Text(syncStatus, color = Color.White.copy(alpha = 0.7f), fontSize = 11.5.sp)
            }
            Spacer(modifier = Modifier.height(8.dp))
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                Button(
                    onClick = onPushSync,
                    colors = ButtonDefaults.buttonColors(containerColor = Color(0xFFFC3C44)),
                ) {
                    Text("推送喜欢 ($likedCount)", fontSize = 12.sp)
                }
                Button(
                    onClick = onPullSync,
                    colors = ButtonDefaults.buttonColors(containerColor = Color(0xFF23283A)),
                ) {
                    Text("拉取合并快照", fontSize = 12.sp)
                }
            }
        }
        Spacer(modifier = Modifier.height(10.dp))

        // 安装 URL 插件与洛雪音源脚本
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
            ) {
                Text("装包", fontSize = 12.sp)
            }
        }
        Spacer(modifier = Modifier.height(6.dp))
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
            ) {
                Text("导入LX", fontSize = 12.sp)
            }
        }
        Spacer(modifier = Modifier.height(10.dp))

        Text(
            text = "纯净宿主原则：不内置或发布第三方商业平台插件。已加载 ${plugins.size} 个：",
            color = Color.White.copy(alpha = 0.72f),
            fontSize = 12.sp,
        )
        Spacer(modifier = Modifier.height(8.dp))

        LazyColumn(verticalArrangement = Arrangement.spacedBy(8.dp)) {
            itemsIndexed(plugins) { _, p ->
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
}
