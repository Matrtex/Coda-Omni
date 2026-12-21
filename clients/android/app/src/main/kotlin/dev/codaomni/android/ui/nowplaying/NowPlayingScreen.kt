// Android 原生影院级正在播放主舞台：流体氛围光、极简抓手、大封面播控、细轨胶囊进度与三态底栏切换。

package dev.codaomni.android.ui.nowplaying

import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectHorizontalDragGestures
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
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
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.codaomni.android.ui.components.FluidColors
import dev.codaomni.shared.CommentItemModel
import dev.codaomni.shared.LoopMode
import dev.codaomni.shared.LyricCursorModel
import dev.codaomni.shared.LyricLineModel
import dev.codaomni.shared.MusicFormatters
import dev.codaomni.shared.SongModel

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
    qualityLabel: String,
    lyrics: List<LyricLineModel>,
    cursor: LyricCursorModel,
    lyricOffsetMs: Long,
    queue: List<SongModel>,
    currentQueueIndex: Int,
    comments: List<CommentItemModel>,
    sleepMinutesLeft: Int,
    onDismiss: () -> Unit,
    onTogglePlay: () -> Unit,
    onToggleLike: () -> Unit,
    onCycleLoopMode: () -> Unit,
    onCycleSleepTimer: () -> Unit,
    onAdjustLyricOffset: (Long) -> Unit,
    onSelectQueueIndex: (Int) -> Unit,
    onPrev: () -> Unit,
    onNext: () -> Unit,
    onSeek: (Long) -> Unit,
) {
    var activePanel by remember { mutableStateOf(PlayerSubPanel.ARTWORK) }
    var isDragging by remember { mutableStateOf(false) }
    var dragFraction by remember { mutableFloatStateOf(0f) }

    val safeDuration = maxOf(durationMs, 1000L)
    val liveFraction = (positionMs.toFloat() / safeDuration.toFloat()).coerceIn(0f, 1f)
    val shownFraction = if (isDragging) dragFraction else liveFraction
    val displayedPos = (shownFraction * safeDuration).toLong()
    val remainMs = (durationMs - displayedPos).coerceAtLeast(0L)
    val shortQuality = qualityLabel.substringBefore(" · ")

    Box(modifier = Modifier.fillMaxSize().background(Color(0xFF111216))) {
        if (artwork != null) {
            Box(
                modifier = Modifier
                    .fillMaxSize()
                    .background(
                        Brush.radialGradient(
                            colors = listOf(fluidColors.primary.copy(alpha = 0.48f), Color.Transparent),
                            center = Offset(220f, 320f),
                            radius = 1100f,
                        ),
                    ),
            )
            Box(
                modifier = Modifier
                    .fillMaxSize()
                    .background(
                        Brush.radialGradient(
                            colors = listOf(fluidColors.secondary.copy(alpha = 0.42f), Color.Transparent),
                            center = Offset(900f, 1500f),
                            radius = 1150f,
                        ),
                    ),
            )
            Box(
                modifier = Modifier
                    .fillMaxSize()
                    .background(
                        Brush.verticalGradient(
                            colors = listOf(Color.Black.copy(alpha = 0.2f), Color.Black.copy(alpha = 0.56f)),
                        ),
                    ),
            )
        }

        Column(
            modifier = Modifier
                .fillMaxSize()
                .padding(horizontal = 24.dp, vertical = 14.dp),
        ) {
            Box(
                modifier = Modifier
                    .fillMaxWidth()
                    .clickable(onClick = onDismiss)
                    .padding(vertical = 8.dp),
                contentAlignment = Alignment.Center,
            ) {
                Box(
                    modifier = Modifier
                        .width(42.dp)
                        .height(5.dp)
                        .clip(RoundedCornerShape(99.dp))
                        .background(Color.White.copy(alpha = 0.36f)),
                )
            }

            if (activePanel == PlayerSubPanel.ARTWORK) {
                Spacer(modifier = Modifier.weight(0.5f))

                Box(
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(horizontal = 6.dp)
                        .aspectRatio(1f)
                        .clip(RoundedCornerShape(20.dp))
                        .background(Color(0xFF1D1E24))
                        .border(1.dp, Color.White.copy(alpha = 0.12f), RoundedCornerShape(20.dp))
                        .clickable { activePanel = PlayerSubPanel.LYRICS },
                    contentAlignment = Alignment.Center,
                ) {
                    if (artwork != null) {
                        Image(bitmap = artwork, contentDescription = song.title, contentScale = ContentScale.Crop, modifier = Modifier.fillMaxSize())
                    } else {
                        Icon(Icons.Rounded.MusicNote, contentDescription = null, tint = Color.White.copy(alpha = 0.34f), modifier = Modifier.size(68.dp))
                    }
                }

                Spacer(modifier = Modifier.weight(0.6f))

                Row(modifier = Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                    Column(modifier = Modifier.weight(1f)) {
                        Text(song.title, color = Color.White, fontSize = 22.sp, fontWeight = FontWeight.Bold, maxLines = 1, overflow = TextOverflow.Ellipsis)
                        Text(song.artistText, color = Color.White.copy(alpha = 0.68f), fontSize = 15.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    }
                    IconButton(onClick = onToggleLike) {
                        Icon(
                            imageVector = if (isLiked) Icons.Rounded.Favorite else Icons.Rounded.FavoriteBorder,
                            contentDescription = "喜欢",
                            tint = if (isLiked) Color(0xFFFA2D48) else Color.White.copy(alpha = 0.86f),
                        )
                    }
                }

                Spacer(modifier = Modifier.height(14.dp))

                FluidThinScrubber(
                    fraction = shownFraction,
                    onScrubStartOrMove = { f ->
                        isDragging = true
                        dragFraction = f
                    },
                    onScrubEnd = { f ->
                        isDragging = false
                        onSeek((f * safeDuration).toLong())
                    },
                )

                Row(
                    modifier = Modifier.fillMaxWidth().padding(top = 4.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.SpaceBetween,
                ) {
                    Text(MusicFormatters.formatDuration(displayedPos), color = Color.White.copy(alpha = 0.62f), fontSize = 11.5.sp)
                    Text(
                        text = shortQuality,
                        color = Color.White.copy(alpha = 0.82f),
                        fontSize = 10.5.sp,
                        fontWeight = FontWeight.Medium,
                        modifier = Modifier
                            .clip(RoundedCornerShape(99.dp))
                            .background(Color.White.copy(alpha = 0.06f))
                            .border(0.7.dp, Color.White.copy(alpha = 0.22f), RoundedCornerShape(99.dp))
                            .padding(horizontal = 10.dp, vertical = 2.dp),
                    )
                    Text("-${MusicFormatters.formatDuration(remainMs)}", color = Color.White.copy(alpha = 0.62f), fontSize = 11.5.sp)
                }

                Spacer(modifier = Modifier.height(22.dp))

                Row(
                    modifier = Modifier.fillMaxWidth().padding(horizontal = 4.dp),
                    horizontalArrangement = Arrangement.SpaceBetween,
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    IconButton(onClick = onCycleLoopMode) {
                        val icon = when (loopMode) {
                            LoopMode.SHUFFLE -> Icons.Rounded.Shuffle
                            LoopMode.REPEAT_ONE -> Icons.Rounded.RepeatOne
                            else -> Icons.Rounded.Repeat
                        }
                        Icon(icon, contentDescription = "循环模式", tint = Color.White.copy(alpha = 0.78f), modifier = Modifier.size(22.dp))
                    }
                    IconButton(onClick = onPrev) {
                        Icon(Icons.Rounded.SkipPrevious, contentDescription = "上一首", tint = Color.White, modifier = Modifier.size(38.dp))
                    }
                    IconButton(onClick = onTogglePlay, modifier = Modifier.size(64.dp)) {
                        Icon(
                            imageVector = if (isPlaying) Icons.Rounded.Pause else Icons.Rounded.PlayArrow,
                            contentDescription = "播放暂停",
                            tint = Color.White,
                            modifier = Modifier.size(48.dp).offset(x = if (isPlaying) 0.dp else 2.dp),
                        )
                    }
                    IconButton(onClick = onNext) {
                        Icon(Icons.Rounded.SkipNext, contentDescription = "下一首", tint = Color.White, modifier = Modifier.size(38.dp))
                    }
                    IconButton(onClick = onCycleSleepTimer) {
                        if (sleepMinutesLeft > 0) {
                            Text("${sleepMinutesLeft}m", color = Color.White, fontSize = 12.sp, fontWeight = FontWeight.SemiBold)
                        } else {
                            Icon(Icons.Rounded.Timer, contentDescription = "睡眠定时", tint = Color.White.copy(alpha = 0.78f), modifier = Modifier.size(22.dp))
                        }
                    }
                }

                Spacer(modifier = Modifier.weight(0.5f))
            } else {
                CompactNowPlayingHeader(
                    song = song,
                    artwork = artwork,
                    isLiked = isLiked,
                    onReturnToArtwork = { activePanel = PlayerSubPanel.ARTWORK },
                    onToggleLike = onToggleLike,
                )

                when (activePanel) {
                    PlayerSubPanel.QUEUE -> NowPlayingQueuePanel(queue, currentQueueIndex, onSelectQueueIndex)
                    PlayerSubPanel.COMMENTS -> NowPlayingCommentsPanel(comments)
                    else -> NowPlayingLyricsPanel(lyrics, cursor, lyricOffsetMs, onAdjustLyricOffset, onSeek)
                }

                Spacer(modifier = Modifier.height(6.dp))
            }

            Row(
                modifier = Modifier.fillMaxWidth().padding(top = 6.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.SpaceBetween,
            ) {
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    Icon(Icons.Rounded.Headphones, contentDescription = null, tint = Color.White.copy(alpha = 0.72f), modifier = Modifier.size(16.dp))
                    Text("Android Media3", color = Color.White.copy(alpha = 0.72f), fontSize = 12.sp)
                }
                Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    PanelIconButton(
                        icon = Icons.Rounded.ChatBubbleOutline,
                        active = activePanel == PlayerSubPanel.COMMENTS,
                        onClick = { activePanel = if (activePanel == PlayerSubPanel.COMMENTS) PlayerSubPanel.ARTWORK else PlayerSubPanel.COMMENTS },
                    )
                    PanelIconButton(
                        icon = Icons.AutoMirrored.Rounded.QueueMusic,
                        active = activePanel == PlayerSubPanel.QUEUE,
                        onClick = { activePanel = if (activePanel == PlayerSubPanel.QUEUE) PlayerSubPanel.ARTWORK else PlayerSubPanel.QUEUE },
                    )
                    PanelIconButton(
                        icon = Icons.Rounded.Lyrics,
                        active = activePanel == PlayerSubPanel.LYRICS,
                        onClick = { activePanel = if (activePanel == PlayerSubPanel.LYRICS) PlayerSubPanel.ARTWORK else PlayerSubPanel.LYRICS },
                    )
                }
            }
        }
    }
}

@Composable
private fun PanelIconButton(icon: ImageVector, active: Boolean, onClick: () -> Unit) {
    Box(
        modifier = Modifier
            .size(36.dp)
            .clip(RoundedCornerShape(10.dp))
            .background(if (active) Color.White.copy(alpha = 0.24f) else Color.Transparent)
            .clickable(onClick = onClick),
        contentAlignment = Alignment.Center,
    ) {
        Icon(icon, contentDescription = null, tint = if (active) Color.White else Color.White.copy(alpha = 0.68f), modifier = Modifier.size(19.dp))
    }
}

@Composable
private fun FluidThinScrubber(
    fraction: Float,
    onScrubStartOrMove: (Float) -> Unit,
    onScrubEnd: (Float) -> Unit,
) {
    var widthPx by remember { mutableFloatStateOf(1f) }
    var currentFrac by remember { mutableFloatStateOf(fraction) }

    Box(
        modifier = Modifier
            .fillMaxWidth()
            .height(24.dp)
            .onSizeChanged { widthPx = it.width.toFloat().coerceAtLeast(1f) }
            .pointerInput(Unit) {
                detectTapGestures { offset ->
                    val f = (offset.x / widthPx).coerceIn(0f, 1f)
                    onScrubEnd(f)
                }
            }
            .pointerInput(Unit) {
                detectHorizontalDragGestures(
                    onHorizontalDrag = { change, _ ->
                        change.consume()
                        currentFrac = (change.position.x / widthPx).coerceIn(0f, 1f)
                        onScrubStartOrMove(currentFrac)
                    },
                    onDragEnd = { onScrubEnd(currentFrac) },
                )
            },
        contentAlignment = Alignment.CenterStart,
    ) {
        Box(
            modifier = Modifier
                .fillMaxWidth()
                .height(4.5.dp)
                .clip(RoundedCornerShape(99.dp))
                .background(Color.White.copy(alpha = 0.24f)),
        ) {
            Box(
                modifier = Modifier
                    .fillMaxWidth(fraction.coerceIn(0.02f, 1f))
                    .fillMaxHeight()
                    .clip(RoundedCornerShape(99.dp))
                    .background(Color.White.copy(alpha = 0.92f)),
            )
        }
    }
}
