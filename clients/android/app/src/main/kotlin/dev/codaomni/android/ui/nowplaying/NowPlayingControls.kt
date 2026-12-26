// Android 正在播放页专属光学控件：Apple Music 级全屏流光模糊背景、iOS 26 晶透水滴进度条、音质胶囊、弹性音质选择器与底栏图标。

package dev.codaomni.android.ui.nowplaying

import android.graphics.Bitmap
import android.graphics.Matrix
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
import androidx.compose.ui.graphics.asImageBitmap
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
import dev.codaomni.shared.QualityTierOption
import kotlin.math.roundToInt


/** 正在播放页实时光学背景舞台：将多彩流光背景录制至 GPU Layer，供底栏歌词球、音质胶囊、输出胶囊与水状黏性球实时折射。 */
@Composable
internal fun NowPlayingBackdropStage(
    artwork: ImageBitmap?,
    fluidColors: FluidColors,
    modifier: Modifier = Modifier,
    driftEnabled: Boolean,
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
            NowPlayingBackdrop(artwork = artwork, fluidColors = fluidColors, driftEnabled = driftEnabled)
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

        // 第三层：四色独立鲜活流体光团（对齐 core/src/color/palette.ts 四色提取，确保多彩封面每个主辅色区都清晰透出）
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

        // 第四层：通透对角大气柔光幕（保留鲜活多彩层次，同时确保高白封面与暗色封面纯白歌词/控件始终清晰易读）
        Box(
            modifier = Modifier
                .fillMaxSize()
                .background(
                    Brush.linearGradient(
                        0.0f to Color(if (isBrightCover) 0xB811131C else 0x8511131C),
                        0.5f to Color(if (isBrightCover) 0xBA0F111A else 0x8A0F111A),
                        1.0f to Color(if (isBrightCover) 0xC00B0D14 else 0x960B0D14),
                    ),
                ),
        )

        // 第五层：与 Windows FilmGrainHelper 1:1 同源的纯银盐胶片微颗粒平铺纹理（单次 GPU ShaderBrush 绘制，零逐像素循环）
        val grainScale = (LocalDensity.current.density * 0.52f).coerceIn(1.1f, 1.85f)
        val grainBrush = remember(grainScale) {
            val shader = ImageShader(AndroidFilmGrainTile, TileMode.Repeated, TileMode.Repeated)
            shader.setLocalMatrix(Matrix().apply { setScale(grainScale, grainScale) })
            ShaderBrush(shader)
        }
        Canvas(modifier = Modifier.fillMaxSize()) {
            drawRect(brush = grainBrush, alpha = if (isBrightCover) 0.042f else 0.052f)
        }
    }
}

/** 一次生成并缓存的 256×256 三角分布纯银盐胶片颗粒纹理（与 Windows FilmGrainHelper.CreateStageGrainBrush 算法 1:1 对齐）。 */
private val AndroidFilmGrainTile: ImageBitmap by lazy {
    val size = 256
    val pixels = IntArray(size * size)
    var state = 0x5A17C93D
    for (i in pixels.indices) {
        state = state xor (state shl 13)
        state = state xor (state ushr 17)
        state = state xor (state shl 5)
        val r1 = state and 0xFF
        state = state xor (state shl 13)
        state = state xor (state ushr 17)
        state = state xor (state shl 5)
        val r2 = state and 0xFF
        val centered = ((r1 + r2) shr 1) - 128
        val lum: Int
        val alpha: Int
        if (centered >= 0) {
            lum = 242
            alpha = (centered * 1.15f).roundToInt().coerceIn(0, 155)
        } else {
            lum = 10
            alpha = (-centered).coerceIn(0, 130)
        }
        pixels[i] = (alpha shl 24) or (lum shl 16) or (lum shl 8) or lum
    }
    Bitmap.createBitmap(pixels, size, size, Bitmap.Config.ARGB_8888).asImageBitmap()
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
    onClick: (() -> Unit)?,
    modifier: Modifier = Modifier,
) {
    val chevronAngleState = animateFloatAsState(
        targetValue = if (expanded) 180f else 0f,
        animationSpec = spring(dampingRatio = Spring.DampingRatioMediumBouncy, stiffness = Spring.StiffnessMedium),
        visibilityThreshold = 0.2f,
        label = "qualityChevron",
    )
    val interaction = remember { MutableInteractionSource() }
    val pressed by interaction.collectIsPressedAsState()
    val pressGlowState = animateFloatAsState(
        targetValue = if (pressed) 1f else 0f,
        animationSpec = spring(dampingRatio = 0.80f, stiffness = 420f),
        visibilityThreshold = 0.001f,
        label = "qualityPressGlow",
    )
    Row(
        modifier = modifier
            .iosLiquidGlass(
                cornerRadius = 99.dp,
                tintAlpha = if (expanded) 0.42f else 0.24f,
                elevation = 4.dp,
                isLight = false,
                pressGlowProvider = { pressGlowState.value },
            )
            .then(if (onClick == null) Modifier else Modifier.clickable(interaction, null, onClick = onClick))
            .padding(start = 11.dp, end = if (onClick == null) 11.dp else 7.dp, top = 4.dp, bottom = 4.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(2.dp),
    ) {
        Text(
            text = qualityLabel.ifBlank { "当前音质" },
            color = Color.White.copy(alpha = 0.92f),
            fontSize = 11.sp,
            fontWeight = FontWeight.Medium,
            maxLines = 1,
            softWrap = false,
            overflow = TextOverflow.Ellipsis,
        )
        if (onClick != null) {
            CodaSfIcon(
                glyph = CodaSfGlyph.ChevronDown,
                contentDescription = "切换播放音质",
                tint = Color.White.copy(alpha = 0.84f),
                size = 11.dp,
                modifier = Modifier.graphicsLayer { rotationZ = chevronAngleState.value },
            )
        }
    }
}

/** 音质胶囊正上方弹性展开的动态液态玻璃音质选择器（按来源平台能力目录动态渲染）。 */
@Composable
internal fun QualityPickerDropdown(
    visible: Boolean,
    preferredQuality: String,
    qualities: List<QualityTierOption> = emptyList(),
    sourceName: String = "",
    onSelectQuality: (String) -> Unit,
    modifier: Modifier = Modifier,
) {
    val panel = dev.codaomni.android.ui.components.LocalGlassSpec.current
    if (qualities.size < 2) return
    val headerTitle = if (sourceName.isNotBlank()) "$sourceName · 播放音质" else "选择播放音质"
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
                .width(248.dp)
                .heightIn(max = 320.dp)
                .iosLiquidGlass(
                    cornerRadius = 18.dp,
                    tintAlpha = 0.88f,
                    elevation = 20.dp,
                    isLight = panel.isLight,
                )
                .padding(horizontal = 8.dp, vertical = 8.dp)
                .verticalScroll(rememberScrollState()),
            verticalArrangement = Arrangement.spacedBy(2.dp),
        ) {
            Text(
                text = headerTitle,
                color = panel.secondaryInk,
                fontSize = 10.5.sp,
                fontWeight = FontWeight.SemiBold,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
                modifier = Modifier.padding(horizontal = 10.dp, vertical = 4.dp),
            )
            qualities.forEach { tier ->
                val canSelect = tier.available && tier.selectable
                val selected = preferredQuality == tier.id
                val rowAlpha = if (canSelect) 1f else 0.78f
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .clip(IosSquircleShape(11.dp))
                        .background(if (selected) panel.activeAccent.copy(alpha = 0.16f) else Color.Transparent)
                        .clickable(enabled = canSelect) { onSelectQuality(tier.id) }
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
                                    .background(panel.activeAccent),
                            )
                            Spacer(modifier = Modifier.width(8.dp))
                        }
                        Text(
                            text = tier.label,
                            color = (if (selected) panel.activeAccent else panel.activeAccent.copy(alpha = 0.88f)).copy(alpha = rowAlpha),
                            fontSize = 12.5.sp,
                            fontWeight = if (selected) FontWeight.Bold else FontWeight.Medium,
                            maxLines = 1,
                            softWrap = false,
                        )
                    }
                    Text(
                        text = if (canSelect) tier.tag else (tier.reason ?: "不可用"),
                        color = if (selected && canSelect) panel.activeAccent else panel.secondaryInk,
                        fontSize = 10.5.sp,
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
