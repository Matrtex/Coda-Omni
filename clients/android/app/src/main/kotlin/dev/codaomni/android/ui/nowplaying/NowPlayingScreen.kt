// Android 原生 Apple Music 风格正在播放主舞台：保留防误触顶部收起抓手条、封面与歌词弹簧平滑形变、全屏独立评论页与高质感队列浮层。

package dev.codaomni.android.ui.nowplaying

import android.content.res.Configuration
import dev.codaomni.android.ui.components.LocalForeground
import dev.codaomni.android.ui.components.LocalMotion
import dev.codaomni.android.ui.components.KeepPlayerAwake
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.animation.Crossfade
import androidx.activity.compose.BackHandler
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.CubicBezierEasing
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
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
import androidx.compose.material3.IconButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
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
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.lerp
import androidx.compose.ui.unit.sp
import dev.codaomni.android.ui.components.CodaSfGlyph
import dev.codaomni.android.ui.components.CodaSfIcon
import dev.codaomni.android.ui.components.FluidColors
import dev.codaomni.android.ui.components.IosSquircleShape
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
    availableQualities: List<dev.codaomni.shared.QualityTierOption> = emptyList(),
    qualitySourceName: String = "",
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
    onCommentsVisibilityChanged: (Boolean) -> Unit,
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
    val scope = rememberCoroutineScope()
    val density = LocalDensity.current
    val config = LocalConfiguration.current
    val hostView = LocalView.current
    val isLandscape = config.orientation == Configuration.ORIENTATION_LANDSCAPE ||
        config.screenWidthDp > config.screenHeightDp + 80
    val audioOutputLabel = rememberLiveAudioOutputLabel(song.songKey)

    KeepPlayerAwake(hostView)

    var isLyricsMode by remember { mutableStateOf(false) }
    // 歌词模式底部功能区完全交由用户按钮显式展开/收起，彻底取消倒计时自动收起
    var lyricsControlsVisible by remember { mutableStateOf(true) }
    var overlaySheet by remember { mutableStateOf<PlayerOverlaySheet?>(null) }
    if (overlaySheet == PlayerOverlaySheet.COMMENTS) {
        DisposableEffect(onCommentsVisibilityChanged) {
            onCommentsVisibilityChanged(true)
            onDispose { onCommentsVisibilityChanged(false) }
        }
    }
    var actionDockExpanded by remember { mutableStateOf(false) }
    var isDraggingScrub by remember { mutableStateOf(false) }
    var dragFraction by remember { mutableFloatStateOf(0f) }
    var qualityMenuOpen by remember(song.songKey, availableQualities) { mutableStateOf(false) }
    var audioOutputMenuOpen by remember { mutableStateOf(false) }
    val toggleQuality: (() -> Unit)? = if (availableQualities.size < 2) null else ({
        actionDockExpanded = false
        audioOutputMenuOpen = false
        qualityMenuOpen = !qualityMenuOpen
    })

    // 系统左滑/返回键逐级回退：音质/输出浮层 -> 水状菜单 -> 评论/队列子页 -> 歌词返回封面 -> 关闭播放页
    BackHandler(enabled = true) {
        when {
            qualityMenuOpen -> qualityMenuOpen = false
            audioOutputMenuOpen -> audioOutputMenuOpen = false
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
        visibilityThreshold = 0.0005f,
        label = "lyricsStageMorph",
    )
    val playScaleState = animateFloatAsState(
        targetValue = if (isPlaying) 1f else 0.93f,
        animationSpec = spring(dampingRatio = 0.78f, stiffness = 320f),
        visibilityThreshold = 0.0005f,
        label = "coverPlayScale",
    )

    val dragOffsetY = remember { Animatable(0f) }
    val dismissThresholdPx = with(density) { 140.dp.toPx() }
    val dismissTargetPx = with(density) { (config.screenHeightDp.dp + 120.dp).toPx() }
    val swipeTrackThresholdPx = with(density) { 78.dp.toPx() }
    val edgeGuardPx = with(density) { 48.dp.toPx() }

    fun finishDragDismiss() {
        scope.launch {
            if (dragOffsetY.value >= dismissThresholdPx) {
                // 从松手位置顺势滑出屏幕底部后再触发卸载，彻底杜绝 snapTo(0f) 闪回顶部重播收起动画的闪烁 Bug
                dragOffsetY.animateTo(
                    targetValue = dismissTargetPx,
                    animationSpec = tween(durationMillis = 190, easing = CubicBezierEasing(0.32f, 0f, 0.85f, 0.55f)),
                )
                onDismiss()
            } else {
                dragOffsetY.animateTo(0f, spring(dampingRatio = 0.78f, stiffness = 420f))
            }
        }
    }

    val safeDuration = maxOf(durationMs, 1000L)
    val liveFraction = (positionMs.toFloat() / safeDuration.toFloat()).coerceIn(0f, 1f)
    val shownFraction = if (isDraggingScrub) dragFraction else liveFraction
    val displayedPos = (shownFraction * safeDuration).toLong()
    val remainMs = (durationMs - displayedPos).coerceAtLeast(0L)
    val commentBadge = MusicFormatters.formatCommentCountCompact(commentTotalCount)

    val grabberDismissModifier = Modifier.pointerInput(dismissThresholdPx) {
        detectVerticalDragGestures(
            onVerticalDrag = { change, dragAmount ->
                val next = (dragOffsetY.value + dragAmount).coerceAtLeast(0f)
                if (next > 0f || dragAmount > 0f) {
                    change.consume(); qualityMenuOpen = false; audioOutputMenuOpen = false
                    scope.launch { dragOffsetY.snapTo(next) }
                }
            },
            onDragEnd = { finishDragDismiss() },
            onDragCancel = { scope.launch { dragOffsetY.animateTo(0f, spring(dampingRatio = 0.78f, stiffness = 420f)) } },
        )
    }

    val artworkGestureModifier = Modifier.pointerInput(isLyricsMode, overlaySheet) {
        if (isLyricsMode || overlaySheet != null) return@pointerInput
        var totalDx = 0f; var totalDy = 0f; var allowHorizontalSkip = false; var lockedAxis = 0
        detectDragGestures(
            onDragStart = { startOffset ->
                totalDx = 0f; totalDy = 0f; lockedAxis = 0
                // 避让左右屏幕边缘 48dp 系统侧滑返回热区，防止返回手势与切歌误触
                allowHorizontalSkip = startOffset.x > edgeGuardPx && startOffset.x < (size.width - edgeGuardPx)
            },
            onDrag = { change, dragAmount ->
                totalDx += dragAmount.x; totalDy += dragAmount.y
                if (lockedAxis == 0 && (abs(totalDx) > 16f || abs(totalDy) > 16f)) {
                    lockedAxis = if (allowHorizontalSkip && abs(totalDx) > abs(totalDy) * 1.25f) 1 else 2
                }
                if (lockedAxis == 2) {
                    val next = (dragOffsetY.value + dragAmount.y).coerceAtLeast(0f)
                    if (next > 0f || dragAmount.y > 0f) {
                        change.consume(); qualityMenuOpen = false; audioOutputMenuOpen = false
                        scope.launch { dragOffsetY.snapTo(next) }
                    }
                } else if (lockedAxis == 1) {
                    change.consume()
                }
            },
            onDragEnd = {
                if (lockedAxis == 1) {
                    if (totalDx <= -swipeTrackThresholdPx) onNext() else if (totalDx >= swipeTrackThresholdPx) onPrev()
                } else if (lockedAxis == 2) {
                    finishDragDismiss()
                }
            },
            onDragCancel = { scope.launch { dragOffsetY.animateTo(0f, spring(dampingRatio = 0.78f, stiffness = 420f)) } },
        )
    }

    val animate = LocalMotion.current && overlaySheet == null
    CompositionLocalProvider(LocalMotion provides animate) {
    NowPlayingBackdropStage(
        driftEnabled = isPlaying && !isLyricsMode,
        artwork = artwork,
        fluidColors = fluidColors,
        modifier = Modifier
            .fillMaxSize()
            .graphicsLayer {
                val off = dragOffsetY.value
                val s = 1f - (off / 1800f).coerceIn(0f, 0.08f)
                translationY = off
                scaleX = s
                scaleY = s
                clip = off > 0.5f
                if (off > 0.5f) {
                    shape = IosSquircleShape((off / 12f).coerceIn(0f, 34f).dp)
                }
            }
            .background(Color(0xFF101118)),
    ) {
        if (isLandscape) {
            Box(modifier = Modifier.fillMaxSize().blur(if (overlaySheet == PlayerOverlaySheet.QUEUE) 14.dp else 0.dp)) {
                LandscapeNowPlayingStage(
                    song = song,
                    artwork = artwork,
                    queue = queue,
                    currentQueueIndex = currentQueueIndex,
                    isPlaying = isPlaying,
                    isLiked = isLiked,
                    isLyricsMode = isLyricsMode,
                    loopMode = loopMode,
                    shownFraction = shownFraction,
                    displayedPos = displayedPos,
                    remainMs = remainMs,
                    qualityLabel = qualityLabel,
                    qualityMenuOpen = qualityMenuOpen,
                    audioOutputLabel = audioOutputLabel,
                    audioOutputMenuOpen = audioOutputMenuOpen,
                    commentBadge = commentBadge,
                    commentsActive = overlaySheet == PlayerOverlaySheet.COMMENTS,
                    queueActive = overlaySheet == PlayerOverlaySheet.QUEUE,
                    lyrics = lyrics,
                    cursor = cursor,
                    lyricOffsetMs = lyricOffsetMs,
                    isDraggingScrub = isDraggingScrub,
                    overlayActive = overlaySheet != null,
                    onDismiss = onDismiss,
                    onSelectQueueIndex = onSelectQueueIndex,
                    onScrubStartOrMove = { f -> isDraggingScrub = true; dragFraction = f },
                    onScrubEnd = { f -> isDraggingScrub = false; onSeek((f * safeDuration).toLong()) },
                    onTogglePlay = onTogglePlay,
                    onToggleLike = onToggleLike,
                    onCycleLoopMode = onCycleLoopMode,
                    onPrev = onPrev,
                    onNext = onNext,
                    onToggleQualityMenu = toggleQuality,
                    onToggleAudioOutput = { qualityMenuOpen = false; audioOutputMenuOpen = !audioOutputMenuOpen },
                    onToggleLyrics = { qualityMenuOpen = false; audioOutputMenuOpen = false; overlaySheet = null; isLyricsMode = !isLyricsMode },
                    onToggleComments = { qualityMenuOpen = false; audioOutputMenuOpen = false; overlaySheet = if (overlaySheet == PlayerOverlaySheet.COMMENTS) null else PlayerOverlaySheet.COMMENTS },
                    onToggleQueue = { qualityMenuOpen = false; audioOutputMenuOpen = false; overlaySheet = if (overlaySheet == PlayerOverlaySheet.QUEUE) null else PlayerOverlaySheet.QUEUE },
                    onAdjustLyricOffset = onAdjustLyricOffset,
                    onSeek = onSeek,
                )
            }
        } else {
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
                    .clickable(interactionSource = remember { MutableInteractionSource() }, indication = null, onClick = onDismiss)
                    .padding(vertical = 8.dp),
                contentAlignment = Alignment.Center,
            ) {
                Box(modifier = Modifier.width(42.dp).height(5.dp).clip(IosSquircleShape(99.dp)).background(Color.White.copy(alpha = 0.38f)))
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

                val titleStartY = coverStartY + bigCoverSize + 20.dp
                val titleEndX = smallCoverSize + 12.dp
                val titleEndY = 6.dp

                val curTitleX = lerp(0.dp, titleEndX, p)
                val curTitleY = lerp(titleStartY, titleEndY, p)
                val curTitleWidth = (maxWidth - curTitleX).coerceAtLeast(120.dp)
                val curTitleSp = (22f + (16.5f - 22f) * p).sp
                val curArtistSp = (15f + (13.5f - 15f) * p).sp

                // 歌词主舞台（随形变进度平滑浮现并占据大头视野）
                if (p > 0.02f && overlaySheet == null && LocalForeground.current) {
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
                            positionMs = positionMs,
                            showTools = lyricsControlsVisible,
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
                            val ps = playScaleState.value
                            val s = ps + (1f - ps) * p
                            scaleX = s
                            scaleY = s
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
                        .clickable {
                            qualityMenuOpen = false
                            isLyricsMode = !isLyricsMode
                        },
                    contentAlignment = Alignment.Center,
                ) {
                    if (artwork != null) {
                        androidx.compose.runtime.key(song.songKey) { Crossfade(artwork, label = "coverResolution") { frame ->
                            Image(
                                bitmap = frame,
                                contentDescription = song.title,
                                contentScale = ContentScale.Crop,
                                modifier = Modifier.fillMaxSize(),
                            )
                        } }
                    } else {
                        CodaSfIcon(
                            glyph = CodaSfGlyph.MusicNote,
                            tint = Color.White.copy(alpha = 0.40f),
                            size = lerp(64.dp, 24.dp, p),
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
                        CodaSfIcon(
                            glyph = if (isLiked) CodaSfGlyph.HeartFill else CodaSfGlyph.HeartOutline,
                            contentDescription = "喜欢",
                            tint = if (isLiked) Color(0xFFFA2D48) else Color.White.copy(alpha = 0.90f),
                            size = 22.dp,
                        )
                    }
                }
            }

            NowPlayingAdaptiveBottomArea(
                showFullDeck = !isLyricsMode || lyricsControlsVisible,
                isLyricsMode = isLyricsMode,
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
                audioOutputMenuOpen = audioOutputMenuOpen,
                commentBadge = commentBadge,
                lyricsActive = isLyricsMode && overlaySheet == null,
                commentsActive = overlaySheet == PlayerOverlaySheet.COMMENTS,
                queueActive = overlaySheet == PlayerOverlaySheet.QUEUE,
                actionDockExpanded = actionDockExpanded,
                onScrubStartOrMove = { f -> isDraggingScrub = true; dragFraction = f },
                onScrubEnd = { f -> isDraggingScrub = false; onSeek((f * safeDuration).toLong()) },
                onToggleQualityMenu = toggleQuality,
                onToggleAudioOutput = { actionDockExpanded = false; qualityMenuOpen = false; audioOutputMenuOpen = !audioOutputMenuOpen },
                onCycleLoopMode = onCycleLoopMode,
                onPrev = onPrev,
                onTogglePlay = onTogglePlay,
                onNext = onNext,
                onCycleSleepTimer = onCycleSleepTimer,
                onToggleLyrics = {
                    qualityMenuOpen = false; audioOutputMenuOpen = false; actionDockExpanded = false; overlaySheet = null
                    isLyricsMode = !isLyricsMode
                },
                onToggleActionDock = {
                    qualityMenuOpen = false; audioOutputMenuOpen = false; actionDockExpanded = !actionDockExpanded
                },
                onToggleComments = {
                    qualityMenuOpen = false; audioOutputMenuOpen = false; actionDockExpanded = false
                    overlaySheet = if (overlaySheet == PlayerOverlaySheet.COMMENTS) null else PlayerOverlaySheet.COMMENTS
                },
                onToggleQueue = {
                    qualityMenuOpen = false; audioOutputMenuOpen = false; actionDockExpanded = false
                    overlaySheet = if (overlaySheet == PlayerOverlaySheet.QUEUE) null else PlayerOverlaySheet.QUEUE
                },
                onExitLyrics = { isLyricsMode = false },
                onExpandLyricsControls = { lyricsControlsVisible = true },
                onCollapseLyricsControls = {
                    qualityMenuOpen = false; audioOutputMenuOpen = false; actionDockExpanded = false
                    lyricsControlsVisible = false
                },
            )
        }
        }

        NowPlayingQueueOverlay(
            visible = overlaySheet == PlayerOverlaySheet.QUEUE,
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

        if (qualityMenuOpen || audioOutputMenuOpen) {
            Box(
                modifier = Modifier
                    .fillMaxSize()
                    .clickable(interactionSource = remember { MutableInteractionSource() }, indication = null) {
                        qualityMenuOpen = false; audioOutputMenuOpen = false
                    },
            )
        }

        QualityPickerDropdown(
            visible = qualityMenuOpen,
            preferredQuality = preferredQuality,
            qualities = availableQualities,
            sourceName = qualitySourceName,
            onSelectQuality = { tierId -> qualityMenuOpen = false; onSelectQuality(tierId) },
            modifier = Modifier.align(Alignment.BottomCenter).navigationBarsPadding().padding(bottom = if (isLandscape) 108.dp else 178.dp),
        )

        AudioOutputPickerDropdown(
            visible = audioOutputMenuOpen,
            onDismiss = { audioOutputMenuOpen = false },
            modifier = Modifier.align(Alignment.BottomCenter).navigationBarsPadding().padding(bottom = if (isLandscape) 108.dp else 78.dp),
        )
    }
    }
}
