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
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.IconButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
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
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.zIndex
import dev.codaomni.android.LocalPane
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
                        .fillMaxHeight(if (LocalPane.current.short) 1f else 0.78f)
                        .safeDrawingPadding()
                        .padding(horizontal = 12.dp, vertical = 12.dp)
                        .drawBehind {
                            drawSoftCapsuleAmbientShadow(
                                left = 0f,
                                top = 0f,
                                width = size.width,
                                height = size.height,
                                cornerRadius = 28.dp.toPx(),
                                isLight = isLight,
                            )
                        }
                        .iosLiquidGlass(
                            cornerRadius = 28.dp,
                            tintAlpha = LiquidGlassOpticalParams.unifiedRequestedTint(isLight),
                            elevation = 18.dp,
                            isLight = isLight,
                            blurRadius = LiquidGlassOpticalParams.unifiedBlurRadiusDp(isLight),
                        )
                        .clickable(
                            interactionSource = remember { MutableInteractionSource() },
                            indication = null,
                            onClick = {},
                        ),
                ) {
                    QueueHeader(
                        "播放列表", queue.size, spec, loopModeLabel, onCycleLoopMode, onClearQueue,
                        CodaSfGlyph.Close, "关闭播放列表", onDismiss,
                        Modifier.padding(start = 18.dp, end = 10.dp, top = 8.dp, bottom = 6.dp),
                    )
                    HorizontalDivider(color = spec.dividerColor, thickness = 0.7.dp)

                    if (queue.isEmpty()) {
                        Column(
                            modifier = Modifier
                                .fillMaxSize()
                                .verticalScroll(rememberScrollState())
                                .padding(horizontal = 28.dp, vertical = 16.dp),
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
                                CodaSfIcon(
                                    glyph = CodaSfGlyph.MusicNote,
                                    tint = spec.mutedInk,
                                    size = 24.dp,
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

// 两个队列入口采用相同的操作顺序，窄屏和大字体下把操作移到第二行。
@Composable
internal fun QueueHeader(
    title: String,
    count: Int,
    spec: LiquidGlassSpec,
    mode: String,
    cycle: () -> Unit,
    clear: () -> Unit,
    icon: CodaSfGlyph,
    closeLabel: String,
    close: () -> Unit,
    modifier: Modifier = Modifier,
) {
    BoxWithConstraints(modifier.fillMaxWidth()) {
        val stacked = maxWidth < with(LocalDensity.current) { 312.sp.toDp() }
        val actions: @Composable () -> Unit = {
            QueueActionPill(mode, spec, cycle)
            if (count > 0) QueueActionPill("清空", spec, clear)
        }
        Column {
            Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                Row(Modifier.weight(1f), verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    Text(title, Modifier.weight(1f, fill = false), color = spec.foregroundInk,
                        style = PanelTypography.title, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    Text("$count 首", color = spec.mutedInk, style = PanelTypography.value, maxLines = 1)
                }
                if (!stacked) actions()
                IconButton(onClick = close) {
                    Box(
                        Modifier
                            .size(32.dp)
                            .iosLiquidGlass(
                                cornerRadius = 99.dp,
                                tintAlpha = LiquidGlassOpticalParams.unifiedRequestedTint(spec.isLight),
                                elevation = 6.dp,
                                isLight = spec.isLight,
                                blurRadius = LiquidGlassOpticalParams.unifiedBlurRadiusDp(spec.isLight),
                            ),
                        contentAlignment = Alignment.Center,
                    ) {
                        CodaSfIcon(icon, tint = spec.foregroundInk, size = 15.dp, contentDescription = closeLabel)
                    }
                }
            }
            if (stacked) Row { actions() }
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
            .heightIn(min = 48.dp)
            .clickable(onClick = onClick)
            .padding(horizontal = 3.dp, vertical = 7.dp)
            .iosLiquidGlass(
                cornerRadius = 99.dp,
                tintAlpha = LiquidGlassOpticalParams.unifiedRequestedTint(spec.isLight),
                elevation = 6.dp,
                isLight = spec.isLight,
                blurRadius = LiquidGlassOpticalParams.unifiedBlurRadiusDp(spec.isLight),
            )
            .padding(horizontal = 11.dp, vertical = 5.5.dp),
        contentAlignment = Alignment.Center,
    ) {
        Text(
            text = label,
            color = spec.foregroundInk.copy(alpha = 0.92f),
            fontSize = 11.5.sp,
            fontWeight = FontWeight.Medium,
            maxLines = 1,
            softWrap = false,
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
    val thumb = dev.codaomni.android.ui.components.rememberCachedArtwork(
        song.coverUrl, song.songKey, referer = song.coverReferer,
    )
    val accentRed = if (spec.isLight) Color(0xFFE52240) else IOS27_ACCENT_RED
    val rowShape = IosSquircleShape(12.dp)
    val highlightBg = if (isDragged) {
        if (spec.isLight) Color(0xE8F4F5F9) else Color(0xB8222532)
    } else {
        Color.Transparent
    }
    Column(modifier = modifier.fillMaxWidth()) {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .graphicsLayer {
                    translationY = dragOffsetY
                    val s = if (isDragged) 1.022f else 1f
                    scaleX = s
                    scaleY = s
                }
                .then(if (isDragged) Modifier.shadow(12.dp, rowShape, clip = false) else Modifier)
                .clip(rowShape)
                .background(highlightBg)
                .then(if (isDragged) Modifier.border(0.75.dp, spec.inputFocusBorder, rowShape) else Modifier)
                .clickable(onClick = onClick)
                .padding(start = 8.dp, end = 4.dp, top = 7.dp, bottom = 7.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Box(
                modifier = Modifier
                    .size(42.dp)
                    .clip(IosSquircleShape(9.dp))
                    .background(spec.inputBg),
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
                        tint = spec.mutedInk,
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
            Spacer(modifier = Modifier.width(11.dp))
            Column(modifier = Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                Text(
                    text = song.title,
                    color = if (isCurrent) accentRed else spec.foregroundInk,
                    fontSize = 14.sp,
                    fontWeight = if (isCurrent) FontWeight.SemiBold else FontWeight.Medium,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                Text(
                    text = song.artistText,
                    color = spec.secondaryInk,
                    fontSize = 12.sp,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
            if (song.durationMs > 0L && LocalPane.current.width >= 360.dp * LocalDensity.current.fontScale) {
                Text(
                    text = MusicFormatters.formatDuration(song.durationMs),
                    color = spec.mutedInk,
                    fontSize = 11.5.sp,
                    modifier = Modifier.padding(end = 2.dp),
                )
            }
            Box(
                modifier = dragHandleModifier
                    .semantics { contentDescription = "拖动排序" }
                    .size(48.dp)
                    .clip(CircleShape),
                contentAlignment = Alignment.Center,
            ) {
                CodaSfIcon(
                    glyph = CodaSfGlyph.DragHandle,
                    tint = spec.mutedInk.copy(alpha = if (isDragged) 0.95f else 0.72f),
                    size = 15.dp,
                )
            }
            IconButton(onClick = onRemove, modifier = Modifier.size(48.dp)) {
                CodaSfIcon(
                    glyph = CodaSfGlyph.Close,
                    tint = spec.mutedInk,
                    size = 13.dp,
                    contentDescription = "从队列移除",
                )
            }
        }
        if (!isDragged) {
            HorizontalDivider(
                modifier = Modifier.padding(start = 61.dp, end = 12.dp),
                color = spec.dividerColor.copy(alpha = 0.55f),
                thickness = 0.5.dp,
            )
        }
    }
}
