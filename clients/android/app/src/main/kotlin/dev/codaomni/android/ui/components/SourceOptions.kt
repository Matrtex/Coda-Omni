// 将音源排序、启停和音质选择收进账号详情，保留音质可用性限制。
package dev.codaomni.android.ui.components

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.codaomni.shared.PlatformAccountModel
import dev.codaomni.shared.QualityTierOption

@OptIn(ExperimentalLayoutApi::class)
@Composable
internal fun SourceOptions(
    source: PlatformAccountModel,
    tiers: List<QualityTierOption>,
    quality: String,
    qualityLabel: String?,
    index: Int,
    count: Int,
    spec: LiquidGlassSpec,
    enabled: Boolean,
    move: (String, Int) -> Unit,
    toggle: (PlatformAccountModel) -> Unit,
    select: (String) -> Unit,
) {
    var choosing by remember { mutableStateOf(false) }
    val id = source.sourceId
    Text(if (index == 0) "主音源" else "音源顺序 · 第 ${index + 1} 位",
        color = spec.secondaryInk, fontSize = 14.sp, fontWeight = FontWeight.SemiBold)
    FlowRow(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        if (index > 0) {
            PlatformPill("设为主音源", spec, enabled, accent = false) { move(id, 0) }
            PlatformPill("上移", spec, enabled, accent = false) { move(id, index - 1) }
        }
        if (index < count - 1) PlatformPill("下移", spec, enabled, accent = false) { move(id, index + 1) }
        PlatformPill(if (source.enabled) "停用" else "启用", spec, enabled, accent = false) { toggle(source) }
    }
    if (qualityLabel != null) PlatformPill("优先音质 · $qualityLabel", spec, enabled) { choosing = true }
    if (choosing) PlatformDialog("优先音质", spec, { choosing = false }) {
        PlatformPill("自动选择最高可用音质", spec, enabled, accent = quality.isBlank()) {
            select("")
            choosing = false
        }
        tiers.forEach { tier ->
            val title = listOf(tier.label, tier.tag, tier.reason.orEmpty()).filter { it.isNotBlank() }.joinToString(" · ")
            PlatformPill(title, spec, enabled && tier.available && tier.selectable, accent = quality == tier.id) {
                select(tier.id)
                choosing = false
            }
        }
        PlatformPill("取消", spec, accent = false) { choosing = false }
    }
}
