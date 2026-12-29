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
import dev.codaomni.android.ui.components.LiquidGlassSpec
import dev.codaomni.shared.LocalDiagnostics
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import java.util.Locale

internal fun Context.displayPrefs() = getSharedPreferences("player_display", Context.MODE_PRIVATE)

@Composable
internal fun MediaSettings(spec: LiquidGlassSpec, status: (String) -> Unit) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val cache = PlayedAudioCache
    var enabled by remember { mutableStateOf(cache.enabled) }
    var limit by remember { mutableStateOf(cache.limit) }
    var usage by remember { mutableStateOf("计算中") }
    var keepOn by remember { mutableStateOf(context.displayPrefs().getBoolean("keep_on", true)) }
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
    suspend fun refresh() {
        val bytes = withContext(Dispatchers.IO) { cache.disk.usage() }
        usage = String.format(Locale.ROOT, "%.2f MB", bytes / 1048576.0)
    }
    LaunchedEffect(limit) {
        withContext(Dispatchers.IO) { cache.resize(limit) }
        refresh()
    }
    SettingsSectionGroup("已播放音乐缓存", spec) {
        SettingsActionRow("缓存完整音频", if (enabled) "已开启" else "已关闭", spec) {
            enabled = !enabled
            cache.setEnabled(enabled)
        }
        SettingsGroupDivider(spec)
        SettingsActionRow("缓存上限", "$limit MB", spec) {
            limit = cache.levels[(cache.levels.indexOf(limit) + 1) % cache.levels.size]
        }
        SettingsGroupDivider(spec)
        SettingsActionRow("已占空间", usage, spec) { scope.launch { refresh() } }
        SettingsGroupDivider(spec)
        SettingsActionRow("清空播放缓存", "立即清空", spec) {
            cache.cancel()
            scope.launch {
                withContext(Dispatchers.IO) { cache.disk.clear() }
                refresh()
            }
        }
    }
    SettingsSectionGroup("显示与本地诊断", spec) {
        SettingsActionRow("播放页保持常亮", if (keepOn) "已开启" else "已关闭", spec) {
            keepOn = !keepOn
            context.displayPrefs().edit().putBoolean("keep_on", keepOn).apply()
        }
        SettingsGroupDivider(spec)
        SettingsActionRow("导出脱敏诊断", "保存到文件", spec) { export.launch("coda-diagnostics.txt") }
    }
}
