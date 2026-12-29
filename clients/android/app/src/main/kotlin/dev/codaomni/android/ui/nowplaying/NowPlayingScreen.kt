// Android 原生 iOS 27 音乐大屏主舞台：图 1 同款全出血融底封面与封面点缀色 + 银盐颗粒，歌词态纯享歌词隐藏全部菜单并配备角落黏性三级环形菜单。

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
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.width
import androidx.compose.material3.Text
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
import androidx.compose.ui.draw.blur
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.codaomni.android.LocalPane
import dev.codaomni.android.playback.CommentState
import dev.codaomni.android.ui.components.CodaSfGlyph
import dev.codaomni.android.ui.components.FluidColors
import dev.codaomni.android.ui.components.IOS27_ACCENT_RED
import dev.codaomni.android.ui.components.IosSquircleShape
import dev.codaomni.android.ui.components.KeepPlayerAwake
import dev.codaomni.android.ui.components.LocalForeground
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
    val accentPalette = remember(fluidColors) { deriveNowPlayingPalette(fluidColors) }

    KeepPlayerAwake(hostView)

    var isLyricsMode by remember { mutableStateOf(false) }
    var radialMenuOpen by remember { mutableStateOf(false) }
    var overlaySheet by remember { mutableStateOf<PlayerOverlaySheet?>(null) }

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
    LaunchedEffect(song.songKey, availableQualities) {
        if (overlaySheet == PlayerOverlaySheet.QUALITY && availableQualities.size < 2) overlaySheet = null
    }
    val qualityMenuOpen = overlaySheet == PlayerOverlaySheet.QUALITY
    val audioOutputMenuOpen = overlaySheet == PlayerOverlaySheet.OUTPUT

    BackHandler {
        when {
            overlaySheet != null -> overlaySheet = null
            radialMenuOpen -> radialMenuOpen = false
            isLyricsMode -> isLyricsMode = false
            else -> onDismiss()
        }
    }

    // 封面大屏 <-> 纯享歌词态连贯弹簧形变进度（0f = 图 1 全出血封面舞台，1f = 隐藏全部菜单的纯歌词舞台）
    val lyricsProgress by animateFloatAsState(
        targetValue = if (isLyricsMode) 1f else 0f,
        animationSpec = spring(dampingRatio = 0.84f, stiffness = 280f),
        visibilityThreshold = 0.0005f,
        label = "lyricsStageMorph",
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
                onMore = { overlaySheet = PlayerOverlaySheet.TOOLS },
                accentPalette = accentPalette,
                onOpenLyrics = if (isLandscape || compact) null else ({ isLyricsMode = true }),
                onOpenOutput = if (isLandscape || compact) null else ({ overlaySheet = PlayerOverlaySheet.OUTPUT }),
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

    val artworkGestureModifier = Modifier.pointerInput(isLyricsMode, overlaySheet) {
        if (isLyricsMode || overlaySheet != null) return@pointerInput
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
    val animate = LocalMotion.current && overlaySheet == null
    val viewport = remember(song.songKey, lyrics) { LyricViewport() }
    val hasAnyTranslation = remember(lyrics) { lyrics.any { !it.translation.isNullOrBlank() } }

    CompositionLocalProvider(
        LocalMotion provides animate,
        LocalLyricViewport provides viewport,
        LocalRenderEffects provides effects,
    ) {
        NowPlayingBackdropStage(
            driftEnabled = isPlaying,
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
            val blurActive = effects && overlaySheet == PlayerOverlaySheet.QUEUE
            val coverUiAlpha = (1f - lyricsProgress * 2.1f).coerceIn(0f, 1f)
            val lyricsUiAlpha = ((lyricsProgress - 0.16f) / 0.84f).coerceIn(0f, 1f)

            Box(modifier = Modifier.fillMaxSize().blur(if (blurActive) 14.dp else 0.dp)) {
                if (isLandscape && !isLyricsMode) {
                    LandscapeNowPlayingStage(
                        song = song,
                        artwork = artwork,
                        queue = queue,
                        currentQueueIndex = currentQueueIndex,
                        isPlaying = isPlaying && preview == null,
                        isLiked = isLiked,
                        isLyricsMode = false,
                        lyricStatus = lyricStatus,
                        positionMs = displayedPos,
                        deck = deck,
                        lyrics = lyrics,
                        cursor = activeCursor,
                        lyricOffsetMs = lyricOffsetMs,
                        onDismiss = onDismiss,
                        onSelectQueueIndex = onSelectQueueIndex,
                        onToggleLike = onToggleLike,
                        onToggleLyrics = { isLyricsMode = true },
                        onAdjustLyricOffset = onAdjustLyricOffset,
                        onSeek = onSeek,
                    )
                } else {
                    // 1. 图 1 全出血融底封面层（随进入歌词态丝滑溶退，露出多彩流体光幕 + 银盐颗粒）
                    if (!isLandscape && coverUiAlpha > 0.01f) {
                        FullBleedCoverBackdrop(
                            songKey = song.songKey,
                            artwork = artwork,
                            palette = accentPalette,
                            coverVisibility = coverUiAlpha,
                        )
                    }

                    // 2. 封面态前景：顶部轻抓手 + 上半点击切歌词触区 + 封面主色点缀标题行 + 无胶囊播控台
                    if (coverUiAlpha > 0.02f) {
                        Column(
                            modifier = Modifier
                                .fillMaxSize()
                                .graphicsLayer {
                                    alpha = coverUiAlpha
                                    translationY = with(density) { (-lyricsProgress * 22.dp.toPx()) }
                                }
                                .safeDrawingPadding()
                                .padding(horizontal = if (compact) 10.dp else 24.dp)
                                .padding(top = if (compact) 0.dp else 4.dp, bottom = if (compact) 4.dp else 14.dp),
                        ) {
                            Box(
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .semantics { contentDescription = "收起播放大屏" }
                                    .then(grabberDismissModifier)
                                    .clickable(interactionSource = remember { MutableInteractionSource() }, indication = null, onClick = onDismiss)
                                    .padding(vertical = 8.dp),
                                contentAlignment = Alignment.Center,
                            ) {
                                Box(
                                    modifier = Modifier
                                        .width(42.dp)
                                        .height(4.5.dp)
                                        .clip(IosSquircleShape(99.dp))
                                        .background(Color.White.copy(alpha = 0.42f)),
                                )
                            }

                            // 上半全出血封面交互区：轻点平滑进入纯歌词态，左右滑切歌，下滑收起
                            Box(
                                modifier = Modifier
                                    .weight(1f)
                                    .fillMaxWidth()
                                    .then(artworkGestureModifier)
                                    .clickable(
                                        interactionSource = remember { MutableInteractionSource() },
                                        indication = null,
                                        enabled = !isLyricsMode,
                                    ) {
                                        isLyricsMode = true
                                    },
                            )

                            // 图 1 标题与主色点缀歌手名 + 右侧液态玻璃模糊变色双圆钮（喜欢 + 更多）
                            Row(
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .padding(bottom = if (compact) 4.dp else 12.dp),
                                verticalAlignment = Alignment.CenterVertically,
                                horizontalArrangement = Arrangement.spacedBy(10.dp),
                            ) {
                                Column(modifier = Modifier.weight(1f)) {
                                    Text(
                                        text = song.title,
                                        color = Color.White,
                                        fontSize = if (compact) 17.sp else 21.sp,
                                        fontWeight = FontWeight.Bold,
                                        maxLines = 1,
                                        overflow = TextOverflow.Ellipsis,
                                    )
                                    dev.codaomni.android.SongLinks(
                                        song,
                                        accentPalette.subtitleAccent,
                                        if (compact) 13.sp else 15.sp,
                                    )
                                }
                                NowPlayingGlassIconOrb(
                                    glyph = if (isLiked) CodaSfGlyph.HeartFill else CodaSfGlyph.StarOutline,
                                    contentDescription = "喜欢",
                                    palette = accentPalette,
                                    active = isLiked,
                                    tintOverride = if (isLiked) IOS27_ACCENT_RED else accentPalette.iconTint,
                                    size = 34.dp,
                                    iconSize = 16.dp,
                                    onClick = onToggleLike,
                                )
                                NowPlayingGlassIconOrb(
                                    glyph = CodaSfGlyph.More,
                                    contentDescription = "更多选项",
                                    palette = accentPalette,
                                    size = 34.dp,
                                    iconSize = 16.dp,
                                    onClick = { overlaySheet = PlayerOverlaySheet.TOOLS },
                                )
                            }

                            deck()
                        }
                    }

                    // 3. 歌词纯享态：隐藏全部底部/顶部菜单，只显示全屏歌词 + 右上角唯一三点黏性三级环形菜单
                    if (lyricsUiAlpha > 0.02f && overlaySheet == null && LocalForeground.current) {
                        Box(
                            modifier = Modifier
                                .fillMaxSize()
                                .safeDrawingPadding()
                                .padding(horizontal = if (compact) 10.dp else 18.dp)
                                .graphicsLayer {
                                    alpha = lyricsUiAlpha
                                    translationY = with(density) { (1f - lyricsProgress) * 36.dp.toPx() }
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
                                showInlineTools = false,
                            )
                        }
                    }
                }
            }

            // 歌词纯享态右上角唯一三点按钮与黏性三级环形菜单（置于最顶层以便圆球无遮挡分裂）
            if (isLyricsMode && overlaySheet == null) {
                val centerAligned = viewport.alignment.value ?: true
                LyricsRadialGooeyMenu(
                    menuOpen = radialMenuOpen,
                    onMenuOpenChange = { radialMenuOpen = it },
                    palette = accentPalette,
                    isPlaying = isPlaying,
                    isLiked = isLiked,
                    loopModeLabel = loopModeLabel,
                    sleepMinutesLeft = sleepMinutesLeft,
                    qualityLabel = qualityLabel,
                    canSwitchQuality = availableQualities.size >= 2,
                    hasTranslation = hasAnyTranslation,
                    showTranslation = viewport.translation.value,
                    centerAligned = centerAligned,
                    lyricOffsetMs = lyricOffsetMs,
                    onBackToCover = { isLyricsMode = false },
                    onPrev = onPrev,
                    onTogglePlay = onTogglePlay,
                    onNext = onNext,
                    onCycleLoopMode = onCycleLoopMode,
                    onCycleSleepTimer = onCycleSleepTimer,
                    onToggleTranslation = { viewport.translation.value = !viewport.translation.value },
                    onToggleAlign = { viewport.alignment.value = !centerAligned },
                    onAdjustLyricOffset = onAdjustLyricOffset,
                    onToggleLike = onToggleLike,
                    onOpenComments = { overlaySheet = PlayerOverlaySheet.COMMENTS },
                    onOpenQueue = { overlaySheet = PlayerOverlaySheet.QUEUE },
                    onOpenQuality = { overlaySheet = PlayerOverlaySheet.QUALITY },
                    onOpenOutput = { overlaySheet = PlayerOverlaySheet.OUTPUT },
                )
            }

            if (overlaySheet == PlayerOverlaySheet.TOOLS) {
                PlaybackTools(
                    mode = loopModeLabel,
                    minutes = sleepMinutesLeft,
                    output = audioOutputLabel,
                    lyrics = isLyricsMode,
                    badge = commentBadge,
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
