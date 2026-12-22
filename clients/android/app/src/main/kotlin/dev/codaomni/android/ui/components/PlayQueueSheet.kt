// Android 全局液态玻璃播放队列抽屉：支持切歌、移除单首、切换循环模式、一键清空与空列表引导态（深浅双套对齐）。

package dev.codaomni.android.ui.components

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutVertically
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectVerticalDragGestures
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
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
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.zIndex
import dev.codaomni.shared.MusicFormatters
import dev.codaomni.shared.SongModel

/** 全局悬浮液态玻璃播放队列抽屉，点击背景幕布平滑收起。 */
@Composable
fun PlayQueueSheet(
    visible: Boolean,
    queue: List<SongModel>,
    currentQueueIndex: Int,
    isPlaying: Boolean,
    loopModeLabel: String,
    isLight: Boolean,
    onDismiss: () -> Unit,
    onCycleLoopMode: () -> Unit,
    onClearQueue: () -> Unit,
    onSelectIndex: (Int) -> Unit,
    onMoveIndex: (Int, Int) -> Unit = { _, _ -> },
    onRemoveIndex: (Int) -> Unit,
    onGoHome: () -> Unit,
) {
    val spec = LiquidGlassSpec.of(isLight)
    AnimatedVisibility(
        visible = visible,
        enter = fadeIn(tween(180)),
        exit = fadeOut(tween(220)),
    ) {
        Box(modifier = Modifier.fillMaxSize()) {
            Box(
                modifier = Modifier
                    .fillMaxSize()
                    .background(Color.Black.copy(alpha = if (isLight) 0.16f else 0.44f))
                    .clickable(
                        interactionSource = remember { MutableInteractionSource() },
                        indication = null,
                        onClick = onDismiss,
                    ),
            )

            AnimatedVisibility(
                visible = visible,
                modifier = Modifier.align(Alignment.BottomCenter),
                enter = slideInVertically(
                    animationSpec = spring(dampingRatio = 0.80f, stiffness = 380f),
                    initialOffsetY = { it / 2 },
                ) + fadeIn(tween(180)),
                exit = slideOutVertically(
                    animationSpec = tween(200),
                    targetOffsetY = { it / 2 },
                ) + fadeOut(tween(160)),
            ) {
                Column(
                    modifier = Modifier
                        .fillMaxWidth()
                        .fillMaxHeight(0.66f)
                        .padding(horizontal = 12.dp, vertical = 12.dp)
                        .iosLiquidGlass(
                            cornerRadius = 26.dp,
                            tintAlpha = if (isLight) 0.90f else 0.80f,
                            elevation = 22.dp,
                            isLight = isLight,
                        )
                        .clickable(
                            interactionSource = remember { MutableInteractionSource() },
                            indication = null,
                            onClick = {},
                        ),
                ) {
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .padding(start = 18.dp, end = 12.dp, top = 16.dp, bottom = 12.dp),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.SpaceBetween,
                    ) {
                        Row(
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(8.dp),
                        ) {
                            Text(
                                text = "播放列表",
                                color = spec.foregroundInk,
                                fontSize = 17.sp,
                                fontWeight = FontWeight.Bold,
                            )
                            Text(
                                text = "${queue.size} 首",
                                color = spec.mutedInk,
                                fontSize = 12.sp,
                            )
                        }
                        Row(
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(6.dp),
                        ) {
                            QueueActionPill(
                                label = loopModeLabel,
                                spec = spec,
                                onClick = onCycleLoopMode,
                            )
                            if (queue.isNotEmpty()) {
                                QueueActionPill(
                                    label = "清空",
                                    spec = spec,
                                    onClick = onClearQueue,
                                )
                            }
                            Box(
                                modifier = Modifier
                                    .size(30.dp)
                                    .clip(CircleShape)
                                    .background(spec.secondaryCtaBg)
                                    .clickable(onClick = onDismiss),
                                contentAlignment = Alignment.Center,
                            ) {
                                Icon(
                                    imageVector = Icons.Rounded.Close,
                                    contentDescription = "关闭播放列表",
                                    tint = spec.secondaryInk,
                                    modifier = Modifier.size(16.dp),
                                )
                            }
                        }
                    }

                    HorizontalDivider(color = spec.dividerColor, thickness = 0.7.dp)

                    if (queue.isEmpty()) {
                        Column(
                            modifier = Modifier
                                .fillMaxSize()
                                .padding(horizontal = 28.dp),
                            horizontalAlignment = Alignment.CenterHorizontally,
                            verticalArrangement = Arrangement.Center,
                        ) {
                            Box(
                                modifier = Modifier
                                    .size(54.dp)
                                    .clip(IosSquircleShape(16.dp))
                                    .background(spec.inputBg),
                                contentAlignment = Alignment.Center,
                            ) {
                                Icon(
                                    imageVector = Icons.Rounded.MusicNote,
                                    contentDescription = null,
                                    tint = spec.mutedInk,
                                    modifier = Modifier.size(24.dp),
                                )
                            }
                            Spacer(modifier = Modifier.height(14.dp))
                            Text(
                                text = "播放列表还是空的",
                                color = spec.foregroundInk,
                                fontSize = 15.5.sp,
                                fontWeight = FontWeight.SemiBold,
                            )
                            Spacer(modifier = Modifier.height(6.dp))
                            Text(
                                text = "在主页或搜索中点选曲目，或点击曲目右侧按钮设为下一首播放即可构建待播队列",
                                color = spec.mutedInk,
                                fontSize = 12.sp,
                                lineHeight = 18.sp,
                                textAlign = TextAlign.Center,
                            )
                            Spacer(modifier = Modifier.height(16.dp))
                            Box(
                                modifier = Modifier
                                    .clip(IosSquircleShape(99.dp))
                                    .background(spec.primaryCtaBg)
                                    .clickable {
                                        onDismiss()
                                        onGoHome()
                                    }
                                    .padding(horizontal = 20.dp, vertical = 9.dp),
                            ) {
                                Text(
                                    text = "去主页发现音乐",
                                    color = spec.primaryCtaFg,
                                    fontSize = 13.sp,
                                    fontWeight = FontWeight.SemiBold,
                                )
                            }
                        }
                    } else {
                        val listState = rememberLazyListState()
                        val haptic = LocalHapticFeedback.current
                        var draggingIndex by remember { mutableIntStateOf(-1) }
                        var dragDeltaY by remember { mutableFloatStateOf(0f) }
                        val latestQueue by rememberUpdatedState(queue)
                        val latestMove by rememberUpdatedState(onMoveIndex)

                        LazyColumn(
                            state = listState,
                            userScrollEnabled = draggingIndex == -1,
                            modifier = Modifier.fillMaxSize(),
                            contentPadding = PaddingValues(horizontal = 10.dp, vertical = 8.dp),
                            verticalArrangement = Arrangement.spacedBy(2.dp),
                        ) {
                            itemsIndexed(queue, key = { _, item -> item.songKey }) { idx, item ->
                                val isCurrent = idx == currentQueueIndex
                                val isDragged = idx == draggingIndex
                                val dragHandleMod = Modifier.pointerInput(item.songKey) {
                                    detectVerticalDragGestures(
                                        onDragStart = {
                                            val liveIdx = latestQueue.indexOfFirst { it.songKey == item.songKey }
                                            if (liveIdx >= 0) {
                                                draggingIndex = liveIdx
                                                dragDeltaY = 0f
                                                haptic.performHapticFeedback(HapticFeedbackType.LongPress)
                                            }
                                        },
                                        onVerticalDrag = { change, dy ->
                                            change.consume()
                                            val curIdx = draggingIndex
                                            if (curIdx !in latestQueue.indices) return@detectVerticalDragGestures
                                            dragDeltaY += dy
                                            val visible = listState.layoutInfo.visibleItemsInfo
                                            val curInfo = visible.firstOrNull { it.index == curIdx } ?: return@detectVerticalDragGestures
                                            val centerY = curInfo.offset + curInfo.size * 0.5f + dragDeltaY
                                            val target = visible.firstOrNull { other ->
                                                other.index != curIdx && centerY >= other.offset && centerY <= other.offset + other.size
                                            }
                                            if (target != null && target.index in latestQueue.indices) {
                                                val deltaOffset = target.offset - curInfo.offset
                                                latestMove(curIdx, target.index)
                                                draggingIndex = target.index
                                                dragDeltaY -= deltaOffset
                                                haptic.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                                            }
                                        },
                                        onDragEnd = { draggingIndex = -1; dragDeltaY = 0f },
                                        onDragCancel = { draggingIndex = -1; dragDeltaY = 0f },
                                    )
                                }
                                QueueSheetRow(
                                    song = item,
                                    isCurrent = isCurrent,
                                    isPlaying = isCurrent && isPlaying,
                                    isDragged = isDragged,
                                    dragOffsetY = if (isDragged) dragDeltaY else 0f,
                                    dragHandleModifier = dragHandleMod,
                                    spec = spec,
                                    onClick = { onSelectIndex(idx) },
                                    onRemove = { onRemoveIndex(idx) },
                                    modifier = if (isDragged) Modifier.zIndex(12f) else Modifier.animateItem(),
                                )
                            }
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun QueueActionPill(
    label: String,
    spec: LiquidGlassSpec,
    onClick: () -> Unit,
) {
    Box(
        modifier = Modifier
            .clip(IosSquircleShape(99.dp))
            .background(spec.secondaryCtaBg)
            .clickable(onClick = onClick)
            .padding(horizontal = 10.dp, vertical = 5.dp),
    ) {
        Text(
            text = label,
            color = spec.secondaryCtaFg,
            fontSize = 11.5.sp,
            fontWeight = FontWeight.Medium,
        )
    }
}

@Composable
private fun QueueSheetRow(
    song: SongModel,
    isCurrent: Boolean,
    isPlaying: Boolean,
    isDragged: Boolean,
    dragOffsetY: Float,
    dragHandleModifier: Modifier,
    spec: LiquidGlassSpec,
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
    val rowShape = IosSquircleShape(13.dp)
    Row(
        modifier = modifier
            .fillMaxWidth()
            .graphicsLayer {
                translationY = dragOffsetY
                val s = if (isDragged) 1.024f else 1f
                scaleX = s
                scaleY = s
            }
            .then(if (isDragged) Modifier.shadow(12.dp, rowShape, clip = false) else Modifier)
            .clip(rowShape)
            .background(if (isDragged || isCurrent) spec.activePillBg else Color.Transparent)
            .then(if (isDragged) Modifier.border(0.8.dp, spec.inputFocusBorder, rowShape) else Modifier)
            .clickable(onClick = onClick)
            .padding(horizontal = 8.dp, vertical = 7.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Box(
            modifier = Modifier
                .size(40.dp)
                .clip(IosSquircleShape(9.dp))
                .background(spec.inputBg),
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
                    tint = spec.mutedInk,
                    modifier = Modifier.size(18.dp),
                )
            }
            if (isPlaying) {
                Box(
                    modifier = Modifier
                        .fillMaxSize()
                        .background(Color.Black.copy(alpha = 0.42f)),
                    contentAlignment = Alignment.Center,
                ) {
                    AnimatedEqualizerWave(color = Color.White, size = 14.dp)
                }
            }
        }
        Spacer(modifier = Modifier.width(10.dp))
        Column(modifier = Modifier.weight(1f)) {
            Text(
                text = song.title,
                color = spec.foregroundInk,
                fontSize = 13.5.sp,
                fontWeight = if (isCurrent) FontWeight.Bold else FontWeight.Medium,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            Text(
                text = song.artistText,
                color = spec.secondaryInk,
                fontSize = 11.5.sp,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
        }
        if (song.durationMs > 0L) {
            Text(
                text = MusicFormatters.formatDuration(song.durationMs),
                color = spec.mutedInk,
                fontSize = 11.sp,
            )
        }
        Box(
            modifier = dragHandleModifier
                .size(30.dp)
                .clip(CircleShape),
            contentAlignment = Alignment.Center,
        ) {
            Icon(
                imageVector = Icons.Rounded.DragHandle,
                contentDescription = "拖动排序",
                tint = spec.mutedInk,
                modifier = Modifier.size(17.dp),
            )
        }
        IconButton(onClick = onRemove, modifier = Modifier.size(28.dp)) {
            Icon(
                imageVector = Icons.Rounded.Close,
                contentDescription = "从队列移除",
                tint = spec.mutedInk,
                modifier = Modifier.size(15.dp),
            )
        }
    }
}
