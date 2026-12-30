// 本地播放偏好、缓存限额与用户主动选择文件的离线诊断导出。
package dev.codaomni.android.ui.screens

import android.content.Context
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.platform.LocalContext
import dev.codaomni.android.playback.PlayedAudioCache
import dev.codaomni.android.ui.components.*
import androidx.compose.foundation.layout.*
import androidx.compose.material3.Text
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.text.font.FontFamily
import dev.codaomni.shared.LocalDiagnostics
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import java.util.Locale

internal fun Context.displayPrefs() = getSharedPreferences("player_display", Context.MODE_PRIVATE)

@Composable
internal fun MediaSettings(spec: LiquidGlassSpec) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val cache = PlayedAudioCache
    var enabled by remember { mutableStateOf(cache.enabled) }
    var limit by remember { mutableStateOf(cache.limit) }
    var usage by remember { mutableStateOf("计算中") }
    var used by remember { mutableStateOf(-1L) }
    var confirm by remember { mutableStateOf(false) }
    var keepOn by remember { mutableStateOf(context.displayPrefs().getBoolean("keep_on", true)) }
    suspend fun refresh() {
        val bytes = withContext(Dispatchers.IO) { cache.disk.usage() }
        used = bytes
        usage = String.format(Locale.ROOT, "%.2f MB", bytes / 1048576.0)
    }
    LaunchedEffect(limit) {
        withContext(Dispatchers.IO) { cache.resize(limit) }
        refresh()
    }
    val menu = LocalHomeMenu.current
    SettingsSectionGroup(1, "外观与播放", spec) {
        Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
            Text("外观", Modifier.weight(1f), color = spec.foregroundInk, fontSize = 15.sp)
            IndexSegments(listOf("浅色", "深色"), if (spec.isLight) 0 else 1, spec, Modifier.width(148.dp)) {
                (menu.themeImmediate ?: menu.theme)(it == 1)
            }
        }
        SettingsGroupDivider(spec)
        SettingsActionRow("播放音质", "按音源设置", spec) { menu.sources() }
        SettingsGroupDivider(spec)
        IndexToggle("播放页保持常亮", keepOn, spec) {
            keepOn = it
            context.displayPrefs().edit().putBoolean("keep_on", it).apply()
        }
    }
    Column {
        SettingsSectionGroup(2, "音频缓存", spec) {
            IndexToggle("缓存完整音频", enabled, spec) {
                enabled = it
                cache.setEnabled(it)
            }
            SettingsGroupDivider(spec)
            IndexSegments(cache.levels.map { if (it < 1024) "$it MB" else "${it / 1024} GB" },
                cache.levels.indexOf(limit), spec, Modifier.fillMaxWidth(), numeric = true) { limit = cache.levels[it] }
            SettingsGroupDivider(spec)
            Row(Modifier.fillMaxWidth().heightIn(min = 48.dp), verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(14.dp)) {
                Text("已用空间", fontSize = 15.sp, color = spec.foregroundInk)
                UsageScale(used, limit, spec, Modifier.weight(1f))
                Text(usage, fontFamily = FontFamily.Monospace, fontSize = 13.sp, color = spec.indexMuted)
            }
            SettingsGroupDivider(spec)
            Text("清空播放缓存…", Modifier.fillMaxWidth().iosTactileClickable { confirm = true }.padding(vertical = 14.dp),
                fontSize = 15.sp, color = spec.platformAccent)
        }
        Text("达到上限后，自动清理最久未播放的缓存。", Modifier.padding(start = 12.dp, top = 8.dp),
            fontSize = 12.sp, color = spec.indexMuted)
    }
    if (confirm) PlatformConfirm("清空播放缓存？", "将删除已缓存的音频，不影响本地音乐和歌单。", "清空", spec,
        { confirm = false }) {
        confirm = false
        cache.cancel()
        scope.launch {
            withContext(Dispatchers.IO) { cache.disk.clear() }
            refresh()
        }
    }
}

@Composable
internal fun DiagnosticsRow(spec: LiquidGlassSpec, status: (String) -> Unit) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val export = rememberLauncherForActivityResult(ActivityResultContracts.CreateDocument("text/plain")) { uri ->
        if (uri != null) scope.launch {
            val saved = withContext(Dispatchers.IO) {
                runCatching {
                    checkNotNull(context.contentResolver.openOutputStream(uri, "wt")).bufferedWriter().use {
                        it.write(LocalDiagnostics.export())
                    }
                }.isSuccess
            }
            status(if (saved) "已导出脱敏诊断" else "无法写入文件，请重新选择保存位置")
        }
    }
    SettingsActionRow("导出脱敏诊断", "保存到文件", spec) { export.launch("coda-diagnostics.txt") }
}
