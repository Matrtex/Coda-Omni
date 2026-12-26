// 音源卡片的顺序、启停和独立音质操作，窄屏与大字模式按可用宽度换行。
package dev.codaomni.android.ui.components

import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import dev.codaomni.shared.PlatformAccountModel
import dev.codaomni.shared.PlatformPreferences

@OptIn(ExperimentalLayoutApi::class)
@Composable
internal fun SourceOptions(
    source: PlatformAccountModel,
    prefs: PlatformPreferences,
    index: Int,
    count: Int,
    spec: LiquidGlassSpec,
    enabled: Boolean,
    move: (String, Int) -> Unit,
    toggle: (PlatformAccountModel) -> Unit,
) {
    val id = source.sourceId
    val tiers = source.qualityCatalog?.menuQualities ?: source.qualities
    var quality by remember(id) { mutableStateOf(prefs.quality(id)) }
    var show by remember(id) { mutableStateOf(false) }
    fun select(value: String) {
        quality = value
        prefs.choose(id, value)
        show = false
    }
    FlowRow {
        if (index == 0) TextButton({}, enabled = false) { Text("主音源", color = spec.foregroundInk) }
        else {
            TextButton({ move(id, 0) }, enabled = enabled) { Text("设为主音源", color = spec.foregroundInk) }
            TextButton({ move(id, index - 1) }, enabled = enabled) { Text("上移", color = spec.foregroundInk) }
        }
        if (index < count - 1) TextButton({ move(id, index + 1) }, enabled = enabled) { Text("下移", color = spec.foregroundInk) }
        TextButton({ toggle(source) }, enabled = enabled) { Text(if (source.enabled) "停用" else "启用", color = spec.foregroundInk) }
        if (tiers.isNotEmpty() || quality.isNotBlank()) {
            val label = tiers.find { it.id == quality }?.label ?: "自动最高"
            TextButton({ quality = prefs.quality(id); show = true }, enabled = enabled) { Text("优先音质 · $label", color = spec.foregroundInk) }
        }
    }
    if (show) AlertDialog(
        onDismissRequest = { show = false },
        title = { Text("${source.name} · 优先音质") },
        text = {
            Column(Modifier.verticalScroll(rememberScrollState())) {
                TextButton({ select("") }) { Text("自动选择最高可用音质") }
                tiers.forEach { tier ->
                    TextButton({ select(tier.id) }, enabled = tier.available && tier.selectable) {
                        Text(listOf(tier.label, tier.tag, tier.reason.orEmpty()).filter { it.isNotBlank() }.joinToString(" · "))
                    }
                }
            }
        },
        confirmButton = { TextButton({ show = false }) { Text("取消") } },
    )
}
