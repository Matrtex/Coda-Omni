// Android 正在播放页专属光学控件：Apple Music 级全屏流光模糊背景、iOS 26 晶透水滴进度条、音质胶囊、弹性音质选择器与底栏图标。

package dev.codaomni.android.ui.nowplaying

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.animation.expandVertically
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.scaleIn
import androidx.compose.animation.shrinkVertically
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectHorizontalDragGestures
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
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
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.BlurredEdgeTreatment
import androidx.compose.ui.draw.blur
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ColorFilter
import androidx.compose.ui.graphics.ColorMatrix
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.TransformOrigin
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.layer.drawLayer
import androidx.compose.ui.graphics.rememberGraphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.layout.positionInRoot
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.codaomni.android.ui.components.CodaSfGlyph
import dev.codaomni.android.ui.components.CodaSfIcon
import dev.codaomni.android.ui.components.FluidColors
import dev.codaomni.android.ui.components.IosSquircleShape
import dev.codaomni.android.ui.components.LiquidGlassBackdropHost
import dev.codaomni.android.ui.components.LocalLiquidGlassBackdrop
import dev.codaomni.android.ui.components.iosLiquidGlass
import dev.codaomni.shared.MusicFormatters
import kotlin.math.roundToInt

/** 正在播放页实时光学背景舞台：将多彩流光背景录制至 GPU Layer，供底栏歌词球、音质胶囊、输出胶囊与水状黏性球实时折射。 */
@Composable
internal fun NowPlayingBackdropStage(
    artwork: ImageBitmap?,
    fluidColors: FluidColors,
    modifier: Modifier = Modifier,
    content: @Composable BoxScope.() -> Unit,
) {
    val bgLayer = rememberGraphicsLayer()
    val backdropHost = remember(bgLayer) { LiquidGlassBackdropHost(bgLayer) }
    LaunchedEffect(artwork, fluidColors) {
        backdropHost.notifyChanged()
    }
    Box(modifier = modifier) {
        Box(
            modifier = Modifier
                .fillMaxSize()
                .onGloballyPositioned { coords ->
                    backdropHost.originInRoot = coords.positionInRoot()
                    backdropHost.sizePx = coords.size
                }
                .drawWithContent {
                    bgLayer.record { this@drawWithContent.drawContent() }
                    drawLayer(bgLayer)
                },
        ) {
            NowPlayingBackdrop(artwork = artwork, fluidColors = fluidColors)
        }
        CompositionLocalProvider(LocalLiquidGlassBackdrop provides backdropHost) {
            content()
        }
    }
}

/** 竖屏优化版 Coda 多彩流体虚化光幕：FillBounds 完整保留封面四角色彩（告别竖屏 Crop 裁成单色）+ 双层高饱和旋转弥散 + 四色流体云团。 */
@Composable
internal fun NowPlayingBackdrop(
    artwork: ImageBitmap?,
    fluidColors: FluidColors,
) {
    val drift = rememberInfiniteTransition(label = "bokehDrift")
    val swirlAngle by drift.animateFloat(
        initialValue = -22f,
        targetValue = -10f,
        animationSpec = infiniteRepeatable(tween(22_000, easing = LinearEasing), RepeatMode.Reverse),
        label = "swirlAngle",
    )
    val swirlShift by drift.animateFloat(
        initialValue = -1f,
        targetValue = 1f,
        animationSpec = infiniteRepeatable(tween(26_000, easing = LinearEasing), RepeatMode.Reverse),
        label = "swirlShift",
    )
    val satBase = remember { ColorFilter.colorMatrix(ColorMatrix().apply { setToSaturation(1.62f) }) }
    val satCloud = remember { ColorFilter.colorMatrix(ColorMatrix().apply { setToSaturation(1.85f) }) }
    val isBrightCover = fluidColors.luminance >= 0.62f

    Box(modifier = Modifier.fillMaxSize().background(Color(0xFF10121A))) {
        if (artwork != null) {
            // 第一层：FillBounds 完整展开封面全部象限色彩（避免竖屏 Crop 把蓝/黄/青等边缘色裁掉导致变单色），搭配 38dp 柔润虚化
            Image(
                bitmap = artwork,
                contentDescription = null,
                contentScale = ContentScale.FillBounds,
                colorFilter = satBase,
                modifier = Modifier
                    .fillMaxSize()
                    .graphicsLayer {
                        scaleX = 1.14f
                        scaleY = 1.14f
                        alpha = 0.86f
                    }
                    .blur(38.dp, edgeTreatment = BlurredEdgeTreatment.Unbounded),
            )

            // 第二层：旋转错位流光云团（复刻 Windows 终版双层旋转弥散 + 缓慢呼吸漂移，让封面辅色在上下象限自然流淌）
            Image(
                bitmap = artwork,
                contentDescription = null,
                contentScale = ContentScale.FillBounds,
                colorFilter = satCloud,
                modifier = Modifier
                    .fillMaxSize()
                    .graphicsLayer {
                        scaleX = 1.65f
                        scaleY = 1.55f
                        rotationZ = swirlAngle
                        translationX = 48f + swirlShift * 42f
                        translationY = -36f - swirlShift * 34f
                        alpha = 0.48f
                    }
                    .blur(56.dp, edgeTreatment = BlurredEdgeTreatment.Unbounded),
            )
        }

        // 第三层：四色独立鲜活流体光团（对齐 core/src/color/palette.ts 四色提取，确保多彩封面每个主辅色区都清晰透出）
        Canvas(modifier = Modifier.fillMaxSize()) {
            val w = size.width
            val h = size.height
            val dx = swirlShift * w * 0.08f
            val dy = swirlShift * h * 0.05f
            drawRect(
                brush = Brush.radialGradient(
                    colors = listOf(fluidColors.primary.copy(alpha = 0.48f), Color.Transparent),
                    center = Offset(w * 0.14f + dx, h * 0.14f + dy),
                    radius = size.maxDimension * 0.58f,
                ),
            )
            drawRect(
                brush = Brush.radialGradient(
                    colors = listOf(fluidColors.secondary.copy(alpha = 0.56f), Color.Transparent),
                    center = Offset(w * 0.88f - dx, h * 0.24f - dy),
                    radius = size.maxDimension * 0.56f,
                ),
            )
            drawRect(
                brush = Brush.radialGradient(
                    colors = listOf(fluidColors.tertiary.copy(alpha = 0.54f), Color.Transparent),
                    center = Offset(w * 0.18f - dx, h * 0.78f + dy),
                    radius = size.maxDimension * 0.58f,
                ),
            )
            drawRect(
                brush = Brush.radialGradient(
                    colors = listOf(fluidColors.quaternary.copy(alpha = 0.46f), Color.Transparent),
                    center = Offset(w * 0.86f + dx, h * 0.84f - dy),
                    radius = size.maxDimension * 0.60f,
                ),
            )
        }

        // 第四层：通透对角大气柔光幕（保留鲜活多彩层次，同时确保高白封面与暗色封面纯白歌词/控件始终清晰易读）
        Box(
            modifier = Modifier
                .fillMaxSize()
                .background(
                    Brush.linearGradient(
                        0.0f to Color(if (isBrightCover) 0x5E11131C else 0x2E11131C),
                        0.5f to Color(if (isBrightCover) 0x740F111A else 0x460F111A),
                        1.0f to Color(if (isBrightCover) 0x900B0D14 else 0x6A0B0D14),
                    ),
                ),
        )

        // 第五层：细腻胶片微颗粒（精确对齐 Windows 0.044，消除 OLED 渐变色带）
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
                        val tint = if ((state and 8) != 0) Color.White.copy(alpha = 0.044f) else Color.Black.copy(alpha = 0.034f)
                        drawCircle(color = tint, radius = 1.0f, center = Offset(x, y))
                    }
                    x += step
                }
                y += step
            }
        }
    }
}

/** iOS 26 晶透水滴进度条：按压或拖拽时轨道弹性膨大并浮现晶透高光水滴。 */
@Composable
internal fun FluidThinScrubber(
    fraction: Float,
    trackBgColor: Color = Color.White.copy(alpha = 0.24f),
    trackFillColor: Color = Color.White.copy(alpha = 0.94f),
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
        targetValue = if (interacting) 8.dp else 4.5.dp,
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
            .height(26.dp)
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
                .background(if (interacting) trackBgColor.copy(alpha = (trackBgColor.alpha + 0.10f).coerceAtMost(1f)) else trackBgColor),
        ) {
            Box(
                modifier = Modifier
                    .fillMaxWidth(safeFrac.coerceIn(0.015f, 1f))
                    .fillMaxHeight()
                    .clip(IosSquircleShape(99.dp))
                    .background(trackFillColor),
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

/** 音质胶囊触发按钮：展示当前实时音质标签与弹性旋转箭头。 */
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
    val interaction = remember { MutableInteractionSource() }
    val pressed by interaction.collectIsPressedAsState()
    val pressGlow by animateFloatAsState(
        targetValue = if (pressed) 1f else 0f,
        animationSpec = spring(dampingRatio = 0.80f, stiffness = 420f),
        label = "qualityPressGlow",
    )
    Row(
        modifier = modifier
            .iosLiquidGlass(
                cornerRadius = 99.dp,
                tintAlpha = if (expanded) 0.42f else 0.24f,
                elevation = 4.dp,
                isLight = false,
                pressGlow = pressGlow,
            )
            .clickable(interactionSource = interaction, indication = null, onClick = onClick)
            .padding(start = 11.dp, end = 7.dp, top = 4.dp, bottom = 4.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(2.dp),
    ) {
        Text(
            text = qualityLabel.ifBlank { "无损" },
            color = Color.White.copy(alpha = 0.92f),
            fontSize = 11.sp,
            fontWeight = FontWeight.Medium,
            maxLines = 1,
            softWrap = false,
            overflow = TextOverflow.Ellipsis,
        )
        CodaSfIcon(
            glyph = CodaSfGlyph.ChevronDown,
            contentDescription = "切换播放音质",
            tint = Color.White.copy(alpha = 0.84f),
            size = 11.dp,
            modifier = Modifier.graphicsLayer { rotationZ = chevronAngle },
        )
    }
}

/** 音质胶囊正上方弹性展开的统一液态玻璃音质选择器（6 档全覆盖，绝不超出手机底部安全区）。 */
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
            expandFrom = Alignment.Bottom,
            animationSpec = spring(dampingRatio = 0.74f, stiffness = 400f),
        ) + scaleIn(
            initialScale = 0.92f,
            transformOrigin = TransformOrigin(0.5f, 1f),
            animationSpec = spring(dampingRatio = 0.74f, stiffness = 400f),
        ) + fadeIn(tween(150)),
        exit = shrinkVertically(
            shrinkTowards = Alignment.Bottom,
            animationSpec = tween(150),
        ) + fadeOut(tween(130)),
    ) {
        Column(
            modifier = Modifier
                .width(232.dp)
                .iosLiquidGlass(
                    cornerRadius = 18.dp,
                    tintAlpha = 0.88f,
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
                            maxLines = 1,
                            softWrap = false,
                        )
                    }
                    Text(
                        text = tier.tag,
                        color = Color.White.copy(alpha = if (selected) 0.86f else 0.50f),
                        fontSize = 10.5.sp,
                        fontWeight = FontWeight.Medium,
                        maxLines = 1,
                        softWrap = false,
                    )
                }
            }
        }
    }
}

/** 正在播放页底栏面板切换图标按钮（OriginOS 7 真实折射液态玻璃球 + 点触弥散光，零白边，与右侧水状球严格 42dp 对称）。 */
@Composable
internal fun PanelIconButton(
    glyph: CodaSfGlyph,
    active: Boolean,
    badge: String = "",
    onClick: () -> Unit,
) {
    val interaction = remember { MutableInteractionSource() }
    val pressed by interaction.collectIsPressedAsState()
    val scale by animateFloatAsState(
        targetValue = if (pressed) 1.07f else 1f,
        animationSpec = spring(dampingRatio = 0.65f, stiffness = 420f),
        label = "panelOrbScale",
    )
    val pressGlow by animateFloatAsState(
        targetValue = if (pressed) 1f else 0f,
        animationSpec = spring(dampingRatio = 0.80f, stiffness = 420f),
        label = "panelOrbGlow",
    )
    Box(contentAlignment = Alignment.Center) {
        Box(
            modifier = Modifier
                .size(42.dp)
                .graphicsLayer(scaleX = scale, scaleY = scale)
                .then(
                    if (active) {
                        Modifier
                            .clip(CircleShape)
                            .background(Color.White.copy(alpha = 0.90f))
                    } else {
                        Modifier.iosLiquidGlass(
                            cornerRadius = 99.dp,
                            tintAlpha = 0.22f,
                            elevation = 6.dp,
                            isLight = false,
                            pressGlow = pressGlow,
                        )
                    },
                )
                .clickable(interactionSource = interaction, indication = null, onClick = onClick),
            contentAlignment = Alignment.Center,
        ) {
            CodaSfIcon(
                glyph = glyph,
                tint = if (active) Color(0xFF14151B) else Color.White.copy(alpha = 0.90f),
                size = 18.dp,
            )
        }
        if (badge.isNotEmpty()) {
            val badgeShape = IosSquircleShape(99.dp)
            Box(
                modifier = Modifier
                    .align(Alignment.TopEnd)
                    .offset(x = 5.dp, y = (-3).dp)
                    .clip(badgeShape)
                    .background(Color(0xE0181A22))
                    .padding(horizontal = 4.5.dp, vertical = 1.dp),
            ) {
                Text(text = badge, color = Color.White, fontSize = 8.5.sp, fontWeight = FontWeight.Bold, lineHeight = 10.sp, maxLines = 1, softWrap = false)
            }
        }
    }
}
