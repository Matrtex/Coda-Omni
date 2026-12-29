// Android 正在播放页专属光学控件：Apple Music 级全屏流光模糊背景、iOS 26 晶透水滴进度条、音质胶囊、弹性音质选择器与底栏图标。

package dev.codaomni.android.ui.nowplaying

import dev.codaomni.android.ui.components.iosTactileClickable
import dev.codaomni.android.ui.components.compactGlass
import dev.codaomni.android.ui.components.LocalRenderEffects
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.RepeatMode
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
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.detectTapGestures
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
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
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
import androidx.compose.ui.graphics.ImageShader
import androidx.compose.ui.graphics.ShaderBrush
import androidx.compose.ui.graphics.TileMode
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
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.codaomni.android.ui.components.FluidColors
import dev.codaomni.android.ui.components.IOS27_ACCENT_RED
import dev.codaomni.android.ui.components.IosSquircleShape
import dev.codaomni.android.ui.components.LiquidGlassBackdropHost
import dev.codaomni.android.ui.components.LiquidGlassOpticalParams
import dev.codaomni.android.ui.components.LocalLiquidGlassBackdrop
import dev.codaomni.android.ui.components.drawSoftCapsuleAmbientShadow
import dev.codaomni.android.ui.components.iosLiquidGlass
import dev.codaomni.shared.QualityTierOption
import kotlin.math.roundToInt


/** 严格还原 v0.1.2（tag v0.1.2 / commit 4d598322）对角大气柔光护字参数，杜绝 1963175d 重暗罩把流光压闷。 */
internal fun computeBackdropScrimStops(isBrightCover: Boolean): Triple<Color, Color, Color> =
    if (isBrightCover) {
        Triple(Color(0x5E11131C), Color(0x740F111A), Color(0x900B0D14))
    } else {
        Triple(Color(0x2E11131C), Color(0x460F111A), Color(0x6A0B0D14))
    }

/** 正在播放页实时光学背景舞台：将多彩流光背景录制至 GPU Layer，供底栏歌词球、音质胶囊、输出胶囊与水状黏性球实时折射。 */
@Composable
internal fun NowPlayingBackdropStage(
    artwork: ImageBitmap?,
    fluidColors: FluidColors,
    modifier: Modifier = Modifier,
    driftEnabled: Boolean,
    content: @Composable BoxScope.() -> Unit,
) {
    if (!LocalRenderEffects.current) {
        Box(modifier) {
            NowPlayingBackdrop(artwork = null, fluidColors = fluidColors)
            content()
        }
        return
    }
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
            NowPlayingBackdrop(artwork = artwork, fluidColors = fluidColors, driftEnabled = driftEnabled)
        }
        CompositionLocalProvider(LocalLiquidGlassBackdrop provides backdropHost) {
            content()
        }
    }
}

/** 1:1 还原 v0.1.2（4d598322）竖屏多彩流体虚化光幕：FillBounds 完整保留封面四角色彩 + 38dp/56dp 双层高饱和旋转弥散 + 完整四色流体云团 + 1:1 像素级银盐胶片颗粒。 */
@Composable
internal fun NowPlayingBackdrop(
    artwork: ImageBitmap?,
    fluidColors: FluidColors,
    driftEnabled: Boolean = false,
) {
    val drift = if (driftEnabled && dev.codaomni.android.ui.components.LocalMotion.current) {
        rememberInfiniteTransition(label = "bokehDrift")
    } else null
    val swirlAngleState = drift?.animateFloat(
        initialValue = -22f,
        targetValue = -10f,
        animationSpec = infiniteRepeatable(tween(22_000, easing = LinearEasing), RepeatMode.Reverse),
        label = "swirlAngle",
    )
    val swirlShiftState = drift?.animateFloat(
        initialValue = -1f,
        targetValue = 1f,
        animationSpec = infiniteRepeatable(tween(26_000, easing = LinearEasing), RepeatMode.Reverse),
        label = "swirlShift",
    )
    val satBase = remember { ColorFilter.colorMatrix(ColorMatrix().apply { setToSaturation(1.62f) }) }
    val satCloud = remember { ColorFilter.colorMatrix(ColorMatrix().apply { setToSaturation(1.85f) }) }
    val isBrightCover = fluidColors.luminance >= 0.62f
    val (scrimTop, scrimMid, scrimBottom) = remember(isBrightCover) { computeBackdropScrimStops(isBrightCover) }

    Box(modifier = Modifier.fillMaxSize().background(Color(0xFF10121A))) {
        if (artwork != null && LocalRenderEffects.current) {
            // 第一层（v0.1.2 原版参数）：FillBounds 完整展开封面全部象限色彩，搭配 38dp 柔润大虚化与 1.62x 饱和提振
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

            // 第二层（v0.1.2 原版参数）：高饱和 1.85x 旋转错位流光云团（56dp 柔化 + 缓慢呼吸漂移，让封面辅色在上下象限自然流淌）
            Image(
                bitmap = artwork,
                contentDescription = null,
                contentScale = ContentScale.FillBounds,
                colorFilter = satCloud,
                modifier = Modifier
                    .fillMaxSize()
                    .graphicsLayer {
                        val shift = swirlShiftState?.value ?: 0f
                        scaleX = 1.65f
                        scaleY = 1.55f
                        rotationZ = swirlAngleState?.value ?: -16f
                        translationX = 48f + shift * 42f
                        translationY = -36f - shift * 34f
                        alpha = 0.48f
                    }
                    .blur(56.dp, edgeTreatment = BlurredEdgeTreatment.Unbounded),
            )
        }

        // 第三层（v0.1.2 原版参数）：四色独立鲜活流体光团（完整 0.48 / 0.56 / 0.54 / 0.46 层次，确保多彩封面主辅色区丰盈透出）
        Canvas(modifier = Modifier.fillMaxSize()) {
            val w = size.width
            val h = size.height
            val shift = swirlShiftState?.value ?: 0f
            val dx = shift * w * 0.08f
            val dy = shift * h * 0.05f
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

        // 第四层（v0.1.2 原版参数）：通透对角大气柔光幕（0x2E -> 0x46 -> 0x6A，保留鲜活多彩层次同时保证纯白文字与控件易读）
        Box(
            modifier = Modifier
                .fillMaxSize()
                .background(
                    Brush.linearGradient(
                        0.0f to scrimTop,
                        0.5f to scrimMid,
                        1.0f to scrimBottom,
                    ),
                ),
        )

        // 第五层：1:1 物理像素级纯银盐胶片微颗粒（复用 ef0826a4 三角分布颗粒纹理，移除非整数双线性缩放抹平，清晰细腻且零 OLED 色带）
        val grainBrush = remember {
            ShaderBrush(ImageShader(AndroidFilmGrainTile, TileMode.Repeated, TileMode.Repeated))
        }
        Canvas(modifier = Modifier.fillMaxSize()) {
            drawRect(brush = grainBrush, alpha = if (isBrightCover) 0.082f else 0.105f)
        }
    }
}

/** 轻触和拖动共用一条手势链，预览期间显示圆点，正常松开时提交一次。 */
@Composable
internal fun FluidThinScrubber(
    fraction: Float,
    trackBgColor: Color = Color.White.copy(alpha = 0.24f),
    trackFillColor: Color = Color.White.copy(alpha = 0.94f),
    onScrubStartOrMove: (Float) -> Unit,
    onScrubEnd: (Float) -> Unit,
    onCancel: () -> Unit,
) {
    val preview by rememberUpdatedState(onScrubStartOrMove)
    val commit by rememberUpdatedState(onScrubEnd)
    val cancelPreview by rememberUpdatedState(onCancel)
    val density = LocalDensity.current
    var widthPx by remember { mutableFloatStateOf(1f) }
    var currentFrac by remember { mutableFloatStateOf(fraction) }
    var isPressing by remember { mutableStateOf(false) }

    val trackHeight by animateDpAsState(
        targetValue = if (isPressing) 8.dp else 4.5.dp,
        animationSpec = spring(dampingRatio = 0.70f, stiffness = 460f),
        label = "scrubberHeight",
    )
    val thumbScale by animateFloatAsState(
        targetValue = if (isPressing) 1f else 0f,
        animationSpec = spring(dampingRatio = 0.68f, stiffness = 440f),
        label = "dropletScale",
    )
    val thumbAlpha by animateFloatAsState(
        targetValue = if (isPressing) 1f else 0f,
        animationSpec = tween(140),
        label = "dropletAlpha",
    )

    val safeFrac = fraction.coerceIn(0f, 1f)
    val dropletWidth = 14.dp
    val dropletHeight = 14.dp
    val dropletWidthPx = with(density) { dropletWidth.toPx() }
    val dropletOffsetX = (safeFrac * widthPx - dropletWidthPx * 0.5f)
        .coerceIn(0f, (widthPx - dropletWidthPx).coerceAtLeast(0f))

    Box(
        modifier = Modifier
            .fillMaxWidth()
            .height(32.dp)
            .semantics { contentDescription = "播放进度" }
            .onSizeChanged { widthPx = it.width.toFloat().coerceAtLeast(1f) }
            .pointerInput(Unit) {
                awaitEachGesture {
                    val down = awaitFirstDown()
                    down.consume()
                    isPressing = true
                    currentFrac = (down.position.x / widthPx).coerceIn(0f, 1f)
                    preview(currentFrac)
                    var released = false
                    try {
                        while (true) {
                            val change = awaitPointerEvent().changes.firstOrNull { it.id == down.id } ?: break
                            if (change.isConsumed) break
                            currentFrac = (change.position.x / widthPx).coerceIn(0f, 1f)
                            change.consume()
                            if (!change.pressed) {
                                released = true
                                commit(currentFrac)
                                break
                            }
                            preview(currentFrac)
                        }
                    } finally {
                        isPressing = false
                        if (!released) cancelPreview()
                    }
                }
            },
        contentAlignment = Alignment.CenterStart,
    ) {
        Box(
            modifier = Modifier
                .fillMaxWidth()
                .height(trackHeight)
                .clip(IosSquircleShape(99.dp))
                .background(if (isPressing) trackBgColor.copy(alpha = (trackBgColor.alpha + 0.10f).coerceAtMost(1f)) else trackBgColor),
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
                    .background(Color.White),
            )
        }
    }
}

/** 仅在存在可选档位时为音质文字提供点击入口。 */
@Composable
internal fun QualityPillTrigger(
    qualityLabel: String,
    onClick: (() -> Unit)?,
    modifier: Modifier = Modifier,
) {
    Text(
        qualityLabel.ifBlank { "当前音质" }, color = Color.White.copy(alpha = 0.86f), fontSize = 12.sp,
        modifier = modifier.then(
            if (onClick == null) Modifier else Modifier.iosTactileClickable(onClickLabel = "切换播放音质", onClick = onClick),
        ).padding(vertical = 6.dp).compactGlass(false).padding(horizontal = 9.dp, vertical = 6.dp),
        maxLines = 1, overflow = TextOverflow.Ellipsis,
    )
}

/** 音质按钮正上方弹性展开的统一液态玻璃音质切换浮层（严格复用播放胶囊清透液态玻璃材质，不改变大屏任何组件颜色）。 */
@Composable
internal fun QualityPickerDropdown(
    visible: Boolean,
    preferredQuality: String,
    qualities: List<QualityTierOption> = emptyList(),
    sourceName: String = "",
    onSelectQuality: (String) -> Unit,
    onUnavailableQuality: (QualityTierOption) -> Unit = {},
    modifier: Modifier = Modifier,
    currentQualityLabel: String = "",
    showCurrentFallback: Boolean = false,
    anchorFromStart: Boolean = false,
) {
    if (qualities.size < 2 && !showCurrentFallback) return
    val headerTitle = if (sourceName.isNotBlank()) "$sourceName · 播放音质" else "选择播放音质"
    val originX = if (anchorFromStart) 0.18f else 0.5f
    AnimatedVisibility(
        visible = visible,
        modifier = modifier,
        enter = expandVertically(
            expandFrom = Alignment.Bottom,
            animationSpec = spring(dampingRatio = 0.78f, stiffness = 380f),
        ) + scaleIn(
            initialScale = 0.90f,
            transformOrigin = TransformOrigin(originX, 1f),
            animationSpec = spring(dampingRatio = 0.78f, stiffness = 380f),
        ) + fadeIn(tween(150)),
        exit = shrinkVertically(
            shrinkTowards = Alignment.Bottom,
            animationSpec = tween(140),
        ) + fadeOut(tween(120)),
    ) {
        Column(
            modifier = Modifier
                .width(248.dp)
                .heightIn(max = 320.dp)
                .drawWithContent {
                    drawSoftCapsuleAmbientShadow(
                        left = 0f,
                        top = 0f,
                        width = size.width,
                        height = size.height,
                        cornerRadius = 22.dp.toPx(),
                        isLight = false,
                    )
                    drawContent()
                }
                .iosLiquidGlass(
                    cornerRadius = 22.dp,
                    tintAlpha = LiquidGlassOpticalParams.unifiedRequestedTint(isLight = false),
                    elevation = 16.dp,
                    isLight = false,
                    blurRadius = LiquidGlassOpticalParams.unifiedBlurRadiusDp(isLight = false),
                )
                .padding(horizontal = 8.dp, vertical = 8.dp)
                .verticalScroll(rememberScrollState()),
            verticalArrangement = Arrangement.spacedBy(2.dp),
        ) {
            Text(
                text = headerTitle,
                color = Color.White.copy(alpha = 0.68f),
                fontSize = 11.sp,
                fontWeight = FontWeight.SemiBold,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
                modifier = Modifier.padding(horizontal = 10.dp, vertical = 4.dp),
            )
            if (qualities.size < 2) {
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .clip(IosSquircleShape(14.dp))
                        .background(Color.White.copy(alpha = 0.12f))
                        .padding(horizontal = 12.dp, vertical = 10.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.SpaceBetween,
                ) {
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                    ) {
                        Box(
                            modifier = Modifier
                                .size(6.dp)
                                .clip(CircleShape)
                                .background(IOS27_ACCENT_RED),
                        )
                        Text(
                            text = currentQualityLabel.ifBlank { "当前默认音质" },
                            color = Color.White,
                            fontSize = 13.sp,
                            fontWeight = FontWeight.SemiBold,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                    }
                    Text(
                        text = "当前",
                        color = Color.White.copy(alpha = 0.65f),
                        fontSize = 11.sp,
                        fontWeight = FontWeight.Medium,
                        maxLines = 1,
                        softWrap = false,
                    )
                }
            } else {
                qualities.forEach { tier ->
                    val canSelect = tier.available && tier.selectable
                    val selected = preferredQuality == tier.id
                    val rowAlpha = if (canSelect || selected) 1f else 0.44f
                    val disabledHint = tier.reason?.takeIf { it.isNotBlank() } ?: "暂不可用"
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .clip(IosSquircleShape(14.dp))
                            .background(if (selected) Color.White.copy(alpha = 0.14f) else Color.Transparent)
                            .then(
                                if (canSelect) {
                                    Modifier.clickable { onSelectQuality(tier.id) }
                                } else {
                                    Modifier
                                        .clickable(enabled = false, onClick = {})
                                        .pointerInput(tier.id) {
                                            detectTapGestures { onUnavailableQuality(tier) }
                                        }
                                },
                            )
                            .padding(horizontal = 11.dp, vertical = 9.dp),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.SpaceBetween,
                    ) {
                        Row(verticalAlignment = Alignment.CenterVertically) {
                            if (selected) {
                                Box(
                                    modifier = Modifier
                                        .size(6.dp)
                                        .clip(CircleShape)
                                        .background(IOS27_ACCENT_RED),
                                )
                                Spacer(modifier = Modifier.width(8.dp))
                            }
                            Text(
                                text = tier.label,
                                color = (if (selected) Color.White else Color.White.copy(alpha = 0.90f)).copy(alpha = rowAlpha),
                                fontSize = 13.sp,
                                fontWeight = if (selected) FontWeight.SemiBold else FontWeight.Medium,
                                maxLines = 1,
                                softWrap = false,
                            )
                        }
                        Text(
                            text = if (canSelect) tier.tag else disabledHint,
                            color = (if (selected && canSelect) Color.White.copy(alpha = 0.90f) else Color.White.copy(alpha = 0.62f)).copy(alpha = rowAlpha),
                            fontSize = 11.sp,
                            fontWeight = FontWeight.Medium,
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
