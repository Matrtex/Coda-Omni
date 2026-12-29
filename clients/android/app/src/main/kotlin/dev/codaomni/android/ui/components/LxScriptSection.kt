// 从文件或粘贴内容导入洛雪脚本，确认后安装并展示当前目标的脚本列表。
package dev.codaomni.android.ui.components

import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import dev.codaomni.shared.BridgeApiClient
import dev.codaomni.shared.LxSource
import dev.codaomni.shared.changeLxSource
import dev.codaomni.shared.importLxScript
import dev.codaomni.shared.listLxSources
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

@OptIn(ExperimentalLayoutApi::class)
@Composable
internal fun LxScriptSection(
    bridge: BridgeApiClient,
    code: String,
    onChange: (String) -> Unit,
    spec: LiquidGlassSpec,
) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    var confirm by remember { mutableStateOf(false) }
    var busy by remember { mutableStateOf(false) }
    var notice by remember { mutableStateOf("") }
    var sources by remember(bridge.baseUrl) { mutableStateOf(emptyList<LxSource>()) }
    val target = if (bridge.hasConfiguredBridge) "Bridge" else "本机"
    suspend fun reload() {
        runCatching { bridge.listLxSources() }.onSuccess { sources = it }
            .onFailure { notice = "无法读取$target 音源列表，请检查连接" }
    }
    LaunchedEffect(bridge.baseUrl, bridge.remoteBridgeOnline) { reload() }
    val picker = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
        if (uri == null) return@rememberLauncherForActivityResult
        scope.launch {
            busy = true
            runCatching {
                withContext(Dispatchers.IO) {
                    context.contentResolver.openInputStream(uri)!!.bufferedReader().use { input ->
                        val text = StringBuilder()
                        val buf = CharArray(8192)
                        while (true) {
                            val n = input.read(buf)
                            if (n < 0) break
                            require(text.length + n <= 2 * 1024 * 1024)
                            text.append(buf, 0, n)
                        }
                        text.toString().removePrefix("\uFEFF").also { require(it.isNotBlank()) }
                    }
                }
            }.onSuccess { onChange(it); notice = "文件已读取，确认后才会执行" }
                .onFailure { notice = "无法读取脚本，请选择不超过 2 MB 的 UTF-8 文件" }
            busy = false
        }
    }
    Text("洛雪 JS 脚本 · $target", color = spec.foregroundInk)
    PlatformField(code, onChange, "粘贴脚本或选择文件", spec, enabled = !busy, lines = 4)
    FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        PlatformButton("选择文件", spec, !busy, accent = false) { picker.launch(arrayOf("*/*")) }
        PlatformButton("导入脚本", spec, !busy && code.isNotBlank()) { confirm = true }
    }
    if (notice.isNotEmpty()) Text(notice, color = spec.secondaryInk)
    if (confirm) PlatformConfirm(
        "在$target 执行第三方脚本？", "脚本可访问网络和曲目信息。请只安装可信来源提供的脚本。",
        "确认导入", spec, { confirm = false },
    ) {
        confirm = false
        busy = true
        scope.launch {
            val result = bridge.importLxScript(code)
            notice = result.message
            if (result.ok) {
                onChange("")
                reload()
            }
            busy = false
        }
    }
    sources.forEach { source ->
        fun change(enabled: Boolean?) {
            busy = true
            scope.launch {
                runCatching { bridge.changeLxSource(source.id, enabled) }
                    .onSuccess { notice = ""; reload() }
                    .onFailure { notice = "操作失败，请检查$target 连接后重试" }
                busy = false
            }
        }
        Text("${source.name} v${source.version} · ${source.platforms.joinToString()}", color = spec.foregroundInk)
        if (source.error != null) Text("初始化失败，请检查脚本兼容性", color = spec.secondaryInk)
        FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            PlatformButton(if (source.enabled) "停用" else "启用", spec, !busy, accent = false) { change(!source.enabled) }
            PlatformButton("移除", spec, !busy) { change(null) }
        }
    }
}
