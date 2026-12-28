// Android 原生 Apple Music 风格正在播放主舞台：保留防误触顶部收起抓手条、封面与歌词弹簧平滑形变、全屏独立评论页与高质感队列浮层。

package dev.codaomni.android.ui.nowplaying

import dev.codaomni.android.ui.components.LocalRenderEffects
import dev.codaomni.android.LocalPane
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.contentDescription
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
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.material3.IconButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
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
import dev.codaomni.android.playback.CommentState
import dev.codaomni.android.ui.components.CodaSfGlyph
import dev.codaomni.android.ui.components.CodaSfIcon
import dev.codaomni.android.ui.components.FluidColors
import dev.codaomni.android.ui.components.IosSquircleShape
import dev.codaomni.shared.LyricCursorModel
import dev.codaomni.shared.LyricLineModel
import dev.codaomni.shared.LyricParser
import dev.codaomni.shared.LyricStatus
import dev.codaomni.shared.MusicFormatters
import dev.codaomni.shared.QualityTierOption
import dev.codaomni.shared.SongModel
import kotlin.math.abs
import kotlinx.coroutines.launch

private enum class PlayerOverlaySheet { TOOLS, QUALITY, OUTPUT, QUEUE, COMMENTS }

@Composable
fun NowPlayingScreen(
    song: SongModel,
    artwork: ImageBitmap?,
    fluidColors: FluidColors,
    isPlaying: Boolean,
    isLiked: Boolean,
    lyricStatus: LyricStatus,
    positionMs: Long,
    durationMs: Long,
    preferredQuality: String,
    qualityLabel: String,
    availableQualities: List<QualityTierOption> = emptyList(),
    qualitySourceName: String = "",
    lyrics: List<LyricLineModel>,
    cursor: LyricCursorModel,
    lyricOffsetMs: Long,
    queue: List<SongModel>,
    currentQueueIndex: Int,
    loopModeLabel: String,
    comments: CommentState,
    onMoreComments: () -> Unit,
    sleepMinutesLeft: Int,
    onDismiss: () -> Unit,
    onTogglePlay: () -> Unit,
    onToggleLike: () -> Unit,
    onCycleLoopMode: () -> Unit,
    onCycleSleepTimer: () -> Unit,
    onSelectQuality: (String) -> Unit,
    onUnavailableQuality: (QualityTierOption) -> Unit = {},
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
    val pane = LocalPane.current
    val isLandscape = pane.landscapePlayer
    val compact = pane.height < (300 + 80 * density.fontScale).dp || pane.width < 320.dp
    val audioOutputLabel = rememberLiveAudioOutputLabel(song.songKey)

    KeepPlayerAwake(hostView)

    var isLyricsMode by remember { mutableStateOf(false) }
    var overlaySheet by remember { mutableStateOf<PlayerOverlaySheet?>(null) }
    if (overlaySheet == PlayerOverlaySheet.COMMENTS) {
        DisposableEffect(onCommentsVisibilityChanged) {
            onCommentsVisibilityChanged(true)
            onDispose { onCommentsVisibilityChanged(false) }
        }
    }
    var preview by remember(song.songKey) { mutableStateOf<Float?>(null) }
    LaunchedEffect(song.songKey, availableQualities) {
        if (overlaySheet == PlayerOverlaySheet.QUALITY && availableQualities.size < 2) overlaySheet = null
    }
    val qualityMenuOpen = overlaySheet == PlayerOverlaySheet.QUALITY
    val audioOutputMenuOpen = overlaySheet == PlayerOverlaySheet.OUTPUT
    BackHandler {
        when {
            overlaySheet != null -> overlaySheet = null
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
    val shownFraction = preview ?: liveFraction
    val displayedPos = preview?.let { (it * safeDuration).toLong() } ?: positionMs
    val activeCursor = if (preview != null) {
        LyricParser.findCursor(lyrics, displayedPos, lyricOffsetMs)
    } else cursor
    val deck: @Composable () -> Unit = {
        key(song.songKey) {
            NowPlayingDeck(
                fraction = shownFraction,
                elapsed = displayedPos,
                remaining = (durationMs - displayedPos).coerceAtLeast(0L),
                quality = qualityLabel,
                playing = isPlaying,
                compact = isLandscape || compact,
                onQuality = if (availableQualities.size < 2) null else ({ overlaySheet = PlayerOverlaySheet.QUALITY }),
                onPreview = { preview = it },
                onCommit = { preview = null; onSeek((it * safeDuration).toLong()) },
                onCancel = { preview = null },
                onPrev = onPrev,
                onPlay = onTogglePlay,
                onNext = onNext,
                onMore = { overlaySheet = PlayerOverlaySheet.TOOLS },
            )
        }
    }

    val grabberDismissModifier = Modifier.pointerInput(dismissThresholdPx) {
        detectVerticalDragGestures(
            onVerticalDrag = { change, dragAmount ->
                val next = (dragOffsetY.value + dragAmount).coerceAtLeast(0f)
                if (next > 0f || dragAmount > 0f) {
                    change.consume()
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
                        change.consume()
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

    val effects = LocalMotion.current && android.os.Build.VERSION.SDK_INT >= 31
    val animate = LocalMotion.current && overlaySheet == null
    val viewport = remember(song.songKey, lyrics) { LyricViewport() }
    CompositionLocalProvider(LocalMotion provides animate, LocalLyricViewport provides viewport, LocalRenderEffects provides effects) {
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
            Box(modifier = Modifier.fillMaxSize().blur(if (effects && overlaySheet == PlayerOverlaySheet.QUEUE) 14.dp else 0.dp)) {
                LandscapeNowPlayingStage(
                    song = song,
                    artwork = artwork,
                    queue = queue,
                    currentQueueIndex = currentQueueIndex,
                    isPlaying = isPlaying && preview == null,
                    isLiked = isLiked,
                    isLyricsMode = isLyricsMode,
                    lyricStatus = lyricStatus,
                    positionMs = displayedPos,
                    deck = deck,
                    lyrics = lyrics,
                    cursor = activeCursor,
                    lyricOffsetMs = lyricOffsetMs,
                    onDismiss = onDismiss,
                    onSelectQueueIndex = onSelectQueueIndex,
                    onToggleLike = onToggleLike,
                    onToggleLyrics = { isLyricsMode = !isLyricsMode },
                    onAdjustLyricOffset = onAdjustLyricOffset,
                    onSeek = onSeek,
                )
            }
        } else {
        Column(
            modifier = Modifier
                .fillMaxSize()
                .blur(if (effects && overlaySheet == PlayerOverlaySheet.QUEUE) 14.dp else 0.dp)
                .safeDrawingPadding()
                .padding(horizontal = if (compact) 6.dp else 24.dp)
                .padding(top = if (compact) 0.dp else 6.dp, bottom = if (compact) 0.dp else 14.dp),
        ) {
            // 顶部收起抓手条：支持轻点或按住下拉收起播放大屏，避免与系统侧滑返回/左滑切歌误触
            Box(
                modifier = Modifier
                    .fillMaxWidth()
                    .semantics { contentDescription = "收起播放大屏" }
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
                val titleSpace = (70 * density.fontScale + 24).dp
                val inline = maxHeight < titleSpace + 84.dp
                val bigCoverSize = if (inline) 54.dp else minOf(maxWidth - 10.dp, maxHeight - titleSpace).coerceIn(48.dp, 338.dp)
                val smallCoverSize = 54.dp

                val coverStartX = if (inline) 0.dp else (maxWidth - bigCoverSize) * 0.5f
                val coverStartY = if (inline) 2.dp else ((maxHeight - bigCoverSize - titleSpace) * 0.52f).coerceAtLeast(8.dp)
                val coverEndX = 0.dp
                val coverEndY = 2.dp

                val curCoverSize = lerp(bigCoverSize, smallCoverSize, p)
                val curCoverX = lerp(coverStartX, coverEndX, p)
                val curCoverY = lerp(coverStartY, coverEndY, p)
                val curCoverCorner = lerp(22.dp, 11.dp, p)

                val titleStartY = if (inline) 6.dp else coverStartY + bigCoverSize + 20.dp
                val titleEndX = smallCoverSize + 12.dp
                val titleEndY = 6.dp

                val curTitleX = if (inline) titleEndX else lerp(0.dp, titleEndX, p)
                val curTitleY = lerp(titleStartY, titleEndY, p)
                val curTitleWidth = (maxWidth - curTitleX).coerceAtLeast(0.dp)
                val curTitleSp = if (inline) 16.sp else (22f + (16.5f - 22f) * p).sp
                val curArtistSp = if (inline) 13.sp else (15f + (13.5f - 15f) * p).sp

                // 歌词主舞台（随形变进度平滑浮现并占据大头视野）
                if (p > 0.02f && overlaySheet == null && LocalForeground.current) {
                    val lyricsAlpha = ((p - 0.14f) / 0.86f).coerceIn(0f, 1f)
                    val lyricsSlidePx = with(density) { (1f - p) * 44.dp.toPx() }
                    Box(
                        modifier = Modifier
                            .fillMaxSize()
                            .padding(top = maxOf(smallCoverSize + 10.dp, (42 * density.fontScale + 10).dp))
                            .graphicsLayer {
                                alpha = lyricsAlpha
                                translationY = lyricsSlidePx
                            },
                    ) {
                        NowPlayingLyricsPanel(
                            lyrics = lyrics,
                            cursor = activeCursor,
                            status = lyricStatus,
                            isPlaying = isPlaying && preview == null,
                            lyricOffsetMs = lyricOffsetMs,
                            positionMs = displayedPos,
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
                        dev.codaomni.android.SongLinks(song, Color.White.copy(alpha = 0.72f), curArtistSp)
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

            deck()
        }
        }

        if (overlaySheet == PlayerOverlaySheet.TOOLS) {
            PlaybackTools(
                mode = loopModeLabel,
                minutes = sleepMinutesLeft,
                output = audioOutputLabel,
                lyrics = isLyricsMode,
                badge = comments.total?.let(MusicFormatters::formatCommentCountCompact).orEmpty(),
                queueSize = queue.size,
                onMode = onCycleLoopMode,
                onTimer = onCycleSleepTimer,
                onOutput = { overlaySheet = PlayerOverlaySheet.OUTPUT },
                onLyrics = { overlaySheet = null; isLyricsMode = !isLyricsMode },
                onComments = { overlaySheet = PlayerOverlaySheet.COMMENTS },
                onQueue = { overlaySheet = PlayerOverlaySheet.QUEUE },
                onClose = { overlaySheet = null },
            )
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
            songKey = song.songKey,
            onMore = onMoreComments,
            onSwitchSort = onSwitchCommentSort,
            onSubmitNote = onSubmitCommentNote,
            onClose = { overlaySheet = null },
        )

        if (qualityMenuOpen || audioOutputMenuOpen) {
            Box(
                modifier = Modifier
                    .fillMaxSize()
                    .clickable(interactionSource = remember { MutableInteractionSource() }, indication = null) {
                        overlaySheet = null
                    },
            )
        }

        QualityPickerDropdown(
            visible = qualityMenuOpen,
            preferredQuality = preferredQuality,
            qualities = availableQualities,
            sourceName = qualitySourceName,
            onSelectQuality = { tierId -> overlaySheet = null; onSelectQuality(tierId) },
            onUnavailableQuality = onUnavailableQuality,
            modifier = Modifier.align(Alignment.BottomCenter).safeDrawingPadding().padding(bottom = if (pane.short) 8.dp else if (isLandscape) 40.dp else 100.dp),
        )

        AudioOutputPickerDropdown(
            visible = audioOutputMenuOpen,
            onDismiss = { overlaySheet = null },
            modifier = Modifier.align(Alignment.BottomCenter).safeDrawingPadding().padding(bottom = if (pane.short) 8.dp else if (isLandscape) 40.dp else 100.dp),
        )
    }
    }
}
