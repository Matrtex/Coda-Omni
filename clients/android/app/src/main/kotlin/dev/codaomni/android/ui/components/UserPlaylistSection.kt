// Android 跨平台用户歌单分组展示组件：极简 Apple Music 杂志风轻盈文字分组标签与清晰分区节奏。

package dev.codaomni.android.ui.components

import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.ui.graphics.lerp
import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.core.spring
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.codaomni.shared.PlaylistGroupSection
import dev.codaomni.shared.PlaylistItemModel
import dev.codaomni.shared.groupUserPlaylistsByPlatform

/** 极简杂志风歌单分组文字标签栏：单平台隐藏重复平台标签，选中态使用柔和细指示条替代刺眼实心色块。 */
@Composable
fun PlaylistGroupFilterBar(
    groups: List<PlaylistGroupSection>,
    totalCount: Int,
    selectedGroupKey: String,
    spec: LiquidGlassSpec,
    onSelectGroup: (String) -> Unit,
    modifier: Modifier = Modifier,
    persistKey: String? = null,
) {
    if (groups.isEmpty()) return
    val multiPlatform = remember(groups) { groups.map { it.sourceId }.distinct().size > 1 }
    val rowState = rememberPersistentLazyListState(persistKey)

    LazyRow(
        state = rowState,
        modifier = modifier
            .fillMaxWidth()
            .trailingEdgeFade(0.08f),
        contentPadding = PaddingValues(start = 2.dp, end = 22.dp),
        horizontalArrangement = Arrangement.spacedBy(20.dp),
    ) {
        item(key = "group-all") {
            EditorialGroupTab(
                label = "全部",
                count = totalCount,
                selected = selectedGroupKey == "all",
                spec = spec,
                onClick = { onSelectGroup("all") },
            )
        }

        items(groups, key = { it.key }) { group ->
            EditorialGroupTab(
                label = group.chipLabel(multiPlatform),
                count = group.playlists.size,
                selected = selectedGroupKey == group.key,
                spec = spec,
                onClick = { onSelectGroup(group.key) },
            )
        }
    }
}

@Composable
private fun EditorialGroupTab(
    label: String,
    count: Int,
    selected: Boolean,
    spec: LiquidGlassSpec,
    onClick: () -> Unit,
) {
    // 只插值选中程度，切换主题的第一帧直接使用新色板，避免波纹截到旧前景色。
    val selection by animateFloatAsState(
        targetValue = if (selected) 1f else 0f,
        animationSpec = tween(180),
        label = "selection",
    )
    val labelColor = lerp(spec.mutedInk.copy(alpha = 0.72f), spec.foregroundInk, selection)
    val countColor = lerp(spec.mutedInk.copy(alpha = 0.62f), spec.secondaryInk, selection)
    val indicatorWidth by animateDpAsState(
        targetValue = if (selected) 20.dp else 0.dp,
        animationSpec = spring(dampingRatio = 0.78f, stiffness = Spring.StiffnessMedium),
        label = "groupTabBarW",
    )
    val interaction = remember { MutableInteractionSource() }

    Column(
        modifier = Modifier
            .clickable(interactionSource = interaction, indication = null, onClick = onClick)
            .padding(vertical = 2.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Row(
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(5.dp),
        ) {
            Text(
                text = label,
                color = labelColor,
                fontSize = 14.sp,
                letterSpacing = (-0.1).sp,
                fontWeight = if (selected) FontWeight.SemiBold else FontWeight.Medium,
                maxLines = 1,
            )
            Text(
                text = count.toString(),
                color = countColor,
                fontSize = 12.sp,
                fontWeight = FontWeight.Normal,
                style = TextStyle(fontFeatureSettings = "tnum"),
                maxLines = 1,
            )
        }
        Spacer(modifier = Modifier.height(5.dp))
        Box(
            modifier = Modifier
                .width(indicatorWidth)
                .height(2.4.dp)
                .clip(RoundedCornerShape(99.dp))
                .background(if (selected) spec.foregroundInk else Color.Transparent),
        )
    }
}

/** 主页「我的歌单」分组货架：极简轻盈文字标签切组，点击标题进入全屏分组大屏。 */
@Composable
fun HomeUserPlaylistsSection(
    playlists: List<PlaylistItemModel>,
    activePlaylistKey: String?,
    isPlaying: Boolean,
    isLight: Boolean,
    headerEndPadding: Dp = 0.dp,
    onOpenAll: () -> Unit,
    onOpenPlaylist: (PlaylistItemModel) -> Unit,
    onPlayPlaylist: (PlaylistItemModel) -> Unit,
) {
    val spec = LiquidGlassSpec.of(isLight)
    val groups = remember(playlists) { groupUserPlaylistsByPlatform(playlists) }
    var selectedGroupKey by remember { mutableStateOf("all") }

    LaunchedEffect(groups) {
        if (selectedGroupKey != "all" && groups.none { it.key == selectedGroupKey }) {
            selectedGroupKey = "all"
        }
    }

    val visiblePlaylists = remember(groups, selectedGroupKey) {
        if (selectedGroupKey == "all") {
            groups.flatMap { it.playlists }
        } else {
            groups.firstOrNull { it.key == selectedGroupKey }?.playlists.orEmpty()
        }
    }

    Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
        val title: @Composable () -> Unit = {
            HomeSectionHeader(
                title = "我的歌单",
                countBadge = playlists.size.toString(),
                spec = spec,
                modifier = Modifier.padding(end = headerEndPadding),
                onClick = onOpenAll,
            )
        }
        val filters: @Composable () -> Unit = {
            if (groups.size > 1) {
                PlaylistGroupFilterBar(
                    groups = groups,
                    totalCount = playlists.size,
                    selectedGroupKey = selectedGroupKey,
                    spec = spec,
                    onSelectGroup = { selectedGroupKey = it },
                    persistKey = "home:my-playlists-groups",
                )
            }
        }
        if (dev.codaomni.android.LocalPane.current.landscape) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Box(Modifier.width(164.dp)) { title() }
                Box(Modifier.weight(1f)) { filters() }
            }
        } else {
            title()
            filters()
        }

        HorizontalPlaylistRow(
            playlists = visiblePlaylists,
            activePlaylistKey = activePlaylistKey,
            isPlaying = isPlaying,
            isLight = isLight,
            onOpenPlaylist = onOpenPlaylist,
            onPlayPlaylist = onPlayPlaylist,
            persistKey = "home:my-playlists:$selectedGroupKey",
        )
    }
}

/** 全屏「我的歌单」分组区块标题行：极简标题 + 轻量化等宽数字计数。 */
@Composable
fun PlaylistGroupSectionHeader(
    section: PlaylistGroupSection,
    spec: LiquidGlassSpec,
    modifier: Modifier = Modifier,
) {
    Row(
        modifier = modifier
            .fillMaxWidth()
            .padding(top = 8.dp, bottom = 2.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Text(
            text = section.sectionTitle,
            color = spec.foregroundInk,
            fontSize = 15.5.sp,
            fontWeight = FontWeight.Bold,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
            modifier = Modifier.weight(1f),
        )
        Text(
            text = "${section.playlists.size} 个",
            color = spec.mutedInk,
            fontSize = 12.sp,
            fontWeight = FontWeight.Medium,
            style = TextStyle(fontFeatureSettings = "tnum"),
        )
    }
}
