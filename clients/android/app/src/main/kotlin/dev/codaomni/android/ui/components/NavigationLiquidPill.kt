// 横纵导航共用 iOS 27 亮白液态玻璃、滑动选区透镜、纯黑饱满图标与按压反馈。
package dev.codaomni.android.ui.components

import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlin.math.roundToInt

@Composable
internal fun NavigationLiquidPill(
    activeTab: String,
    collapsedTabId: String,
    navPopoverOpen: Boolean,
    mergeProgress: Float,
    width: Dp,
    height: Dp,
    spec: LiquidGlassSpec,
    onSelectTab: (String) -> Unit,
    onExpandNav: () -> Unit,
    modifier: Modifier = Modifier,
    vertical: Boolean = false,
) {
    val activeIndex = allDockItems.indexOfFirst { it.id == activeTab }.coerceAtLeast(0)
    val collapsedItem = primaryPopoverItems.firstOrNull { it.id == collapsedTabId } ?: primaryPopoverItems.first()
    val expandedAlpha = (1f - mergeProgress * 2.2f).coerceIn(0f, 1f)
    val collapsedAlpha = ((mergeProgress - 0.36f) / 0.54f).coerceIn(0f, 1f)

    // 支持 iOS 27 底部导航栏横向拖动选区：拖动时液态透镜丝滑跟手并轻微放大，松手落位至对应页签。
    var dragging by remember { mutableStateOf(false) }
    var dragIndex by remember { mutableFloatStateOf(activeIndex.toFloat()) }
    val latestSelectTab by rememberUpdatedState(onSelectTab)
    val latestMerge by rememberUpdatedState(mergeProgress)

    val indicatorTarget = if (dragging) dragIndex else activeIndex.toFloat()
    val indicatorIndexState = animateFloatAsState(
        targetValue = indicatorTarget,
        animationSpec = if (dragging) spring(dampingRatio = 0.92f, stiffness = 900f)
        else spring(dampingRatio = 0.80f, stiffness = 360f),
        visibilityThreshold = 0.001f,
        label = "dockActiveIndicator",
    )
    val dragLiftState = animateFloatAsState(
        targetValue = if (dragging) 1f else 0f,
        animationSpec = spring(dampingRatio = 0.78f, stiffness = 420f),
        visibilityThreshold = 0.001f,
        label = "dockLensDragLift",
    )

    val interactions = remember { List(allDockItems.size) { MutableInteractionSource() } }
    val pressedStates = interactions.map { it.collectIsPressedAsState() }
    val scaleStates = pressedStates.mapIndexed { idx, pressedState ->
        animateFloatAsState(
            targetValue = if (pressedState.value) 0.95f else 1f,
            animationSpec = spring(dampingRatio = 0.80f, stiffness = 460f),
            visibilityThreshold = 0.0005f,
            label = "dockTabScale_$idx",
        )
    }
    val glowStates = pressedStates.mapIndexed { idx, pressedState ->
        animateFloatAsState(
            targetValue = if (pressedState.value) 1f else 0f,
            animationSpec = spring(dampingRatio = 0.86f, stiffness = 460f),
            visibilityThreshold = 0.002f,
            label = "dockTabGlow_$idx",
        )
    }

    val innerPadH = if (vertical) 4.5.dp else if (width < 252.dp) 3.dp else 5.dp
    val innerPadV = 4.5.dp
    val accentRed = if (spec.isLight) DockLightAccentRed else IOS27_ACCENT_RED

    Box(
        modifier = modifier
            .width(width)
            .height(height)
            .kyantLiquidGlass(
                cornerRadius = 99.dp,
                isLight = spec.isLight,
                elevation = if (spec.isLight) 10.dp else 13.dp,
                surfaceAlpha = if (spec.isLight) 0.70f else 0.56f,
                pressGlowProvider = {
                    var maxGlow = if (dragging) 0.35f else 0f
                    for (g in glowStates) {
                        val v = g.value
                        if (v > maxGlow) maxGlow = v
                    }
                    maxGlow * 0.50f
                },
            ),
        contentAlignment = Alignment.Center,
    ) {
        if (expandedAlpha > 0.02f) {
            val dragModifier = if (!vertical) {
                Modifier.pointerInput(allDockItems.size) {
                    val slotCount = allDockItems.size
                    val slop = viewConfiguration.touchSlop
                    awaitEachGesture {
                        val down = awaitFirstDown(requireUnconsumed = false)
                        if (latestMerge >= 0.35f) return@awaitEachGesture
                        val startX = down.position.x
                        var activeDrag = false
                        while (true) {
                            val event = awaitPointerEvent()
                            val change = event.changes.firstOrNull { it.id == down.id } ?: break
                            if (!change.pressed) {
                                if (activeDrag) {
                                    val target = dragIndex.roundToInt().coerceIn(0, slotCount - 1)
                                    dragging = false
                                    latestSelectTab(allDockItems[target].id)
                                }
                                break
                            }
                            if (!activeDrag && kotlin.math.abs(change.position.x - startX) > slop) {
                                activeDrag = true
                                dragging = true
                            }
                            if (activeDrag) {
                                change.consume()
                                val padPx = innerPadH.toPx()
                                val innerW = (size.width - padPx * 2f).coerceAtLeast(1f)
                                val slotW = innerW / slotCount
                                dragIndex = ((change.position.x - padPx) / slotW - 0.5f).coerceIn(0f, (slotCount - 1).toFloat())
                            }
                        }
                        if (dragging) dragging = false
                    }
                }
            } else {
                Modifier
            }
            Box(
                modifier = Modifier
                    .fillMaxSize()
                    .then(dragModifier)
                    .graphicsLayer { alpha = expandedAlpha }
                    .drawBehind {
                        val padHPx = innerPadH.toPx()
                        val padVPx = innerPadV.toPx()
                        val innerW = (size.width - padHPx * 2f).coerceAtLeast(1f)
                        val innerH = (size.height - padVPx * 2f).coerceAtLeast(1f)
                        val slotCount = allDockItems.size
                        val slotW = if (vertical) innerW else innerW / slotCount
                        val slotH = if (vertical) innerH / slotCount else innerH
                        fun left(index: Float) = padHPx + if (vertical) 0f else index * slotW
                        fun top(index: Float) = padVPx + if (vertical) index * slotH else 0f

                        // 1. 按压槽位清透柔光反馈
                        for (i in 0 until slotCount) {
                            val glow = glowStates[i].value
                            if (glow > 0.008f) {
                                val slotCx = left(i.toFloat()) + slotW * 0.5f
                                val slotCy = top(i.toFloat()) + slotH * 0.5f
                                val glowRadius = maxOf(slotW * 0.62f, slotH * 0.72f)
                                val glowColor = Color.White.copy(alpha = glow * if (spec.isLight) 0.42f else 0.16f)
                                drawRoundRect(
                                    brush = Brush.radialGradient(
                                        colors = listOf(glowColor, Color.Transparent),
                                        center = Offset(slotCx, slotCy),
                                        radius = glowRadius,
                                    ),
                                    topLeft = Offset(left(i.toFloat()), top(i.toFloat())),
                                    size = Size(slotW, slotH),
                                    cornerRadius = CornerRadius(slotH * 0.5f, slotH * 0.5f),
                                )
                            }
                        }

                        // 2. iOS 27 亮白清透选中透镜气泡（浅色通透明亮不发灰，拖动时轻微膨胀形变）
                        val indicatorPos = indicatorIndexState.value.coerceIn(0f, (slotCount - 1).toFloat())
                        val activeScale = scaleStates[activeIndex].value
                        val dragLift = dragLiftState.value
                        val pillPressScale = (1f - (1f - activeScale) * 0.50f) * (1f + 0.06f * dragLift)
                        val pillW = (slotW * pillPressScale).coerceAtMost(innerW)
                        val pillH = (slotH * (1f + 0.04f * dragLift) * (1f - (1f - activeScale) * 0.40f)).coerceAtMost(innerH + 2.dp.toPx())
                        val pillCx = (left(indicatorPos) + slotW * 0.5f).coerceIn(padHPx + pillW * 0.5f, size.width - padHPx - pillW * 0.5f)
                        val pillCy = top(indicatorPos) + slotH * 0.5f
                        val pillTopLeft = Offset(pillCx - pillW * 0.5f, pillCy - pillH * 0.5f)
                        val pillSize = Size(pillW, pillH)
                        val pillCorner = CornerRadius(pillH * 0.5f, pillH * 0.5f)

                        drawPlanARecessedCapsule(
                            topLeft = pillTopLeft,
                            pillSize = pillSize,
                            corner = pillCorner,
                            isLight = spec.isLight,
                            lifted = dragLift,
                        )
                    },
            ) {
                val tabsModifier = Modifier.fillMaxSize()
                    .padding(horizontal = innerPadH, vertical = if (vertical) innerPadV else 0.dp)
                    .selectableGroup()
                val labelSize = if (vertical) minOf(11f, 14f / LocalDensity.current.fontScale).sp else 11.sp
                val hoveredIdx = if (dragging) dragIndex.roundToInt().coerceIn(0, allDockItems.lastIndex) else activeIndex
                val tab: @Composable (Int, DockItem, Modifier) -> Unit = { idx, item, cell ->
                    val inactiveIconInk = if (spec.isLight) spec.foregroundInk else Color(0xFFF5F7FA)
                    val inactiveTextInk = if (spec.isLight) spec.foregroundInk else Color(0xFFEAEFF8)
                    val selected = if (dragging) idx == hoveredIdx else activeTab == item.id
                    // 只插值选中程度，切换主题的第一帧直接使用新色板，避免波纹截到旧前景色。
                    val selection by animateFloatAsState(
                        targetValue = if (selected) 1f else 0f,
                        animationSpec = tween(160),
                        label = "selection",
                    )
                    val iconTint = lerp(inactiveIconInk, accentRed, selection)
                    val labelTint = lerp(inactiveTextInk, accentRed, selection)
                    val scaleState = scaleStates[idx]
                    Box(
                        modifier = cell
                            .selectable(
                                selected = activeTab == item.id,
                                enabled = mergeProgress < 0.5f,
                                interactionSource = interactions[idx],
                                indication = null,
                                role = Role.Tab,
                                onClick = { onSelectTab(item.id) },
                            ),
                        contentAlignment = Alignment.Center,
                    ) {
                        Column(
                            modifier = Modifier
                                .padding(vertical = if (vertical) 0.dp else innerPadV)
                                .graphicsLayer {
                                    val s = scaleState.value
                                    scaleX = s
                                    scaleY = s
                                },
                            horizontalAlignment = Alignment.CenterHorizontally,
                            verticalArrangement = Arrangement.Center,
                        ) {
                            CodaIcon(kind = item.icon, tint = iconTint, size = 24.5.dp)
                            Spacer(Modifier.height(1.5.dp))
                            Text(
                                text = item.label,
                                color = labelTint,
                                fontSize = labelSize,
                                lineHeight = labelSize * 1.14f,
                                fontWeight = if (selected) FontWeight.SemiBold else FontWeight.Medium,
                                textAlign = TextAlign.Center,
                                maxLines = 1,
                                softWrap = false,
                                overflow = TextOverflow.Ellipsis,
                            )
                        }
                    }
                }
                if (vertical) {
                    Column(tabsModifier) {
                        allDockItems.forEachIndexed { i, item -> tab(i, item, Modifier.weight(1f).fillMaxWidth()) }
                    }
                } else {
                    Row(tabsModifier) {
                        allDockItems.forEachIndexed { i, item -> tab(i, item, Modifier.weight(1f).fillMaxHeight()) }
                    }
                }
            }
        }

        // 下滑融合态：左侧导航球（点击从球正上方原位弹出紧凑液态玻璃导航浮层，中间播放胶囊原地不动）
        if (collapsedAlpha > 0.02f) {
            val orbInteraction = remember { MutableInteractionSource() }
            val orbPressed by orbInteraction.collectIsPressedAsState()
            val orbScaleState = animateFloatAsState(
                targetValue = if (orbPressed) 0.94f else 1f,
                animationSpec = spring(dampingRatio = 0.82f, stiffness = 440f),
                visibilityThreshold = 0.001f,
                label = "dockCollapsedOrbScale",
            )
            val isPrimaryActive = activeTab != "search"
            Box(
                modifier = Modifier
                    .fillMaxSize()
                    .graphicsLayer {
                        alpha = collapsedAlpha
                        val s = (0.82f + 0.18f * collapsedAlpha) * orbScaleState.value
                        scaleX = s
                        scaleY = s
                    }
                    .drawWithContent {
                        if (navPopoverOpen) {
                            drawCircle(
                                color = accentRed.copy(alpha = if (spec.isLight) 0.12f else 0.22f),
                                radius = this.size.minDimension * 0.40f,
                            )
                        }
                        drawContent()
                    }
                    .semantics { contentDescription = "展开导航栏" }
                    .clickable(
                        interactionSource = orbInteraction,
                        indication = null,
                        enabled = mergeProgress >= 0.5f,
                        onClick = onExpandNav,
                    ),
                contentAlignment = Alignment.Center,
            ) {
                CodaIcon(
                    kind = collapsedItem.icon,
                    tint = when {
                        navPopoverOpen -> accentRed
                        isPrimaryActive && spec.isLight -> spec.foregroundInk
                        isPrimaryActive -> Color(0xFFF5F7FA)
                        else -> if (spec.isLight) spec.secondaryInk else Color(0xDCE6EAF2)
                    },
                    size = 24.dp,
                )
            }
        }
    }
}

/** iOS 27 亮白/黑曜液态玻璃选中透镜气泡：浅色清透高光不发灰，深色通透有层次。 */
internal fun DrawScope.drawPlanARecessedCapsule(
    topLeft: Offset,
    pillSize: Size,
    corner: CornerRadius,
    isLight: Boolean,
    lifted: Float = 0f,
) {
    val fillBrush = if (isLight) {
        // 浅色亮白清透透镜：轻柔中性冷白层次 + 饱满高光，彻底告别旧版发黑发脏灰块。
        val topA = 0.065f + 0.025f * lifted
        val midA = 0.095f + 0.030f * lifted
        val botA = 0.055f + 0.020f * lifted
        Brush.verticalGradient(
            0f to Color.Black.copy(alpha = topA),
            0.52f to Color.Black.copy(alpha = midA),
            1f to Color.Black.copy(alpha = botA),
            startY = topLeft.y,
            endY = topLeft.y + pillSize.height,
        )
    } else {
        Brush.verticalGradient(
            0f to Color.White.copy(alpha = 0.16f + 0.06f * lifted),
            0.55f to Color.White.copy(alpha = 0.11f + 0.04f * lifted),
            1f to Color.White.copy(alpha = 0.08f + 0.03f * lifted),
            startY = topLeft.y,
            endY = topLeft.y + pillSize.height,
        )
    }
    drawRoundRect(
        brush = fillBrush,
        topLeft = topLeft,
        size = pillSize,
        cornerRadius = corner,
    )

    // 亮白顶部玻璃高光边（对标真 iOS 27 底部 Tab 选中透镜的清晰液态折光边缘）
    val strokePx = 0.75.dp.toPx()
    val inset = strokePx * 0.5f
    val specularRim = if (isLight) {
        Brush.verticalGradient(
            0f to Color.White.copy(alpha = 0.90f),
            0.46f to Color.White.copy(alpha = 0.25f),
            1f to Color.White.copy(alpha = 0.55f),
            startY = topLeft.y,
            endY = topLeft.y + pillSize.height,
        )
    } else {
        Brush.verticalGradient(
            0f to Color.White.copy(alpha = 0.24f),
            0.50f to Color.Transparent,
            1f to Color.White.copy(alpha = 0.10f),
            startY = topLeft.y,
            endY = topLeft.y + pillSize.height,
        )
    }
    drawRoundRect(
        brush = specularRim,
        topLeft = Offset(topLeft.x + inset, topLeft.y + inset),
        size = Size((pillSize.width - strokePx).coerceAtLeast(1f), (pillSize.height - strokePx).coerceAtLeast(1f)),
        cornerRadius = CornerRadius((corner.x - inset).coerceAtLeast(0f), (corner.y - inset).coerceAtLeast(0f)),
        style = Stroke(width = strokePx),
    )
}
