// Android 正在播放页高质感待播队列子面板：封面缩略图、动效声波、手柄按住拖动实时重排、循环模式与清空控制。

package dev.codaomni.android.ui.nowplaying

import dev.codaomni.android.ui.components.LiquidGlassOrbButton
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
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.wrapContentWidth
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.zIndex
import dev.codaomni.android.LocalPane
import dev.codaomni.android.ui.components.AnimatedEqualizerWave
import dev.codaomni.android.ui.components.CodaSfGlyph
import dev.codaomni.android.ui.components.CodaSfIcon
import dev.codaomni.android.ui.components.IOS27_ACCENT_RED
import dev.codaomni.android.ui.components.IosSquircleShape
import dev.codaomni.android.ui.components.LiquidGlassOpticalParams
import dev.codaomni.android.ui.components.LiquidGlassSpec
import dev.codaomni.android.ui.components.LocalGlassSpec
import dev.codaomni.android.ui.components.QueueHeader
import dev.codaomni.android.ui.components.drawSoftCapsuleAmbientShadow
import dev.codaomni.android.ui.components.iosLiquidGlass
import dev.codaomni.shared.MusicFormatters
import dev.codaomni.shared.SongModel

/** 待播队列独立上浮清透液态玻璃浮层：严格复用播放胶囊同套液态玻璃材质（无死黑遮底、无灰框割裂），仅关闭队列不退出播放大屏。 */
@Composable
internal fun BoxScope.NowPlayingQueueOverlay(
    visible: Boolean,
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
    val split = LocalPane.current.landscapePlayer
    AnimatedVisibility(visible = visible && !split, enter = fadeIn(tween(180)), exit = fadeOut(tween(180))) {
        Box(
            modifier = Modifier
                .fillMaxSize()
                .background(Color.Black.copy(alpha = 0.16f))
                .clickable(interactionSource = remember { MutableInteractionSource() }, indication = null, onClick = onClose),
        )
    }

    AnimatedVisibility(
        visible = visible,
        modifier = Modifier.align(Alignment.BottomCenter),
        enter = slideInVertically(spring(dampingRatio = 0.84f, stiffness = 360f)) { it / 2 } + fadeIn(tween(180)),
        exit = slideOutVertically(tween(210)) { it / 2 } + fadeOut(tween(150)),
    ) {
        // 横屏分栏沿用沉浸式深色舞台，竖屏队列随应用主题切换玻璃和文字。
        val panel = if (split) LiquidGlassSpec.Dark else LocalGlassSpec.current
        CompositionLocalProvider(LocalGlassSpec provides panel) {
            Box(
                modifier = Modifier
                    .fillMaxWidth()
                    .fillMaxSize(if (split || LocalPane.current.short) 1f else 0.78f)
                    .safeDrawingPadding()
                    .then(if (split) Modifier.wrapContentWidth(Alignment.End).fillMaxWidth(0.54f) else Modifier)
                    .padding(horizontal = 12.dp, vertical = 10.dp)
                    .drawBehind {
                        drawSoftCapsuleAmbientShadow(
                            left = 0f,
                            top = 0f,
                            width = size.width,
                            height = size.height,
                            cornerRadius = 28.dp.toPx(),
                            isLight = panel.isLight,
                        )
                    }
                    .iosLiquidGlass(
                        cornerRadius = 28.dp,
                        tintAlpha = LiquidGlassOpticalParams.unifiedRequestedTint(isLight = panel.isLight),
                        elevation = 18.dp,
                        isLight = panel.isLight,
                        blurRadius = LiquidGlassOpticalParams.unifiedBlurRadiusDp(isLight = panel.isLight),
                    )
                    .clickable(interactionSource = remember { MutableInteractionSource() }, indication = null, onClick = {})
                    .padding(horizontal = 16.dp, vertical = 12.dp),
            ) {
                Column(modifier = Modifier.fillMaxSize()) {
                    NowPlayingQueuePanel(
                        queue = queue,
                        currentQueueIndex = currentQueueIndex,
                        isPlaying = isPlaying,
                        loopModeLabel = loopModeLabel,
                        onCycleLoopMode = onCycleLoopMode,
                        onClearQueue = onClearQueue,
                        onSelectQueueIndex = onSelectQueueIndex,
                        onMoveQueueIndex = onMoveQueueIndex,
                        onRemoveQueueIndex = onRemoveQueueIndex,
                        onClose = onClose,
                    )
                }
            }
        }
    }
}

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
    val panel = dev.codaomni.android.ui.components.LocalGlassSpec.current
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

    QueueHeader(
        "待播队列", queue.size, panel, loopModeLabel, onCycleLoopMode, onClearQueue,
        CodaSfGlyph.ChevronDown, "收起队列", onClose,
        Modifier.pointerInput(Unit) {
            var totalDy = 0f
            detectVerticalDragGestures(
                onDragStart = { totalDy = 0f },
                onVerticalDrag = { _, dy -> if (dy > 0) totalDy += dy },
                onDragEnd = { if (totalDy > 90f) onClose() },
            )
        },
    )

    HorizontalDivider(color = panel.activeAccent.copy(alpha = 0.12f), thickness = 0.7.dp)
    Spacer(modifier = Modifier.height(6.dp))

    if (queue.isEmpty()) {
        Box(
            modifier = Modifier
                .weight(1f)
                .fillMaxWidth(),
            contentAlignment = Alignment.Center,
        ) {
            Column(horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(8.dp)) {
                CodaSfIcon(
                    glyph = CodaSfGlyph.MusicNote,
                    tint = panel.activeAccent.copy(alpha = 0.42f),
                    size = 32.dp,
                )
                Text("待播队列暂无歌曲", color = panel.secondaryInk, fontSize = 14.sp)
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
            verticalArrangement = Arrangement.spacedBy(0.dp),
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
    val panel = dev.codaomni.android.ui.components.LocalGlassSpec.current
    val thumb = dev.codaomni.android.ui.components.rememberCachedArtwork(
        song.coverUrl, song.songKey, referer = song.coverReferer,
    )
    val accentRed = if (panel.isLight) Color(0xFFE52240) else IOS27_ACCENT_RED

    // 彻底去掉当前播放行的孤立灰底框：整表通透统一，仅靠珊瑚红歌名 + 封面白色动态三柱音浪标识当前播放
    val rowShape = IosSquircleShape(12.dp)
    val rowBg = if (isDragged) {
        if (panel.isLight) Color(0xE8F4F6FA) else Color(0xB8202430)
    } else {
        Color.Transparent
    }
    Column(modifier = modifier.fillMaxWidth()) {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .graphicsLayer {
                    translationY = dragOffsetY
                    val s = if (isDragged) 1.024f else 1f
                    scaleX = s
                    scaleY = s
                }
                .then(
                    if (isDragged) {
                        Modifier.shadow(14.dp, rowShape, clip = false, spotColor = Color.Black.copy(alpha = 0.55f))
                    } else {
                        Modifier
                    },
                )
                .clip(rowShape)
                .background(rowBg)
                .then(
                    if (isDragged) {
                        Modifier.border(0.75.dp, panel.inputFocusBorder, rowShape)
                    } else {
                        Modifier
                    },
                )
                .clickable(onClick = onClick)
                .padding(start = 8.dp, end = 2.dp, top = 8.dp, bottom = 8.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Box(
                modifier = Modifier
                    .size(44.dp)
                    .clip(IosSquircleShape(9.dp))
                    .background(panel.inputBg),
                contentAlignment = Alignment.Center,
            ) {
                if (thumb != null) {
                    Image(
                        bitmap = thumb,
                        contentDescription = song.title,
                        contentScale = ContentScale.Crop,
                        modifier = Modifier.fillMaxSize(),
                    )
                } else {
                    CodaSfIcon(
                        glyph = CodaSfGlyph.MusicNote,
                        tint = panel.mutedInk,
                        size = 18.dp,
                    )
                }
                if (isCurrent) {
                    Box(
                        modifier = Modifier
                            .fillMaxSize()
                            .background(Color.Black.copy(alpha = 0.42f)),
                        contentAlignment = Alignment.Center,
                    ) {
                        AnimatedEqualizerWave(
                            color = Color.White,
                            size = 15.dp,
                            animated = isPlaying,
                        )
                    }
                }
            }

            Spacer(modifier = Modifier.width(12.dp))

            Column(modifier = Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                Text(
                    text = song.title,
                    color = if (isCurrent) accentRed else panel.foregroundInk,
                    fontWeight = if (isCurrent) FontWeight.SemiBold else FontWeight.Medium,
                    fontSize = 14.5.sp,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                Text(
                    text = song.artistText,
                    color = panel.secondaryInk,
                    fontSize = 12.sp,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }

            if (song.durationMs > 0L && LocalPane.current.width >= 360.dp * LocalDensity.current.fontScale) {
                Text(
                    text = MusicFormatters.formatDuration(song.durationMs),
                    color = panel.mutedInk,
                    fontSize = 11.5.sp,
                    modifier = Modifier.padding(horizontal = 4.dp),
                )
            }

            // 拖动排序手柄（按住即刻上下拖动重排队列）
            Box(
                modifier = dragHandleModifier
                    .semantics { contentDescription = "按住拖动排序" }
                    .size(44.dp)
                    .clip(CircleShape),
                contentAlignment = Alignment.Center,
            ) {
                CodaSfIcon(
                    glyph = CodaSfGlyph.DragHandle,
                    tint = panel.mutedInk.copy(alpha = if (isDragged) 0.96f else 0.72f),
                    size = 15.dp,
                )
            }

            LiquidGlassOrbButton(30.dp, onRemove, isLight = panel.isLight, touchSize = 44.dp) {
                CodaSfIcon(
                    glyph = CodaSfGlyph.Close,
                    tint = panel.mutedInk,
                    size = 13.dp,
                    contentDescription = "从队列移除",
                )
            }
        }
        if (!isDragged) {
            HorizontalDivider(
                modifier = Modifier.padding(start = 64.dp, end = 8.dp),
                color = panel.dividerColor.copy(alpha = 0.60f),
                thickness = 0.5.dp,
            )
        }
    }
}
