// 横纵导航共用内嵌选区与弹簧过渡，整栏只采样一次页面背景。
package dev.codaomni.android.ui.components

import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.spring
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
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
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.input.pointer.changedToUp
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.kyant.capsule.ContinuousCapsule
import kotlin.math.abs

// 点击只标记已切换的页面，跨项时不点亮路过的标签。拖动预览与选区使用同一个弹簧位置。
internal fun dockTabSelection(index: Int, activeIndex: Int, position: Float, dragging: Boolean): Float {
    if (!dragging && index != activeIndex) return 0f
    // 选区边缘到达槽位中心才开始上色，跨越分界时不会同时点亮两个标签。
    return (1f - 2f * abs(position - index)).coerceIn(0f, 1f)
}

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
    val anyTabPressed = pressedStates.any { it.value }
    val pressStretchState = animateFloatAsState(
        targetValue = when {
            dragging -> 1f
            anyTabPressed -> 0.72f
            else -> 0f
        },
        animationSpec = spring(dampingRatio = 0.72f, stiffness = 420f),
        visibilityThreshold = 0.002f,
        label = "dockPressStretch",
    )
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
    val innerPadV = 4.dp
    val accentRed = if (spec.isLight) DockLightAccentRed else IOS27_ACCENT_RED

    Box(
        modifier = modifier
            .width(width)
            .height(height)
            .kyantLiquidGlass(
                cornerRadius = 99.dp,
                isLight = spec.isLight,
                elevation = if (spec.isLight) 8.dp else 12.dp,
                dockSurfaceColor = Ios27GlassOptics.dockSurfaceColor(spec.isLight),
                blurDp = Ios27GlassOptics.DockBlurDp,
                refractionHeight = Ios27GlassOptics.DockRefractionHeightDp,
                refractionAmount = Ios27GlassOptics.DockRefractionAmountDp,
                pressGlowProvider = {
                    var maxGlow = if (dragging) 0.30f else 0f
                    for (g in glowStates) {
                        val v = g.value
                        if (v > maxGlow) maxGlow = v
                    }
                    maxGlow * 0.40f
                },
            ),
        contentAlignment = Alignment.Center,
    ) {
        if (expandedAlpha > 0.02f) {
            val dragModifier = if (!vertical) {
                Modifier.pointerInput(allDockItems.size, innerPadH) {
                    val slotCount = allDockItems.size
                    val slop = viewConfiguration.touchSlop
                    awaitEachGesture {
                        val down = awaitFirstDown(requireUnconsumed = false)
                        if (latestMerge >= 0.35f) return@awaitEachGesture
                        val startX = down.position.x
                        val padPx = innerPadH.toPx()
                        val slotW = (size.width - padPx * 2f).coerceAtLeast(1f) / slotCount
                        try {
                            while (true) {
                                val event = awaitPointerEvent()
                                val change = event.changes.firstOrNull { it.id == down.id } ?: break
                                if (latestMerge >= 0.35f || event.changes.size != 1) break
                                if (!change.pressed) {
                                    // 系统取消也会生成未按下的事件，只有未消费的抬手才提交导航。
                                    val inside = change.position.x in 0f..size.width.toFloat() &&
                                        change.position.y in 0f..size.height.toFloat()
                                    if (dragging && inside && change.changedToUp()) {
                                        val slot = (change.position.x - padPx) / slotW
                                        val target = slot.toInt().coerceIn(0, slotCount - 1)
                                        latestSelectTab(allDockItems[target].id)
                                    }
                                    break
                                }
                                if (!dragging && abs(change.position.x - startX) <= slop) continue
                                dragging = true
                                change.consume()
                                val slot = (change.position.x - padPx) / slotW
                                dragIndex = (slot - 0.5f).coerceIn(0f, (slotCount - 1).toFloat())
                            }
                        } finally {
                            dragging = false
                        }
                    }
                }
            } else {
                Modifier
            }
            BoxWithConstraints(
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
                                val glowColor = Color.White.copy(alpha = glow * if (spec.isLight) 0.24f else 0.14f)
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
                    },
            ) {
                // 选区始终叠在整栏已滤色的玻璃上。按压只改变形状与透光度，避免二次取景透出原始列表。
                val slotCount = allDockItems.size
                val innerWidthDp = (maxWidth - innerPadH * 2).coerceAtLeast(1.dp)
                val innerHeightDp = (maxHeight - innerPadV * 2).coerceAtLeast(1.dp)
                val slotWidthDp = if (vertical) innerWidthDp else innerWidthDp / slotCount
                val slotHeightDp = if (vertical) innerHeightDp / slotCount else innerHeightDp
                val indicatorPos = indicatorIndexState.value.coerceIn(0f, (slotCount - 1).toFloat())
                val stretch = pressStretchState.value.coerceIn(0f, 1f)
                val dragLift = dragLiftState.value.coerceIn(0f, 1f)
                val activeScale = scaleStates[activeIndex].value
                val density = LocalDensity.current
                val pillOffsetX = with(density) { (innerPadH + if (vertical) 0.dp else slotWidthDp * indicatorPos).roundToPx() }
                val pillOffsetY = with(density) { (innerPadV + if (vertical) slotHeightDp * indicatorPos else 0.dp).roundToPx() }
                val restTint = if (spec.isLight) Color.Black.copy(alpha = 0.075f) else Color.White.copy(alpha = 0.12f)

                Box(
                    modifier = Modifier
                        .offset { IntOffset(pillOffsetX, pillOffsetY) }
                        .width(slotWidthDp)
                        .height(slotHeightDp)
                        .graphicsLayer {
                            val stretchX = (1f + 0.08f * stretch + 0.04f * dragLift) * (1f - (1f - activeScale) * 0.25f)
                            val stretchY = (1f + 0.06f * stretch + 0.02f * dragLift) * (1f - (1f - activeScale) * 0.20f)
                            scaleX = stretchX
                            scaleY = stretchY
                        }
                        .clip(ContinuousCapsule)
                        .drawBehind {
                            drawRect(restTint.copy(alpha = restTint.alpha * (1f - 0.45f * stretch)))
                        },
                )

                val tabsModifier = Modifier.fillMaxSize()
                    .padding(horizontal = innerPadH, vertical = if (vertical) innerPadV else 0.dp)
                    .selectableGroup()
                val labelSize = if (vertical) minOf(11.5f, 14f / LocalDensity.current.fontScale).sp else 11.5.sp
                val tab: @Composable (Int, DockItem, Modifier) -> Unit = { idx, item, cell ->
                    val inactiveIconInk = if (spec.isLight) spec.foregroundInk else Color(0xFFF5F7FA)
                    val inactiveTextInk = if (spec.isLight) spec.foregroundInk else Color(0xFFEAEFF8)
                    val selection = dockTabSelection(idx, activeIndex, indicatorPos, dragging)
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
                            DockTabIcon(item.icon, iconTint)
                            Text(
                                text = item.label,
                                color = labelTint,
                                fontSize = labelSize,
                                lineHeight = labelSize * 1.15f,
                                fontWeight = FontWeight.SemiBold,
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

/** iOS 26/27 极清透选中微光胶囊（底层玻璃折射色彩 100% 穿透，彻底杜绝不透明灰块）。 */
internal fun DrawScope.drawPlanARecessedCapsule(
    topLeft: Offset,
    pillSize: Size,
    corner: CornerRadius,
    isLight: Boolean,
    lifted: Float = 0f,
) {
    val fillColor = if (isLight) {
        Color.Black.copy(alpha = 0.075f + 0.02f * lifted)
    } else {
        Color.White.copy(alpha = 0.12f + 0.03f * lifted)
    }
    drawRoundRect(
        color = fillColor,
        topLeft = topLeft,
        size = pillSize,
        cornerRadius = corner,
    )
}
