// 音质在同一张面板内往返，档位、可用原因和选择均来自当前音源。
package dev.codaomni.android.ui.components

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.*
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.unit.*
import dev.codaomni.shared.QualityTierOption

@Composable
internal fun SourceOptions(tiers: List<QualityTierOption>, quality: String, spec: LiquidGlassSpec,
    enabled: Boolean, select: (String) -> Unit) {
    Column(Modifier.background(spec.groupPaper, IosSquircleShape(IndexRadii.GroupCard)).padding(horizontal = 16.dp).selectableGroup()) {
        @Composable fun option(id: String, name: String, tag: String, available: Boolean, reason: String = "") {
            val current = id == quality || (id.isEmpty() && tiers.none { it.id == quality })
            Row(Modifier.fillMaxWidth().heightIn(min = 51.dp).semantics { selected = current }
                .iosTactileClickable(enabled && available, role = Role.RadioButton) { select(id) },
                verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                Column(Modifier.weight(1f)) {
                    Text(name, color = if (available) spec.foregroundInk else spec.indexMuted, fontSize = 15.sp)
                    if (reason.isNotBlank()) Text(reason, color = spec.indexMuted, fontSize = 12.sp)
                }
                if (tag.isNotBlank()) Text(tag, color = spec.indexMuted, fontFamily = FontFamily.Monospace, fontSize = 13.sp)
                if (current) Text("✓", color = spec.platformAccent, fontSize = 19.sp)
            }
        }
        option("", "自动最高", "", true)
        tiers.forEach {
            Spacer(Modifier.fillMaxWidth().height(.5.dp).background(spec.rule))
            option(it.id, it.label, it.tag, it.available && it.selectable, it.reason.orEmpty())
        }
    }
    Text("所选音质不可用时，自动切换到可用档位。", color = spec.indexMuted, fontSize = 12.sp)
}
