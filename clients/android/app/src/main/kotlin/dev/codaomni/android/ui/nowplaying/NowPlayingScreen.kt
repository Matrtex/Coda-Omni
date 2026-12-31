// Android 原生 Apple Music / iOS 26 风格正在播放主舞台：居中圆角专辑封面卡片 + 多彩流光银盐背景，点击封面平滑收起至左上并展开左对齐歌词与右上角统一液态玻璃环形菜单。

package dev.codaomni.android.ui.nowplaying

import androidx.activity.compose.BackHandler
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.CubicBezierEasing
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectDragGestures
import androidx.compose.foundation.gestures.detectVerticalDragGestures
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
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
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.layer.drawLayer
import androidx.compose.ui.graphics.rememberGraphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.positionInRoot
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.unit.dp
import com.kyant.backdrop.backdrops.layerBackdrop
import com.kyant.backdrop.backdrops.rememberLayerBackdrop
import dev.codaomni.android.LocalPane
import dev.codaomni.android.playback.CommentState
import dev.codaomni.android.ui.components.FluidColors
import dev.codaomni.android.ui.components.IosSquircleShape
import dev.codaomni.android.ui.components.KeepPlayerAwake
import dev.codaomni.android.ui.components.LiquidGlassBackdropHost
import dev.codaomni.android.ui.components.LocalForeground
import dev.codaomni.android.ui.components.LocalKyantBackdrop
import dev.codaomni.android.ui.components.LocalLiquidGlassBackdrop
import dev.codaomni.android.ui.components.LocalMotion
import dev.codaomni.android.ui.components.LocalRenderEffects
import dev.codaomni.shared.LyricCursorModel
import dev.codaomni.shared.LyricLineModel
import dev.codaomni.shared.LyricParser
import dev.codaomni.shared.LyricStatus
import dev.codaomni.shared.MusicFormatters
import dev.codaomni.shared.QualityTierOption
import dev.codaomni.shared.SongModel
import kotlin.math.abs
import kotlinx.coroutines.launch

private enum class PlayerOverlaySheet { TOOLS, QUALITY, QUEUE, COMMENTS }

/** 封面态底栏淡出曲线：切入歌词前半段（p: 0 -> 0.38）先干净退隐，彻底消除与歌词页右下角三点按钮同框闪现错位。 */
internal fun computeCoverDeckAlpha(lyricsProgress: Float): Float =
    (1f - lyricsProgress.coerceIn(0f, 1f) / 0.38f).coerceIn(0f, 1f)

/** 歌词页右下角三点按钮准备阈值：等底栏完全退隐、封面收起至左上角且歌词画面稳定后（p >= 0.82）才允许浮现。 */
internal const val LYRICS_MENU_READY_PROGRESS = 0.82f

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
    onPostComment: (String) -> Unit,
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
    val accentPalette = remember(fluidColors) { deriveNowPlayingPalette(fluidColors) }

    KeepPlayerAwake(hostView)

    var isLyricsMode by remember { mutableStateOf(false) }
    var radialMenuOpen by remember(isLandscape) { mutableStateOf(false) }
    var overlaySheet by remember { mutableStateOf<PlayerOverlaySheet?>(null) }
    var toolsAnchoredTop by remember { mutableStateOf(false) }

    LaunchedEffect(isLyricsMode) {
        if (!isLyricsMode) radialMenuOpen = false
    }
    if (overlaySheet == PlayerOverlaySheet.COMMENTS) {
        DisposableEffect(onCommentsVisibilityChanged) {
            onCommentsVisibilityChanged(true)
            onDispose { onCommentsVisibilityChanged(false) }
        }
    }
    var preview by remember(song.songKey) { mutableStateOf<Float?>(null) }
    val qualityMenuOpen = overlaySheet == PlayerOverlaySheet.QUALITY

    BackHandler {
        when {
            overlaySheet != null -> overlaySheet = null
            radialMenuOpen -> radialMenuOpen = false
            isLyricsMode && !isLandscape -> isLyricsMode = false
            else -> onDismiss()
        }
    }

    // 居中圆角封面 <-> 左上小封面 + 沉浸纯歌词连贯弹簧形变进度（0f = 居中大封面舞台，1f = 封面收起至上方进入纯歌词态）
    val lyricsProgress by animateFloatAsState(
        targetValue = if (isLyricsMode) 1f else 0f,
        animationSpec = spring(dampingRatio = 0.84f, stiffness = 280f),
        visibilityThreshold = 0.0005f,
        label = "lyricsStageMorph",
    )

    // 分段编排：进歌词先让底栏淡出、封面收起、歌词铺开稳定后，右下角「...」最后轻柔浮现；退回封面时先淡出该按钮再恢复底栏
    val lyricsMenuReady = isLyricsMode && overlaySheet == null && lyricsProgress >= LYRICS_MENU_READY_PROGRESS
    val lyricsMenuEntryProgress by animateFloatAsState(
        targetValue = if (lyricsMenuReady) 1f else 0f,
        animationSpec = if (lyricsMenuReady) {
            tween(durationMillis = 220, delayMillis = 45, easing = CubicBezierEasing(0.22f, 1f, 0.36f, 1f))
        } else {
            tween(durationMillis = 110, easing = CubicBezierEasing(0.4f, 0f, 1f, 1f))
        },
        visibilityThreshold = 0.002f,
        label = "lyricsMenuEntry",
    )

    // Apple Music 经典播放/暂停封面呼吸缩放（播放 1.0x，暂停轻收 0.91x）
    val playScaleState = animateFloatAsState(
        targetValue = if (isPlaying) 1f else 0.91f,
        animationSpec = spring(dampingRatio = 0.78f, stiffness = 260f),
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
    val commentBadge = comments.total?.let(MusicFormatters::formatCommentCountCompact).orEmpty()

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
                onMore = {
                    toolsAnchoredTop = false
                    overlaySheet = PlayerOverlaySheet.TOOLS
                },
                accentPalette = accentPalette,
                onOpenQuality = if (isLandscape || compact) null else ({
                    overlaySheet = if (overlaySheet == PlayerOverlaySheet.QUALITY) null else PlayerOverlaySheet.QUALITY
                }),
                qualityMenuOpen = qualityMenuOpen,
                onOpenQueue = if (isLandscape || compact) null else ({ overlaySheet = PlayerOverlaySheet.QUEUE }),
                onOpenComments = if (isLandscape || compact) null else ({ overlaySheet = PlayerOverlaySheet.COMMENTS }),
                commentBadge = commentBadge,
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

    val artworkGestureModifier = Modifier.pointerInput(isLandscape, isLyricsMode, overlaySheet) {
        if ((!isLandscape && isLyricsMode) || overlaySheet != null) return@pointerInput
        var totalDx = 0f; var totalDy = 0f; var allowHorizontalSkip = false; var lockedAxis = 0
        detectDragGestures(
            onDragStart = { startOffset ->
                totalDx = 0f; totalDy = 0f; lockedAxis = 0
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
    val viewport = remember(song.songKey, lyrics) { LyricViewport() }
    val hasAnyTranslation = remember(lyrics) { lyrics.any { !it.translation.isNullOrBlank() } }
    val stageLayer = if (effects) rememberGraphicsLayer() else null
    val stageBackdropHost = remember(stageLayer) { stageLayer?.let(::LiquidGlassBackdropHost) }
    LaunchedEffect(
        stageBackdropHost,
        artwork,
        fluidColors,
        song.songKey,
        isLyricsMode,
        overlaySheet,
        radialMenuOpen,
        activeCursor.lineIndex,
        isPlaying,
    ) {
        stageBackdropHost?.notifyChanged()
    }

    // 关键修复：绝不在 overlaySheet 打开时把 LocalMotion 置为 false，防止全局 iosLiquidGlass 丢失实时取景退化为死黑圆导致组件整体变暗变色。
    CompositionLocalProvider(
        LocalLyricViewport provides viewport,
        LocalRenderEffects provides effects,
    ) {
        Box(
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
            val stageMotion = LocalMotion.current
            val stageKyantBackdrop = rememberLayerBackdrop()
            val stageCaptureModifier = if (stageLayer != null && stageBackdropHost != null) {
                Modifier
                    .fillMaxSize()
                    .onGloballyPositioned { coords ->
                        stageBackdropHost.originInRoot = coords.positionInRoot()
                        stageBackdropHost.sizePx = coords.size
                    }
                    .drawWithContent {
                        stageLayer.record { this@drawWithContent.drawContent() }
                        drawLayer(stageLayer)
                    }
            } else {
                Modifier.fillMaxSize()
            }

            // 1. 主舞台（多彩大模糊银盐背景 + 居中封面/歌词/播控）：整层录制供浮层与歌词球实时折射真实背景与正文
            Box(
                modifier = stageCaptureModifier.then(
                    if (stageMotion) Modifier.layerBackdrop(stageKyantBackdrop) else Modifier,
                ),
            ) {
                NowPlayingBackdropStage(
                    driftEnabled = isPlaying && overlaySheet != PlayerOverlaySheet.COMMENTS,
                    artwork = artwork,
                    fluidColors = fluidColors,
                    modifier = Modifier.fillMaxSize(),
                ) {
                    if (isLandscape) {
                        LandscapeSplitLyricsStage(
                            song, artwork, isLiked, accentPalette, artworkGestureModifier,
                            onDismiss, onToggleLike, onQueue = { overlaySheet = PlayerOverlaySheet.QUEUE },
                            queueOpen = overlaySheet == PlayerOverlaySheet.QUEUE,
                            deck = deck,
                        ) {
                            if (LocalForeground.current) {
                                NowPlayingLyricsPanel(
                                    lyrics, lyricStatus, activeCursor, isPlaying && preview == null,
                                    lyricOffsetMs, displayedPos, onAdjustLyricOffset, onSeek,
                                )
                            }
                        }
                    } else {
                        PortraitNowPlayingStage(
                            song, artwork, compact, isLyricsMode, lyricsProgress.coerceIn(0f, 1f),
                            overlaySheet == null, { playScaleState.value }, isLiked, accentPalette,
                            grabberDismissModifier, artworkGestureModifier, lyrics, activeCursor,
                            lyricStatus, isPlaying && preview == null, lyricOffsetMs, displayedPos,
                            onAdjustLyricOffset, onSeek, onDismiss, onToggleLike,
                            onLyrics = { isLyricsMode = it },
                            onMore = { toolsAnchoredTop = true; overlaySheet = PlayerOverlaySheet.TOOLS },
                            deck = deck,
                        )
                    }
                }
            }

            // 2. 浮层与菜单层：全部接入 stageKyantBackdrop 与 stageBackdropHost，严格复用 Kyant0 液态玻璃材质实时折射真实封面与歌词
            CompositionLocalProvider(
                LocalLiquidGlassBackdrop provides stageBackdropHost,
                LocalKyantBackdrop provides stageKyantBackdrop.takeIf { stageMotion },
            ) {
                if (!isLandscape && overlaySheet == null && (lyricsMenuReady || lyricsMenuEntryProgress > 0.01f)) {
                    LyricsRadialGooeyMenu(
                        menuOpen = radialMenuOpen,
                        onMenuOpenChange = { radialMenuOpen = it },
                        palette = accentPalette,
                        isPlaying = isPlaying,
                        hasTranslation = hasAnyTranslation,
                        showTranslation = viewport.translation.value,
                        lyricOffsetMs = lyricOffsetMs,
                        entryProgress = lyricsMenuEntryProgress,
                        onTogglePlay = onTogglePlay,
                        onNext = onNext,
                        onToggleTranslation = { viewport.translation.value = !viewport.translation.value },
                        onAdjustLyricOffset = onAdjustLyricOffset,
                    )
                }

                PlaybackToolsOverlay(
                    visible = overlaySheet == PlayerOverlaySheet.TOOLS,
                    anchorTop = toolsAnchoredTop,
                    mode = loopModeLabel,
                    minutes = sleepMinutesLeft,
                    qualityLabel = qualityLabel,
                    lyrics = isLyricsMode,
                    badge = commentBadge,
                    queueSize = queue.size,
                    onMode = onCycleLoopMode,
                    onTimer = onCycleSleepTimer,
                    onQuality = { overlaySheet = PlayerOverlaySheet.QUALITY },
                    onLyrics = {
                        overlaySheet = null
                        if (!isLandscape) isLyricsMode = !isLyricsMode
                    },
                    onComments = { overlaySheet = PlayerOverlaySheet.COMMENTS },
                    onQueue = { overlaySheet = PlayerOverlaySheet.QUEUE },
                    onClose = { overlaySheet = null },
                )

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
                    onPostComment = onPostComment,
                    onClose = { overlaySheet = null },
                )

                if (qualityMenuOpen) {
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
                    currentQualityLabel = qualityLabel,
                    showCurrentFallback = true,
                    anchorFromStart = !isLandscape && !compact,
                    onSelectQuality = { tierId -> overlaySheet = null; onSelectQuality(tierId) },
                    onUnavailableQuality = onUnavailableQuality,
                    modifier = Modifier
                        .align(if (isLandscape || compact) Alignment.BottomCenter else Alignment.BottomStart)
                        .safeDrawingPadding()
                        .padding(
                            start = if (isLandscape || compact) 0.dp else 24.dp,
                            bottom = if (pane.short) 8.dp else if (isLandscape) 40.dp else 78.dp,
                        ),
                )
            }
        }
    }
}
