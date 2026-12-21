// Android 正在播放页子面板集合：紧凑曲目头、待播队列与支持手动滚动 38% 黄金区聚焦的逐字同步歌词面板。

package dev.codaomni.android.ui.nowplaying

import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsDraggedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.Favorite
import androidx.compose.material.icons.rounded.FavoriteBorder
import androidx.compose.material.icons.rounded.MusicNote
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.blur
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
import dev.codaomni.android.ui.components.AnimatedEqualizerWave
import dev.codaomni.android.ui.components.IosSquircleShape
import dev.codaomni.shared.LyricCursorModel
import dev.codaomni.shared.LyricLineModel
import dev.codaomni.shared.SongModel
import kotlinx.coroutines.delay
import kotlin.math.abs
import kotlin.math.floor

@Composable
internal fun CompactNowPlayingHeader(
    song: SongModel,
    artwork: ImageBitmap?,
    isLiked: Boolean,
    onReturnToArtwork: () -> Unit,
    onToggleLike: () -> Unit,
    modifier: Modifier = Modifier,
) {
    Row(
        modifier = modifier
            .fillMaxWidth()
            .clickable(onClick = onReturnToArtwork)
            .padding(vertical = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Box(
            modifier = Modifier
                .size(48.dp)
                .clip(IosSquircleShape(11.dp))
                .background(Color(0xFF1A1B21)),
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
                Icon(Icons.Rounded.MusicNote, contentDescription = null, tint = Color.White.copy(alpha = 0.38f))
            }
        }
        Spacer(modifier = Modifier.width(12.dp))
        Column(modifier = Modifier.weight(1f)) {
            Text(
                text = song.title,
                color = Color.White,
                fontSize = 16.sp,
                fontWeight = FontWeight.Bold,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            Text(
                text = song.artistText,
                color = Color.White.copy(alpha = 0.68f),
                fontSize = 13.sp,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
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
    isPlaying: Boolean,
    onSelectQueueIndex: (Int) -> Unit,
    onRemoveQueueIndex: (Int) -> Unit,
) {
    LazyColumn(
        modifier = Modifier
            .weight(1f)
            .fillMaxWidth(),
        verticalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        itemsIndexed(queue, key = { idx, item -> "np-q-${item.songKey}-$idx" }) { idx, item ->
            val isCurrent = idx == currentQueueIndex
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .clip(IosSquircleShape(13.dp))
                    .background(Color.White.copy(alpha = if (isCurrent) 0.18f else 0.06f))
                    .clickable { onSelectQueueIndex(idx) }
                    .padding(start = 14.dp, end = 6.dp, top = 10.dp, bottom = 10.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                if (isCurrent && isPlaying) {
                    AnimatedEqualizerWave(color = Color.White, size = 14.dp)
                }
                Column(modifier = Modifier.weight(1f)) {
                    Text(
                        text = item.title,
                        color = Color.White,
                        fontWeight = if (isCurrent) FontWeight.Bold else FontWeight.Medium,
                        fontSize = 14.sp,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                    Text(
                        text = item.artistText,
                        color = Color.White.copy(alpha = 0.60f),
                        fontSize = 12.sp,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
                IconButton(onClick = { onRemoveQueueIndex(idx) }, modifier = Modifier.size(30.dp)) {
                    Icon(
                        imageVector = Icons.Rounded.Close,
                        contentDescription = "移除",
                        tint = Color.White.copy(alpha = 0.52f),
                        modifier = Modifier.size(15.dp),
                    )
                }
            }
        }
    }
}

@Composable
internal fun ColumnScope.NowPlayingLyricsPanel(
    lyrics: List<LyricLineModel>,
    cursor: LyricCursorModel,
    isPlaying: Boolean,
    lyricOffsetMs: Long,
    onAdjustLyricOffset: (Long) -> Unit,
    onSeek: (Long) -> Unit,
) {
    val listState = rememberLazyListState()
    val isUserDragging by listState.interactionSource.collectIsDraggedAsState()
    var manualFocusIndex by remember { mutableStateOf<Int?>(null) }
    var userScrollActive by remember { mutableStateOf(false) }
    var isProgrammaticScroll by remember { mutableStateOf(false) }

    LaunchedEffect(isUserDragging) {
        if (isUserDragging) {
            userScrollActive = true
        }
    }

    // 监听用户手动滚动与惯性滑行：动态计算距离视野 38% 黄金区最近的歌词行并临时清晰聚焦
    LaunchedEffect(listState, lyrics.size) {
        snapshotFlow {
            Triple(
                listState.isScrollInProgress,
                listState.firstVisibleItemIndex,
                listState.firstVisibleItemScrollOffset,
            )
        }.collect { (scrolling, _, _) ->
            if ((isUserDragging || (scrolling && userScrollActive)) && !isProgrammaticScroll && lyrics.isNotEmpty()) {
                val info = listState.layoutInfo
                val viewportHeight = (info.viewportEndOffset - info.viewportStartOffset).coerceAtLeast(1)
                val targetY = info.viewportStartOffset + viewportHeight * 0.38f
                val closest = info.visibleItemsInfo.minByOrNull { item ->
                    abs((item.offset + item.size * 0.5f) - targetY)
                }
                if (closest != null && closest.index in lyrics.indices) {
                    manualFocusIndex = closest.index
                }
            }
        }
    }

    // 停止手动滚动后静置 3.2 秒（播放中）自动丝滑回归当前演唱行
    LaunchedEffect(listState.isScrollInProgress, isUserDragging, userScrollActive, manualFocusIndex, isPlaying) {
        if (!listState.isScrollInProgress && !isUserDragging && userScrollActive && manualFocusIndex != null && isPlaying) {
            delay(3_200L)
            userScrollActive = false
            manualFocusIndex = null
            if (cursor.lineIndex in lyrics.indices) {
                isProgrammaticScroll = true
                try {
                    listState.animateScrollToItem(index = cursor.lineIndex, scrollOffset = -220)
                } finally {
                    isProgrammaticScroll = false
                }
            }
        }
    }

    LaunchedEffect(cursor.lineIndex) {
        if (manualFocusIndex == null && !userScrollActive && !listState.isScrollInProgress && cursor.lineIndex in lyrics.indices) {
            isProgrammaticScroll = true
            try {
                listState.animateScrollToItem(index = cursor.lineIndex, scrollOffset = -220)
            } finally {
                isProgrammaticScroll = false
            }
        }
    }

    val focusIndex = manualFocusIndex ?: cursor.lineIndex

    LazyColumn(
        state = listState,
        modifier = Modifier
            .weight(1f)
            .fillMaxWidth(),
        contentPadding = PaddingValues(top = 150.dp, bottom = 240.dp),
        verticalArrangement = Arrangement.spacedBy(18.dp),
    ) {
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
                val isFocused = idx == focusIndex
                val isSingingActive = idx == cursor.lineIndex && manualFocusIndex == null
                val dist = if (focusIndex >= 0) abs(idx - focusIndex) else idx
                val blurDp = if (isFocused) 0.dp else (dist * 2.1f).coerceAtMost(9.5f).dp
                val lineAlpha = when (dist) {
                    0 -> 1.0f
                    1 -> 0.46f
                    2 -> 0.30f
                    3 -> 0.19f
                    4 -> 0.11f
                    else -> 0.06f
                }
                val align = if (line.isSecondaryAgent) TextAlign.End else TextAlign.Start
                Column(
                    modifier = Modifier
                        .fillMaxWidth()
                        .alpha(lineAlpha)
                        .blur(blurDp)
                        .clickable(
                            interactionSource = remember { MutableInteractionSource() },
                            indication = null,
                        ) {
                            userScrollActive = false
                            manualFocusIndex = null
                            onSeek(line.startMs)
                        }
                        .padding(vertical = 4.dp),
                ) {
                    if (isSingingActive) {
                        val fullText = line.text
                        val totalChars = fullText.length
                        val charCursor = if (line.words.isNotEmpty()) {
                            var acc = 0f
                            for ((wIdx, w) in line.words.withIndex()) {
                                if (wIdx < cursor.wordIndex) {
                                    acc += w.text.length
                                } else if (wIdx == cursor.wordIndex) {
                                    acc += w.text.length * cursor.wordProgress.coerceIn(0f, 1f)
                                    break
                                } else {
                                    break
                                }
                            }
                            acc.coerceIn(0f, totalChars.toFloat())
                        } else {
                            (cursor.wordProgress.coerceIn(0f, 1f) * totalChars).coerceIn(0f, totalChars.toFloat())
                        }
                        val solidCount = floor(charCursor).toInt().coerceIn(0, totalChars)
                        val frac = charCursor - solidCount
                        val annotated = buildAnnotatedString {
                            if (solidCount > 0) {
                                withStyle(SpanStyle(color = Color.White)) {
                                    append(fullText.substring(0, solidCount))
                                }
                            }
                            var nextIdx = solidCount
                            if (nextIdx < totalChars && charCursor > 0.01f && charCursor < totalChars.toFloat()) {
                                withStyle(SpanStyle(color = Color.White.copy(alpha = if (frac >= 0.52f) 0.86f else 0.64f))) {
                                    append(fullText[nextIdx])
                                }
                                nextIdx++
                                if (nextIdx < totalChars && frac >= 0.65f) {
                                    withStyle(SpanStyle(color = Color.White.copy(alpha = 0.62f))) {
                                        append(fullText[nextIdx])
                                    }
                                    nextIdx++
                                }
                            }
                            if (nextIdx < totalChars) {
                                withStyle(SpanStyle(color = Color.White.copy(alpha = 0.42f))) {
                                    append(fullText.substring(nextIdx))
                                }
                            }
                        }
                        Text(
                            text = annotated,
                            fontSize = 30.sp,
                            lineHeight = 39.sp,
                            fontWeight = FontWeight.Bold,
                            textAlign = align,
                            modifier = Modifier.fillMaxWidth(),
                        )
                    } else {
                        Text(
                            text = line.text,
                            color = Color.White,
                            fontSize = if (isFocused) 30.sp else 22.5.sp,
                            lineHeight = if (isFocused) 39.sp else 30.sp,
                            fontWeight = if (isFocused) FontWeight.Bold else FontWeight.SemiBold,
                            textAlign = align,
                            modifier = Modifier.fillMaxWidth(),
                        )
                    }
                    if (!line.romanization.isNullOrBlank()) {
                        Text(
                            text = line.romanization!!,
                            color = Color.White.copy(alpha = 0.70f),
                            fontSize = 12.sp,
                            textAlign = align,
                            modifier = Modifier.fillMaxWidth(),
                        )
                    }
                    if (!line.translation.isNullOrBlank()) {
                        Text(
                            text = line.translation!!,
                            color = Color.White.copy(alpha = 0.84f),
                            fontSize = if (isFocused) 16.sp else 14.sp,
                            textAlign = align,
                            modifier = Modifier.fillMaxWidth(),
                        )
                    }
                }
            }
        }
    }

    Row(
        modifier = Modifier
            .fillMaxWidth()
            .padding(vertical = 6.dp),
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
                    .clip(IosSquircleShape(99.dp))
                    .background(Color.White.copy(alpha = 0.14f))
                    .clickable { onAdjustLyricOffset(-500L) }
                    .padding(horizontal = 10.dp, vertical = 4.dp),
            )
            Text(
                text = "+0.5s",
                color = Color.White,
                fontSize = 11.5.sp,
                modifier = Modifier
                    .clip(IosSquircleShape(99.dp))
                    .background(Color.White.copy(alpha = 0.14f))
                    .clickable { onAdjustLyricOffset(500L) }
                    .padding(horizontal = 10.dp, vertical = 4.dp),
            )
        }
    }
}
