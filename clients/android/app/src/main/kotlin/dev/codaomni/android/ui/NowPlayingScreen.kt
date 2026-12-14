// Android 原生全屏正在播放视图：流光渐变背景、同步歌词滚动、偏移微调、喜欢收藏、循环模式与进度拖动。

package dev.codaomni.android.ui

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
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Favorite
import androidx.compose.material.icons.rounded.FavoriteBorder
import androidx.compose.material.icons.rounded.KeyboardArrowDown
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
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.codaomni.shared.LoopMode
import dev.codaomni.shared.LyricLineModel
import dev.codaomni.shared.MusicFormatters
import dev.codaomni.shared.SongModel

@Composable
fun NowPlayingScreen(
    song: SongModel,
    isPlaying: Boolean,
    isLiked: Boolean,
    loopMode: LoopMode,
    positionMs: Long,
    durationMs: Long,
    qualityLabel: String,
    lyrics: List<LyricLineModel>,
    activeLyricIndex: Int,
    lyricOffsetMs: Long,
    onDismiss: () -> Unit,
    onTogglePlay: () -> Unit,
    onToggleLike: () -> Unit,
    onCycleLoopMode: () -> Unit,
    onAdjustLyricOffset: (Long) -> Unit,
    onPrev: () -> Unit,
    onNext: () -> Unit,
    onSeek: (Long) -> Unit,
) {
    val fluidBrush = Brush.verticalGradient(
        colors = listOf(Color(0xFF2B224C), Color(0xFF1A162D), Color(0xFF0C0D12)),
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
            .padding(horizontal = 24.dp, vertical = 18.dp),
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
                color = Color.White.copy(alpha = 0.85f),
                fontSize = 12.sp,
                modifier = Modifier
                    .clip(RoundedCornerShape(99.dp))
                    .background(Color.White.copy(alpha = 0.14f))
                    .padding(horizontal = 12.dp, vertical = 5.dp),
            )
            IconButton(onClick = onToggleLike) {
                Icon(
                    imageVector = if (isLiked) Icons.Rounded.Favorite else Icons.Rounded.FavoriteBorder,
                    contentDescription = "喜欢",
                    tint = if (isLiked) Color(0xFFFC3C44) else Color.White,
                )
            }
        }

        Spacer(modifier = Modifier.height(10.dp))
        Text(
            text = song.title,
            color = Color.White,
            fontSize = 24.sp,
            fontWeight = FontWeight.Bold,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
        Text(
            text = song.artistText,
            color = Color.White.copy(alpha = 0.72f),
            fontSize = 15.sp,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )

        Spacer(modifier = Modifier.height(12.dp))
        Row(
            modifier = Modifier.fillMaxWidth(),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.SpaceBetween,
        ) {
            Text(
                text = "歌词偏移 %.1fs".format(lyricOffsetMs / 1000.0),
                color = Color.White.copy(alpha = 0.68f),
                fontSize = 12.sp,
            )
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                Text(
                    text = "-0.5s",
                    color = Color.White,
                    fontSize = 12.sp,
                    modifier = Modifier
                        .clip(RoundedCornerShape(99.dp))
                        .background(Color.White.copy(alpha = 0.14f))
                        .clickable { onAdjustLyricOffset(-500L) }
                        .padding(horizontal = 10.dp, vertical = 4.dp),
                )
                Text(
                    text = "+0.5s",
                    color = Color.White,
                    fontSize = 12.sp,
                    modifier = Modifier
                        .clip(RoundedCornerShape(99.dp))
                        .background(Color.White.copy(alpha = 0.14f))
                        .clickable { onAdjustLyricOffset(500L) }
                        .padding(horizontal = 10.dp, vertical = 4.dp),
                )
            }
        }

        Spacer(modifier = Modifier.height(12.dp))

        LazyColumn(
            modifier = Modifier
                .weight(1f)
                .fillMaxWidth(),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            if (lyrics.isEmpty()) {
                item {
                    Text(
                        text = "暂无同步歌词",
                        color = Color.White.copy(alpha = 0.55f),
                        fontSize = 17.sp,
                        modifier = Modifier.padding(top = 48.dp),
                    )
                }
            } else {
                itemsIndexed(lyrics) { idx, line ->
                    val active = idx == activeLyricIndex
                    Column(
                        modifier = Modifier
                            .fillMaxWidth()
                            .clip(RoundedCornerShape(12.dp))
                            .clickable { onSeek(line.startMs) }
                            .padding(vertical = 4.dp),
                    ) {
                        Text(
                            text = line.text,
                            color = if (active) Color.White else Color.White.copy(alpha = 0.38f),
                            fontSize = if (active) 22.sp else 18.sp,
                            fontWeight = if (active) FontWeight.Bold else FontWeight.Medium,
                        )
                        if (!line.translation.isNullOrBlank()) {
                            Text(
                                text = line.translation!!,
                                color = if (active) Color.White.copy(alpha = 0.8f) else Color.White.copy(alpha = 0.28f),
                                fontSize = 14.sp,
                            )
                        }
                    }
                }
            }
        }

        Spacer(modifier = Modifier.height(12.dp))

        Slider(
            value = positionMs.coerceIn(0L, maxOf(durationMs, 1L)).toFloat(),
            onValueChange = { onSeek(it.toLong()) },
            valueRange = 0f..maxOf(durationMs, 1L).toFloat(),
            colors = SliderDefaults.colors(
                thumbColor = Color.White,
                activeTrackColor = Color(0xFFFC3C44),
                inactiveTrackColor = Color.White.copy(alpha = 0.24f),
            ),
        )
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.SpaceBetween,
        ) {
            Text(MusicFormatters.formatDuration(positionMs), color = Color.White.copy(alpha = 0.7f), fontSize = 12.sp)
            Text(MusicFormatters.formatDuration(durationMs), color = Color.White.copy(alpha = 0.7f), fontSize = 12.sp)
        }

        Spacer(modifier = Modifier.height(12.dp))
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.SpaceBetween,
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Text(
                text = modeLabel,
                color = Color.White.copy(alpha = 0.85f),
                fontSize = 12.5.sp,
                modifier = Modifier
                    .clip(RoundedCornerShape(99.dp))
                    .background(Color.White.copy(alpha = 0.14f))
                    .clickable(onClick = onCycleLoopMode)
                    .padding(horizontal = 12.dp, vertical = 6.dp),
            )
            IconButton(onClick = onPrev) {
                Icon(Icons.Rounded.SkipPrevious, contentDescription = "上一首", tint = Color.White, modifier = Modifier.size(34.dp))
            }
            Box(
                modifier = Modifier
                    .size(64.dp)
                    .clip(CircleShape)
                    .background(Color(0xFFFC3C44))
                    .clickable(onClick = onTogglePlay),
                contentAlignment = Alignment.Center,
            ) {
                Icon(
                    imageVector = if (isPlaying) Icons.Rounded.Pause else Icons.Rounded.PlayArrow,
                    contentDescription = if (isPlaying) "暂停" else "播放",
                    tint = Color.White,
                    modifier = Modifier.size(34.dp),
                )
            }
            IconButton(onClick = onNext) {
                Icon(Icons.Rounded.SkipNext, contentDescription = "下一首", tint = Color.White, modifier = Modifier.size(34.dp))
            }
            Spacer(modifier = Modifier.size(44.dp))
        }
    }
}
