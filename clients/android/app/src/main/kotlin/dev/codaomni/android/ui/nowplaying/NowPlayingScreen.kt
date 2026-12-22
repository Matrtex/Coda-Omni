// Android 原生 Apple Music 风格正在播放主舞台：保留防误触顶部收起抓手条、封面与歌词弹簧平滑形变、全屏独立评论页与高质感队列浮层。

package dev.codaomni.android.ui.nowplaying

import androidx.activity.compose.BackHandler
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
import androidx.compose.foundation.gestures.detectDragGestures
import androidx.compose.foundation.gestures.detectVerticalDragGestures
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Favorite
import androidx.compose.material.icons.rounded.FavoriteBorder
import androidx.compose.material.icons.rounded.MusicNote
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.blur
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.lerp
import androidx.compose.ui.unit.sp
import dev.codaomni.android.playback.OemMediaCompat
import dev.codaomni.android.ui.components.FluidColors
import dev.codaomni.android.ui.components.IosSquircleShape
import dev.codaomni.android.ui.components.iosLiquidGlass
import dev.codaomni.shared.CommentItemModel
import dev.codaomni.shared.LoopMode
import dev.codaomni.shared.LyricCursorModel
import dev.codaomni.shared.LyricLineModel
import dev.codaomni.shared.MusicFormatters
import dev.codaomni.shared.SongModel
import kotlinx.coroutines.launch
import kotlin.math.abs

private enum class PlayerOverlaySheet { QUEUE, COMMENTS }

@Composable
fun NowPlayingScreen(
    song: SongModel,
    artwork: ImageBitmap?,
    fluidColors: FluidColors,
    isPlaying: Boolean,
    isLiked: Boolean,
    loopMode: LoopMode,
    positionMs: Long,
    durationMs: Long,
    preferredQuality: String,
    qualityLabel: String,
    lyrics: List<LyricLineModel>,
    cursor: LyricCursorModel,
    lyricOffsetMs: Long,
    queue: List<SongModel>,
    currentQueueIndex: Int,
    loopModeLabel: String,
    comments: List<CommentItemModel>,
    commentTotalCount: Long,
    commentSort: String,
    commentsLoading: Boolean,
    sleepMinutesLeft: Int,
    onDismiss: () -> Unit,
    onTogglePlay: () -> Unit,
    onToggleLike: () -> Unit,
    onCycleLoopMode: () -> Unit,
    onCycleSleepTimer: () -> Unit,
    onSelectQuality: (String) -> Unit,
    onSwitchCommentSort: (String) -> Unit,
    onSubmitCommentNote: (String) -> Unit,
    onAdjustLyricOffset: (Long) -> Unit,
    onSelectQueueIndex: (Int) -> Unit,
    onMoveQueueIndex: (Int, Int) -> Unit,
    onRemoveQueueIndex: (Int) -> Unit,
    onClearQueue: () -> Unit,
    onPrev: () -> Unit,
    onNext: () -> Unit,
    onSeek: (Long) -> Unit,
) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val density = LocalDensity.current
    val audioOutputLabel = remember(song.songKey) { OemMediaCompat.currentAudioOutputLabel(context) }

    var isLyricsMode by remember { mutableStateOf(false) }
    var overlaySheet by remember { mutableStateOf<PlayerOverlaySheet?>(null) }
    var actionDockExpanded by remember { mutableStateOf(false) }
    var isDraggingScrub by remember { mutableStateOf(false) }
    var dragFraction by remember { mutableFloatStateOf(0f) }
    var qualityMenuOpen by remember { mutableStateOf(false) }

    // 系统左滑/返回键逐级回退：音质浮层 -> 水状菜单 -> 评论/队列子页 -> 歌词返回封面 -> 关闭播放页
    BackHandler(enabled = true) {
        when {
            qualityMenuOpen -> qualityMenuOpen = false
            overlaySheet != null -> overlaySheet = null
            actionDockExpanded -> actionDockExpanded = false
            isLyricsMode -> isLyricsMode = false
            else -> onDismiss()
        }
    }

    // 封面与歌词主舞台连续弹簧形变进度（0f = 封面大屏，1f = Apple Music 歌词大头舞台）
    val lyricsProgress by animateFloatAsState(
        targetValue = if (isLyricsMode) 1f else 0f,
        animationSpec = spring(dampingRatio = 0.84f, stiffness = 290f),
        label = "lyricsStageMorph",
    )
    val playScale by animateFloatAsState(
        targetValue = if (isPlaying) 1f else 0.93f,
        animationSpec = spring(dampingRatio = 0.78f, stiffness = 320f),
        label = "coverPlayScale",
    )

    val dragOffsetY = remember { Animatable(0f) }
    val dismissThresholdPx = with(density) { 140.dp.toPx() }
    val swipeTrackThresholdPx = with(density) { 78.dp.toPx() }
    val edgeGuardPx = with(density) { 48.dp.toPx() }

    val safeDuration = maxOf(durationMs, 1000L)
    val liveFraction = (positionMs.toFloat() / safeDuration.toFloat()).coerceIn(0f, 1f)
    val shownFraction = if (isDraggingScrub) dragFraction else liveFraction
    val displayedPos = (shownFraction * safeDuration).toLong()
    val remainMs = (durationMs - displayedPos).coerceAtLeast(0L)
    val commentBadge = MusicFormatters.formatCommentCountCompact(commentTotalCount)

    val offsetPx = dragOffsetY.value
    val stageScale = 1f - (offsetPx / 1800f).coerceIn(0f, 0.08f)
    val stageCornerDp = (offsetPx / 12f).coerceIn(0f, 34f).dp

    val grabberDismissModifier = Modifier.pointerInput(dismissThresholdPx) {
        detectVerticalDragGestures(
            onVerticalDrag = { change, dragAmount ->
                val next = (dragOffsetY.value + dragAmount).coerceAtLeast(0f)
                if (next > 0f || dragAmount > 0f) {
                    change.consume()
                    qualityMenuOpen = false
                    scope.launch { dragOffsetY.snapTo(next) }
                }
            },
            onDragEnd = {
                scope.launch {
                    if (dragOffsetY.value >= dismissThresholdPx) {
                        onDismiss()
                        dragOffsetY.snapTo(0f)
                    } else {
                        dragOffsetY.animateTo(0f, spring(dampingRatio = 0.78f, stiffness = 420f))
                    }
                }
            },
            onDragCancel = {
                scope.launch { dragOffsetY.animateTo(0f, spring(dampingRatio = 0.78f, stiffness = 420f)) }
            },
        )
    }

    val artworkGestureModifier = Modifier.pointerInput(isLyricsMode, overlaySheet) {
        if (isLyricsMode || overlaySheet != null) return@pointerInput
        var totalDx = 0f
        var totalDy = 0f
        var allowHorizontalSkip = false
        var lockedAxis = 0 // 0=未定 1=水平切歌 2=下拉关闭
        detectDragGestures(
            onDragStart = { startOffset ->
                totalDx = 0f
                totalDy = 0f
                lockedAxis = 0
                // 避让左右屏幕边缘 48dp 系统侧滑返回热区，防止返回手势与切歌误触
                allowHorizontalSkip = startOffset.x > edgeGuardPx && startOffset.x < (size.width - edgeGuardPx)
            },
            onDrag = { change, dragAmount ->
                totalDx += dragAmount.x
                totalDy += dragAmount.y
                if (lockedAxis == 0 && (abs(totalDx) > 16f || abs(totalDy) > 16f)) {
                    lockedAxis = if (allowHorizontalSkip && abs(totalDx) > abs(totalDy) * 1.25f) 1 else 2
                }
                if (lockedAxis == 2) {
                    val next = (dragOffsetY.value + dragAmount.y).coerceAtLeast(0f)
                    if (next > 0f || dragAmount.y > 0f) {
                        change.consume()
                        qualityMenuOpen = false
                        scope.launch { dragOffsetY.snapTo(next) }
                    }
                } else if (lockedAxis == 1) {
                    change.consume()
                }
            },
            onDragEnd = {
                if (lockedAxis == 1) {
                    if (totalDx <= -swipeTrackThresholdPx) onNext()
                    else if (totalDx >= swipeTrackThresholdPx) onPrev()
                } else if (lockedAxis == 2) {
                    scope.launch {
                        if (dragOffsetY.value >= dismissThresholdPx) {
                            onDismiss()
                            dragOffsetY.snapTo(0f)
                        } else {
                            dragOffsetY.animateTo(0f, spring(dampingRatio = 0.78f, stiffness = 420f))
                        }
                    }
                }
            },
            onDragCancel = {
                scope.launch {
                    dragOffsetY.animateTo(0f, spring(dampingRatio = 0.78f, stiffness = 420f))
                }
            },
        )
    }

    Box(
        modifier = Modifier
            .fillMaxSize()
            .graphicsLayer {
                translationY = offsetPx
                scaleX = stageScale
                scaleY = stageScale
            }
            .clip(IosSquircleShape(stageCornerDp))
            .background(Color(0xFF101118)),
    ) {
        NowPlayingBackdrop(artwork = artwork, fluidColors = fluidColors)

        Column(
            modifier = Modifier
                .fillMaxSize()
                .blur(if (overlaySheet == PlayerOverlaySheet.QUEUE) 14.dp else 0.dp)
                .statusBarsPadding()
                .navigationBarsPadding()
                .padding(horizontal = 24.dp)
                .padding(top = 6.dp, bottom = 14.dp),
        ) {
            // 顶部收起抓手条：支持轻点或按住下拉收起播放大屏，避免与系统侧滑返回/左滑切歌误触
            Box(
                modifier = Modifier
                    .fillMaxWidth()
                    .then(grabberDismissModifier)
                    .clickable(
                        interactionSource = remember { MutableInteractionSource() },
                        indication = null,
                        onClick = onDismiss,
                    )
                    .padding(vertical = 8.dp),
                contentAlignment = Alignment.Center,
            ) {
                Box(
                    modifier = Modifier
                        .width(42.dp)
                        .height(5.dp)
                        .clip(IosSquircleShape(99.dp))
                        .background(Color.White.copy(alpha = 0.38f)),
                )
            }

            // 上半核心变形舞台：平滑插值 封面大屏 <-> Apple Music 歌词大头布局
            BoxWithConstraints(
                modifier = Modifier
                    .weight(1f)
                    .fillMaxWidth()
                    .then(artworkGestureModifier),
            ) {
                val p = lyricsProgress.coerceIn(0f, 1f)
                val bigCoverSize = minOf(maxWidth - 10.dp, maxHeight - 86.dp).coerceIn(210.dp, 338.dp)
                val smallCoverSize = 54.dp

                val coverStartX = (maxWidth - bigCoverSize) * 0.5f
                val coverStartY = ((maxHeight - bigCoverSize - 82.dp) * 0.52f).coerceAtLeast(8.dp)
                val coverEndX = 0.dp
                val coverEndY = 2.dp

                val curCoverSize = lerp(bigCoverSize, smallCoverSize, p)
                val curCoverX = lerp(coverStartX, coverEndX, p)
                val curCoverY = lerp(coverStartY, coverEndY, p)
                val curCoverCorner = lerp(22.dp, 11.dp, p)
                val curPlayScale = playScale + (1f - playScale) * p

                val titleStartY = coverStartY + bigCoverSize + 20.dp
                val titleEndX = smallCoverSize + 12.dp
                val titleEndY = 6.dp

                val curTitleX = lerp(0.dp, titleEndX, p)
                val curTitleY = lerp(titleStartY, titleEndY, p)
                val curTitleWidth = (maxWidth - curTitleX).coerceAtLeast(120.dp)
                val curTitleSp = (22f + (16.5f - 22f) * p).sp
                val curArtistSp = (15f + (13.5f - 15f) * p).sp

                // 歌词主舞台（随形变进度平滑浮现并占据大头视野）
                if (p > 0.02f) {
                    val lyricsAlpha = ((p - 0.14f) / 0.86f).coerceIn(0f, 1f)
                    val lyricsSlidePx = with(density) { (1f - p) * 44.dp.toPx() }
                    Box(
                        modifier = Modifier
                            .fillMaxSize()
                            .padding(top = smallCoverSize + 10.dp)
                            .graphicsLayer {
                                alpha = lyricsAlpha
                                translationY = lyricsSlidePx
                            },
                    ) {
                        NowPlayingLyricsPanel(
                            lyrics = lyrics,
                            cursor = cursor,
                            isPlaying = isPlaying,
                            lyricOffsetMs = lyricOffsetMs,
                            onAdjustLyricOffset = onAdjustLyricOffset,
                            onSeek = onSeek,
                        )
                    }
                }

                // 连续形变封面卡片（轻点平滑切换歌词/封面，零瞬跳）
                val coverShape = IosSquircleShape(curCoverCorner)
                Box(
                    modifier = Modifier
                        .offset(x = curCoverX, y = curCoverY)
                        .size(curCoverSize)
                        .graphicsLayer {
                            scaleX = curPlayScale
                            scaleY = curPlayScale
                        }
                        .shadow(
                            elevation = lerp(22.dp, 8.dp, p),
                            shape = coverShape,
                            clip = false,
                            ambientColor = Color.Black.copy(alpha = 0.42f),
                            spotColor = Color.Black.copy(alpha = 0.45f),
                        )
                        .clip(coverShape)
                        .background(Color(0xFF1A1C24))
                        .border(0.8.dp, Color.White.copy(alpha = 0.18f), coverShape)
                        .clickable {
                            qualityMenuOpen = false
                            isLyricsMode = !isLyricsMode
                        },
                    contentAlignment = Alignment.Center,
                ) {
                    if (artwork != null) {
                        Image(
                            bitmap = artwork,
                            contentDescription = song.title,
                            contentScale = ContentScale.Crop,
                            modifier = Modifier.fillMaxSize(),
                        )
                    } else {
                        Icon(
                            imageVector = Icons.Rounded.MusicNote,
                            contentDescription = null,
                            tint = Color.White.copy(alpha = 0.40f),
                            modifier = Modifier.size(lerp(66.dp, 24.dp, p)),
                        )
                    }
                }

                // 连续形变标题/歌手 + 喜欢心形行
                Row(
                    modifier = Modifier
                        .offset(x = curTitleX, y = curTitleY)
                        .width(curTitleWidth)
                        .clickable(
                            interactionSource = remember { MutableInteractionSource() },
                            indication = null,
                            enabled = isLyricsMode,
                            onClick = { isLyricsMode = false },
                        ),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Column(modifier = Modifier.weight(1f)) {
                        Text(
                            text = song.title,
                            color = Color.White,
                            fontSize = curTitleSp,
                            fontWeight = FontWeight.Bold,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                        Text(
                            text = song.artistText,
                            color = Color.White.copy(alpha = 0.72f),
                            fontSize = curArtistSp,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                    }
                    IconButton(onClick = onToggleLike) {
                        Icon(
                            imageVector = if (isLiked) Icons.Rounded.Favorite else Icons.Rounded.FavoriteBorder,
                            contentDescription = "喜欢",
                            tint = if (isLiked) Color(0xFFFA2D48) else Color.White.copy(alpha = 0.90f),
                            modifier = Modifier.size(23.dp),
                        )
                    }
                }
            }

            NowPlayingBottomDeck(
                lyricsProgress = lyricsProgress,
                shownFraction = shownFraction,
                displayedPos = displayedPos,
                remainMs = remainMs,
                qualityLabel = qualityLabel,
                qualityMenuOpen = qualityMenuOpen,
                isPlaying = isPlaying,
                loopMode = loopMode,
                sleepMinutesLeft = sleepMinutesLeft,
                audioOutputLabel = audioOutputLabel,
                commentBadge = commentBadge,
                lyricsActive = isLyricsMode && overlaySheet == null,
                commentsActive = overlaySheet == PlayerOverlaySheet.COMMENTS,
                queueActive = overlaySheet == PlayerOverlaySheet.QUEUE,
                actionDockExpanded = actionDockExpanded,
                onScrubStartOrMove = { f ->
                    isDraggingScrub = true
                    dragFraction = f
                },
                onScrubEnd = { f ->
                    isDraggingScrub = false
                    onSeek((f * safeDuration).toLong())
                },
                onToggleQualityMenu = {
                    actionDockExpanded = false
                    qualityMenuOpen = !qualityMenuOpen
                },
                onCycleLoopMode = onCycleLoopMode,
                onPrev = onPrev,
                onTogglePlay = onTogglePlay,
                onNext = onNext,
                onCycleSleepTimer = onCycleSleepTimer,
                onToggleLyrics = {
                    qualityMenuOpen = false
                    actionDockExpanded = false
                    overlaySheet = null
                    isLyricsMode = !isLyricsMode
                },
                onToggleActionDock = {
                    qualityMenuOpen = false
                    actionDockExpanded = !actionDockExpanded
                },
                onToggleComments = {
                    qualityMenuOpen = false
                    actionDockExpanded = false
                    overlaySheet = if (overlaySheet == PlayerOverlaySheet.COMMENTS) null else PlayerOverlaySheet.COMMENTS
                },
                onToggleQueue = {
                    qualityMenuOpen = false
                    actionDockExpanded = false
                    overlaySheet = if (overlaySheet == PlayerOverlaySheet.QUEUE) null else PlayerOverlaySheet.QUEUE
                },
            )
        }

        // 待播队列独立上浮液态玻璃面板（仅关闭队列，不退出播放大屏）
        AnimatedVisibility(
            visible = overlaySheet == PlayerOverlaySheet.QUEUE,
            enter = fadeIn(tween(180)),
            exit = fadeOut(tween(180)),
        ) {
            Box(
                modifier = Modifier
                    .fillMaxSize()
                    .background(Color.Black.copy(alpha = 0.56f))
                    .clickable(
                        interactionSource = remember { MutableInteractionSource() },
                        indication = null,
                        onClick = { overlaySheet = null },
                    ),
            )
        }

        AnimatedVisibility(
            visible = overlaySheet == PlayerOverlaySheet.QUEUE,
            modifier = Modifier.align(Alignment.BottomCenter),
            enter = slideInVertically(
                animationSpec = spring(dampingRatio = 0.84f, stiffness = 360f),
                initialOffsetY = { it / 2 },
            ) + fadeIn(tween(180)),
            exit = slideOutVertically(
                animationSpec = tween(210),
                targetOffsetY = { it / 2 },
            ) + fadeOut(tween(150)),
        ) {
            Box(
                modifier = Modifier
                    .fillMaxWidth()
                    .fillMaxSize(0.82f)
                    .navigationBarsPadding()
                    .padding(horizontal = 10.dp, vertical = 10.dp)
                    .iosLiquidGlass(
                        cornerRadius = 26.dp,
                        tintAlpha = 0.94f,
                        elevation = 24.dp,
                        isLight = false,
                    )
                    .background(Color(0xCC13151C), IosSquircleShape(26.dp))
                    .clickable(
                        interactionSource = remember { MutableInteractionSource() },
                        indication = null,
                        onClick = {},
                    )
                    .padding(horizontal = 16.dp, vertical = 12.dp),
            ) {
                Column(modifier = Modifier.fillMaxSize()) {
                    NowPlayingQueuePanel(
                        queue = queue,
                        currentQueueIndex = currentQueueIndex,
                        isPlaying = isPlaying,
                        loopModeLabel = loopModeLabel,
                        onCycleLoopMode = onCycleLoopMode,
                        onClearQueue = onClearQueue,
                        onSelectQueueIndex = onSelectQueueIndex,
                        onMoveQueueIndex = onMoveQueueIndex,
                        onRemoveQueueIndex = onRemoveQueueIndex,
                        onClose = { overlaySheet = null },
                    )
                }
            }
        }

        FullScreenCommentsOverlay(
            visible = overlaySheet == PlayerOverlaySheet.COMMENTS,
            songTitle = song.title,
            songArtist = song.artistText,
            artwork = artwork,
            fluidColors = fluidColors,
            comments = comments,
            commentTotalCount = commentTotalCount,
            commentSort = commentSort,
            loading = commentsLoading,
            onSwitchSort = onSwitchCommentSort,
            onSubmitNote = onSubmitCommentNote,
            onClose = { overlaySheet = null },
        )

        if (qualityMenuOpen) {
            Box(
                modifier = Modifier
                    .fillMaxSize()
                    .clickable(
                        interactionSource = remember { MutableInteractionSource() },
                        indication = null,
                        onClick = { qualityMenuOpen = false },
                    ),
            )
        }

        QualityPickerDropdown(
            visible = qualityMenuOpen,
            preferredQuality = preferredQuality,
            onSelectQuality = { tierId ->
                qualityMenuOpen = false
                onSelectQuality(tierId)
            },
            modifier = Modifier
                .align(Alignment.BottomCenter)
                .navigationBarsPadding()
                .padding(bottom = 178.dp),
        )
    }
}
