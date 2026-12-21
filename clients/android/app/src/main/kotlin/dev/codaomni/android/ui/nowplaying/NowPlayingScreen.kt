// Android 原生影院级正在播放主舞台：下拉拖拽手势收起、流体氛围光、晶透水滴进度、弹性音质下拉与真实评论数角标。

package dev.codaomni.android.ui.nowplaying

import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.spring
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectVerticalDragGestures
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.FormatListBulleted
import androidx.compose.material.icons.automirrored.rounded.QueueMusic
import androidx.compose.material.icons.rounded.ChatBubbleOutline
import androidx.compose.material.icons.rounded.Favorite
import androidx.compose.material.icons.rounded.FavoriteBorder
import androidx.compose.material.icons.rounded.Headphones
import androidx.compose.material.icons.rounded.Lyrics
import androidx.compose.material.icons.rounded.MusicNote
import androidx.compose.material.icons.rounded.Pause
import androidx.compose.material.icons.rounded.PlayArrow
import androidx.compose.material.icons.rounded.Repeat
import androidx.compose.material.icons.rounded.RepeatOne
import androidx.compose.material.icons.rounded.Shuffle
import androidx.compose.material.icons.rounded.SkipNext
import androidx.compose.material.icons.rounded.SkipPrevious
import androidx.compose.material.icons.rounded.Timer
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.positionInRoot
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.codaomni.android.ui.components.FluidColors
import dev.codaomni.android.ui.components.IosSquircleShape
import dev.codaomni.shared.CommentItemModel
import dev.codaomni.shared.LoopMode
import dev.codaomni.shared.LyricCursorModel
import dev.codaomni.shared.LyricLineModel
import dev.codaomni.shared.MusicFormatters
import dev.codaomni.shared.SongModel
import kotlinx.coroutines.launch
import kotlin.math.roundToInt

private enum class PlayerSubPanel { ARTWORK, LYRICS, QUEUE, COMMENTS }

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
    onRemoveQueueIndex: (Int) -> Unit,
    onPrev: () -> Unit,
    onNext: () -> Unit,
    onSeek: (Long) -> Unit,
) {
    val scope = rememberCoroutineScope()
    val density = LocalDensity.current
    var activePanel by remember { mutableStateOf(PlayerSubPanel.ARTWORK) }
    var isDraggingScrub by remember { mutableStateOf(false) }
    var dragFraction by remember { mutableFloatStateOf(0f) }
    var qualityMenuOpen by remember { mutableStateOf(false) }
    var rootTopY by remember { mutableFloatStateOf(0f) }
    var pillBottomOffsetPx by remember { mutableIntStateOf(0) }

    val dragOffsetY = remember { Animatable(0f) }
    val dismissThresholdPx = with(density) { 140.dp.toPx() }

    val safeDuration = maxOf(durationMs, 1000L)
    val liveFraction = (positionMs.toFloat() / safeDuration.toFloat()).coerceIn(0f, 1f)
    val shownFraction = if (isDraggingScrub) dragFraction else liveFraction
    val displayedPos = (shownFraction * safeDuration).toLong()
    val remainMs = (durationMs - displayedPos).coerceAtLeast(0L)
    val commentBadge = MusicFormatters.formatCommentCountCompact(commentTotalCount)

    val offsetPx = dragOffsetY.value
    val stageScale = 1f - (offsetPx / 1800f).coerceIn(0f, 0.08f)
    val stageCornerDp = (offsetPx / 12f).coerceIn(0f, 34f).dp

    val verticalDismissModifier = Modifier.pointerInput(dismissThresholdPx) {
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
                        dragOffsetY.animateTo(
                            targetValue = 0f,
                            animationSpec = spring(dampingRatio = 0.78f, stiffness = 420f),
                        )
                    }
                }
            },
            onDragCancel = {
                scope.launch {
                    dragOffsetY.animateTo(
                        targetValue = 0f,
                        animationSpec = spring(dampingRatio = 0.78f, stiffness = 420f),
                    )
                }
            },
        )
    }

    Box(
        modifier = Modifier
            .fillMaxSize()
            .onGloballyPositioned { coords -> rootTopY = coords.positionInRoot().y }
            .graphicsLayer {
                translationY = offsetPx
                scaleX = stageScale
                scaleY = stageScale
            }
            .clip(IosSquircleShape(stageCornerDp))
            .background(Color(0xFF0B0B0D)),
    ) {
        NowPlayingBackdrop(artwork = artwork, fluidColors = fluidColors)

        Column(
            modifier = Modifier
                .fillMaxSize()
                .padding(horizontal = 24.dp, vertical = 14.dp),
        ) {
            Box(
                modifier = Modifier
                    .fillMaxWidth()
                    .then(verticalDismissModifier)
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
                        .background(Color.White.copy(alpha = 0.36f)),
                )
            }

            if (activePanel == PlayerSubPanel.ARTWORK) {
                Column(
                    modifier = Modifier
                        .weight(1f)
                        .fillMaxWidth()
                        .then(verticalDismissModifier),
                ) {
                    Spacer(modifier = Modifier.weight(0.5f))

                    val coverShape = IosSquircleShape(22.dp)
                    Box(
                        modifier = Modifier
                            .fillMaxWidth()
                            .padding(horizontal = 6.dp)
                            .aspectRatio(1f)
                            .clip(coverShape)
                            .background(Color(0xFF17181E))
                            .border(0.85.dp, Color.White.copy(alpha = 0.14f), coverShape)
                            .clickable {
                                qualityMenuOpen = false
                                activePanel = PlayerSubPanel.LYRICS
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
                                tint = Color.White.copy(alpha = 0.34f),
                                modifier = Modifier.size(68.dp),
                            )
                        }
                    }

                    Spacer(modifier = Modifier.weight(0.6f))

                    Row(modifier = Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                        Column(modifier = Modifier.weight(1f)) {
                            Text(
                                text = song.title,
                                color = Color.White,
                                fontSize = 22.sp,
                                fontWeight = FontWeight.Bold,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                            )
                            Text(
                                text = song.artistText,
                                color = Color.White.copy(alpha = 0.68f),
                                fontSize = 15.sp,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                            )
                        }
                        IconButton(onClick = onToggleLike) {
                            Icon(
                                imageVector = if (isLiked) Icons.Rounded.Favorite else Icons.Rounded.FavoriteBorder,
                                contentDescription = "喜欢",
                                tint = if (isLiked) Color(0xFFFA2D48) else Color.White.copy(alpha = 0.86f),
                            )
                        }
                    }

                    Spacer(modifier = Modifier.height(12.dp))

                    FluidThinScrubber(
                        fraction = shownFraction,
                        onScrubStartOrMove = { f ->
                            isDraggingScrub = true
                            dragFraction = f
                        },
                        onScrubEnd = { f ->
                            isDraggingScrub = false
                            onSeek((f * safeDuration).toLong())
                        },
                    )

                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .padding(top = 4.dp),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.SpaceBetween,
                    ) {
                        Text(
                            text = MusicFormatters.formatDuration(displayedPos),
                            color = Color.White.copy(alpha = 0.62f),
                            fontSize = 11.5.sp,
                        )
                        QualityPillTrigger(
                            qualityLabel = qualityLabel,
                            expanded = qualityMenuOpen,
                            onClick = { qualityMenuOpen = !qualityMenuOpen },
                            modifier = Modifier.onGloballyPositioned { coords ->
                                val bottomY = coords.positionInRoot().y + coords.size.height
                                pillBottomOffsetPx = (bottomY - rootTopY).roundToInt().coerceAtLeast(0)
                            },
                        )
                        Text(
                            text = "-${MusicFormatters.formatDuration(remainMs)}",
                            color = Color.White.copy(alpha = 0.62f),
                            fontSize = 11.5.sp,
                        )
                    }

                    Spacer(modifier = Modifier.height(22.dp))

                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .padding(horizontal = 4.dp),
                        horizontalArrangement = Arrangement.SpaceBetween,
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        IconButton(onClick = onCycleLoopMode) {
                            val icon = when (loopMode) {
                                LoopMode.SHUFFLE -> Icons.Rounded.Shuffle
                                LoopMode.REPEAT_ONE -> Icons.Rounded.RepeatOne
                                LoopMode.SEQUENCE -> Icons.AutoMirrored.Rounded.FormatListBulleted
                                LoopMode.REPEAT_ALL -> Icons.Rounded.Repeat
                            }
                            Icon(
                                imageVector = icon,
                                contentDescription = "切换播放模式",
                                tint = Color.White.copy(alpha = if (loopMode == LoopMode.SEQUENCE) 0.62f else 0.90f),
                                modifier = Modifier.size(22.dp),
                            )
                        }
                        IconButton(onClick = onPrev) {
                            Icon(
                                imageVector = Icons.Rounded.SkipPrevious,
                                contentDescription = "上一首",
                                tint = Color.White,
                                modifier = Modifier.size(38.dp),
                            )
                        }
                        IconButton(onClick = onTogglePlay, modifier = Modifier.size(64.dp)) {
                            Icon(
                                imageVector = if (isPlaying) Icons.Rounded.Pause else Icons.Rounded.PlayArrow,
                                contentDescription = "播放暂停",
                                tint = Color.White,
                                modifier = Modifier
                                    .size(48.dp)
                                    .offset(x = if (isPlaying) 0.dp else 2.dp),
                            )
                        }
                        IconButton(onClick = onNext) {
                            Icon(
                                imageVector = Icons.Rounded.SkipNext,
                                contentDescription = "下一首",
                                tint = Color.White,
                                modifier = Modifier.size(38.dp),
                            )
                        }
                        IconButton(onClick = onCycleSleepTimer) {
                            if (sleepMinutesLeft > 0) {
                                Text(
                                    text = "${sleepMinutesLeft}m",
                                    color = Color.White,
                                    fontSize = 12.sp,
                                    fontWeight = FontWeight.SemiBold,
                                )
                            } else {
                                Icon(
                                    imageVector = Icons.Rounded.Timer,
                                    contentDescription = "睡眠定时",
                                    tint = Color.White.copy(alpha = 0.78f),
                                    modifier = Modifier.size(22.dp),
                                )
                            }
                        }
                    }

                    Spacer(modifier = Modifier.weight(0.5f))
                }
            } else {
                CompactNowPlayingHeader(
                    song = song,
                    artwork = artwork,
                    isLiked = isLiked,
                    onReturnToArtwork = { activePanel = PlayerSubPanel.ARTWORK },
                    onToggleLike = onToggleLike,
                    modifier = verticalDismissModifier,
                )

                when (activePanel) {
                    PlayerSubPanel.QUEUE -> NowPlayingQueuePanel(
                        queue = queue,
                        currentQueueIndex = currentQueueIndex,
                        isPlaying = isPlaying,
                        onSelectQueueIndex = onSelectQueueIndex,
                        onRemoveQueueIndex = onRemoveQueueIndex,
                    )
                    PlayerSubPanel.COMMENTS -> NowPlayingCommentsPanel(
                        comments = comments,
                        commentTotalCount = commentTotalCount,
                        commentSort = commentSort,
                        loading = commentsLoading,
                        onSwitchSort = onSwitchCommentSort,
                        onSubmitNote = onSubmitCommentNote,
                    )
                    else -> NowPlayingLyricsPanel(
                        lyrics = lyrics,
                        cursor = cursor,
                        isPlaying = isPlaying,
                        lyricOffsetMs = lyricOffsetMs,
                        onAdjustLyricOffset = onAdjustLyricOffset,
                        onSeek = onSeek,
                    )
                }

                Spacer(modifier = Modifier.height(6.dp))
            }

            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(top = 6.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.SpaceBetween,
            ) {
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(6.dp),
                ) {
                    Icon(
                        imageVector = Icons.Rounded.Headphones,
                        contentDescription = null,
                        tint = Color.White.copy(alpha = 0.72f),
                        modifier = Modifier.size(16.dp),
                    )
                    Text("Android Media3", color = Color.White.copy(alpha = 0.72f), fontSize = 12.sp)
                }
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    PanelIconButton(
                        icon = Icons.Rounded.ChatBubbleOutline,
                        active = activePanel == PlayerSubPanel.COMMENTS,
                        badge = commentBadge,
                        onClick = {
                            qualityMenuOpen = false
                            activePanel = if (activePanel == PlayerSubPanel.COMMENTS) PlayerSubPanel.ARTWORK else PlayerSubPanel.COMMENTS
                        },
                    )
                    PanelIconButton(
                        icon = Icons.AutoMirrored.Rounded.QueueMusic,
                        active = activePanel == PlayerSubPanel.QUEUE,
                        onClick = {
                            qualityMenuOpen = false
                            activePanel = if (activePanel == PlayerSubPanel.QUEUE) PlayerSubPanel.ARTWORK else PlayerSubPanel.QUEUE
                        },
                    )
                    PanelIconButton(
                        icon = Icons.Rounded.Lyrics,
                        active = activePanel == PlayerSubPanel.LYRICS,
                        onClick = {
                            qualityMenuOpen = false
                            activePanel = if (activePanel == PlayerSubPanel.LYRICS) PlayerSubPanel.ARTWORK else PlayerSubPanel.LYRICS
                        },
                    )
                }
            }
        }

        if (qualityMenuOpen && activePanel == PlayerSubPanel.ARTWORK) {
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
            visible = qualityMenuOpen && activePanel == PlayerSubPanel.ARTWORK,
            preferredQuality = preferredQuality,
            onSelectQuality = { tierId ->
                qualityMenuOpen = false
                onSelectQuality(tierId)
            },
            modifier = Modifier
                .align(Alignment.TopCenter)
                .offset { IntOffset(0, pillBottomOffsetPx + with(density) { 8.dp.roundToPx() }) },
        )
    }
}
