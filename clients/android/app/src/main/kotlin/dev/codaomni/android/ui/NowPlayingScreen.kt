// Android 原生全屏正在播放视图：封面动态四色流光、逐字卡拉OK渐亮歌词、评论与队列视图、睡眠定时与进度拖动。

package dev.codaomni.android.ui

import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.QueueMusic
import androidx.compose.material.icons.rounded.ChatBubbleOutline
import androidx.compose.material.icons.rounded.Favorite
import androidx.compose.material.icons.rounded.FavoriteBorder
import androidx.compose.material.icons.rounded.KeyboardArrowDown
import androidx.compose.material.icons.rounded.MusicNote
import androidx.compose.material.icons.rounded.Pause
import androidx.compose.material.icons.rounded.PlayArrow
import androidx.compose.material.icons.rounded.SkipNext
import androidx.compose.material.icons.rounded.SkipPrevious
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.Slider
import androidx.compose.material3.SliderDefaults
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
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.codaomni.shared.CommentItemModel
import dev.codaomni.shared.LoopMode
import dev.codaomni.shared.LyricCursorModel
import dev.codaomni.shared.LyricLineModel
import dev.codaomni.shared.MusicFormatters
import dev.codaomni.shared.SongModel

private enum class PlayerSubPanel { LYRICS, QUEUE, COMMENTS }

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
    var activePanel by remember { mutableStateOf(PlayerSubPanel.LYRICS) }
    var isDragging by remember { mutableStateOf(false) }
    var dragPositionMs by remember { mutableFloatStateOf(0f) }

    val fluidBrush = Brush.verticalGradient(
        colors = listOf(fluidColors.primary, fluidColors.secondary, Color(0xFF0C0D12)),
    )
    val modeLabel = when (loopMode) {
        LoopMode.REPEAT_ALL -> "循环"
        LoopMode.SHUFFLE -> "随机"
        LoopMode.REPEAT_ONE -> "单曲"
        LoopMode.SEQUENCE -> "顺序"
    }

    Column(
        modifier = Modifier
            .fillMaxSize()
            .background(fluidBrush)
            .padding(horizontal = 24.dp, vertical = 16.dp),
    ) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.SpaceBetween,
        ) {
            IconButton(onClick = onDismiss) {
                Icon(Icons.Rounded.KeyboardArrowDown, contentDescription = "收起", tint = Color.White)
            }
            Text(
                text = qualityLabel,
                color = Color.White.copy(alpha = 0.88f),
                fontSize = 12.sp,
                modifier = Modifier
                    .clip(RoundedCornerShape(99.dp))
                    .background(Color.White.copy(alpha = 0.14f))
                    .padding(horizontal = 12.dp, vertical = 5.dp),
            )
            Row {
                IconButton(onClick = { activePanel = if (activePanel == PlayerSubPanel.COMMENTS) PlayerSubPanel.LYRICS else PlayerSubPanel.COMMENTS }) {
                    Icon(Icons.Rounded.ChatBubbleOutline, contentDescription = "评论", tint = if (activePanel == PlayerSubPanel.COMMENTS) fluidColors.accent else Color.White)
                }
                IconButton(onClick = { activePanel = if (activePanel == PlayerSubPanel.QUEUE) PlayerSubPanel.LYRICS else PlayerSubPanel.QUEUE }) {
                    Icon(Icons.AutoMirrored.Rounded.QueueMusic, contentDescription = "队列", tint = if (activePanel == PlayerSubPanel.QUEUE) fluidColors.accent else Color.White)
                }
            }
        }

        Row(
            modifier = Modifier
                .fillMaxWidth()
                .padding(vertical = 8.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Box(
                modifier = Modifier
                    .size(56.dp)
                    .clip(RoundedCornerShape(12.dp))
                    .background(Color.White.copy(alpha = 0.14f)),
                contentAlignment = Alignment.Center,
            ) {
                if (artwork != null) {
                    Image(bitmap = artwork, contentDescription = song.title, contentScale = ContentScale.Crop, modifier = Modifier.fillMaxSize())
                } else {
                    Icon(Icons.Rounded.MusicNote, contentDescription = null, tint = Color.White.copy(alpha = 0.7f))
                }
            }
            Spacer(modifier = Modifier.width(12.dp))
            Column(modifier = Modifier.weight(1f)) {
                Text(song.title, color = Color.White, fontSize = 20.sp, fontWeight = FontWeight.Bold, maxLines = 1, overflow = TextOverflow.Ellipsis)
                Text(song.artistText, color = Color.White.copy(alpha = 0.74f), fontSize = 13.5.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
            IconButton(onClick = onToggleLike) {
                Icon(
                    imageVector = if (isLiked) Icons.Rounded.Favorite else Icons.Rounded.FavoriteBorder,
                    contentDescription = "喜欢",
                    tint = if (isLiked) fluidColors.accent else Color.White,
                )
            }
        }

        when (activePanel) {
            PlayerSubPanel.QUEUE -> {
                LazyColumn(modifier = Modifier.weight(1f).fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    itemsIndexed(queue) { idx, item ->
                        Row(
                            modifier = Modifier
                                .fillMaxWidth()
                                .clip(RoundedCornerShape(12.dp))
                                .background(Color.White.copy(alpha = if (idx == currentQueueIndex) 0.18f else 0.06f))
                                .clickable { onSelectQueueIndex(idx) }
                                .padding(horizontal = 14.dp, vertical = 10.dp),
                            horizontalArrangement = Arrangement.SpaceBetween,
                        ) {
                            Text(item.title, color = if (idx == currentQueueIndex) fluidColors.accent else Color.White, fontWeight = FontWeight.Medium, maxLines = 1, modifier = Modifier.weight(1f))
                            Text(item.artistText, color = Color.White.copy(alpha = 0.6f), fontSize = 12.sp, maxLines = 1)
                        }
                    }
                }
            }

            PlayerSubPanel.COMMENTS -> {
                LazyColumn(modifier = Modifier.weight(1f).fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                    if (comments.isEmpty()) {
                        item {
                            Text("当前曲目暂无评论，或所选插件未提供评论能力。", color = Color.White.copy(alpha = 0.6f), modifier = Modifier.padding(top = 36.dp))
                        }
                    } else {
                        itemsIndexed(comments) { _, c ->
                            Column(
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .clip(RoundedCornerShape(12.dp))
                                    .background(Color.White.copy(alpha = 0.08f))
                                    .padding(12.dp),
                            ) {
                                Row(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
                                    Text(c.nickname, color = Color.White.copy(alpha = 0.85f), fontSize = 12.sp, fontWeight = FontWeight.SemiBold)
                                    Text("♥ ${c.likedCount}", color = Color.White.copy(alpha = 0.55f), fontSize = 11.sp)
                                }
                                Spacer(modifier = Modifier.height(4.dp))
                                Text(c.content, color = Color.White, fontSize = 13.5.sp)
                            }
                        }
                    }
                }
            }

            PlayerSubPanel.LYRICS -> {
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.SpaceBetween,
                ) {
                    Text("歌词偏移 %.1fs".format(lyricOffsetMs / 1000.0), color = Color.White.copy(alpha = 0.68f), fontSize = 12.sp)
                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        Text("-0.5s", color = Color.White, fontSize = 12.sp, modifier = Modifier.clip(RoundedCornerShape(99.dp)).background(Color.White.copy(alpha = 0.14f)).clickable { onAdjustLyricOffset(-500L) }.padding(horizontal = 10.dp, vertical = 4.dp))
                        Text("+0.5s", color = Color.White, fontSize = 12.sp, modifier = Modifier.clip(RoundedCornerShape(99.dp)).background(Color.White.copy(alpha = 0.14f)).clickable { onAdjustLyricOffset(500L) }.padding(horizontal = 10.dp, vertical = 4.dp))
                    }
                }
                Spacer(modifier = Modifier.height(8.dp))
                LazyColumn(modifier = Modifier.weight(1f).fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                    if (lyrics.isEmpty()) {
                        item { Text("暂无同步歌词", color = Color.White.copy(alpha = 0.55f), fontSize = 17.sp, modifier = Modifier.padding(top = 48.dp)) }
                    } else {
                        itemsIndexed(lyrics) { idx, line ->
                            val active = idx == cursor.lineIndex
                            val align = if (line.isSecondaryAgent) TextAlign.End else TextAlign.Start
                            Column(
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .clip(RoundedCornerShape(12.dp))
                                    .clickable { onSeek(line.startMs) }
                                    .padding(vertical = 4.dp),
                            ) {
                                if (active && line.words.isNotEmpty()) {
                                    val annotated = buildAnnotatedString {
                                        line.words.forEachIndexed { wIdx, w ->
                                            val lit = wIdx <= cursor.wordIndex
                                            withStyle(SpanStyle(color = if (lit) Color.White else Color.White.copy(alpha = 0.44f))) {
                                                append(w.text)
                                            }
                                        }
                                    }
                                    Text(text = annotated, fontSize = 22.sp, fontWeight = FontWeight.Bold, textAlign = align, modifier = Modifier.fillMaxWidth())
                                } else {
                                    Text(
                                        text = line.text,
                                        color = if (active) Color.White else Color.White.copy(alpha = 0.38f),
                                        fontSize = if (active) 22.sp else 18.sp,
                                        fontWeight = if (active) FontWeight.Bold else FontWeight.Medium,
                                        textAlign = align,
                                        modifier = Modifier.fillMaxWidth(),
                                    )
                                }
                                if (!line.romanization.isNullOrBlank()) {
                                    Text(line.romanization!!, color = if (active) Color.White.copy(alpha = 0.68f) else Color.White.copy(alpha = 0.22f), fontSize = 12.sp, textAlign = align, modifier = Modifier.fillMaxWidth())
                                }
                                if (!line.translation.isNullOrBlank()) {
                                    Text(line.translation!!, color = if (active) Color.White.copy(alpha = 0.82f) else Color.White.copy(alpha = 0.28f), fontSize = 14.sp, textAlign = align, modifier = Modifier.fillMaxWidth())
                                }
                            }
                        }
                    }
                }
            }
        }

        Spacer(modifier = Modifier.height(10.dp))
        val displayedPos = if (isDragging) dragPositionMs.toLong() else positionMs
        Slider(
            value = displayedPos.coerceIn(0L, maxOf(durationMs, 1L)).toFloat(),
            onValueChange = {
                isDragging = true
                dragPositionMs = it
            },
            onValueChangeFinished = {
                isDragging = false
                onSeek(dragPositionMs.toLong())
            },
            valueRange = 0f..maxOf(durationMs, 1L).toFloat(),
            colors = SliderDefaults.colors(
                thumbColor = Color.White,
                activeTrackColor = fluidColors.accent,
                inactiveTrackColor = Color.White.copy(alpha = 0.24f),
            ),
        )
        Row(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
            Text(MusicFormatters.formatDuration(displayedPos), color = Color.White.copy(alpha = 0.7f), fontSize = 12.sp)
            Text(MusicFormatters.formatDuration(durationMs), color = Color.White.copy(alpha = 0.7f), fontSize = 12.sp)
        }

        Spacer(modifier = Modifier.height(10.dp))
        Row(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween, verticalAlignment = Alignment.CenterVertically) {
            Text(modeLabel, color = Color.White.copy(alpha = 0.85f), fontSize = 12.sp, modifier = Modifier.clip(RoundedCornerShape(99.dp)).background(Color.White.copy(alpha = 0.14f)).clickable(onClick = onCycleLoopMode).padding(horizontal = 10.dp, vertical = 6.dp))
            IconButton(onClick = onPrev) { Icon(Icons.Rounded.SkipPrevious, contentDescription = "上一首", tint = Color.White, modifier = Modifier.size(34.dp)) }
            Box(
                modifier = Modifier.size(62.dp).clip(CircleShape).background(fluidColors.accent).clickable(onClick = onTogglePlay),
                contentAlignment = Alignment.Center,
            ) {
                Icon(if (isPlaying) Icons.Rounded.Pause else Icons.Rounded.PlayArrow, contentDescription = "播放暂停", tint = Color.White, modifier = Modifier.size(34.dp))
            }
            IconButton(onClick = onNext) { Icon(Icons.Rounded.SkipNext, contentDescription = "下一首", tint = Color.White, modifier = Modifier.size(34.dp)) }
            Text(if (sleepMinutesLeft > 0) "${sleepMinutesLeft}m" else "定时", color = Color.White.copy(alpha = 0.85f), fontSize = 12.sp, modifier = Modifier.clip(RoundedCornerShape(99.dp)).background(Color.White.copy(alpha = 0.14f)).clickable(onClick = onCycleSleepTimer).padding(horizontal = 10.dp, vertical = 6.dp))
        }
    }
}
