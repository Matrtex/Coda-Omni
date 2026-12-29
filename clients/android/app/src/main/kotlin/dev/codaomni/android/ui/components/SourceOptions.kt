// 音源管理直接展示播放偏好，仅在选择音质时展开选项。
package dev.codaomni.android.ui.components

import androidx.compose.runtime.*
import dev.codaomni.shared.PlatformAccountModel
import dev.codaomni.shared.QualityTierOption

@Composable
internal fun SourceOptions(
    source: PlatformAccountModel,
    tiers: List<QualityTierOption>,
    quality: String,
    qualityLabel: String?,
    index: Int,
    spec: LiquidGlassSpec,
    enabled: Boolean,
    move: (String, Int) -> Unit,
    toggle: (PlatformAccountModel) -> Unit,
    select: (String) -> Unit,
) {
    var choosing by remember { mutableStateOf(false) }
    FolioHeading("播放", spec)
    FolioSwitchRow("启用", source.enabled, spec, enabled, FolioGlyph.Signal) { toggle(source) }
    if (qualityLabel != null) {
        FolioOption("音质", spec, FolioGlyph.Quality, qualityLabel, enabled) { choosing = true }
    }
    if (index == 0) FolioOption("顺序", spec, FolioGlyph.Sort, "主音源")
    else FolioOption("设为主音源", spec, FolioGlyph.Sort, "第 ${index + 1} 位", enabled) { move(source.sourceId, 0) }
    if (choosing) PlatformDialog("音质", spec, { choosing = false }) {
        FolioOption("自动最高", spec, enabled = enabled, selected = quality.isBlank()) {
            select("")
            choosing = false
        }
        tiers.forEach { tier ->
            val title = listOf(tier.label, tier.tag, tier.reason.orEmpty()).filter(String::isNotBlank).distinct().joinToString(" · ")
            FolioOption(title, spec, enabled = enabled && tier.available && tier.selectable, selected = quality == tier.id) {
                select(tier.id)
                choosing = false
            }
        }
        FolioOption("取消", spec) { choosing = false }
    }
}
