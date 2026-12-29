// iOS 27 悬浮重磨砂液态玻璃底栏：顶部双胶囊分离、下滑播放胶囊黏性融入导航行（左导航球 + 中播放胶囊 + 右红搜索球）、右滑收球不触发融合。

package dev.codaomni.android.ui.components

import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.spring
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.WindowInsetsSides
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.material3.IconButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.lerp
import androidx.compose.ui.unit.sp
import dev.codaomni.android.LocalPane
import kotlin.math.roundToInt
import kotlin.math.sin

private data class DockItem(val id: String, val label: String, val icon: CodaIconKind)

private val primaryDockItems = listOf(
    DockItem("home", "主页", CodaIconKind.Home),
    DockItem("discover", "新发现", CodaIconKind.Explore),
    DockItem("plugins", "我的", CodaIconKind.Platforms),
)

private val allDockItems = primaryDockItems + DockItem("search", "搜索", CodaIconKind.Search)

// 悬浮胶囊高度与基础外留白常量，与 MainActivity 页面底部避让保持联动。
internal val DockCapsuleEmbed = 28.dp
internal val DockCapsuleHeight = 54.dp
private val DockNavHeight = 56.dp
private val DockRowGap = 10.dp
private val DockOrbMergedSize = 52.dp
private val DockOrbGap = 10.dp

@Composable
internal fun LiquidGlassDock(
    playerExpanded: Boolean,
    activeTab: String,
    onSelectTab: (String) -> Unit,
    modifier: Modifier = Modifier,
    spec: LiquidGlassSpec = LocalGlassSpec.current,
    safeInsets: WindowInsets = WindowInsets.safeDrawing,
    dockMerged: Boolean = false,
    onExpandDockNav: () -> Unit = {},
    onCompactPlayer: () -> Unit = {},
    miniPlayer: @Composable () -> Unit,
) {
    val sides = safeInsets.only(WindowInsetsSides.Horizontal)
    val density = LocalDensity.current
    val pane = LocalPane.current
    val bottomInset = with(density) {
        (safeInsets.getBottom(this) - pane.margins.getBottom(this)).coerceAtLeast(0).toDp()
    }
    val actionHeight = maxOf(54.dp, 33.dp + with(density) { 14.sp.toDp() })
    if (pane.short) {
        Row(
            modifier.fillMaxWidth().pageBackground(spec).windowInsetsPadding(sides)
                .padding(bottom = bottomInset).height(actionHeight),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            CompactShortDockActions(activeTab, onSelectTab, spec, Modifier.weight(1f))
            IconButton(onClick = onCompactPlayer) {
                CodaSfIcon(CodaSfGlyph.MusicNote, contentDescription = "打开播放台", tint = spec.foregroundInk, size = 22.dp)
            }
        }
        return
    }

    // 关键约束：仅当播放胶囊处于展开态时，下滑才允许触发融合；若用户已右滑收起为小球，则锁定 0f 保持原样。
    // 采用 iOS 26 近似临界阻尼平滑弹簧（0.90f / 240f），消除高频过冲晃动，配合 DockMergeController 320ms 驻留冷却避免中途反复打断。
    val effectiveMerged = dockMerged && playerExpanded
    val mergeState = animateFloatAsState(
        targetValue = if (effectiveMerged) 1f else 0f,
        animationSpec = spring(dampingRatio = 0.90f, stiffness = 240f),
        visibilityThreshold = 0.0005f,
        label = "ios27DockMerge",
    )
    val m = mergeState.value.coerceIn(0f, 1f)
    val bottomPadding = bottomInset + 10.dp
    val totalHeight = DockCapsuleHeight + DockRowGap + DockNavHeight + bottomPadding
    val navRowHeight = lerp(DockNavHeight, DockOrbMergedSize, m)
    val searchSize = lerp(DockNavHeight, DockOrbMergedSize, m)
    val leftOrbSize = DockOrbMergedSize

    BoxWithConstraints(modifier.fillMaxWidth()) {
        val sidePadding = sides.asPaddingValues()
        val direction = LocalLayoutDirection.current
        val horizontalEdge = if (maxWidth < 360.dp) 10.dp else 16.dp
        val usableWidth = (maxWidth - sidePadding.calculateLeftPadding(direction) - sidePadding.calculateRightPadding(direction) - horizontalEdge * 2)
            .coerceAtLeast(180.dp)

        val expandedNavWidth = (usableWidth - searchSize - DockOrbGap).coerceAtLeast(148.dp)
        val curNavWidth = lerp(expandedNavWidth, leftOrbSize, m)
        val mergedPlayerWidth = (usableWidth - leftOrbSize - searchSize - DockOrbGap * 2).coerceAtLeast(120.dp)
        val curPlayerWidth = lerp(usableWidth, mergedPlayerWidth, m)
        val curPlayerOffsetX = lerp(0.dp, leftOrbSize + DockOrbGap, m)
        val curPlayerOffsetY = with(density) { (-(DockNavHeight + DockRowGap).toPx() * (1f - m)).roundToInt() }
        val bridgeColor = if (spec.isLight) Color(0xDCF2F4F9) else Color(0xE2161922)

        Box(
            modifier = Modifier
                .fillMaxWidth()
                .height(totalHeight)
                .windowInsetsPadding(sides)
                .padding(horizontal = horizontalEdge)
                .padding(bottom = bottomPadding),
        ) {
            // 黏性水桥层：融合或展开中段在播放胶囊与左右导航/搜索小球之间拉出短暂柔和液颈
            val bridgeStrength = sin(m * Math.PI).toFloat().coerceIn(0f, 1f)
            if (bridgeStrength > 0.05f) {
                Canvas(modifier = Modifier.fillMaxSize()) {
                    val navCy = size.height - navRowHeight.toPx() * 0.5f
                    val playerCy = navCy + curPlayerOffsetY.toFloat()
                    val leftCx = curNavWidth.toPx() * 0.5f
                    val rightCx = size.width - searchSize.toPx() * 0.5f
                    val playerCenterLeft = curPlayerOffsetX.toPx() + 26.dp.toPx()
                    val playerCenterRight = curPlayerOffsetX.toPx() + curPlayerWidth.toPx() - 26.dp.toPx()
                    val bridgeTint = bridgeColor.copy(alpha = bridgeColor.alpha * bridgeStrength * 0.72f)
                    drawMetaballBridge(
                        center1 = Offset(leftCx, navCy),
                        radius1 = navRowHeight.toPx() * 0.44f,
                        center2 = Offset(playerCenterLeft, playerCy),
                        radius2 = 24.dp.toPx(),
                        color = bridgeTint,
                        maxDistanceFactor = 2.8f,
                    )
                    drawMetaballBridge(
                        center1 = Offset(rightCx, navCy),
                        radius1 = searchSize.toPx() * 0.44f,
                        center2 = Offset(playerCenterRight, playerCy),
                        radius2 = 24.dp.toPx(),
                        color = bridgeTint,
                        maxDistanceFactor = 2.8f,
                    )
                }
            }

            // 1. 底层右侧：iOS 27 独立圆形重磨砂搜索小球（红放大镜点缀）
            SearchOrbButton(
                selected = activeTab == "search",
                mergeProgress = m,
                size = searchSize,
                spec = spec,
                onClick = { onSelectTab("search") },
                modifier = Modifier.align(Alignment.BottomEnd),
            )

            // 2. 底层左侧：导航胶囊 <-> 黏性收缩左侧圆球
            NavigationLiquidPill(
                activeTab = activeTab,
                mergeProgress = m,
                width = curNavWidth,
                height = navRowHeight,
                spec = spec,
                onSelectTab = onSelectTab,
                onExpandNav = onExpandDockNav,
                modifier = Modifier.align(Alignment.BottomStart),
            )

            // 3. 播放胶囊：顶部时悬于导航胶囊正上方独立展开，下滑时沿弹簧连贯沉入底栏中央
            CompositionLocalProvider(LocalDockMergeProgress provides { mergeState.value }) {
                Box(
                    modifier = Modifier
                        .align(Alignment.BottomStart)
                        .offset { IntOffset(curPlayerOffsetX.roundToPx(), curPlayerOffsetY) }
                        .width(curPlayerWidth)
                        .height(lerp(DockCapsuleHeight, DockOrbMergedSize, m)),
                ) {
                    miniPlayer()
                }
            }
        }
    }
}

@Composable
private fun NavigationLiquidPill(
    activeTab: String,
    mergeProgress: Float,
    width: Dp,
    height: Dp,
    spec: LiquidGlassSpec,
    onSelectTab: (String) -> Unit,
    onExpandNav: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val activeItem = primaryDockItems.firstOrNull { it.id == activeTab } ?: primaryDockItems.first()
    val expandedAlpha = (1f - mergeProgress * 2.2f).coerceIn(0f, 1f)
    val collapsedAlpha = ((mergeProgress - 0.36f) / 0.54f).coerceIn(0f, 1f)

    Box(
        modifier = modifier
            .width(width)
            .height(height)
            .iosLiquidGlass(
                cornerRadius = 99.dp,
                tintAlpha = if (spec.isLight) 0.72f else 0.60f,
                elevation = if (spec.isLight) 12.dp else 14.dp,
                isLight = spec.isLight,
            ),
        contentAlignment = Alignment.Center,
    ) {
        if (expandedAlpha > 0.02f) {
            Row(
                modifier = Modifier
                    .fillMaxSize()
                    .padding(horizontal = 6.dp)
                    .graphicsLayer { alpha = expandedAlpha }
                    .selectableGroup(),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                primaryDockItems.forEach { item ->
                    val selected = activeTab == item.id
                    val ink = if (selected) spec.activeAccent else spec.mutedInk.copy(alpha = 0.72f)
                    val interaction = remember { MutableInteractionSource() }
                    Column(
                        modifier = Modifier
                            .weight(1f)
                            .fillMaxHeight()
                            .padding(vertical = 4.dp)
                            .clip(IosSquircleShape(99.dp))
                            .background(if (selected) spec.activePillBg else Color.Transparent)
                            .selectable(
                                selected = selected,
                                enabled = mergeProgress < 0.5f,
                                interactionSource = interaction,
                                indication = null,
                                role = Role.Tab,
                                onClick = { onSelectTab(item.id) },
                            ),
                        horizontalAlignment = Alignment.CenterHorizontally,
                        verticalArrangement = Arrangement.Center,
                    ) {
                        CodaIcon(kind = item.icon, tint = ink, size = 20.dp)
                        Spacer(Modifier.height(2.dp))
                        Text(
                            text = item.label,
                            color = ink,
                            fontSize = 10.5.sp,
                            lineHeight = 12.sp,
                            fontWeight = if (selected) FontWeight.SemiBold else FontWeight.Medium,
                            textAlign = TextAlign.Center,
                            maxLines = 1,
                            softWrap = false,
                            overflow = TextOverflow.Ellipsis,
                        )
                    }
                }
            }
        }

        // 下滑融合态：导航胶囊自然黏性缩为左侧圆形小球，显示当前所在页签图标，点击平滑展开导航胶囊
        if (collapsedAlpha > 0.02f) {
            Box(
                modifier = Modifier
                    .fillMaxSize()
                    .graphicsLayer {
                        alpha = collapsedAlpha
                        val s = 0.82f + 0.18f * collapsedAlpha
                        scaleX = s
                        scaleY = s
                    }
                    .semantics { contentDescription = "展开导航栏" }
                    .clickable(
                        interactionSource = remember { MutableInteractionSource() },
                        indication = null,
                        enabled = mergeProgress >= 0.5f,
                        onClick = onExpandNav,
                    ),
                contentAlignment = Alignment.Center,
            ) {
                CodaIcon(
                    kind = activeItem.icon,
                    tint = spec.foregroundInk,
                    size = 21.dp,
                )
            }
        }
    }
}

@Composable
private fun SearchOrbButton(
    selected: Boolean,
    mergeProgress: Float,
    size: Dp,
    spec: LiquidGlassSpec,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val labelAlpha = (1f - mergeProgress * 2.4f).coerceIn(0f, 1f)
    val interaction = remember { MutableInteractionSource() }
    val searchTint = IOS27_ACCENT_RED

    Box(
        modifier = modifier
            .size(size)
            .iosLiquidGlass(
                cornerRadius = 99.dp,
                tintAlpha = if (spec.isLight) 0.72f else 0.60f,
                elevation = if (spec.isLight) 12.dp else 14.dp,
                isLight = spec.isLight,
            )
            .background(if (selected) searchTint.copy(alpha = if (spec.isLight) 0.12f else 0.18f) else Color.Transparent)
            .selectable(
                selected = selected,
                interactionSource = interaction,
                indication = null,
                role = Role.Tab,
                onClick = onClick,
            ),
        contentAlignment = Alignment.Center,
    ) {
        Column(
            horizontalAlignment = Alignment.CenterHorizontally,
            verticalArrangement = Arrangement.Center,
        ) {
            CodaIcon(
                kind = CodaIconKind.Search,
                tint = searchTint,
                size = lerp(19.dp, 21.dp, mergeProgress),
            )
            if (labelAlpha > 0.04f) {
                Text(
                    text = "搜索",
                    color = searchTint,
                    fontSize = 9.5.sp,
                    lineHeight = 11.sp,
                    fontWeight = if (selected) FontWeight.Bold else FontWeight.SemiBold,
                    maxLines = 1,
                    softWrap = false,
                    modifier = Modifier.graphicsLayer { alpha = labelAlpha },
                )
            }
        }
    }
}

@Composable
private fun CompactShortDockActions(
    activeTab: String,
    onSelectTab: (String) -> Unit,
    spec: LiquidGlassSpec,
    modifier: Modifier,
) {
    val pane = LocalPane.current
    val tabWidth = (pane.width - 49.dp) / allDockItems.size
    val labelSize = with(LocalDensity.current) { minOf(11f, (tabWidth.coerceAtLeast(48.dp) / 3.2f).toSp().value).sp }
    Row(modifier.selectableGroup(), verticalAlignment = Alignment.CenterVertically) {
        allDockItems.forEach { item ->
            val selected = activeTab == item.id
            val ink = when {
                item.id == "search" -> IOS27_ACCENT_RED
                selected -> spec.activeAccent
                else -> spec.mutedInk.copy(alpha = 0.65f)
            }
            val interaction = remember { MutableInteractionSource() }
            Column(
                modifier = Modifier.weight(1f)
                    .selectable(
                        selected = selected,
                        interactionSource = interaction,
                        indication = null,
                        role = Role.Tab,
                        onClick = { onSelectTab(item.id) },
                    )
                    .heightIn(min = 48.dp)
                    .padding(vertical = 4.dp),
                horizontalAlignment = Alignment.CenterHorizontally,
                verticalArrangement = Arrangement.Center,
            ) {
                CodaIcon(kind = item.icon, tint = ink, size = 20.dp)
                Spacer(Modifier.height(2.dp))
                Text(
                    text = item.label,
                    color = ink,
                    fontSize = labelSize,
                    lineHeight = 13.sp,
                    fontWeight = FontWeight.Medium,
                    textAlign = TextAlign.Center,
                    maxLines = 1,
                    softWrap = false,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        }
    }
}
