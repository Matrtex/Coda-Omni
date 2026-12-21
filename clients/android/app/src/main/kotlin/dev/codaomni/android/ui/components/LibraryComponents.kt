// Android 曲目列表与听歌报告统计卡片共享原生 Compose 组件（极简中性炭黑质感）。

package dev.codaomni.android.ui.components

import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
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
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.MusicNote
import androidx.compose.material.icons.rounded.PlayArrow
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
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
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.codaomni.shared.MusicFormatters
import dev.codaomni.shared.SongModel

private val EDITORIAL_EYEBROWS = listOf("每日精选", "编辑推荐", "私人漫游", "沉浸声景", "器乐精选")
private val EDITORIAL_PALETTES = listOf(
    listOf(Color(0xFF1E2B44), Color(0xFF131927)),
    listOf(Color(0xFF213138), Color(0xFF151C21)),
    listOf(Color(0xFF38232E), Color(0xFF191318)),
    listOf(Color(0xFF1E2D26), Color(0xFF111815)),
    listOf(Color(0xFF2A273D), Color(0xFF161521)),
)

/** Apple Music 风格横向 4:5 竖版编辑精选大卡货架。 */
@Composable
fun AppleMusicEditorialRow(songs: List<SongModel>, onPlay: (Int) -> Unit) {
    LazyRow(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
        itemsIndexed(songs.take(6)) { idx, song ->
            var thumb by remember(song.coverUrl) { mutableStateOf<ImageBitmap?>(null) }
            LaunchedEffect(song.coverUrl) {
                if (!song.coverUrl.isNullOrBlank()) {
                    thumb = ArtworkCache.loadBitmapAndPalette(song.coverUrl, song.songKey).first
                }
            }
            Column(
                modifier = Modifier
                    .width(172.dp)
                    .clickable { onPlay(idx) },
            ) {
                Text(
                    text = EDITORIAL_EYEBROWS[idx % EDITORIAL_EYEBROWS.size],
                    color = Color.White.copy(alpha = 0.56f),
                    fontSize = 11.5.sp,
                    maxLines = 1,
                )
                Spacer(modifier = Modifier.height(5.dp))
                Box(
                    modifier = Modifier
                        .width(172.dp)
                        .height(216.dp)
                        .clip(RoundedCornerShape(14.dp))
                        .background(Brush.linearGradient(EDITORIAL_PALETTES[idx % EDITORIAL_PALETTES.size]))
                        .border(0.8.dp, Color.White.copy(alpha = 0.1f), RoundedCornerShape(14.dp)),
                ) {
                    if (thumb != null) {
                        Image(
                            bitmap = thumb!!,
                            contentDescription = song.title,
                            contentScale = ContentScale.Crop,
                            modifier = Modifier.fillMaxSize(),
                        )
                    }
                    Box(
                        modifier = Modifier
                            .fillMaxWidth()
                            .height(106.dp)
                            .align(Alignment.BottomCenter)
                            .background(
                                Brush.verticalGradient(
                                    listOf(Color.Transparent, Color.Black.copy(alpha = 0.84f)),
                                ),
                            ),
                    )
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .align(Alignment.BottomStart)
                            .padding(12.dp),
                        verticalAlignment = Alignment.Bottom,
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                    ) {
                        Column(modifier = Modifier.weight(1f)) {
                            Text(
                                text = song.title,
                                color = Color.White,
                                fontSize = 14.sp,
                                fontWeight = FontWeight.Bold,
                                maxLines = 2,
                                overflow = TextOverflow.Ellipsis,
                            )
                            Text(
                                text = song.artistText,
                                color = Color.White.copy(alpha = 0.72f),
                                fontSize = 11.5.sp,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                            )
                        }
                        Box(
                            modifier = Modifier
                                .size(28.dp)
                                .clip(CircleShape)
                                .background(Color.White.copy(alpha = 0.22f)),
                            contentAlignment = Alignment.Center,
                        ) {
                            Icon(
                                imageVector = Icons.Rounded.PlayArrow,
                                contentDescription = null,
                                tint = Color.White,
                                modifier = Modifier.size(16.dp).offset(x = 1.dp),
                            )
                        }
                    }
                }
            }
        }
    }
}

@Composable
fun ReportStatCard(label: String, value: String, modifier: Modifier = Modifier) {
    Column(
        modifier = modifier
            .iosLiquidGlass(cornerRadius = 18.dp, tintAlpha = 0.18f, elevation = 6.dp)
            .padding(vertical = 14.dp, horizontal = 8.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Text(value, color = Color.White, fontSize = 20.sp, fontWeight = FontWeight.Bold, maxLines = 1, overflow = TextOverflow.Ellipsis)
        Text(label, color = Color.White.copy(alpha = 0.62f), fontSize = 11.5.sp)
    }
}

@Composable
fun TrackLazyList(songs: List<SongModel>, activeSongKey: String?, onPlay: (Int) -> Unit) {
    LazyColumn {
        itemsIndexed(songs) { idx, song ->
            var thumb by remember(song.coverUrl) { mutableStateOf<ImageBitmap?>(null) }
            val isActive = activeSongKey == song.songKey
            LaunchedEffect(song.coverUrl) {
                if (!song.coverUrl.isNullOrBlank()) {
                    thumb = ArtworkCache.loadBitmapAndPalette(song.coverUrl, song.songKey).first
                }
            }
            Column {
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .height(64.dp)
                        .clip(RoundedCornerShape(12.dp))
                        .clickable { onPlay(idx) }
                        .padding(horizontal = 4.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Box(
                        modifier = Modifier
                            .size(46.dp)
                            .clip(RoundedCornerShape(9.dp))
                            .background(Color(0xFF1E1F25))
                            .border(0.8.dp, Color.White.copy(alpha = 0.08f), RoundedCornerShape(9.dp)),
                        contentAlignment = Alignment.Center,
                    ) {
                        if (thumb != null) {
                            Image(bitmap = thumb!!, contentDescription = null, contentScale = ContentScale.Crop, modifier = Modifier.fillMaxSize())
                        } else {
                            Icon(Icons.Rounded.MusicNote, contentDescription = null, tint = Color.White.copy(alpha = 0.34f), modifier = Modifier.size(20.dp))
                        }
                    }
                    Spacer(modifier = Modifier.width(12.dp))
                    Column(modifier = Modifier.weight(1f)) {
                        Text(song.title, color = if (isActive) Color(0xFFFA2D48) else Color.White, fontSize = 14.5.sp, fontWeight = FontWeight.Medium, maxLines = 1, overflow = TextOverflow.Ellipsis)
                        Text(song.artistText, color = Color.White.copy(alpha = 0.58f), fontSize = 12.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    }
                    Text(MusicFormatters.formatDuration(song.durationMs), color = Color.White.copy(alpha = 0.44f), fontSize = 12.sp)
                }
                if (idx + 1 < songs.size) {
                    HorizontalDivider(modifier = Modifier.padding(start = 62.dp), thickness = 0.5.dp, color = Color.White.copy(alpha = 0.07f))
                }
            }
        }
    }
}
