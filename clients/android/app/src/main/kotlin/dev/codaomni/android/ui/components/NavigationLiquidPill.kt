// 横纵导航共用液态玻璃、滑动选中胶囊与按压反馈。
package dev.codaomni.android.ui.components

import androidx.compose.ui.graphics.lerp
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.foundation.clickable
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
import androidx.compose.runtime.remember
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

    // 定稿方案 A：干脆稳重弹簧滑移（0.84 / 360）
    val indicatorIndexState = animateFloatAsState(
        targetValue = activeIndex.toFloat(),
        animationSpec = spring(dampingRatio = 0.84f, stiffness = 360f),
        visibilityThreshold = 0.001f,
        label = "dockActiveIndicator",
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

    val blurRadius = LiquidGlassOpticalParams.unifiedBlurRadiusDp(spec.isLight)
    val tintAlpha = LiquidGlassOpticalParams.unifiedRequestedTint(spec.isLight)
    val innerPadH = if (vertical) 4.5.dp else if (width < 252.dp) 3.dp else 5.5.dp
    val innerPadV = 4.5.dp
    val selectedInk = spec.signalInk

    Box(
        modifier = modifier
            .width(width)
            .height(height)
            .drawBehind {
                drawSoftCapsuleAmbientShadow(
                    left = 0f,
                    top = 0f,
                    width = size.width,
                    height = size.height,
                    cornerRadius = minOf(size.width, size.height) * 0.5f,
                    isLight = spec.isLight,
                )
            },
        contentAlignment = Alignment.Center,
    ) {
        // 玻璃轮廓仅裁剪光学层，四个导航目标独立接收完整矩形触区内的点击。
        Box(
            Modifier.matchParentSize().iosLiquidGlass(
                cornerRadius = 99.dp,
                tintAlpha = tintAlpha,
                elevation = if (spec.isLight) 11.dp else 13.dp,
                isLight = spec.isLight,
                blurRadius = blurRadius,
                pressGlowProvider = {
                    var maxGlow = 0f
                    for (g in glowStates) {
                        val v = g.value
                        if (v > maxGlow) maxGlow = v
                    }
                    maxGlow * 0.55f
                },
            ),
        )
        if (expandedAlpha > 0.02f) {
            Box(
                modifier = Modifier
                    .fillMaxSize()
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

                        // 1. 按压槽位中性柔光反馈
                        for (i in 0 until slotCount) {
                            val glow = glowStates[i].value
                            if (glow > 0.008f) {
                                val slotCx = left(i.toFloat()) + slotW * 0.5f
                                val slotCy = top(i.toFloat()) + slotH * 0.5f
                                val glowRadius = maxOf(slotW * 0.62f, slotH * 0.72f)
                                val glowColor = Color.White.copy(alpha = glow * if (spec.isLight) 0.28f else 0.16f)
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

                        // 2. 定稿方案 A 精雕随色内凹选中胶囊
                        val indicatorPos = indicatorIndexState.value.coerceIn(0f, (slotCount - 1).toFloat())
                        val activeScale = scaleStates[activeIndex].value
                        val pillPressScale = 1f - (1f - activeScale) * 0.55f
                        val pillW = slotW * pillPressScale
                        val pillH = slotH * pillPressScale
                        val pillCx = left(indicatorPos) + slotW * 0.5f
                        val pillCy = top(indicatorPos) + slotH * 0.5f
                        val pillTopLeft = Offset(pillCx - pillW * 0.5f, pillCy - pillH * 0.5f)
                        val pillSize = Size(pillW, pillH)
                        val pillCorner = CornerRadius(pillH * 0.5f, pillH * 0.5f)

                        drawPlanARecessedCapsule(
                            topLeft = pillTopLeft,
                            pillSize = pillSize,
                            corner = pillCorner,
                            isLight = spec.isLight,
                        )
                    },
            ) {
                val tabsModifier = Modifier.fillMaxSize()
                    .padding(horizontal = innerPadH, vertical = if (vertical) innerPadV else 0.dp)
                    .selectableGroup()
                val labelSize = if (vertical) minOf(10.5f, 14f / LocalDensity.current.fontScale).sp else 10.5.sp
                val tab: @Composable (Int, DockItem, Modifier) -> Unit = { idx, item, cell ->
                    val inactiveIconInk = if (spec.isLight) spec.foregroundInk.copy(alpha = 0.80f) else Color(0xF0F4F6FA)
                    val inactiveTextInk = if (spec.isLight) spec.secondaryInk.copy(alpha = 0.84f) else Color(0xDCE6EBF4)
                    val selected = activeTab == item.id
                    // 只插值选中程度，切换主题的第一帧直接使用新色板，避免波纹截到旧前景色。
                    val selection by animateFloatAsState(
                        targetValue = if (selected) 1f else 0f,
                        animationSpec = tween(180),
                        label = "selection",
                    )
                    val iconTint = lerp(inactiveIconInk, selectedInk, selection)
                    val labelTint = lerp(inactiveTextInk, spec.foregroundInk, selection)
                    val scaleState = scaleStates[idx]
                    Box(
                        modifier = cell
                            .selectable(
                                selected = selected,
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
                            CodaIcon(kind = item.icon, tint = iconTint, size = 20.5.dp)
                            Spacer(Modifier.height(2.5.dp))
                            Text(
                                text = item.label,
                                color = labelTint,
                                fontSize = labelSize,
                                lineHeight = labelSize * 1.15f,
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
                                color = spec.foregroundInk.copy(alpha = if (spec.isLight) 0.14f else 0.22f),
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
                        navPopoverOpen -> selectedInk
                        isPrimaryActive && spec.isLight -> spec.foregroundInk
                        isPrimaryActive -> Color(0xF5F6F8FC)
                        else -> if (spec.isLight) spec.secondaryInk.copy(alpha = 0.78f) else Color(0xC8E6EAF2)
                    },
                    size = 21.dp,
                )
            }
        }
    }
}

/** 定稿方案 A 精雕 · 随色内凹选中胶囊：略提纯深浅对比度与内收留白，自然透出底层色彩，零生硬白边。 */
internal fun DrawScope.drawPlanARecessedCapsule(
    topLeft: Offset,
    pillSize: Size,
    corner: CornerRadius,
    isLight: Boolean,
) {
    val fillBrush = if (isLight) {
        Brush.verticalGradient(
            0f to Color(0x24101422),
            0.55f to Color(0x1A141826),
            1f to Color(0x12141826),
            startY = topLeft.y,
            endY = topLeft.y + pillSize.height,
        )
    } else {
        Brush.verticalGradient(
            0f to Color(0x78060A14),
            0.55f to Color(0x620A0F1C),
            1f to Color(0x520E1424),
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

    val strokePx = 0.65.dp.toPx()
    val inset = strokePx * 0.5f
    val innerRim = if (isLight) {
        Brush.verticalGradient(
            0f to Color.Black.copy(alpha = 0.075f),
            0.48f to Color.Transparent,
            1f to Color.White.copy(alpha = 0.24f),
            startY = topLeft.y,
            endY = topLeft.y + pillSize.height,
        )
    } else {
        Brush.verticalGradient(
            0f to Color.Black.copy(alpha = 0.28f),
            0.50f to Color.Transparent,
            1f to Color.White.copy(alpha = 0.055f),
            startY = topLeft.y,
            endY = topLeft.y + pillSize.height,
        )
    }
    drawRoundRect(
        brush = innerRim,
        topLeft = Offset(topLeft.x + inset, topLeft.y + inset),
        size = Size((pillSize.width - strokePx).coerceAtLeast(1f), (pillSize.height - strokePx).coerceAtLeast(1f)),
        cornerRadius = CornerRadius((corner.x - inset).coerceAtLeast(0f), (corner.y - inset).coerceAtLeast(0f)),
        style = Stroke(width = strokePx),
    )
}
