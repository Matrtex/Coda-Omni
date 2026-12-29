// 巡展基础控件：实面按钮、单滑块分段条、轻操作和只点亮滑钮的开关。
package dev.codaomni.android.ui.components

import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

internal val LiquidGlassSpec.spark get() = if (isLight) Color(0xFFD3EF46) else Color(0xFFD9F65C)
internal val LiquidGlassSpec.signalInk get() = if (isLight) foregroundInk else spark
internal val LiquidGlassSpec.danger get() = if (isLight) Color(0xFFB52D24) else Color(0xFFFF9484)

internal fun Modifier.folioFace(color: Color, radius: Dp = 12.dp) = clip(IosSquircleShape(radius))
    .background(color)
    .background(Brush.linearGradient(listOf(Color(0x0BFFFFFF), Color.Transparent, Color(0x07000000))))

@Composable
internal fun FolioSegments(
    labels: List<String>,
    selected: Int,
    spec: LiquidGlassSpec,
    role: Role = Role.Tab,
    onSelect: (Int) -> Unit,
) {
    val position by animateFloatAsState(selected.coerceAtLeast(0).toFloat(), tween(if (LocalMotion.current) 180 else 0), label = "分段")
    BoxWithConstraints(Modifier.fillMaxWidth().selectableGroup()) {
        val cell = maxWidth / labels.size
        if (selected in labels.indices) Box(Modifier.matchParentSize().padding(vertical = 6.dp)) {
            Box(Modifier.offset(x = cell * position).width(cell).fillMaxHeight().folioFace(spec.activePillBg))
        }
        Row(Modifier.fillMaxWidth().height(IntrinsicSize.Min)) {
            labels.forEachIndexed { index, label ->
                val active = index == selected
                Box(
                    Modifier.weight(1f).fillMaxHeight().heightIn(min = 48.dp)
                        .tactileSelectable(active, role) { onSelect(index) }.padding(vertical = 8.dp, horizontal = 3.dp),
                    contentAlignment = Alignment.Center,
                ) {
                    Text(label, color = if (active) spec.foregroundInk else spec.secondaryInk,
                        fontWeight = if (active) FontWeight.SemiBold else FontWeight.Normal,
                        textAlign = TextAlign.Center, fontSize = if (labels.size > 2) 13.sp else 15.sp, lineHeight = 18.sp)
                }
            }
        }
    }
}

@Composable
internal fun FolioHeading(title: String, spec: LiquidGlassSpec) {
    Text(title, Modifier.padding(bottom = 6.dp), color = spec.secondaryInk, fontSize = 13.sp,
        lineHeight = 18.sp, fontWeight = FontWeight.Medium)
}

@Composable
internal fun FolioSwitchRow(
    label: String,
    checked: Boolean,
    spec: LiquidGlassSpec,
    enabled: Boolean = true,
    glyph: FolioGlyph? = null,
    change: (Boolean) -> Unit,
) {
    val progress by animateFloatAsState(if (checked) 1f else 0f, tween(if (LocalMotion.current) 180 else 0), label = "开关")
    Row(Modifier.fillMaxWidth().clip(IosSquircleShape(12.dp)).toggleable(checked, enabled, Role.Switch, change)
        .heightIn(min = 48.dp), verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(10.dp)) {
        if (glyph != null) FolioIcon(glyph, spec.secondaryInk)
        Text(label, Modifier.weight(1f), color = if (enabled) spec.foregroundInk else spec.mutedInk, style = PanelTypography.item)
        Box(Modifier.size(44.dp, 26.dp).folioFace(if (checked) spec.primaryCtaBg else spec.trackBg, 13.dp).padding(2.dp)) {
            Box(Modifier.offset(x = 18.dp * progress).size(22.dp)
                .background(if (checked) spec.spark else Color.White, CircleShape))
        }
    }
}

@Composable
internal fun FolioOption(
    label: String,
    spec: LiquidGlassSpec,
    glyph: FolioGlyph? = null,
    value: String? = null,
    enabled: Boolean = true,
    danger: Boolean = false,
    selected: Boolean = false,
    action: (() -> Unit)? = null,
) {
    val ink = when {
        !enabled -> spec.mutedInk.copy(alpha = .65f)
        danger -> spec.danger
        else -> spec.foregroundInk
    }
    val target = if (action != null) Modifier.iosTactileClickable(enabled, .99f, role = Role.Button, onClick = action) else Modifier
    Row(Modifier.fillMaxWidth().then(target).heightIn(min = 48.dp), verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(10.dp)) {
        if (glyph != null) FolioIcon(glyph, if (danger) ink else spec.secondaryInk)
        Text(label, Modifier.weight(1f), color = ink, style = PanelTypography.item)
        if (value != null) Text(value, Modifier.widthIn(max = 130.dp), color = spec.secondaryInk, style = PanelTypography.value)
        if (selected) FolioIcon(FolioGlyph.Check, spec.signalInk)
        else if (value != null && action != null) CodaSfIcon(CodaSfGlyph.ChevronRight, spec.secondaryInk, 12.dp)
    }
}
