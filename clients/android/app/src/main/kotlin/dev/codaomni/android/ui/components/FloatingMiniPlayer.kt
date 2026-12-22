// Android 悬浮液态玻璃迷你播放岛组件：支持空闲空轨态与在播态，展示封面、标题、播控与播放队列抽屉入口。

package dev.codaomni.android.ui.components

import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.QueueMusic
import androidx.compose.material.icons.rounded.MusicNote
import androidx.compose.material.icons.rounded.Pause
import androidx.compose.material.icons.rounded.PlayArrow
import androidx.compose.material.icons.rounded.SkipNext
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.codaomni.shared.SongModel

@Composable
fun FloatingMiniPlayer(
    song: SongModel?,
    artwork: ImageBitmap?,
    isPlaying: Boolean,
    onOpenNowPlaying: () -> Unit,
    onTogglePlay: () -> Unit,
    onNext: () -> Unit,
    onOpenQueue: () -> Unit = {},
    isLight: Boolean = false,
) {
    val spec = LiquidGlassSpec.of(isLight)
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .height(60.dp)
            .iosLiquidGlass(
                cornerRadius = 99.dp,
                tintAlpha = if (isLight) 0.84f else 0.60f,
                elevation = if (isLight) 11.dp else 16.dp,
                isLight = isLight,
            )
            .clickable(onClick = onOpenNowPlaying)
            .padding(start = 10.dp, end = 6.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Box(
            modifier = Modifier
                .size(40.dp)
                .clip(IosSquircleShape(10.dp))
                .background(if (isLight) Color(0xFFEAEBF0) else Color(0xFF1A1B20)),
            contentAlignment = Alignment.Center,
        ) {
            if (artwork != null && song != null) {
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
                    tint = spec.mutedInk,
                    modifier = Modifier.size(18.dp),
                )
            }
        }
        Spacer(modifier = Modifier.width(12.dp))
        Column(modifier = Modifier.weight(1f)) {
            Text(
                text = song?.title ?: "未在播放",
                color = if (song != null) spec.foregroundInk else spec.secondaryInk,
                fontSize = 14.sp,
                fontWeight = FontWeight.SemiBold,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            Text(
                text = song?.artistText ?: "轻点主页曲目开始聆听",
                color = spec.mutedInk,
                fontSize = 11.5.sp,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
        }
        IconButton(onClick = onTogglePlay, modifier = Modifier.size(38.dp)) {
            Icon(
                imageVector = if (isPlaying && song != null) Icons.Rounded.Pause else Icons.Rounded.PlayArrow,
                contentDescription = "播放暂停",
                tint = if (song != null) spec.foregroundInk else spec.mutedInk,
                modifier = Modifier
                    .size(25.dp)
                    .offset(x = if (isPlaying && song != null) 0.dp else 1.dp),
            )
        }
        IconButton(onClick = onNext, modifier = Modifier.size(36.dp)) {
            Icon(
                imageVector = Icons.Rounded.SkipNext,
                contentDescription = "下一首",
                tint = if (song != null) spec.foregroundInk else spec.mutedInk,
                modifier = Modifier.size(22.dp),
            )
        }
        IconButton(onClick = onOpenQueue, modifier = Modifier.size(36.dp)) {
            Icon(
                imageVector = Icons.AutoMirrored.Rounded.QueueMusic,
                contentDescription = "播放列表",
                tint = spec.secondaryInk,
                modifier = Modifier.size(21.dp),
            )
        }
    }
}
