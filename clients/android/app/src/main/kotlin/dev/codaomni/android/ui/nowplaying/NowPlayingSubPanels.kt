// Android 正在播放页子面板集合：紧凑曲目头、逐字同步歌词面板、待播队列与听友评论面板。

package dev.codaomni.android.ui.nowplaying

import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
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
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Favorite
import androidx.compose.material.icons.rounded.FavoriteBorder
import androidx.compose.material.icons.rounded.MusicNote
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
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.codaomni.shared.CommentItemModel
import dev.codaomni.shared.LyricCursorModel
import dev.codaomni.shared.LyricLineModel
import dev.codaomni.shared.SongModel

@Composable
internal fun CompactNowPlayingHeader(
    song: SongModel,
    artwork: ImageBitmap?,
    isLiked: Boolean,
    onReturnToArtwork: () -> Unit,
    onToggleLike: () -> Unit,
) {
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .clickable(onClick = onReturnToArtwork)
            .padding(vertical = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Box(
            modifier = Modifier
                .size(48.dp)
                .clip(RoundedCornerShape(10.dp))
                .background(Color(0xFF1E1F25)),
            contentAlignment = Alignment.Center,
        ) {
            if (artwork != null) {
                Image(bitmap = artwork, contentDescription = song.title, contentScale = ContentScale.Crop, modifier = Modifier.fillMaxSize())
            } else {
                Icon(Icons.Rounded.MusicNote, contentDescription = null, tint = Color.White.copy(alpha = 0.38f))
            }
        }
        Spacer(modifier = Modifier.width(12.dp))
        Column(modifier = Modifier.weight(1f)) {
            Text(song.title, color = Color.White, fontSize = 16.sp, fontWeight = FontWeight.Bold, maxLines = 1, overflow = TextOverflow.Ellipsis)
            Text(song.artistText, color = Color.White.copy(alpha = 0.68f), fontSize = 13.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
        IconButton(onClick = onToggleLike) {
            Icon(
                imageVector = if (isLiked) Icons.Rounded.Favorite else Icons.Rounded.FavoriteBorder,
                contentDescription = "喜欢",
                tint = if (isLiked) Color(0xFFFA2D48) else Color.White,
            )
        }
    }
}

@Composable
internal fun ColumnScope.NowPlayingQueuePanel(
    queue: List<SongModel>,
    currentQueueIndex: Int,
    onSelectQueueIndex: (Int) -> Unit,
) {
    LazyColumn(modifier = Modifier.weight(1f).fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        itemsIndexed(queue) { idx, item ->
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .clip(RoundedCornerShape(12.dp))
                    .background(Color.White.copy(alpha = if (idx == currentQueueIndex) 0.18f else 0.06f))
                    .clickable { onSelectQueueIndex(idx) }
                    .padding(horizontal = 14.dp, vertical = 12.dp),
                horizontalArrangement = Arrangement.SpaceBetween,
            ) {
                Text(
                    text = item.title,
                    color = if (idx == currentQueueIndex) Color(0xFFFA2D48) else Color.White,
                    fontWeight = FontWeight.Medium,
                    maxLines = 1,
                    modifier = Modifier.weight(1f),
                )
                Text(item.artistText, color = Color.White.copy(alpha = 0.6f), fontSize = 12.sp, maxLines = 1)
            }
        }
    }
}

@Composable
internal fun ColumnScope.NowPlayingCommentsPanel(comments: List<CommentItemModel>) {
    LazyColumn(modifier = Modifier.weight(1f).fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(10.dp)) {
        if (comments.isEmpty()) {
            item { Text("当前曲目暂无评论。", color = Color.White.copy(alpha = 0.6f), modifier = Modifier.padding(top = 36.dp)) }
        } else {
            itemsIndexed(comments) { _, c ->
                Column(
                    modifier = Modifier
                        .fillMaxWidth()
                        .clip(RoundedCornerShape(14.dp))
                        .background(Color.White.copy(alpha = 0.08f))
                        .padding(14.dp),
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

@Composable
internal fun ColumnScope.NowPlayingLyricsPanel(
    lyrics: List<LyricLineModel>,
    cursor: LyricCursorModel,
    lyricOffsetMs: Long,
    onAdjustLyricOffset: (Long) -> Unit,
    onSeek: (Long) -> Unit,
) {
    LazyColumn(modifier = Modifier.weight(1f).fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(18.dp)) {
        if (lyrics.isEmpty()) {
            item {
                Text(
                    text = "暂无同步歌词",
                    color = Color.White.copy(alpha = 0.55f),
                    fontSize = 20.sp,
                    fontWeight = FontWeight.SemiBold,
                    modifier = Modifier.padding(top = 48.dp),
                )
            }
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
                                withStyle(SpanStyle(color = if (lit) Color.White else Color.White.copy(alpha = 0.42f))) {
                                    append(w.text)
                                }
                            }
                        }
                        Text(text = annotated, fontSize = 27.sp, lineHeight = 35.sp, fontWeight = FontWeight.Bold, textAlign = align, modifier = Modifier.fillMaxWidth())
                    } else {
                        Text(
                            text = line.text,
                            color = if (active) Color.White else Color.White.copy(alpha = 0.32f),
                            fontSize = if (active) 27.sp else 23.sp,
                            lineHeight = if (active) 35.sp else 30.sp,
                            fontWeight = FontWeight.Bold,
                            textAlign = align,
                            modifier = Modifier.fillMaxWidth(),
                        )
                    }
                    if (!line.romanization.isNullOrBlank()) {
                        Text(
                            text = line.romanization!!,
                            color = if (active) Color.White.copy(alpha = 0.7f) else Color.White.copy(alpha = 0.22f),
                            fontSize = 12.sp,
                            textAlign = align,
                            modifier = Modifier.fillMaxWidth(),
                        )
                    }
                    if (!line.translation.isNullOrBlank()) {
                        Text(
                            text = line.translation!!,
                            color = if (active) Color.White.copy(alpha = 0.84f) else Color.White.copy(alpha = 0.28f),
                            fontSize = 15.sp,
                            textAlign = align,
                            modifier = Modifier.fillMaxWidth(),
                        )
                    }
                }
            }
        }
    }

    Row(
        modifier = Modifier.fillMaxWidth().padding(vertical = 6.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.SpaceBetween,
    ) {
        Text("偏移 %.1fs".format(lyricOffsetMs / 1000.0), color = Color.White.copy(alpha = 0.56f), fontSize = 11.5.sp)
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Text(
                text = "-0.5s",
                color = Color.White,
                fontSize = 11.5.sp,
                modifier = Modifier
                    .clip(RoundedCornerShape(99.dp))
                    .background(Color.White.copy(alpha = 0.14f))
                    .clickable { onAdjustLyricOffset(-500L) }
                    .padding(horizontal = 10.dp, vertical = 4.dp),
            )
            Text(
                text = "+0.5s",
                color = Color.White,
                fontSize = 11.5.sp,
                modifier = Modifier
                    .clip(RoundedCornerShape(99.dp))
                    .background(Color.White.copy(alpha = 0.14f))
                    .clickable { onAdjustLyricOffset(500L) }
                    .padding(horizontal = 10.dp, vertical = 4.dp),
            )
        }
    }
}
