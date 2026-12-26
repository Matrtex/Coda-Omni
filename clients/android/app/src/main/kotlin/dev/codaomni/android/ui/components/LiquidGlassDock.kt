// 主界面贴底玻璃栏，播放器与三个主页签、搜索入口各自保留独立触区。
package dev.codaomni.android.ui.components

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.WindowInsetsSides
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

private data class DockItem(val id: String, val label: String, val icon: CodaIconKind)

private val dockItems = listOf(
    DockItem("home", "主页", CodaIconKind.Home),
    DockItem("discover", "新发现", CodaIconKind.Explore),
    DockItem("plugins", "我的", CodaIconKind.Platforms),
    DockItem("search", "搜索", CodaIconKind.Search),
)

// 在纯色页面上也能辨认整块玻璃的边界，只在上沿分隔，不沿四周描边。
internal val LiquidGlassSpec.dockTint: Color
    get() = if (isLight) Color(0x0A141518) else Color(0x0FFFFFFF)

@Composable
internal fun LiquidGlassDock(
    playerExpanded: Boolean,
    activeTab: String,
    onSelectTab: (String) -> Unit,
    modifier: Modifier = Modifier,
    isLight: Boolean = false,
    safeInsets: WindowInsets = WindowInsets.safeDrawing,
    miniPlayer: @Composable () -> Unit,
) {
    val spec = LiquidGlassSpec.of(isLight)
    val sides = safeInsets.only(WindowInsetsSides.Horizontal)
    // 去掉旧的全宽底板背景，播放器胶囊与导航胶囊各自使用同款液态玻璃。
    val container = Modifier.fillMaxWidth()
        .windowInsetsPadding(safeInsets.only(WindowInsetsSides.Horizontal + WindowInsetsSides.Bottom))
        .padding(horizontal = 12.dp)

    BoxWithConstraints(modifier.fillMaxWidth()) {
        val padding = sides.asPaddingValues()
        val direction = LocalLayoutDirection.current
        val usableWidth = maxWidth - padding.calculateLeftPadding(direction) - padding.calculateRightPadding(direction)
        if (usableWidth >= 600.dp && maxWidth > maxHeight) {
            Row(container, verticalAlignment = Alignment.CenterVertically) {
                // 收起时只给唱片留位，导航可使用其余宽度。
                val player = if (playerExpanded) Modifier.weight(1.2f) else Modifier.width(80.dp)
                Box(player) { miniPlayer() }
                CapsuleLiquidGlassBox(
                    isLight = isLight,
                    modifier = Modifier.weight(1f).padding(start = 8.dp).height(60.dp),
                ) {
                    DockActions(activeTab, onSelectTab, spec, Modifier.fillMaxSize())
                }
            }
        } else {
            Column(container, verticalArrangement = Arrangement.spacedBy(6.dp)) {
                Box(Modifier.fillMaxWidth()) { miniPlayer() }
                CapsuleLiquidGlassBox(
                    isLight = isLight,
                    modifier = Modifier.fillMaxWidth().height(60.dp),
                ) {
                    DockActions(activeTab, onSelectTab, spec, Modifier.fillMaxSize())
                }
            }
        }
    }
}

@Composable
private fun DockActions(
    activeTab: String,
    onSelectTab: (String) -> Unit,
    spec: LiquidGlassSpec,
    modifier: Modifier,
) {
    Row(
        modifier.selectableGroup(),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        dockItems.forEach { item ->
            if (item.id == "search") {
                Spacer(Modifier.width(1.dp).height(24.dp).background(spec.inputFocusBorder))
            }
            val selected = activeTab == item.id
            val ink = if (selected) spec.activeAccent else spec.mutedInk
            Column(
                modifier = Modifier.weight(1f)
                    .selectable(selected, role = Role.Tab, onClick = { onSelectTab(item.id) })
                    .heightIn(min = 54.dp)
                    .drawBehind {
                        if (selected) {
                            val y = 1.dp.toPx()
                            val half = 12.dp.toPx()
                            drawLine(ink, Offset(center.x - half, y), Offset(center.x + half, y), 2.dp.toPx())
                        }
                    }
                    .padding(top = 5.dp, bottom = 2.dp),
                horizontalAlignment = Alignment.CenterHorizontally,
                verticalArrangement = Arrangement.Center,
            ) {
                CodaIcon(kind = item.icon, tint = ink, size = 23.dp, active = selected)
                Text(
                    text = item.label,
                    color = ink,
                    fontSize = 11.sp,
                    lineHeight = 15.sp,
                    fontWeight = if (selected) FontWeight.SemiBold else FontWeight.Normal,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        }
    }
}
