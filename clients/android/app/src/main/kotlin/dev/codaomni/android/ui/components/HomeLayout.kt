// 首页排版独立持久化，展开态按排版呈现音源入口，菜单方案仍决定账户入口。
package dev.codaomni.android.ui.components

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.codaomni.android.storage.AndroidLocalStore

internal enum class HomeLayout(val label: String) {
    E("E 编辑画廊"), F("F 六格快选"), G("G 黑胶唱片室");

    companion object {
        const val KEY = "home_layout_comparison"
        fun from(value: String?) = entries.firstOrNull { it.name == value } ?: G
    }
}

internal data class HomeLayoutChoice(val current: HomeLayout = HomeLayout.G, val select: (HomeLayout) -> Unit = {})
internal val LocalHomeLayout = compositionLocalOf { HomeLayoutChoice() }

@Composable
internal fun rememberHomeLayout(store: AndroidLocalStore, showHome: () -> Unit): HomeLayoutChoice {
    var layout by remember(store) { mutableStateOf(HomeLayout.from(store.getString(HomeLayout.KEY))) }
    return HomeLayoutChoice(layout) {
        layout = it
        store.putString(HomeLayout.KEY, it.name)
        showHome()
    }
}

@Composable
internal fun HomeSourceTabs(
    options: List<HeaderPlatformOption>,
    selected: HeaderPlatformOption,
    spec: LiquidGlassSpec,
    quick: Boolean,
    onSelect: (String) -> Unit,
    onOpenLocal: (() -> Unit)?,
    onExpand: () -> Unit,
    anchor: Modifier,
    modifier: Modifier = Modifier,
) {
    val state = rememberLazyListState()
    LaunchedEffect(selected.id, options) {
        val index = options.indexOfFirst { it.id == selected.id }
        if (index >= 0 && state.layoutInfo.visibleItemsInfo.none { it.index == index }) state.scrollToItem(index)
    }
    LazyRow(
        modifier = modifier.height(44.dp).selectableGroup(),
        state = state,
        horizontalArrangement = Arrangement.spacedBy(if (quick) 8.dp else 25.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        items(options, key = { it.id }, contentType = { "source" }) { option ->
            val active = selected.id == option.id
            val name = if (option.id == "aggregate") "全部" else option.label
            val ink = if (active) spec.foregroundInk else spec.foregroundInk.copy(alpha = 0.59f)
            Box(Modifier.fillParentMaxHeight().widthIn(max = 138.dp).then(if (active) anchor else Modifier)
                .semantics { contentDescription = "切换音乐平台：${option.label}" }
                .tactileSelectable(active, Role.Tab) { if (active) onExpand() else onSelect(option.id) },
                contentAlignment = Alignment.Center) {
                Text(name, Modifier
                    .clip(IosSquircleShape(99.dp))
                    .background(if (quick && active) spec.foregroundInk else Color.Transparent)
                    .padding(horizontal = if (quick) 13.dp else 0.dp, vertical = 6.dp),
                    color = if (quick && active) spec.pageCanvas else ink,
                    fontWeight = if (active) FontWeight.Bold else FontWeight.Medium, fontSize = 15.sp,
                    maxLines = 1, overflow = TextOverflow.Ellipsis)
                if (!quick && active) Box(Modifier.matchParentSize(), contentAlignment = Alignment.BottomStart) {
                    Box(Modifier.fillMaxWidth().height(2.dp).background(spec.platformAccent, IosSquircleShape(1.dp)))
                }
            }
        }
        if (onOpenLocal != null) item {
            Text("本地", Modifier.iosTactileClickable(onClick = onOpenLocal)
                .padding(horizontal = if (quick) 12.dp else 0.dp, vertical = 10.dp),
                fontSize = 15.sp, fontWeight = FontWeight.Medium, color = spec.foregroundInk.copy(alpha = 0.59f))
        }
    }
}

@Composable
internal fun ExpandedHomeHeader(
    layout: HomeLayout, spec: LiquidGlassSpec, collapse: Float,
    options: List<HeaderPlatformOption>, selected: HeaderPlatformOption,
    onSelect: (String) -> Unit, onOpenLocal: (() -> Unit)?, onExpand: () -> Unit,
    anchor: Modifier, onOpenDrawer: () -> Unit, onSettings: () -> Unit, onTitle: () -> Unit,
) {
    val plan = LocalHomeMenu.current.plan
    val quick = layout == HomeLayout.F
    val vinyl = layout == HomeLayout.G
    Column(Modifier.fillMaxWidth().padding(start = 20.dp, end = 20.dp, top = 10.dp)) {
        Row(Modifier.fillMaxWidth().height(46.dp), verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(12.dp)) {
            if (plan == HomeMenuPlan.B || (quick && plan == HomeMenuPlan.A)) {
                HomeMenuButton(plan, spec, onOpenDrawer)
            }
            if (quick) {
                HomeSourceTabs(options, selected, spec, true, onSelect, onOpenLocal, onExpand, anchor, Modifier.weight(1f))
            } else {
                Text(if (vinyl) "唱片室" else "主页", Modifier.weight(1f)
                    .iosTactileClickable(pressedScale = 0.99f, onClick = onTitle),
                    fontSize = minOf(33f - 13f * collapse, 35f / LocalDensity.current.fontScale).sp,
                    fontWeight = FontWeight.Bold, letterSpacing = (-0.6).sp, color = spec.foregroundInk, maxLines = 1)
                if (vinyl) {
                    val menu = plan == HomeMenuPlan.A
                    LiquidGlassOrbButton(42.dp, if (menu) onOpenDrawer else onSettings, isLight = spec.isLight,
                        modifier = Modifier.semantics { contentDescription = if (menu) "打开导航菜单" else "设置与关于" }) {
                        CodaIcon(CodaIconKind.Settings, spec.foregroundInk, 21.dp)
                    }
                } else if (plan == HomeMenuPlan.A) HomeMenuButton(plan, spec, onOpenDrawer)
            }
        }
        if (!quick) Column(Modifier.height(46.dp * (1f - collapse)).graphicsLayer { alpha = 1f - collapse }) {
            if (vinyl) {
                Row(anchor.height(44.dp).semantics { contentDescription = "切换音乐平台：${selected.label}" }
                    .iosTactileClickable(onClick = onExpand),
                    verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    Text(if (selected.id == "aggregate") "全部音源" else selected.label, color = spec.foregroundInk,
                        fontSize = 14.sp, fontWeight = FontWeight.SemiBold, maxLines = 1,
                        modifier = Modifier.weight(1f, fill = false), overflow = TextOverflow.Ellipsis)
                    CodaSfIcon(CodaSfGlyph.ChevronDown, spec.foregroundInk, 11.dp)
                }
                HorizontalDivider(color = spec.foregroundInk.copy(alpha = 0.2f), thickness = 0.7.dp)
            } else HomeSourceTabs(options, selected, spec, false, onSelect, onOpenLocal, onExpand, anchor)
        }
    }
}
