// Android 悬浮 iOS 27 亮白液态玻璃播放胶囊：与底栏共享 kyant0/backdrop + capsule 引擎，支持展开、右滑收球黑胶旋转及下滑融合紧凑态。

package dev.codaomni.android.ui.components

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
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.lerp
import androidx.compose.ui.unit.sp
import dev.codaomni.shared.SongModel
import kotlin.math.abs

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
    @Suppress("UNUSED_PARAMETER") dockStyle: DockVisualStyle = LocalDockVisualStyle.current,
) {
    val spec = LiquidGlassSpec.of(isLight)
    val density = LocalDensity.current
    val mergeProgressProvider = LocalDockMergeProgress.current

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

    val swipeCollapseThresholdPx = with(density) { 42.dp.toPx() }
    val swipeExpandThresholdPx = with(density) { 24.dp.toPx() }

    BoxWithConstraints(
        modifier = Modifier.fillMaxSize(),
        contentAlignment = Alignment.CenterEnd,
    ) {
        val merge = mergeProgressProvider().coerceIn(0f, 1f)
        val mergedCompact = merge > 0.35f
        val capsuleHeightDp = maxHeight
        val p = leadState.value.coerceIn(0f, 1f)
        val pillWidthDp = lerp(capsuleHeightDp.coerceAtMost(maxWidth), maxWidth, p)
        val emptyCompact = song == null && (maxWidth < 340.dp || density.fontScale > 1.45f)
        val buttonSize = if (mergedCompact) 36.dp else if (maxWidth < 350.dp) ((maxWidth - 176.dp) / 4).coerceIn(34.dp, 38.dp) else ((maxWidth - 120.dp) / 4).coerceIn(36.dp, 42.dp)
        val extraButtonsAlpha = (1f - merge * 2.5f).coerceIn(0f, 1f)
        val activeRightButtons = if (mergedCompact) 2 else if (emptyCompact) 2 else 4
        val coverSizeDp = if (mergedCompact) 34.dp else 36.dp
        val fullWidthPx = with(density) { maxWidth.toPx() }
        val capsulePx = with(density) { capsuleHeightDp.toPx() }
        val padCollapsedPx = with(density) { ((capsuleHeightDp - coverSizeDp) / 2).toPx() }
        val padExpandedPx = with(density) { if (mergedCompact) 8.dp.toPx() else 9.dp.toPx() }
        val titleSlideMaxPx = with(density) { 14.dp.toPx() }
        val controlsSlideMaxPx = with(density) { 8.dp.toPx() }
        val overFollowPx = with(density) { 120.dp.toPx() }

        // 统一 iOS 26/27 清透液态玻璃胶囊背板（与下排导航栏 100% 同源 kyant0/backdrop + capsule）
        Box(
            modifier = Modifier
                .align(Alignment.CenterEnd)
                .width(pillWidthDp)
                .height(capsuleHeightDp)
                .graphicsLayer {
                    val ps = pressScaleState.value
                    scaleX = ps
                    scaleY = ps
                }
                .kyantLiquidGlass(
                    cornerRadius = 99.dp,
                    isLight = isLight,
                    elevation = if (isLight) 8.dp else 12.dp,
                    dockSurfaceColor = Ios27GlassOptics.miniPlayerSurfaceColor(isLight),
                    blurDp = Ios27GlassOptics.MiniPlayerBlurDp,
                    refractionHeight = Ios27GlassOptics.MiniPlayerRefractionHeightDp,
                    refractionAmount = Ios27GlassOptics.MiniPlayerRefractionAmountDp,
                    pressGlowProvider = { pressGlowState.value },
                ),
        )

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
            // 2a. 歌曲标题与副标（纯黑主标题 + 中性灰副标题，拉满视觉重量对比）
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
                        val clamped = raw.coerceIn(0f, 1f)
                        val over = (raw - 1f).coerceIn(0f, 0.05f)
                        val a = if (expanded) smoothStep(0.32f, 0.86f, clamped) else smoothStep(0.54f, 0.95f, clamped)
                        alpha = a
                        translationX = (1f - a) * titleSlideMaxPx - over * overFollowPx
                    },
            ) {
                Text(
                    text = song?.title ?: "未在播放",
                    color = spec.foregroundInk,
                    fontSize = if (mergedCompact) 13.sp else 14.sp,
                    lineHeight = if (mergedCompact) 16.5.sp else 18.sp,
                    letterSpacing = (-0.2).sp,
                    fontWeight = FontWeight.SemiBold,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                if (density.fontScale <= 1.45f) Text(
                    text = song?.artistText ?: "轻点主页曲目开始聆听",
                    color = if (isLight) spec.secondaryInk else spec.subtitleInk,
                    fontSize = if (mergedCompact) 11.sp else 12.sp,
                    lineHeight = if (mergedCompact) 14.sp else 15.5.sp,
                    fontWeight = FontWeight.Normal,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }

            // 2b. 右侧播控按钮组（饱满纯黑实心 SF 图标，直接落于亮白玻璃胶囊表面）
            Row(
                modifier = Modifier
                    .align(Alignment.CenterEnd)
                    .fillMaxHeight()
                    .padding(end = if (mergedCompact) 4.dp else 6.dp)
                    .graphicsLayer {
                        val clamped = leadState.value.coerceIn(0f, 1f)
                        val a = if (expanded) smoothStep(0.38f, 0.90f, clamped) else smoothStep(0.56f, 0.95f, clamped)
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
                                strokeWidth = 2.2.dp,
                                modifier = Modifier.size(18.dp),
                            )
                        } else {
                            CodaSfIcon(
                                glyph = if (isPlaying && song != null) CodaSfGlyph.Pause else CodaSfGlyph.Play,
                                contentDescription = "播放暂停",
                                tint = if (isLight || song != null) spec.foregroundInk else spec.secondaryInk,
                                size = if (mergedCompact) 21.dp else 23.5.dp,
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
                            tint = if (isLight || song != null) spec.foregroundInk else spec.secondaryInk,
                            size = if (mergedCompact) 21.dp else 23.5.dp,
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
                            tint = spec.foregroundInk,
                            size = 22.dp,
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
                            tint = if (isLight) spec.foregroundInk else spec.secondaryInk,
                            size = 16.dp,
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
                        val clamped = raw.coerceIn(0f, 1f)
                        val over = (raw - 1f).coerceIn(0f, 0.05f)
                        val ps = pressScaleState.value
                        val pillW = capsulePx + (fullWidthPx - capsulePx) * clamped
                        val pillLeft = fullWidthPx - pillW
                        val startPad = padCollapsedPx + (padExpandedPx - padCollapsedPx) * clamped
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
                            val clamped = leadState.value.coerceIn(0f, 1f)
                            rotationZ = vinylAngleState.floatValue
                            clip = true
                            shape = RoundedCornerShape(20.dp - 11.dp * clamped)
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
                                    val clamped = leadState.value.coerceIn(0f, 1f)
                                    alpha = (1f - clamped * 3.2f).coerceIn(0f, 1f)
                                }
                                .clip(CircleShape)
                                .background(if (isLight) Color(0xE6FFFFFF) else Color(0xD812141B)),
                        )
                    } else {
                        CodaSfIcon(
                            glyph = CodaSfGlyph.MusicNote,
                            tint = if (!isLight && expanded) spec.secondaryInk else spec.foregroundInk,
                            size = 19.dp,
                        )
                    }
                }

                if (isPlaying && song != null) {
                    Box(
                        modifier = Modifier
                            .align(Alignment.TopEnd)
                            .offset(x = 2.dp, y = (-2).dp)
                            .graphicsLayer {
                                val clamped = leadState.value.coerceIn(0f, 1f)
                                alpha = (1f - clamped * 3.2f).coerceIn(0f, 1f)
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
    val pressTint = if (isLight) Color(0xFF000000) else Color.White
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
