// Android 悬浮通透液态玻璃可展开/收起/融合播放胶囊：支持顶部全宽展开、右滑收球黑胶旋转及下滑融入底栏单行紧凑态。

package dev.codaomni.android.ui.components

import android.graphics.RenderEffect
import android.graphics.RuntimeShader
import android.os.Build
import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.spring
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectHorizontalDragGestures
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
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
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asComposeRenderEffect
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.translate
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.layer.drawLayer
import androidx.compose.ui.graphics.rememberGraphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.positionInRoot
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.codaomni.shared.SongModel
import kotlin.math.abs
import kotlin.math.roundToInt

private fun smoothStep(edge0: Float, edge1: Float, x: Float): Float {
    val t = ((x - edge0) / (edge1 - edge0)).coerceIn(0f, 1f)
    return t * t * (3f - 2f * t)
}

@Composable
fun FloatingMiniPlayer(
    song: SongModel?,
    artwork: ImageBitmap?,
    isPlaying: Boolean,
    isLoading: Boolean = false,
    expanded: Boolean = true,
    onToggleExpanded: () -> Unit = {},
    onOpenNowPlaying: () -> Unit,
    onTogglePlay: () -> Unit,
    onNext: () -> Unit,
    onOpenQueue: () -> Unit = {},
    isLight: Boolean = false,
    dockStyle: DockVisualStyle = LocalDockVisualStyle.current,
) {
    val spec = LiquidGlassSpec.of(isLight)
    val density = LocalDensity.current
    val backdrop = LocalLiquidGlassBackdrop.current
    val mergeProgressProvider = LocalDockMergeProgress.current
    var myOriginInRoot by remember { mutableStateOf(Offset.Unspecified) }

    val capsuleInteraction = remember { MutableInteractionSource() }
    val capsulePressed by capsuleInteraction.collectIsPressedAsState()

    val pressGlowState = animateFloatAsState(
        targetValue = if (capsulePressed) 1f else 0f,
        animationSpec = spring(dampingRatio = 0.92f, stiffness = 460f),
        visibilityThreshold = 0.001f,
        label = "miniCapsuleGlow",
    )
    val pressScaleState = animateFloatAsState(
        targetValue = if (capsulePressed && !expanded) 0.955f else 1f,
        animationSpec = spring(dampingRatio = 0.90f, stiffness = 480f),
        visibilityThreshold = 0.0005f,
        label = "miniCapsulePressScale",
    )
    val leadState = animateFloatAsState(
        targetValue = if (expanded) 1f else 0f,
        animationSpec = spring(dampingRatio = 0.84f, stiffness = 290f),
        visibilityThreshold = 0.0002f,
        label = "miniCapsuleLead",
    )
    val trailState = animateFloatAsState(
        targetValue = if (expanded) 1f else 0f,
        animationSpec = spring(dampingRatio = Spring.DampingRatioNoBouncy, stiffness = 155f),
        visibilityThreshold = 0.0002f,
        label = "miniCapsuleTrail",
    )

    val vinylAngleState = remember { mutableFloatStateOf(0f) }
    val motion = LocalMotion.current
    LaunchedEffect(isPlaying, song?.songKey, expanded, motion) {
        if (!motion) return@LaunchedEffect
        var lastNs = 0L
        while (true) {
            withFrameNanos { nowNs ->
                if (lastNs == 0L) {
                    lastNs = nowNs
                    return@withFrameNanos
                }
                val dtSec = ((nowNs - lastNs) / 1_000_000_000f).coerceIn(0f, 0.05f)
                lastNs = nowNs
                val cur = vinylAngleState.floatValue
                if (!expanded && isPlaying && song != null) {
                    vinylAngleState.floatValue = (cur + dtSec * 22.5f) % 360f
                } else if (expanded && cur != 0f) {
                    val shortestDelta = if (cur > 180f) 360f - cur else -cur
                    val step = shortestDelta * (dtSec * 12f).coerceAtMost(1f)
                    vinylAngleState.floatValue = if (abs(shortestDelta) < 0.25f) 0f else ((cur + step) % 360f + 360f) % 360f
                }
            }
            if (expanded && vinylAngleState.floatValue == 0f) break
            if (!expanded && (!isPlaying || song == null)) break
        }
    }

    val blurLayer = if (backdrop != null && Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) rememberGraphicsLayer() else null
    val lensLayer = if (backdrop != null && Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) rememberGraphicsLayer() else null
    val cache = remember(backdrop, blurLayer) { GlassLayerCache() }
    val capsuleShader = remember(backdrop != null) {
        if (backdrop != null && Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            runCatching { RuntimeShader(MINI_PLAYER_CAPSULE_AGSL) }.getOrNull()
        } else {
            null
        }
    }

    val swipeCollapseThresholdPx = with(density) { 42.dp.toPx() }
    val swipeExpandThresholdPx = with(density) { 24.dp.toPx() }
    val flowDir = if (expanded) 1f else -1f

    BoxWithConstraints(
        modifier = Modifier
            .fillMaxSize()
            .onGloballyPositioned { coords -> myOriginInRoot = coords.positionInRoot() }
            .drawBehind {
                val w = size.width
                val h = size.height
                if (w < 2f || h < 2f) return@drawBehind

                val lead = leadState.value
                val trail = trailState.value
                val pressScale = pressScaleState.value
                val pressGlow = pressGlowState.value
                val p = lead.coerceIn(0f, 1f)
                val overExpand = (lead - 1f).coerceIn(0f, 0.05f)
                val overCollapse = (-lead).coerceIn(0f, 0.05f)
                val liquidTension = (lead - trail).coerceIn(-0.35f, 0.35f)

                val capsulePx = h.coerceAtMost(w)
                val collapseSquishX = overCollapse * 110.dp.toPx()
                val cushionY = (overCollapse * 72.dp.toPx() - overExpand * 56.dp.toPx()).coerceIn(-1.dp.toPx(), 1.2.dp.toPx())
                val basePillW = (capsulePx + (w - capsulePx) * p - collapseSquishX).coerceIn(capsulePx * 0.90f, w)
                val pillHalfH = ((capsulePx * 0.5f + cushionY) * pressScale).coerceAtMost(h * 0.5f)
                val pillHalfW = (basePillW * 0.5f * pressScale).coerceAtLeast(pillHalfH)
                val pillCx = w - (capsulePx + (w - capsulePx) * p) * 0.5f
                val cy = h * 0.5f

                // 柔和底部环境投影（让浅色与深色模式下的播放胶囊清晰悬浮脱离底面，无生硬黑边）
                drawSoftCapsuleAmbientShadow(
                    left = pillCx - pillHalfW,
                    top = cy - pillHalfH,
                    width = pillHalfW * 2f,
                    height = pillHalfH * 2f,
                    cornerRadius = pillHalfH,
                    isLight = isLight,
                )

                if (
                    Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU &&
                    backdrop != null &&
                    blurLayer != null &&
                    lensLayer != null &&
                    capsuleShader != null &&
                    myOriginInRoot != Offset.Unspecified &&
                    backdrop.sizePx.width >= 2
                ) {
                    val bleedPx = cache.capture(this, backdrop, myOriginInRoot, blurLayer,
                        LiquidGlassOpticalParams.unifiedBlurRadiusDp(isLight).toPx(), spec)

                    if (cache.updateLens(LensParams(size, this.density, isLight, pillHalfH, bleedPx,
                            glow = pressGlow, center = pillCx, halfWidth = pillHalfW,
                            expansion = p, tension = liquidTension, direction = flowDir))) {
                        // 完整悬浮通透液态玻璃胶囊：与下排导航胶囊及全局玻璃球共享同一套定稿方案 A 光学基准。
                        val requestedTint = LiquidGlassOpticalParams.unifiedRequestedTint(isLight)
                        capsuleShader.setFloatUniform("uDockCanvas", 0f, 0f, 0f, 0f)
                        capsuleShader.setFloatUniform("uSize", w, h)
                        capsuleShader.setFloatUniform("uPillCenter", pillCx, cy)
                        capsuleShader.setFloatUniform("uPillHalf", pillHalfW, pillHalfH)
                        capsuleShader.setFloatUniform("uPillR", pillHalfH)
                        capsuleShader.setFloatUniform("uExpand", p)
                        capsuleShader.setFloatUniform("uTension", liquidTension)
                        capsuleShader.setFloatUniform("uFlowDir", flowDir)
                        capsuleShader.setFloatUniform("uIsLight", if (isLight) 1f else 0f)
                        capsuleShader.setFloatUniform("uTintAlpha", LiquidGlassOpticalParams.tintAlpha(isLight, requestedTint))
                        capsuleShader.setFloatUniform("uSaturation", LiquidGlassOpticalParams.saturation)
                        capsuleShader.setFloatUniform("uPxPerDp", this.density)
                        capsuleShader.setFloatUniform("uBevelPx", LiquidGlassOpticalParams.bevelDp.toPx())
                        capsuleShader.setFloatUniform("uRefractPx", LiquidGlassOpticalParams.refractDp(isLight).toPx())
                        capsuleShader.setFloatUniform("uDispersionPx", LiquidGlassOpticalParams.dispersionDp.toPx())
                        capsuleShader.setFloatUniform("uPressGlow", pressGlow)

                        lensLayer.renderEffect = RenderEffect.createRuntimeShaderEffect(
                            capsuleShader,
                            "uInput",
                        ).asComposeRenderEffect()
                        lensLayer.record(size = IntSize(w.roundToInt(), h.roundToInt())) {
                            translate(left = -bleedPx.toFloat(), top = -bleedPx.toFloat()) {
                                drawLayer(blurLayer)
                            }
                        }
                    }
                    drawLayer(lensLayer)
                } else {
                    val fillBrush = Brush.verticalGradient(
                        0f to spec.fallbackFillTop,
                        1f to spec.fallbackFillBottom,
                        startY = cy - pillHalfH,
                        endY = cy + pillHalfH,
                    )
                    drawRoundRect(
                        brush = fillBrush,
                        topLeft = Offset(pillCx - pillHalfW, cy - pillHalfH),
                        size = Size(pillHalfW * 2f, pillHalfH * 2f),
                        cornerRadius = CornerRadius(pillHalfH, pillHalfH),
                    )
                    val borderColor = if (isLight) Color.Black.copy(alpha = 0.045f) else Color.White.copy(alpha = 0.035f)
                    val inset = 0.4.dp.toPx()
                    drawRoundRect(
                        color = borderColor,
                        topLeft = Offset(pillCx - pillHalfW + inset, cy - pillHalfH + inset),
                        size = Size((pillHalfW - inset) * 2f, (pillHalfH - inset) * 2f),
                        cornerRadius = CornerRadius(pillHalfH - inset),
                        style = Stroke(inset * 2f),
                    )
                }
            },
        contentAlignment = Alignment.CenterEnd,
    ) {
        val merge = mergeProgressProvider().coerceIn(0f, 1f)
        val mergedCompact = merge > 0.35f
        val capsuleHeightDp = maxHeight
        val emptyCompact = song == null && (maxWidth < 340.dp || density.fontScale > 1.45f)
        val buttonSize = if (mergedCompact) 34.dp else if (maxWidth < 350.dp) ((maxWidth - 176.dp) / 4).coerceIn(34.dp, 38.dp) else ((maxWidth - 120.dp) / 4).coerceIn(34.dp, 44.dp)
        val extraButtonsAlpha = (1f - merge * 2.5f).coerceIn(0f, 1f)
        val activeRightButtons = if (mergedCompact) 2 else if (emptyCompact) 2 else 4
        val coverSizeDp = if (mergedCompact) 36.dp else 38.dp
        val fullWidthPx = with(density) { maxWidth.toPx() }
        val capsulePx = with(density) { capsuleHeightDp.toPx() }
        val padCollapsedPx = with(density) { 8.dp.toPx() }
        val padExpandedPx = with(density) { if (mergedCompact) 8.dp.toPx() else 10.dp.toPx() }
        val titleSlideMaxPx = with(density) { 14.dp.toPx() }
        val controlsSlideMaxPx = with(density) { 8.dp.toPx() }
        val overFollowPx = with(density) { 120.dp.toPx() }

        // 1. 展开态背景触控层：点击进播放大屏，右滑直接收起为小球
        if (expanded) {
            Box(
                modifier = Modifier
                    .align(Alignment.CenterEnd)
                    .fillMaxSize()
                    .semantics { contentDescription = song?.title ?: "未在播放" }
                    .pointerInput(swipeCollapseThresholdPx) {
                        var dxSum = 0f
                        detectHorizontalDragGestures(
                            onDragStart = { dxSum = 0f },
                            onHorizontalDrag = { _, dragAmount -> dxSum += dragAmount },
                            onDragEnd = { if (dxSum > swipeCollapseThresholdPx) onToggleExpanded() },
                        )
                    }
                    .clickable(
                        interactionSource = capsuleInteraction,
                        indication = null,
                        onClick = onOpenNowPlaying,
                    ),
            )
        }

        // 2. 固定全宽内容层
        Box(modifier = Modifier.fillMaxSize()) {
            // 2a. 歌曲标题与副标
            Column(
                modifier = Modifier
                    .align(Alignment.CenterStart)
                    .fillMaxWidth()
                    .padding(
                        start = coverSizeDp + if (mergedCompact) 14.dp else 16.dp,
                        end = buttonSize * activeRightButtons + if (mergedCompact) 6.dp else 8.dp,
                    )
                    .graphicsLayer {
                        val raw = leadState.value
                        val p = raw.coerceIn(0f, 1f)
                        val over = (raw - 1f).coerceIn(0f, 0.05f)
                        val a = if (expanded) smoothStep(0.32f, 0.86f, p) else smoothStep(0.54f, 0.95f, p)
                        alpha = a
                        translationX = (1f - a) * titleSlideMaxPx - over * overFollowPx
                    },
            ) {
                Text(
                    text = song?.title ?: "未在播放",
                    color = if (song != null) spec.foregroundInk else spec.secondaryInk,
                    fontSize = if (mergedCompact) 12.5.sp else 13.5.sp,
                    fontWeight = FontWeight.SemiBold,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                if (density.fontScale <= 1.45f) Text(
                    text = song?.artistText ?: "轻点主页曲目开始聆听",
                    color = spec.mutedInk,
                    fontSize = if (mergedCompact) 10.5.sp else 11.sp,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }

            // 2b. 右侧播控按钮组（纯前景图标直接落于液态玻璃胶囊表面，零圆底套叠，融合紧凑态保留播放/暂停 + 下一首双键）
            Row(
                modifier = Modifier
                    .align(Alignment.CenterEnd)
                    .fillMaxHeight()
                    .padding(end = if (mergedCompact) 4.dp else 6.dp)
                    .graphicsLayer {
                        val p = leadState.value.coerceIn(0f, 1f)
                        val a = if (expanded) smoothStep(0.38f, 0.90f, p) else smoothStep(0.56f, 0.95f, p)
                        alpha = a
                        val s = 0.88f + 0.12f * a
                        scaleX = s
                        scaleY = s
                        translationX = (1f - a) * controlsSlideMaxPx
                    },
                verticalAlignment = Alignment.CenterVertically,
            ) {
                if (!emptyCompact || mergedCompact) {
                    MiniPlayerControlButton(
                        touchSize = buttonSize,
                        isLight = isLight,
                        enabled = expanded,
                        onClick = onTogglePlay,
                    ) {
                        if (isLoading && song != null) {
                            CircularProgressIndicator(
                                color = spec.foregroundInk,
                                strokeWidth = 2.dp,
                                modifier = Modifier.size(16.dp),
                            )
                        } else {
                            CodaSfIcon(
                                glyph = if (isPlaying && song != null) CodaSfGlyph.Pause else CodaSfGlyph.Play,
                                contentDescription = "播放暂停",
                                tint = if (song != null) spec.foregroundInk else spec.mutedInk,
                                size = if (mergedCompact) 16.5.dp else 18.dp,
                            )
                        }
                    }
                    MiniPlayerControlButton(
                        touchSize = buttonSize,
                        isLight = isLight,
                        enabled = expanded,
                        onClick = onNext,
                    ) {
                        CodaSfIcon(
                            glyph = CodaSfGlyph.Forward,
                            contentDescription = "下一首",
                            tint = if (song != null) spec.foregroundInk else spec.mutedInk,
                            size = if (mergedCompact) 16.dp else 18.dp,
                        )
                    }
                }
                if (!mergedCompact && extraButtonsAlpha > 0.05f) {
                    MiniPlayerControlButton(
                        touchSize = buttonSize,
                        isLight = isLight,
                        enabled = expanded,
                        onClick = onOpenQueue,
                        modifier = Modifier.graphicsLayer { alpha = extraButtonsAlpha },
                    ) {
                        CodaSfIcon(
                            glyph = CodaSfGlyph.Queue,
                            contentDescription = "播放列表",
                            tint = spec.secondaryInk,
                            size = 16.dp,
                        )
                    }
                    MiniPlayerControlButton(
                        touchSize = buttonSize,
                        isLight = isLight,
                        enabled = expanded,
                        onClick = onToggleExpanded,
                        modifier = Modifier.graphicsLayer { alpha = extraButtonsAlpha },
                    ) {
                        CodaSfIcon(
                            glyph = CodaSfGlyph.ChevronRight,
                            contentDescription = "收起播放胶囊",
                            tint = spec.mutedInk,
                            size = 13.dp,
                        )
                    }
                }
            }

            // 2c. 共享专辑封面
            Box(
                modifier = Modifier
                    .align(Alignment.CenterStart)
                    .size(coverSizeDp)
                    .graphicsLayer {
                        val raw = leadState.value
                        val p = raw.coerceIn(0f, 1f)
                        val over = (raw - 1f).coerceIn(0f, 0.05f)
                        val ps = pressScaleState.value
                        val pillW = capsulePx + (fullWidthPx - capsulePx) * p
                        val pillLeft = fullWidthPx - pillW
                        val startPad = padCollapsedPx + (padExpandedPx - padCollapsedPx) * p
                        translationX = pillLeft + startPad - over * overFollowPx
                        scaleX = ps
                        scaleY = ps
                    },
                contentAlignment = Alignment.Center,
            ) {
                Box(
                    modifier = Modifier
                        .fillMaxSize()
                        .graphicsLayer {
                            val p = leadState.value.coerceIn(0f, 1f)
                            rotationZ = vinylAngleState.floatValue
                            clip = true
                            shape = RoundedCornerShape(19.dp - 10.dp * p)
                        }
                        .background(if (isLight) Color(0xFFEAEBF0) else Color(0xFF1A1B20)),
                    contentAlignment = Alignment.Center,
                ) {
                    if (artwork != null && song != null) {
                        Image(
                            bitmap = artwork,
                            contentDescription = song.title,
                            contentScale = ContentScale.Crop,
                            modifier = Modifier.fillMaxSize(),
                        )
                        Box(
                            modifier = Modifier
                                .size(8.dp)
                                .graphicsLayer {
                                    val p = leadState.value.coerceIn(0f, 1f)
                                    alpha = (1f - p * 3.2f).coerceIn(0f, 1f)
                                }
                                .clip(CircleShape)
                                .background(if (isLight) Color(0xE6F7F8FC) else Color(0xD812141B)),
                        )
                    } else {
                        CodaSfIcon(
                            glyph = CodaSfGlyph.MusicNote,
                            tint = if (expanded) spec.mutedInk else spec.foregroundInk,
                            size = 18.dp,
                        )
                    }
                }

                if (isPlaying && song != null) {
                    Box(
                        modifier = Modifier
                            .align(Alignment.TopEnd)
                            .offset(x = 2.dp, y = (-2).dp)
                            .graphicsLayer {
                                val p = leadState.value.coerceIn(0f, 1f)
                                alpha = (1f - p * 3.2f).coerceIn(0f, 1f)
                            }
                            .size(7.dp)
                            .clip(CircleShape)
                            .background(IOS27_ACCENT_RED),
                    )
                }
            }
        }

        // 3. 收起态水珠顶层触控区（点击或左滑恢复展开）
        if (!expanded) {
            Box(
                modifier = Modifier
                    .align(Alignment.CenterEnd)
                    .size(capsuleHeightDp)
                    .semantics { contentDescription = "展开播放胶囊" }
                    .pointerInput(swipeExpandThresholdPx) {
                        var dxSum = 0f
                        detectHorizontalDragGestures(
                            onDragStart = { dxSum = 0f },
                            onHorizontalDrag = { _, dragAmount -> dxSum += dragAmount },
                            onDragEnd = { if (dxSum < -swipeExpandThresholdPx) onToggleExpanded() },
                        )
                    }
                    .clickable(
                        interactionSource = capsuleInteraction,
                        indication = null,
                        onClick = onToggleExpanded,
                    ),
            )
        }
    }
}

/** 播放胶囊内无底圆纯图标控制按钮：常态零背景直接落于玻璃胶囊上，按压态给轻缩放与微亮反馈。 */
@Composable
private fun MiniPlayerControlButton(
    touchSize: Dp,
    isLight: Boolean,
    enabled: Boolean,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    content: @Composable () -> Unit,
) {
    val interaction = remember { MutableInteractionSource() }
    val pressed by interaction.collectIsPressedAsState()
    val scale by animateFloatAsState(
        targetValue = if (pressed && enabled) 0.88f else 1f,
        animationSpec = spring(dampingRatio = 0.82f, stiffness = 560f),
        label = "miniCtrlScale",
    )
    val pressAlpha by animateFloatAsState(
        targetValue = if (pressed && enabled) (if (isLight) 0.08f else 0.14f) else 0f,
        animationSpec = spring(dampingRatio = 0.90f, stiffness = 520f),
        label = "miniCtrlGlow",
    )
    val pressTint = if (isLight) Color(0xFF141518) else Color.White
    Box(
        modifier = modifier
            .size(touchSize)
            .clickable(
                interactionSource = interaction,
                indication = null,
                enabled = enabled,
                role = Role.Button,
                onClick = onClick,
            )
            .drawBehind {
                if (pressAlpha > 0.002f) {
                    drawCircle(pressTint.copy(alpha = pressAlpha), radius = (size.minDimension - 6.dp.toPx()) * 0.5f)
                }
            }
            .graphicsLayer {
                scaleX = scale
                scaleY = scale
            },
        contentAlignment = Alignment.Center,
    ) {
        content()
    }
}
