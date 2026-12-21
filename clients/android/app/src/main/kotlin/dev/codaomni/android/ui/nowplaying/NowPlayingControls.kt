// Android 正在播放页专属光学控件：流体胶片氛围背景、iOS 26 晶透水滴进度条、音质胶囊、向下弹性音质选择器与带角标底栏图标。

package dev.codaomni.android.ui.nowplaying

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.animation.expandVertically
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.scaleIn
import androidx.compose.animation.shrinkVertically
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectHorizontalDragGestures
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.KeyboardArrowDown
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.TransformOrigin
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.codaomni.android.ui.components.FluidColors
import dev.codaomni.android.ui.components.IosSquircleShape
import dev.codaomni.android.ui.components.iosLiquidGlass
import dev.codaomni.shared.MusicFormatters
import kotlin.math.roundToInt

/** 影院级流体渐变氛围光与细腻胶片微颗粒背景层。 */
@Composable
internal fun NowPlayingBackdrop(
    artwork: ImageBitmap?,
    fluidColors: FluidColors,
) {
    if (artwork != null) {
        Box(
            modifier = Modifier
                .fillMaxSize()
                .background(
                    Brush.radialGradient(
                        colors = listOf(fluidColors.primary.copy(alpha = 0.50f), Color.Transparent),
                        center = Offset(220f, 320f),
                        radius = 1100f,
                    ),
                ),
        )
        Box(
            modifier = Modifier
                .fillMaxSize()
                .background(
                    Brush.radialGradient(
                        colors = listOf(fluidColors.secondary.copy(alpha = 0.44f), Color.Transparent),
                        center = Offset(900f, 1500f),
                        radius = 1150f,
                    ),
                ),
        )
        Box(
            modifier = Modifier
                .fillMaxSize()
                .background(
                    Brush.verticalGradient(
                        colors = listOf(Color.Black.copy(alpha = 0.16f), Color.Black.copy(alpha = 0.50f)),
                    ),
                ),
        )
    }
    Canvas(modifier = Modifier.fillMaxSize()) {
        var state = 0x5A17C93D
        val step = 12f
        var y = 0f
        while (y < size.height) {
            var x = 0f
            while (x < size.width) {
                state = state xor (state shl 13)
                state = state xor (state ushr 17)
                state = state xor (state shl 5)
                if ((state and 7) == 0) {
                    val tint = if ((state and 8) != 0) Color.White.copy(alpha = 0.055f) else Color.Black.copy(alpha = 0.045f)
                    drawCircle(color = tint, radius = 1.1f, center = Offset(x, y))
                }
                x += step
            }
            y += step
        }
    }
}

/** iOS 26 晶透水滴进度条：按压或拖拽时轨道弹性膨大（4.5dp -> 7.5dp），并浮现 24dp×14dp 液态晶透水滴胶囊滑块随指滑行。 */
@Composable
internal fun FluidThinScrubber(
    fraction: Float,
    onScrubStartOrMove: (Float) -> Unit,
    onScrubEnd: (Float) -> Unit,
) {
    val density = LocalDensity.current
    var widthPx by remember { mutableFloatStateOf(1f) }
    var currentFrac by remember { mutableFloatStateOf(fraction) }
    var isPressing by remember { mutableStateOf(false) }
    var isDragging by remember { mutableStateOf(false) }

    val interacting = isPressing || isDragging
    val trackHeight by animateDpAsState(
        targetValue = if (interacting) 7.5.dp else 4.5.dp,
        animationSpec = spring(dampingRatio = 0.70f, stiffness = 460f),
        label = "scrubberHeight",
    )
    val thumbScale by animateFloatAsState(
        targetValue = if (interacting) 1f else 0f,
        animationSpec = spring(dampingRatio = 0.68f, stiffness = 440f),
        label = "dropletScale",
    )
    val thumbAlpha by animateFloatAsState(
        targetValue = if (interacting) 1f else 0f,
        animationSpec = tween(140),
        label = "dropletAlpha",
    )

    val safeFrac = fraction.coerceIn(0f, 1f)
    val dropletWidth = 24.dp
    val dropletHeight = 14.dp
    val dropletWidthPx = with(density) { dropletWidth.toPx() }
    val dropletOffsetX = (safeFrac * widthPx - dropletWidthPx * 0.5f)
        .coerceIn(0f, (widthPx - dropletWidthPx).coerceAtLeast(0f))

    Box(
        modifier = Modifier
            .fillMaxWidth()
            .height(28.dp)
            .onSizeChanged { widthPx = it.width.toFloat().coerceAtLeast(1f) }
            .pointerInput(Unit) {
                detectTapGestures(
                    onPress = { offset ->
                        isPressing = true
                        currentFrac = (offset.x / widthPx).coerceIn(0f, 1f)
                        tryAwaitRelease()
                        isPressing = false
                    },
                    onTap = { offset ->
                        val f = (offset.x / widthPx).coerceIn(0f, 1f)
                        onScrubEnd(f)
                    },
                )
            }
            .pointerInput(Unit) {
                detectHorizontalDragGestures(
                    onDragStart = { offset ->
                        isDragging = true
                        currentFrac = (offset.x / widthPx).coerceIn(0f, 1f)
                        onScrubStartOrMove(currentFrac)
                    },
                    onHorizontalDrag = { change, _ ->
                        change.consume()
                        currentFrac = (change.position.x / widthPx).coerceIn(0f, 1f)
                        onScrubStartOrMove(currentFrac)
                    },
                    onDragEnd = {
                        isDragging = false
                        onScrubEnd(currentFrac)
                    },
                    onDragCancel = {
                        isDragging = false
                        onScrubEnd(currentFrac)
                    },
                )
            },
        contentAlignment = Alignment.CenterStart,
    ) {
        Box(
            modifier = Modifier
                .fillMaxWidth()
                .height(trackHeight)
                .clip(IosSquircleShape(99.dp))
                .background(Color.White.copy(alpha = if (interacting) 0.30f else 0.24f)),
        ) {
            Box(
                modifier = Modifier
                    .fillMaxWidth(safeFrac.coerceIn(0.015f, 1f))
                    .fillMaxHeight()
                    .clip(IosSquircleShape(99.dp))
                    .background(Color.White.copy(alpha = 0.94f)),
            )
        }

        if (thumbAlpha > 0.01f) {
            val dropletShape = IosSquircleShape(99.dp)
            Box(
                modifier = Modifier
                    .offset { IntOffset(dropletOffsetX.roundToInt(), 0) }
                    .size(width = dropletWidth, height = dropletHeight)
                    .graphicsLayer {
                        scaleX = 0.65f + 0.35f * thumbScale
                        scaleY = 0.65f + 0.35f * thumbScale
                        alpha = thumbAlpha
                    }
                    .shadow(
                        elevation = 8.dp,
                        shape = dropletShape,
                        clip = false,
                        ambientColor = Color.White.copy(alpha = 0.45f),
                        spotColor = Color.Black.copy(alpha = 0.45f),
                    )
                    .clip(dropletShape)
                    .background(
                        Brush.verticalGradient(
                            colors = listOf(
                                Color.White.copy(alpha = 0.96f),
                                Color(0xFFE5EEFF).copy(alpha = 0.80f),
                            ),
                        ),
                    )
                    .border(0.9.dp, Color.White.copy(alpha = 0.92f), dropletShape),
            )
        }
    }
}

/** 音质胶囊触发按钮：展示当前实时音质标签（如 无损 · 614.8 kbps）与弹性旋转箭头。 */
@Composable
internal fun QualityPillTrigger(
    qualityLabel: String,
    expanded: Boolean,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val chevronAngle by animateFloatAsState(
        targetValue = if (expanded) 180f else 0f,
        animationSpec = spring(dampingRatio = Spring.DampingRatioMediumBouncy, stiffness = Spring.StiffnessMedium),
        label = "qualityChevron",
    )
    val pillShape = IosSquircleShape(99.dp)
    Row(
        modifier = modifier
            .clip(pillShape)
            .background(Color.White.copy(alpha = if (expanded) 0.16f else 0.08f))
            .border(0.75.dp, Color.White.copy(alpha = if (expanded) 0.34f else 0.22f), pillShape)
            .clickable(onClick = onClick)
            .padding(start = 11.dp, end = 7.dp, top = 3.dp, bottom = 3.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(2.dp),
    ) {
        Text(
            text = qualityLabel.ifBlank { "无损" },
            color = Color.White.copy(alpha = 0.90f),
            fontSize = 11.sp,
            fontWeight = FontWeight.Medium,
        )
        Icon(
            imageVector = Icons.Rounded.KeyboardArrowDown,
            contentDescription = "切换播放音质",
            tint = Color.White.copy(alpha = 0.82f),
            modifier = Modifier
                .size(15.dp)
                .graphicsLayer { rotationZ = chevronAngle },
        )
    }
}

/** 音质胶囊正下方弹性展开的统一液态玻璃音质选择器（6 档全覆盖，绝不遮挡上方封面与曲目名）。 */
@Composable
internal fun QualityPickerDropdown(
    visible: Boolean,
    preferredQuality: String,
    onSelectQuality: (String) -> Unit,
    modifier: Modifier = Modifier,
) {
    val activeId = MusicFormatters.normalizeQuality(preferredQuality)
    AnimatedVisibility(
        visible = visible,
        modifier = modifier,
        enter = expandVertically(
            expandFrom = Alignment.Top,
            animationSpec = spring(dampingRatio = 0.72f, stiffness = 400f),
        ) + scaleIn(
            initialScale = 0.90f,
            transformOrigin = TransformOrigin(0.5f, 0f),
            animationSpec = spring(dampingRatio = 0.72f, stiffness = 400f),
        ) + fadeIn(tween(150)),
        exit = shrinkVertically(
            shrinkTowards = Alignment.Top,
            animationSpec = tween(160),
        ) + fadeOut(tween(140)),
    ) {
        Column(
            modifier = Modifier
                .width(228.dp)
                .iosLiquidGlass(
                    cornerRadius = 18.dp,
                    tintAlpha = 0.86f,
                    elevation = 20.dp,
                    isLight = false,
                )
                .padding(horizontal = 8.dp, vertical = 8.dp),
            verticalArrangement = Arrangement.spacedBy(2.dp),
        ) {
            Text(
                text = "选择播放音质",
                color = Color.White.copy(alpha = 0.56f),
                fontSize = 10.5.sp,
                fontWeight = FontWeight.SemiBold,
                modifier = Modifier.padding(horizontal = 10.dp, vertical = 4.dp),
            )
            MusicFormatters.qualityTiers.forEach { tier ->
                val selected = activeId == tier.id
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .clip(IosSquircleShape(11.dp))
                        .background(if (selected) Color.White.copy(alpha = 0.16f) else Color.Transparent)
                        .clickable { onSelectQuality(tier.id) }
                        .padding(horizontal = 10.dp, vertical = 7.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.SpaceBetween,
                ) {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        if (selected) {
                            Box(
                                modifier = Modifier
                                    .size(5.5.dp)
                                    .clip(CircleShape)
                                    .background(Color.White),
                            )
                            Spacer(modifier = Modifier.width(8.dp))
                        }
                        Text(
                            text = tier.label,
                            color = if (selected) Color.White else Color.White.copy(alpha = 0.88f),
                            fontSize = 12.5.sp,
                            fontWeight = if (selected) FontWeight.Bold else FontWeight.Medium,
                        )
                    }
                    Text(
                        text = tier.tag,
                        color = Color.White.copy(alpha = if (selected) 0.86f else 0.50f),
                        fontSize = 10.5.sp,
                        fontWeight = FontWeight.Medium,
                    )
                }
            }
        }
    }
}

/** 正在播放页底栏面板切换图标按钮（可选右上角评论总数角标）。 */
@Composable
internal fun PanelIconButton(
    icon: ImageVector,
    active: Boolean,
    badge: String = "",
    onClick: () -> Unit,
) {
    Box(contentAlignment = Alignment.Center) {
        Box(
            modifier = Modifier
                .size(38.dp)
                .clip(IosSquircleShape(11.dp))
                .background(if (active) Color.White.copy(alpha = 0.22f) else Color.Transparent)
                .clickable(onClick = onClick),
            contentAlignment = Alignment.Center,
        ) {
            Icon(
                imageVector = icon,
                contentDescription = null,
                tint = if (active) Color.White else Color.White.copy(alpha = 0.72f),
                modifier = Modifier.size(19.dp),
            )
        }
        if (badge.isNotEmpty()) {
            val badgeShape = IosSquircleShape(99.dp)
            Box(
                modifier = Modifier
                    .align(Alignment.TopEnd)
                    .offset(x = 5.dp, y = (-3).dp)
                    .clip(badgeShape)
                    .background(Color(0xD91A1B20))
                    .border(0.65.dp, Color.White.copy(alpha = 0.30f), badgeShape)
                    .padding(horizontal = 4.5.dp, vertical = 1.dp),
            ) {
                Text(
                    text = badge,
                    color = Color.White,
                    fontSize = 8.5.sp,
                    fontWeight = FontWeight.Bold,
                    lineHeight = 10.sp,
                )
            }
        }
    }
}
