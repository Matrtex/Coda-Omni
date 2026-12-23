// Android 横屏正在播放 3D 播放列表封面流（Cover Flow）舞台：统一水平反光镜面底板、丝滑横向切歌与默认收起/轻点浮现自动隐藏播控栏。

package dev.codaomni.android.ui.nowplaying

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutVertically
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectHorizontalDragGestures
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.displayCutoutPadding
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.blur
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.graphics.BlendMode
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.CompositingStrategy
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.TransformOrigin
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.zIndex
import dev.codaomni.android.ui.components.CodaSfGlyph
import dev.codaomni.android.ui.components.CodaSfIcon
import dev.codaomni.android.ui.components.IosSquircleShape
import dev.codaomni.android.ui.components.iosLiquidGlass
import dev.codaomni.android.ui.components.rememberCachedArtwork
import dev.codaomni.shared.LoopMode
import dev.codaomni.shared.LyricCursorModel
import dev.codaomni.shared.LyricLineModel
import dev.codaomni.shared.SongModel
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlin.math.abs
import kotlin.math.roundToInt

/** 横屏正在播放舞台：默认展示 3D 播放列表封面流（播控条默认收起、轻点浮现、闲置 4.2 秒自动收起），切歌词时展示左右分栏歌词。 */
@Composable
internal fun LandscapeNowPlayingStage(
    song: SongModel,
    artwork: ImageBitmap?,
    queue: List<SongModel>,
    currentQueueIndex: Int,
    isPlaying: Boolean,
    isLiked: Boolean,
    isLyricsMode: Boolean,
    loopMode: LoopMode,
    shownFraction: Float,
    displayedPos: Long,
    remainMs: Long,
    qualityLabel: String,
    qualityMenuOpen: Boolean,
    audioOutputLabel: String,
    audioOutputMenuOpen: Boolean,
    commentBadge: String,
    commentsActive: Boolean,
    queueActive: Boolean,
    lyrics: List<LyricLineModel>,
    cursor: LyricCursorModel,
    lyricOffsetMs: Long,
    isDraggingScrub: Boolean,
    overlayActive: Boolean,
    onDismiss: () -> Unit,
    onSelectQueueIndex: (Int) -> Unit,
    onScrubStartOrMove: (Float) -> Unit,
    onScrubEnd: (Float) -> Unit,
    onTogglePlay: () -> Unit,
    onToggleLike: () -> Unit,
    onCycleLoopMode: () -> Unit,
    onPrev: () -> Unit,
    onNext: () -> Unit,
    onToggleQualityMenu: () -> Unit,
    onToggleAudioOutput: () -> Unit,
    onToggleLyrics: () -> Unit,
    onToggleComments: () -> Unit,
    onToggleQueue: () -> Unit,
    onAdjustLyricOffset: (Long) -> Unit,
    onSeek: (Long) -> Unit,
) {
    val tracks = remember(queue, song) { if (queue.isNotEmpty()) queue else listOf(song) }
    val activeIdx = currentQueueIndex.coerceIn(0, tracks.lastIndex)

    // 默认播放进度条与播控栏完全收起；轻点舞台浮现，无操作 4.2 秒自动收起
    var controlsVisible by remember { mutableStateOf(false) }
    var interactionNonce by remember { mutableIntStateOf(0) }

    fun touchControls() {
        controlsVisible = true
        interactionNonce += 1
    }

    LaunchedEffect(controlsVisible, interactionNonce, isDraggingScrub, qualityMenuOpen, audioOutputMenuOpen, overlayActive) {
        if (controlsVisible && !isDraggingScrub && !qualityMenuOpen && !audioOutputMenuOpen && !overlayActive) {
            delay(4_200L)
            controlsVisible = false
        }
    }

    Box(
        modifier = Modifier
            .fillMaxSize()
            .statusBarsPadding()
            .navigationBarsPadding(),
    ) {
        if (isLyricsMode) {
            LandscapeSplitLyricsStage(
                song = song,
                artwork = artwork,
                isPlaying = isPlaying,
                isLiked = isLiked,
                lyrics = lyrics,
                cursor = cursor,
                lyricOffsetMs = lyricOffsetMs,
                controlsVisible = controlsVisible,
                onToggleControls = {
                    controlsVisible = !controlsVisible
                    if (controlsVisible) interactionNonce += 1
                },
                onToggleLike = {
                    touchControls()
                    onToggleLike()
                },
                onBackToCoverFlow = onToggleLyrics,
                onAdjustLyricOffset = onAdjustLyricOffset,
                onSeek = onSeek,
            )
        } else {
            LandscapePlaylistCoverFlow(
                tracks = tracks,
                activeIdx = activeIdx,
                activeArtwork = artwork,
                controlsVisible = controlsVisible,
                onToggleControls = {
                    controlsVisible = !controlsVisible
                    if (controlsVisible) interactionNonce += 1
                },
                onSelectTrack = { targetIdx ->
                    if (targetIdx in tracks.indices && targetIdx != activeIdx) {
                        onSelectQueueIndex(targetIdx)
                    }
                },
            )
        }

        // 顶部浮现控制条（收起播放大屏按钮 + 队列位置与交互提示，与底部进度条同步显隐）
        AnimatedVisibility(
            visible = controlsVisible,
            modifier = Modifier
                .align(Alignment.TopCenter)
                .fillMaxWidth()
                .displayCutoutPadding()
                .padding(horizontal = 20.dp, vertical = 10.dp),
            enter = fadeIn(tween(180)) + slideInVertically(tween(220)) { -it / 2 },
            exit = fadeOut(tween(180)) + slideOutVertically(tween(200)) { -it / 2 },
        ) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Box(
                    modifier = Modifier
                        .size(38.dp)
                        .iosLiquidGlass(cornerRadius = 99.dp, tintAlpha = 0.28f, elevation = 8.dp, isLight = false)
                        .clickable(onClick = onDismiss),
                    contentAlignment = Alignment.Center,
                ) {
                    CodaSfIcon(
                        glyph = CodaSfGlyph.ChevronDown,
                        contentDescription = "收起播放大屏",
                        tint = Color.White,
                        size = 16.dp,
                    )
                }

                Box(
                    modifier = Modifier
                        .iosLiquidGlass(cornerRadius = 99.dp, tintAlpha = 0.24f, elevation = 6.dp, isLight = false)
                        .padding(horizontal = 12.dp, vertical = 6.dp),
                ) {
                    Text(
                        text = if (isLyricsMode) "横屏歌词 · 轻点封面返回封面流" else "播放列表流 · ${activeIdx + 1} / ${tracks.size}",
                        color = Color.White.copy(alpha = 0.86f),
                        fontSize = 11.5.sp,
                        fontWeight = FontWeight.Medium,
                        maxLines = 1,
                        softWrap = false,
                    )
                }
            }
        }

        // 底部默认收起、轻点自下方平滑浮现的悬浮液态玻璃进度与播控栏
        AnimatedVisibility(
            visible = controlsVisible,
            modifier = Modifier
                .align(Alignment.BottomCenter)
                .displayCutoutPadding()
                .padding(horizontal = 20.dp, vertical = 10.dp),
            enter = slideInVertically(
                animationSpec = spring(dampingRatio = 0.80f, stiffness = 360f),
                initialOffsetY = { it },
            ) + fadeIn(tween(180)),
            exit = slideOutVertically(
                animationSpec = tween(220),
                targetOffsetY = { it },
            ) + fadeOut(tween(170)),
        ) {
            LandscapeFloatingControlDock(
                shownFraction = shownFraction,
                displayedPos = displayedPos,
                remainMs = remainMs,
                qualityLabel = qualityLabel,
                qualityMenuOpen = qualityMenuOpen,
                audioOutputLabel = audioOutputLabel,
                audioOutputMenuOpen = audioOutputMenuOpen,
                isPlaying = isPlaying,
                isLiked = isLiked,
                loopMode = loopMode,
                isLyricsMode = isLyricsMode,
                commentBadge = commentBadge,
                commentsActive = commentsActive,
                queueActive = queueActive,
                onScrubStartOrMove = { f -> touchControls(); onScrubStartOrMove(f) },
                onScrubEnd = { f -> touchControls(); onScrubEnd(f) },
                onToggleQualityMenu = { touchControls(); onToggleQualityMenu() },
                onToggleAudioOutput = { touchControls(); onToggleAudioOutput() },
                onCycleLoopMode = { touchControls(); onCycleLoopMode() },
                onPrev = { touchControls(); onPrev() },
                onTogglePlay = { touchControls(); onTogglePlay() },
                onNext = { touchControls(); onNext() },
                onToggleLike = { touchControls(); onToggleLike() },
                onToggleLyrics = { touchControls(); onToggleLyrics() },
                onToggleComments = { touchControls(); onToggleComments() },
                onToggleQueue = { touchControls(); onToggleQueue() },
            )
        }
    }
}

/** 横屏 3D 播放列表封面流核心舞台（对齐 Windows Cover Flow 90° 统一反光玻璃地台与居中景深）。 */
@Composable
private fun LandscapePlaylistCoverFlow(
    tracks: List<SongModel>,
    activeIdx: Int,
    activeArtwork: ImageBitmap?,
    controlsVisible: Boolean,
    onToggleControls: () -> Unit,
    onSelectTrack: (Int) -> Unit,
) {
    val scope = rememberCoroutineScope()
    val density = LocalDensity.current
    val visualIndex = remember { Animatable(activeIdx.toFloat()) }
    var isDraggingFlow by remember { mutableStateOf(false) }

    LaunchedEffect(activeIdx) {
        if (!isDraggingFlow) {
            visualIndex.animateTo(
                targetValue = activeIdx.toFloat(),
                animationSpec = spring(dampingRatio = 0.80f, stiffness = 240f),
            )
        }
    }

    val captionAlpha by animateFloatAsState(
        targetValue = if (controlsVisible) 0f else 1f,
        animationSpec = tween(200),
        label = "landscapeCaptionAlpha",
    )

    BoxWithConstraints(
        modifier = Modifier
            .fillMaxSize()
            .pointerInput(tracks.size, activeIdx) {
                detectTapGestures(onTap = { onToggleControls() })
            }
            .pointerInput(tracks.size) {
                var lastDragDelta = 0f
                detectHorizontalDragGestures(
                    onDragStart = {
                        isDraggingFlow = true
                        lastDragDelta = 0f
                    },
                    onHorizontalDrag = { change, dragAmount ->
                        change.consume()
                        lastDragDelta = dragAmount
                        val stepPx = (size.width * 0.24f).coerceAtLeast(140f)
                        val rawNext = visualIndex.value - dragAmount / stepPx
                        val clamped = rawNext.coerceIn(-0.35f, tracks.lastIndex + 0.35f)
                        scope.launch { visualIndex.snapTo(clamped) }
                    },
                    onDragEnd = {
                        isDraggingFlow = false
                        val momentum = (-lastDragDelta * 0.012f).coerceIn(-0.65f, 0.65f)
                        val target = (visualIndex.value + momentum).roundToInt().coerceIn(0, tracks.lastIndex)
                        scope.launch {
                            visualIndex.animateTo(
                                targetValue = target.toFloat(),
                                animationSpec = spring(dampingRatio = 0.78f, stiffness = 280f),
                            )
                        }
                        onSelectTrack(target)
                    },
                    onDragCancel = {
                        isDraggingFlow = false
                        val target = visualIndex.value.roundToInt().coerceIn(0, tracks.lastIndex)
                        scope.launch {
                            visualIndex.animateTo(target.toFloat(), spring(dampingRatio = 0.80f, stiffness = 280f))
                        }
                    },
                )
            },
    ) {
        val coverSize = minOf(maxHeight * 0.56f, maxWidth * 0.26f).coerceIn(132.dp, 224.dp)
        val reflectionHeight = coverSize * 0.38f
        val coverSizePx = with(density) { coverSize.toPx() }
        val floorPivotY = coverSize.value / (coverSize.value + reflectionHeight.value)

        // 水平暗面玻璃反光地台微光带（锚定在封面统一底边之下）
        val floorTop = (maxHeight - coverSize - reflectionHeight) * 0.44f + coverSize
        Box(
            modifier = Modifier
                .fillMaxWidth()
                .height(reflectionHeight + 36.dp)
                .offset(y = floorTop)
                .background(
                    Brush.verticalGradient(
                        0.0f to Color.White.copy(alpha = 0.055f),
                        0.18f to Color.Black.copy(alpha = 0.14f),
                        1.0f to Color.Transparent,
                    ),
                ),
        )

        val centerIdxFloat = visualIndex.value
        val focusedIdx = centerIdxFloat.roundToInt().coerceIn(0, tracks.lastIndex)
        val visibleRange = ((focusedIdx - 4).coerceAtLeast(0)..(focusedIdx + 4).coerceAtMost(tracks.lastIndex))
        val drawOrder = visibleRange.sortedByDescending { abs(it - centerIdxFloat) }

        val stageTopY = ((maxHeight - coverSize - reflectionHeight) * 0.44f).coerceAtLeast(10.dp)

        Box(
            modifier = Modifier
                .fillMaxSize()
                .padding(top = stageTopY),
            contentAlignment = Alignment.TopCenter,
        ) {
            drawOrder.forEach { idx ->
                val track = tracks[idx]
                val rel = idx - centerIdxFloat
                val absRel = abs(rel)
                if (absRel <= 4.35f) {
                    val sign = if (rel >= 0f) 1f else -1f
                    val rawBlend = (absRel / 0.85f).coerceIn(0f, 1f)
                    val smoothBlend = rawBlend * rawBlend * (3f - 2f * rawBlend)
                    val rotY = -sign * smoothBlend * 54f
                    val cardScale = (1f - smoothBlend * 0.16f - (absRel - 1f).coerceAtLeast(0f) * 0.045f).coerceAtLeast(0.62f)
                    val tx = sign * (smoothBlend * coverSizePx * 0.72f + (absRel - 1f).coerceAtLeast(0f) * coverSizePx * 0.34f)
                    val cardAlpha = (1f - (absRel - 2.6f).coerceAtLeast(0f) * 0.48f).coerceIn(0f, 1f)
                    val isCenter = absRel < 0.32f

                    CoverFlowAlbumCard(
                        track = track,
                        overrideArtwork = if (idx == activeIdx) activeArtwork else null,
                        coverSize = coverSize,
                        reflectionHeight = reflectionHeight,
                        floorPivotY = floorPivotY,
                        rotationYDeg = rotY,
                        scale = cardScale,
                        translationX = tx,
                        alpha = cardAlpha,
                        shadeAlpha = (smoothBlend * 0.30f).coerceIn(0f, 0.42f),
                        isCenter = isCenter,
                        zOrder = 10f - absRel,
                        onTap = {
                            if (idx == activeIdx && absRel < 0.45f) {
                                onToggleControls()
                            } else {
                                scope.launch {
                                    visualIndex.animateTo(
                                        targetValue = idx.toFloat(),
                                        animationSpec = spring(dampingRatio = 0.78f, stiffness = 260f),
                                    )
                                }
                                onSelectTrack(idx)
                            }
                        },
                    )
                }
            }
        }

        // 居中当前曲目标题、歌手与曲目序号（播控栏收起时清晰浮于淡出镜面区，播控栏浮现时柔和退让防叠字）
        val centeredTrack = tracks[focusedIdx]
        if (captionAlpha > 0.02f) {
            Column(
                modifier = Modifier
                    .align(Alignment.BottomCenter)
                    .padding(horizontal = 36.dp, vertical = 14.dp)
                    .graphicsLayer { alpha = captionAlpha },
                horizontalAlignment = Alignment.CenterHorizontally,
                verticalArrangement = Arrangement.spacedBy(2.dp),
            ) {
                Text(
                    text = centeredTrack.title,
                    color = Color.White,
                    fontSize = 18.sp,
                    fontWeight = FontWeight.Bold,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    textAlign = TextAlign.Center,
                )
                Text(
                    text = "${centeredTrack.artistText}  ·  ${focusedIdx + 1} / ${tracks.size}",
                    color = Color.White.copy(alpha = 0.72f),
                    fontSize = 12.5.sp,
                    fontWeight = FontWeight.Medium,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    textAlign = TextAlign.Center,
                )
            }
        }
    }
}

@Composable
private fun CoverFlowAlbumCard(
    track: SongModel,
    overrideArtwork: ImageBitmap?,
    coverSize: Dp,
    reflectionHeight: Dp,
    floorPivotY: Float,
    rotationYDeg: Float,
    scale: Float,
    translationX: Float,
    alpha: Float,
    shadeAlpha: Float,
    isCenter: Boolean,
    zOrder: Float,
    onTap: () -> Unit,
) {
    val cachedArtwork = if (overrideArtwork == null) {
        rememberCachedArtwork(track.coverUrl, track.songKey)
    } else {
        null
    }
    val bmp = overrideArtwork ?: cachedArtwork
    val coverShape = IosSquircleShape(18.dp)

    Column(
        modifier = Modifier
            .zIndex(zOrder)
            .width(coverSize)
            .graphicsLayer {
                this.translationX = translationX
                scaleX = scale
                scaleY = scale
                rotationY = rotationYDeg
                cameraDistance = 14f * density
                transformOrigin = TransformOrigin(0.5f, floorPivotY)
                this.alpha = alpha
            },
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Box(
            modifier = Modifier
                .size(coverSize)
                .shadow(
                    elevation = if (isCenter) 22.dp else 10.dp,
                    shape = coverShape,
                    clip = false,
                    ambientColor = Color.Black.copy(alpha = 0.45f),
                    spotColor = Color.Black.copy(alpha = 0.50f),
                )
                .clip(coverShape)
                .background(Color(0xFF1A1C24))
                .then(
                    if (isCenter) Modifier.border(0.85.dp, Color.White.copy(alpha = 0.24f), coverShape) else Modifier,
                )
                .clickable(
                    interactionSource = remember { MutableInteractionSource() },
                    indication = null,
                    onClick = onTap,
                ),
            contentAlignment = Alignment.Center,
        ) {
            if (bmp != null) {
                Image(
                    bitmap = bmp,
                    contentDescription = track.title,
                    contentScale = ContentScale.Crop,
                    modifier = Modifier.fillMaxSize(),
                )
            } else {
                CodaSfIcon(
                    glyph = CodaSfGlyph.MusicNote,
                    tint = Color.White.copy(alpha = 0.36f),
                    size = coverSize * 0.28f,
                )
            }
            if (shadeAlpha > 0.01f) {
                Box(modifier = Modifier.fillMaxSize().background(Color.Black.copy(alpha = shadeAlpha)))
            }
        }

        // 紧贴封面底边的 90° 镜面倒影（与封面同步 3D 透视旋转，底缘像素无缝衔接并柔和虚化衰减）
        Box(
            modifier = Modifier
                .width(coverSize)
                .height(reflectionHeight)
                .clip(IosSquircleShape(18.dp))
                .clipToBounds()
                .graphicsLayer(compositingStrategy = CompositingStrategy.Offscreen)
                .drawWithContent {
                    drawContent()
                    drawRect(
                        brush = Brush.verticalGradient(
                            0.0f to Color.Black.copy(alpha = 0.34f),
                            0.45f to Color.Black.copy(alpha = 0.14f),
                            0.85f to Color.Black.copy(alpha = 0.02f),
                            1.0f to Color.Transparent,
                        ),
                        blendMode = BlendMode.DstIn,
                    )
                },
            contentAlignment = Alignment.TopCenter,
        ) {
            if (bmp != null) {
                Image(
                    bitmap = bmp,
                    contentDescription = null,
                    contentScale = ContentScale.Crop,
                    modifier = Modifier
                        .size(coverSize)
                        .graphicsLayer { scaleY = -1f }
                        .blur(2.5.dp),
                )
            } else {
                Box(
                    modifier = Modifier
                        .fillMaxSize()
                        .background(Color.White.copy(alpha = 0.08f)),
                )
            }
        }
    }
}
