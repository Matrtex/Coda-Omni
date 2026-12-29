// 通透液态玻璃双排等宽悬浮底栏（定稿方案 A 精雕）：柔和环境投影、随色内凹选中胶囊、搜索收起态 Active 与左侧导航球原位向上液态 Popover。

package dev.codaomni.android.ui.components

import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.spring
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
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
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.TransformOrigin
import androidx.compose.ui.graphics.drawscope.DrawScope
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

internal data class DockItem(val id: String, val label: String, val icon: CodaIconKind)

internal val allDockItems = listOf(
    DockItem("home", "主页", CodaIconKind.Home),
    DockItem("discover", "新发现", CodaIconKind.Explore),
    DockItem("plugins", "我的", CodaIconKind.Platforms),
    DockItem("search", "搜索", CodaIconKind.Search),
)

internal val primaryPopoverItems = listOf(
    DockItem("home", "主页", CodaIconKind.Home),
    DockItem("discover", "新发现", CodaIconKind.Explore),
    DockItem("plugins", "我的", CodaIconKind.Platforms),
)

// 悬浮胶囊高度与基础外留白常量，与 MainActivity 页面底部避让保持联动。
internal val DockCapsuleEmbed = 28.dp
internal val DockCapsuleHeight = 54.dp
private val DockNavBaseHeight = 60.dp
private val DockRowGap = 7.dp
private val DockOrbMergedSize = 52.dp
private val DockOrbGap = 10.dp
internal val DockLightAccentRed = Color(0xFFE52240)

/** 绘制干净、柔和的胶囊底部环境投影（解决浅色模式下外胶囊与瓷白底面融在一起缺少悬浮体量感的问题，零生硬黑边）。 */
internal fun DrawScope.drawSoftCapsuleAmbientShadow(
    left: Float,
    top: Float,
    width: Float,
    height: Float,
    cornerRadius: Float,
    isLight: Boolean,
) {
    if (width <= 2f || height <= 2f) return
    val layers = if (isLight) {
        listOf(
            Triple(1.5.dp.toPx(), 1.5.dp.toPx(), 0.055f),
            Triple(3.5.dp.toPx(), 3.2.dp.toPx(), 0.042f),
            Triple(6.5.dp.toPx(), 5.5.dp.toPx(), 0.026f),
        )
    } else {
        listOf(
            Triple(1.5.dp.toPx(), 2.0.dp.toPx(), 0.14f),
            Triple(4.0.dp.toPx(), 4.5.dp.toPx(), 0.09f),
        )
    }
    for ((spread, offsetY, alpha) in layers) {
        val r = cornerRadius + spread
        drawRoundRect(
            color = Color.Black.copy(alpha = alpha),
            topLeft = Offset(left - spread, top + offsetY - spread * 0.45f),
            size = Size(width + spread * 2f, height + spread * 1.45f),
            cornerRadius = CornerRadius(r, r),
        )
    }
}

@Composable
internal fun LiquidGlassDock(
    playerExpanded: Boolean,
    activeTab: String,
    onSelectTab: (String) -> Unit,
    modifier: Modifier = Modifier,
    spec: LiquidGlassSpec = LocalGlassSpec.current,
    safeInsets: WindowInsets = WindowInsets.safeDrawing,
    dockMerged: Boolean = false,
    navPopoverOpen: Boolean = false,
    onExpandDockNav: () -> Unit = {},
    onCompactPlayer: () -> Unit = {},
    dockStyle: DockVisualStyle = LocalDockVisualStyle.current,
    miniPlayer: @Composable () -> Unit,
) {
    val sides = safeInsets.only(WindowInsetsSides.Horizontal)
    val density = LocalDensity.current
    val pane = LocalPane.current
    val bottomInset = with(density) {
        (safeInsets.getBottom(this) - pane.margins.getBottom(this)).coerceAtLeast(0).toDp()
    }
    val actionHeight = maxOf(54.dp, 33.dp + with(density) { 14.sp.toDp() })
    if (pane.useRail) {
        Box(modifier.fillMaxSize().windowInsetsPadding(safeInsets)) {
            NavigationLiquidPill(
                activeTab, activeTab, false, 0f, 64.dp, minOf(pane.height - 6.dp, 257.dp),
                spec, onSelectTab, {}, Modifier.align(Alignment.CenterStart).padding(start = 10.dp),
                vertical = true,
            )
            Box(
                Modifier.align(Alignment.BottomCenter).padding(start = pane.railSpace + 12.dp, end = 12.dp, bottom = 6.dp)
                    .width(minOf(412.dp, pane.width - pane.railSpace - 24.dp)).height(DockCapsuleHeight),
            ) { miniPlayer() }
        }
        return
    }
    if (pane.landscape) {
        Row(
            modifier.windowInsetsPadding(sides).padding(bottom = bottomInset),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            NavigationLiquidPill(activeTab, activeTab, false, 0f, 332.dp, actionHeight, spec, onSelectTab, {})
            LiquidGlassOrbButton(size = 48.dp, isLight = spec.isLight, onClick = onCompactPlayer) {
                CodaSfIcon(CodaSfGlyph.MusicNote, contentDescription = "打开播放台", tint = spec.foregroundInk, size = 22.dp)
            }
        }
        return
    }
    if (pane.short) {
        Row(
            modifier.fillMaxWidth().pageBackground(spec).windowInsetsPadding(sides)
                .padding(bottom = bottomInset).height(actionHeight),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            CompactShortDockActions(activeTab, onSelectTab, spec, Modifier.weight(1f))
            LiquidGlassOrbButton(38.dp, onCompactPlayer, isLight = spec.isLight, touchSize = 48.dp) {
                CodaSfIcon(CodaSfGlyph.MusicNote, contentDescription = "打开播放台", tint = spec.foregroundInk, size = 22.dp)
            }
        }
        return
    }

    // 关键约束：仅当播放胶囊处于展开态时，下滑才允许触发融合；若用户已右滑收起为小球，则锁定 0f 保持原样。
    val effectiveMerged = dockMerged && playerExpanded
    val mergeState = animateFloatAsState(
        targetValue = if (effectiveMerged) 1f else 0f,
        animationSpec = spring(dampingRatio = 0.90f, stiffness = 240f),
        visibilityThreshold = 0.0005f,
        label = "ios27DockMerge",
    )
    val m = mergeState.value.coerceIn(0f, 1f)
    val navExpandedHeight = maxOf(DockNavBaseHeight, 38.dp + with(density) { 11.sp.toDp() })
    val bottomPadding = bottomInset + 10.dp
    val totalHeight = DockCapsuleHeight + DockRowGap + navExpandedHeight + bottomPadding
    val navRowHeight = lerp(navExpandedHeight, DockOrbMergedSize, m)
    val searchSize = DockOrbMergedSize
    val leftOrbSize = DockOrbMergedSize
    val mergedSearchAlpha = ((m - 0.36f) / 0.54f).coerceIn(0f, 1f)

    // 记录最近访问的主页签（主页/新发现/我的），搜索收起态下左侧导航球展示主图标，右侧搜索球高亮 Active，避免双放大镜冲突
    var lastPrimaryTab by remember { mutableStateOf("home") }
    LaunchedEffect(activeTab) {
        if (activeTab != "search") lastPrimaryTab = activeTab
    }

    BoxWithConstraints(modifier.fillMaxWidth()) {
        val sidePadding = sides.asPaddingValues()
        val direction = LocalLayoutDirection.current
        val horizontalEdge = if (maxWidth < 360.dp) 10.dp else 16.dp
        val usableWidth = (maxWidth - sidePadding.calculateLeftPadding(direction) - sidePadding.calculateRightPadding(direction) - horizontalEdge * 2)
            .coerceAtLeast(192.dp)

        // 常态下上排播放胶囊与下排四等分导航胶囊 100% 等宽对齐；下滑融合时平滑收缩为「左导航球 + 中播放胶囊 + 右搜索球」
        val curNavWidth = lerp(usableWidth, leftOrbSize, m)
        val mergedPlayerWidth = (usableWidth - leftOrbSize - searchSize - DockOrbGap * 2).coerceAtLeast(120.dp)
        val curPlayerWidth = lerp(usableWidth, mergedPlayerWidth, m)
        val curPlayerOffsetX = lerp(0.dp, leftOrbSize + DockOrbGap, m)
        val curPlayerOffsetY = with(density) { (-(navExpandedHeight + DockRowGap).toPx() * (1f - m)).roundToInt() }
        val bridgeColor = if (spec.isLight) Color(0xB8F2F4F9) else Color(0xB8161922)

        Box(
            modifier = Modifier
                .fillMaxWidth()
                .height(totalHeight)
                .windowInsetsPadding(sides)
                .padding(horizontal = horizontalEdge)
                .padding(bottom = bottomPadding),
        ) {
            // 黏性水桥层：融合或展开中段在播放胶囊与左右小球之间拉出短暂柔和液颈
            val bridgeStrength = sin(m * Math.PI).toFloat().coerceIn(0f, 1f)
            if (bridgeStrength > 0.05f) {
                Canvas(modifier = Modifier.fillMaxSize()) {
                    val navCy = size.height - navRowHeight.toPx() * 0.5f
                    val playerCy = navCy + curPlayerOffsetY.toFloat()
                    val leftCx = curNavWidth.toPx() * 0.5f
                    val rightCx = size.width - searchSize.toPx() * 0.5f
                    val playerCenterLeft = curPlayerOffsetX.toPx() + 26.dp.toPx()
                    val playerCenterRight = curPlayerOffsetX.toPx() + curPlayerWidth.toPx() - 26.dp.toPx()
                    val bridgeTint = bridgeColor.copy(alpha = bridgeColor.alpha * bridgeStrength * 0.70f)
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

            // 1. 下滑融合态右侧独立搜索球（进入搜索保持收起态不变，并展示清晰珊瑚红 Active 态）
            if (mergedSearchAlpha > 0.02f) {
                MergedSearchOrbButton(
                    selected = activeTab == "search",
                    alpha = mergedSearchAlpha,
                    enabled = m >= 0.5f,
                    size = searchSize,
                    spec = spec,
                    onClick = { onSelectTab("search") },
                    modifier = Modifier.align(Alignment.BottomEnd),
                )
            }

            // 2. 底层全宽导航胶囊（定稿方案 A）<-> 下滑黏性收缩左侧导航球（点击原位向上弹出紧凑液态玻璃 Popover）
            NavigationLiquidPill(
                activeTab = activeTab,
                collapsedTabId = lastPrimaryTab,
                navPopoverOpen = navPopoverOpen,
                mergeProgress = m,
                width = curNavWidth,
                height = navRowHeight,
                spec = spec,
                onSelectTab = onSelectTab,
                onExpandNav = onExpandDockNav,
                modifier = Modifier.align(Alignment.BottomStart),
            )

            // 3. 上排播放胶囊：顶部等宽悬于导航胶囊正上方（7dp 窄间距），下滑沿弹簧连贯沉入底栏中央（Popover 展开时原地不动）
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

/** 左侧导航球「形态一」：原位向上液态弹出的紧凑液态玻璃导航浮层（主页 / 新发现 / 我的），与播放胶囊共用同一套液态玻璃材质。 */
@Composable
internal fun CollapsedNavPopoverOverlay(
    visible: Boolean,
    activeTab: String,
    spec: LiquidGlassSpec,
    safeInsets: WindowInsets = WindowInsets.safeDrawing,
    onSelectTab: (String) -> Unit,
    onDismiss: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val progress by animateFloatAsState(
        targetValue = if (visible) 1f else 0f,
        animationSpec = spring(dampingRatio = 0.78f, stiffness = 360f),
        visibilityThreshold = 0.001f,
        label = "collapsedNavPopover",
    )
    if (!visible && progress <= 0.01f) return

    val sides = safeInsets.only(WindowInsetsSides.Horizontal)
    val density = LocalDensity.current
    val pane = LocalPane.current
    val bottomInset = with(density) {
        (safeInsets.getBottom(this) - pane.margins.getBottom(this)).coerceAtLeast(0).toDp()
    }
    val bottomOffset = bottomInset + 10.dp + DockOrbMergedSize + 10.dp
    val accentRed = if (spec.isLight) DockLightAccentRed else IOS27_ACCENT_RED

    BoxWithConstraints(modifier = modifier.fillMaxSize()) {
        val horizontalEdge = if (maxWidth < 360.dp) 10.dp else 16.dp

        // 点击空白处自动自然收回小球
        if (visible) {
            Box(
                modifier = Modifier
                    .fillMaxSize()
                    .clickable(
                        interactionSource = remember { MutableInteractionSource() },
                        indication = null,
                        onClick = onDismiss,
                    ),
            )
        }

        // 原位正上方液态弹出的紧凑液态玻璃浮层（复用全局统一液态玻璃材质 + 柔和底部环境投影）
        val p = progress.coerceIn(0f, 1f)
        val slideY = with(density) { (1f - p) * 18.dp.toPx() }
        val scale = 0.74f + 0.26f * p
        Box(
            modifier = Modifier
                .align(Alignment.BottomStart)
                .windowInsetsPadding(sides)
                .padding(start = horizontalEdge, bottom = bottomOffset)
                .width(148.dp)
                .graphicsLayer {
                    alpha = p
                    scaleX = scale
                    scaleY = scale
                    translationY = slideY
                    transformOrigin = TransformOrigin(0.20f, 1f)
                }
                .drawBehind {
                    drawSoftCapsuleAmbientShadow(
                        left = 0f,
                        top = 0f,
                        width = size.width,
                        height = size.height,
                        cornerRadius = 24.dp.toPx(),
                        isLight = spec.isLight,
                    )
                }
                .iosLiquidGlass(
                    cornerRadius = 24.dp,
                    tintAlpha = LiquidGlassOpticalParams.unifiedRequestedTint(spec.isLight),
                    elevation = 14.dp,
                    isLight = spec.isLight,
                    blurRadius = LiquidGlassOpticalParams.unifiedBlurRadiusDp(spec.isLight),
                )
                .padding(6.dp),
        ) {
            Column(verticalArrangement = Arrangement.spacedBy(3.dp)) {
                primaryPopoverItems.forEach { item ->
                    val selected = activeTab == item.id
                    val itemInteraction = remember { MutableInteractionSource() }
                    val itemPressed by itemInteraction.collectIsPressedAsState()
                    val itemScale by animateFloatAsState(
                        targetValue = if (itemPressed) 0.96f else 1f,
                        animationSpec = spring(dampingRatio = 0.84f, stiffness = 440f),
                        visibilityThreshold = 0.001f,
                        label = "popoverItemScale_${item.id}",
                    )
                    val iconTint = if (selected) accentRed else if (spec.isLight) spec.foregroundInk.copy(alpha = 0.84f) else Color(0xF0F4F6FA)
                    val textTint = if (selected) accentRed else if (spec.isLight) spec.foregroundInk.copy(alpha = 0.88f) else Color(0xF0F2F5FA)

                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .height(42.dp)
                            .graphicsLayer {
                                scaleX = itemScale
                                scaleY = itemScale
                            }
                            .clip(IosSquircleShape(16.dp))
                            .drawBehind {
                                if (selected) {
                                    drawPlanARecessedCapsule(
                                        topLeft = Offset.Zero,
                                        pillSize = size,
                                        corner = CornerRadius(16.dp.toPx(), 16.dp.toPx()),
                                        isLight = spec.isLight,
                                    )
                                }
                            }
                            .clickable(
                                interactionSource = itemInteraction,
                                indication = null,
                                enabled = p > 0.45f,
                                onClick = {
                                    onSelectTab(item.id)
                                    onDismiss()
                                },
                            )
                            .padding(horizontal = 12.dp),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(10.dp),
                    ) {
                        CodaIcon(kind = item.icon, tint = iconTint, size = 19.dp)
                        Text(
                            text = item.label,
                            color = textTint,
                            fontSize = 13.5.sp,
                            fontWeight = if (selected) FontWeight.SemiBold else FontWeight.Medium,
                            maxLines = 1,
                            softWrap = false,
                            overflow = TextOverflow.Ellipsis,
                        )
                    }
                }
            }
        }
    }
}

@Composable
private fun MergedSearchOrbButton(
    selected: Boolean,
    alpha: Float,
    enabled: Boolean,
    size: Dp,
    spec: LiquidGlassSpec,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val interaction = remember { MutableInteractionSource() }
    val pressed by interaction.collectIsPressedAsState()
    val scaleState = animateFloatAsState(
        targetValue = if (pressed) 0.95f else 1f,
        animationSpec = spring(dampingRatio = 0.84f, stiffness = 420f),
        visibilityThreshold = 0.001f,
        label = "mergedSearchOrbScale",
    )
    val accentRed = if (spec.isLight) DockLightAccentRed else IOS27_ACCENT_RED

    Box(
        modifier = modifier
            .size(size)
            .graphicsLayer {
                this.alpha = alpha
                val s = (0.82f + 0.18f * alpha) * scaleState.value
                scaleX = s
                scaleY = s
            }
            .drawBehind {
                drawSoftCapsuleAmbientShadow(
                    left = 0f,
                    top = 0f,
                    width = this.size.width,
                    height = this.size.height,
                    cornerRadius = this.size.minDimension * 0.5f,
                    isLight = spec.isLight,
                )
            }
            .iosLiquidGlass(
                cornerRadius = 99.dp,
                tintAlpha = LiquidGlassOpticalParams.unifiedRequestedTint(spec.isLight),
                elevation = if (spec.isLight) 11.dp else 13.dp,
                isLight = spec.isLight,
                blurRadius = LiquidGlassOpticalParams.unifiedBlurRadiusDp(spec.isLight),
            )
            .drawWithContent {
                // 收起态进入搜索时，清晰珊瑚红图标 + 柔和内圆高亮，不强制展开底栏
                if (selected) {
                    val innerR = this.size.minDimension * 0.40f
                    drawCircle(
                        brush = Brush.radialGradient(
                            0f to accentRed.copy(alpha = if (spec.isLight) 0.22f else 0.30f),
                            0.72f to accentRed.copy(alpha = if (spec.isLight) 0.13f else 0.18f),
                            1f to Color.Transparent,
                            radius = innerR * 1.15f,
                        ),
                        radius = innerR * 1.15f,
                    )
                    drawCircle(
                        color = accentRed.copy(alpha = if (spec.isLight) 0.12f else 0.16f),
                        radius = innerR,
                    )
                }
                drawContent()
            }
            .semantics { contentDescription = "搜索" }
            .selectable(
                selected = selected,
                enabled = enabled,
                interactionSource = interaction,
                indication = null,
                role = Role.Tab,
                onClick = onClick,
            ),
        contentAlignment = Alignment.Center,
    ) {
        CodaIcon(
            kind = CodaIconKind.Search,
            tint = if (selected) accentRed else if (spec.isLight) spec.foregroundInk else Color(0xF5F6F8FC),
            size = 21.dp,
        )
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
    val accentRed = if (spec.isLight) DockLightAccentRed else IOS27_ACCENT_RED
    Row(modifier.selectableGroup(), verticalAlignment = Alignment.CenterVertically) {
        allDockItems.forEach { item ->
            val selected = activeTab == item.id
            val ink = if (selected) accentRed else spec.mutedInk.copy(alpha = 0.72f)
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
