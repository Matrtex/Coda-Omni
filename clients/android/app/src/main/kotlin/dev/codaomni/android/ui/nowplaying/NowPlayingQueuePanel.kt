// Android 正在播放页高质感待播队列子面板：封面缩略图、动效声波、手柄按住拖动实时重排、循环模式与清空控制。

package dev.codaomni.android.ui.nowplaying

import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectVerticalDragGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.PaddingValues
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
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.DragHandle
import androidx.compose.material.icons.rounded.KeyboardArrowDown
import androidx.compose.material.icons.rounded.MusicNote
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.zIndex
import dev.codaomni.android.ui.components.AnimatedEqualizerWave
import dev.codaomni.android.ui.components.ArtworkCache
import dev.codaomni.android.ui.components.IosSquircleShape
import dev.codaomni.shared.MusicFormatters
import dev.codaomni.shared.SongModel

/** 高质感待播队列面板：支持按住右侧手柄实时上下拖动排序（带触感反馈与悬空缩放动效）及独立收起。 */
@Composable
internal fun ColumnScope.NowPlayingQueuePanel(
    queue: List<SongModel>,
    currentQueueIndex: Int,
    isPlaying: Boolean,
    loopModeLabel: String,
    onCycleLoopMode: () -> Unit,
    onClearQueue: () -> Unit,
    onSelectQueueIndex: (Int) -> Unit,
    onMoveQueueIndex: (Int, Int) -> Unit,
    onRemoveQueueIndex: (Int) -> Unit,
    onClose: () -> Unit,
) {
    val listState = rememberLazyListState()
    val haptic = LocalHapticFeedback.current
    var draggingIndex by remember { mutableIntStateOf(-1) }
    var dragDeltaY by remember { mutableFloatStateOf(0f) }
    val latestQueue by rememberUpdatedState(queue)
    val latestMove by rememberUpdatedState(onMoveQueueIndex)

    LaunchedEffect(Unit) {
        if (currentQueueIndex in queue.indices) {
            listState.scrollToItem((currentQueueIndex - 1).coerceAtLeast(0))
        }
    }

    Row(
        modifier = Modifier
            .fillMaxWidth()
            .pointerInput(Unit) {
                var totalDy = 0f
                detectVerticalDragGestures(
                    onDragStart = { totalDy = 0f },
                    onVerticalDrag = { _, dy -> if (dy > 0) totalDy += dy },
                    onDragEnd = { if (totalDy > 90f) onClose() },
                )
            }
            .padding(vertical = 6.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.SpaceBetween,
    ) {
        Row(
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            Text(
                text = "待播队列",
                color = Color.White,
                fontSize = 19.sp,
                fontWeight = FontWeight.Bold,
            )
            Box(
                modifier = Modifier
                    .clip(IosSquircleShape(99.dp))
                    .background(Color.White.copy(alpha = 0.14f))
                    .padding(horizontal = 8.dp, vertical = 2.dp),
            ) {
                Text(
                    text = "${queue.size} 首",
                    color = Color.White.copy(alpha = 0.86f),
                    fontSize = 11.sp,
                    fontWeight = FontWeight.SemiBold,
                )
            }
        }

        Row(
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(6.dp),
        ) {
            Box(
                modifier = Modifier
                    .clip(IosSquircleShape(99.dp))
                    .background(Color.White.copy(alpha = 0.12f))
                    .clickable(onClick = onCycleLoopMode)
                    .padding(horizontal = 10.dp, vertical = 5.dp),
            ) {
                Text(
                    text = loopModeLabel,
                    color = Color.White.copy(alpha = 0.90f),
                    fontSize = 11.sp,
                    fontWeight = FontWeight.Medium,
                )
            }
            if (queue.isNotEmpty()) {
                Box(
                    modifier = Modifier
                        .clip(IosSquircleShape(99.dp))
                        .background(Color.White.copy(alpha = 0.10f))
                        .clickable(onClick = onClearQueue)
                        .padding(horizontal = 9.dp, vertical = 5.dp),
                ) {
                    Text(
                        text = "清空",
                        color = Color.White.copy(alpha = 0.72f),
                        fontSize = 11.sp,
                        fontWeight = FontWeight.Medium,
                    )
                }
            }
            Box(
                modifier = Modifier
                    .size(30.dp)
                    .clip(CircleShape)
                    .background(Color.White.copy(alpha = 0.14f))
                    .clickable(onClick = onClose),
                contentAlignment = Alignment.Center,
            ) {
                Icon(
                    imageVector = Icons.Rounded.KeyboardArrowDown,
                    contentDescription = "收起队列",
                    tint = Color.White.copy(alpha = 0.90f),
                    modifier = Modifier.size(18.dp),
                )
            }
        }
    }

    HorizontalDivider(color = Color.White.copy(alpha = 0.12f), thickness = 0.7.dp)
    Spacer(modifier = Modifier.height(6.dp))

    if (queue.isEmpty()) {
        Box(
            modifier = Modifier
                .weight(1f)
                .fillMaxWidth(),
            contentAlignment = Alignment.Center,
        ) {
            Column(horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Icon(
                    imageVector = Icons.Rounded.MusicNote,
                    contentDescription = null,
                    tint = Color.White.copy(alpha = 0.42f),
                    modifier = Modifier.size(32.dp),
                )
                Text("待播队列暂无歌曲", color = Color.White.copy(alpha = 0.68f), fontSize = 14.sp)
            }
        }
    } else {
        LazyColumn(
            state = listState,
            userScrollEnabled = draggingIndex == -1,
            modifier = Modifier
                .weight(1f)
                .fillMaxWidth(),
            contentPadding = PaddingValues(top = 4.dp, bottom = 18.dp),
            verticalArrangement = Arrangement.spacedBy(6.dp),
        ) {
            itemsIndexed(queue, key = { _, item -> item.songKey }) { idx, item ->
                val isCurrent = idx == currentQueueIndex
                val isDragged = idx == draggingIndex
                val dragHandleModifier = Modifier.pointerInput(item.songKey) {
                    detectVerticalDragGestures(
                        onDragStart = {
                            val liveIdx = latestQueue.indexOfFirst { it.songKey == item.songKey }
                            if (liveIdx >= 0) {
                                draggingIndex = liveIdx
                                dragDeltaY = 0f
                                haptic.performHapticFeedback(HapticFeedbackType.LongPress)
                            }
                        },
                        onVerticalDrag = { change, dragAmount ->
                            change.consume()
                            val curIdx = draggingIndex
                            if (curIdx !in latestQueue.indices) return@detectVerticalDragGestures
                            dragDeltaY += dragAmount
                            val visible = listState.layoutInfo.visibleItemsInfo
                            val curInfo = visible.firstOrNull { it.index == curIdx } ?: return@detectVerticalDragGestures
                            val draggedCenterY = curInfo.offset + curInfo.size * 0.5f + dragDeltaY
                            val target = visible.firstOrNull { other ->
                                other.index != curIdx &&
                                    draggedCenterY >= other.offset &&
                                    draggedCenterY <= other.offset + other.size
                            }
                            if (target != null && target.index in latestQueue.indices) {
                                val deltaOffset = target.offset - curInfo.offset
                                latestMove(curIdx, target.index)
                                draggingIndex = target.index
                                dragDeltaY -= deltaOffset
                                haptic.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                            }
                        },
                        onDragEnd = {
                            draggingIndex = -1
                            dragDeltaY = 0f
                        },
                        onDragCancel = {
                            draggingIndex = -1
                            dragDeltaY = 0f
                        },
                    )
                }

                NowPlayingQueueRow(
                    song = item,
                    index = idx,
                    isCurrent = isCurrent,
                    isPlaying = isCurrent && isPlaying,
                    isDragged = isDragged,
                    dragOffsetY = if (isDragged) dragDeltaY else 0f,
                    dragHandleModifier = dragHandleModifier,
                    onClick = { onSelectQueueIndex(idx) },
                    onRemove = { onRemoveQueueIndex(idx) },
                    modifier = if (isDragged) Modifier.zIndex(12f) else Modifier.animateItem(),
                )
            }
        }
    }
}

@Composable
private fun NowPlayingQueueRow(
    song: SongModel,
    index: Int,
    isCurrent: Boolean,
    isPlaying: Boolean,
    isDragged: Boolean,
    dragOffsetY: Float,
    dragHandleModifier: Modifier,
    onClick: () -> Unit,
    onRemove: () -> Unit,
    modifier: Modifier = Modifier,
) {
    var thumb by remember(song.coverUrl) { mutableStateOf<ImageBitmap?>(null) }
    LaunchedEffect(song.coverUrl) {
        if (!song.coverUrl.isNullOrBlank()) {
            thumb = ArtworkCache.loadBitmapAndPalette(song.coverUrl, song.songKey).first
        }
    }

    val rowShape = IosSquircleShape(14.dp)
    Row(
        modifier = modifier
            .fillMaxWidth()
            .graphicsLayer {
                translationY = dragOffsetY
                val s = if (isDragged) 1.028f else 1f
                scaleX = s
                scaleY = s
            }
            .then(
                if (isDragged) {
                    Modifier.shadow(16.dp, rowShape, clip = false, spotColor = Color.Black.copy(alpha = 0.65f))
                } else {
                    Modifier
                },
            )
            .clip(rowShape)
            .background(
                when {
                    isDragged -> Color(0xE6252836)
                    isCurrent -> Color.White.copy(alpha = 0.18f)
                    else -> Color.White.copy(alpha = 0.06f)
                },
            )
            .then(
                if (isDragged || isCurrent) {
                    Modifier.border(0.9.dp, Color.White.copy(alpha = if (isDragged) 0.44f else 0.28f), rowShape)
                } else {
                    Modifier
                },
            )
            .clickable(onClick = onClick)
            .padding(start = 8.dp, end = 6.dp, top = 7.dp, bottom = 7.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Box(
            modifier = Modifier
                .size(46.dp)
                .clip(IosSquircleShape(10.dp))
                .background(Color.White.copy(alpha = 0.10f)),
            contentAlignment = Alignment.Center,
        ) {
            if (thumb != null) {
                Image(
                    bitmap = thumb!!,
                    contentDescription = song.title,
                    contentScale = ContentScale.Crop,
                    modifier = Modifier.fillMaxSize(),
                )
            } else {
                Icon(
                    imageVector = Icons.Rounded.MusicNote,
                    contentDescription = null,
                    tint = Color.White.copy(alpha = 0.42f),
                    modifier = Modifier.size(18.dp),
                )
            }
            if (isCurrent) {
                Box(
                    modifier = Modifier
                        .fillMaxSize()
                        .background(Color.Black.copy(alpha = 0.44f)),
                    contentAlignment = Alignment.Center,
                ) {
                    if (isPlaying) {
                        AnimatedEqualizerWave(color = Color.White, size = 16.dp)
                    } else {
                        Text(
                            text = "${index + 1}",
                            color = Color.White,
                            fontSize = 12.sp,
                            fontWeight = FontWeight.Bold,
                        )
                    }
                }
            }
        }

        Spacer(modifier = Modifier.width(11.dp))

        Column(modifier = Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(6.dp),
            ) {
                Text(
                    text = song.title,
                    color = Color.White,
                    fontWeight = if (isCurrent) FontWeight.Bold else FontWeight.Medium,
                    fontSize = 14.sp,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.weight(1f, fill = false),
                )
                if (isCurrent) {
                    Box(
                        modifier = Modifier
                            .clip(IosSquircleShape(99.dp))
                            .background(Color.White.copy(alpha = 0.22f))
                            .padding(horizontal = 6.dp, vertical = 1.dp),
                    ) {
                        Text(
                            text = "播放中",
                            color = Color.White,
                            fontSize = 9.sp,
                            fontWeight = FontWeight.SemiBold,
                        )
                    }
                }
            }
            Text(
                text = song.artistText,
                color = Color.White.copy(alpha = 0.64f),
                fontSize = 12.sp,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
        }

        if (song.durationMs > 0L) {
            Text(
                text = MusicFormatters.formatDuration(song.durationMs),
                color = Color.White.copy(alpha = 0.46f),
                fontSize = 11.sp,
                modifier = Modifier.padding(horizontal = 4.dp),
            )
        }

        // 拖动排序手柄（按住即刻上下拖动重排队列）
        Box(
            modifier = dragHandleModifier
                .size(32.dp)
                .clip(CircleShape),
            contentAlignment = Alignment.Center,
        ) {
            Icon(
                imageVector = Icons.Rounded.DragHandle,
                contentDescription = "按住拖动排序",
                tint = Color.White.copy(alpha = if (isDragged) 0.96f else 0.50f),
                modifier = Modifier.size(18.dp),
            )
        }

        IconButton(onClick = onRemove, modifier = Modifier.size(28.dp)) {
            Box(
                modifier = Modifier
                    .size(21.dp)
                    .clip(CircleShape)
                    .background(Color.White.copy(alpha = 0.10f)),
                contentAlignment = Alignment.Center,
            ) {
                Icon(
                    imageVector = Icons.Rounded.Close,
                    contentDescription = "从队列移除",
                    tint = Color.White.copy(alpha = 0.68f),
                    modifier = Modifier.size(12.5.dp),
                )
            }
        }
    }
}
