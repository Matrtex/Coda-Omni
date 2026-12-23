// Android 正在播放页歌词子面板：智能识别中文短句居中大字排版 + 英文长句左对齐排版、一键对齐切换、上下羽化与逐字卡拉 OK 高亮。

package dev.codaomni.android.ui.nowplaying

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsDraggedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.CircleShape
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
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.graphics.BlendMode
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.CompositingStrategy
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.codaomni.android.ui.components.CodaSfGlyph
import dev.codaomni.android.ui.components.CodaSfIcon
import dev.codaomni.android.ui.components.IosSquircleShape
import dev.codaomni.android.ui.components.iosLiquidGlass
import dev.codaomni.shared.LyricCursorModel
import dev.codaomni.shared.LyricLineModel
import kotlinx.coroutines.delay
import kotlin.math.abs
import kotlin.math.floor

/** 计算歌词视觉长度以智能区分短诗意中文行与多词长行（中文字符按 1.45 宽计，英文按 1.0 计）。 */
private fun shouldDefaultCenterLyrics(lyrics: List<LyricLineModel>): Boolean {
    if (lyrics.isEmpty()) return true
    if (lyrics.any { it.isSecondaryAgent }) return false
    var sum = 0f
    var count = 0
    for (line in lyrics) {
        val text = line.text.trim()
        if (text.isEmpty()) continue
        var visualLen = 0f
        for (ch in text) {
            visualLen += if (ch.code > 0x2E80) 1.45f else 1.0f
        }
        sum += visualLen
        count++
    }
    return count > 0 && (sum / count) <= 17.5f
}

/** Apple Music 风格大字滚动歌词舞台：短句自动居中饱满排版（消除右侧大面积留白）、长句左对齐、纯净模式下自动隐藏角标工具钮。 */
@Composable
internal fun NowPlayingLyricsPanel(
    lyrics: List<LyricLineModel>,
    cursor: LyricCursorModel,
    isPlaying: Boolean,
    lyricOffsetMs: Long,
    showTools: Boolean = true,
    onAdjustLyricOffset: (Long) -> Unit,
    onSeek: (Long) -> Unit,
) {
    val listState = rememberLazyListState()
    val isUserDragging by listState.interactionSource.collectIsDraggedAsState()
    var manualFocusIndex by remember { mutableStateOf<Int?>(null) }
    var userScrollActive by remember { mutableStateOf(false) }
    var isProgrammaticScroll by remember { mutableStateOf(false) }
    var showTranslation by remember { mutableStateOf(true) }
    var offsetControlsOpen by remember { mutableStateOf(false) }

    val autoCentered = remember(lyrics) { shouldDefaultCenterLyrics(lyrics) }
    var alignOverride by remember(lyrics) { mutableStateOf<Boolean?>(null) }
    val centerAligned = alignOverride ?: autoCentered
    val hasAnyTranslation = remember(lyrics) { lyrics.any { !it.translation.isNullOrBlank() } }

    LaunchedEffect(isUserDragging) {
        if (isUserDragging) userScrollActive = true
    }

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
                val targetY = info.viewportStartOffset + viewportHeight * 0.34f
                val closest = info.visibleItemsInfo.minByOrNull { item ->
                    abs((item.offset + item.size * 0.5f) - targetY)
                }
                if (closest != null && closest.index in lyrics.indices) {
                    manualFocusIndex = closest.index
                }
            }
        }
    }

    LaunchedEffect(listState.isScrollInProgress, isUserDragging, userScrollActive, manualFocusIndex, isPlaying) {
        if (!listState.isScrollInProgress && !isUserDragging && userScrollActive && manualFocusIndex != null && isPlaying) {
            delay(3_200L)
            userScrollActive = false
            manualFocusIndex = null
            if (cursor.lineIndex in lyrics.indices) {
                isProgrammaticScroll = true
                try {
                    listState.animateScrollToItem(index = cursor.lineIndex, scrollOffset = -170)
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
                listState.animateScrollToItem(index = cursor.lineIndex, scrollOffset = -170)
            } finally {
                isProgrammaticScroll = false
            }
        }
    }

    val focusIndex = manualFocusIndex ?: cursor.lineIndex
    val activeFontSp = if (centerAligned) 32.sp else 29.sp
    val activeLineHeightSp = if (centerAligned) 42.sp else 38.sp
    val inactiveFontSp = if (centerAligned) 25.5.sp else 23.5.sp
    val inactiveLineHeightSp = if (centerAligned) 34.sp else 31.sp
    val trackingSp = if (centerAligned) 0.5.sp else 0.sp

    Box(modifier = Modifier.fillMaxSize()) {
        LazyColumn(
            state = listState,
            modifier = Modifier
                .fillMaxSize()
                .graphicsLayer(compositingStrategy = CompositingStrategy.Offscreen)
                .drawWithContent {
                    drawContent()
                    drawRect(
                        brush = Brush.verticalGradient(
                            0.0f to Color.Transparent,
                            0.10f to Color.Black,
                            0.84f to Color.Black,
                            1.0f to Color.Transparent,
                        ),
                        blendMode = BlendMode.DstIn,
                    )
                },
            contentPadding = PaddingValues(top = 68.dp, bottom = 156.dp, start = 4.dp, end = 4.dp),
            verticalArrangement = Arrangement.spacedBy(22.dp),
        ) {
            if (lyrics.isEmpty()) {
                item {
                    Text(
                        text = "暂无同步歌词",
                        color = Color.White.copy(alpha = 0.60f),
                        fontSize = 22.sp,
                        fontWeight = FontWeight.Bold,
                        textAlign = TextAlign.Center,
                        modifier = Modifier.fillMaxWidth().padding(top = 64.dp),
                    )
                }
            } else {
                itemsIndexed(lyrics) { idx, line ->
                    val isFocused = idx == focusIndex
                    val isSingingActive = idx == cursor.lineIndex && manualFocusIndex == null
                    val dist = if (focusIndex >= 0) abs(idx - focusIndex) else idx
                    val blurDp = if (isFocused) 0.dp else (dist * 1.45f).coerceAtMost(5.5f).dp
                    val lineAlpha = when (dist) {
                        0 -> 1.0f
                        1 -> 0.48f
                        2 -> 0.30f
                        3 -> 0.18f
                        else -> 0.10f
                    }
                    val align = when {
                        line.isSecondaryAgent -> TextAlign.End
                        centerAligned -> TextAlign.Center
                        else -> TextAlign.Start
                    }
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
                            .padding(vertical = 3.dp),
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
                                    withStyle(SpanStyle(color = Color.White.copy(alpha = if (frac >= 0.52f) 0.88f else 0.64f))) {
                                        append(fullText[nextIdx])
                                    }
                                    nextIdx++
                                    if (nextIdx < totalChars && frac >= 0.65f) {
                                        withStyle(SpanStyle(color = Color.White.copy(alpha = 0.60f))) {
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
                                fontSize = activeFontSp,
                                lineHeight = activeLineHeightSp,
                                letterSpacing = trackingSp,
                                fontWeight = FontWeight.Bold,
                                textAlign = align,
                                modifier = Modifier.fillMaxWidth(),
                            )
                        } else {
                            Text(
                                text = line.text,
                                color = Color.White,
                                fontSize = if (isFocused) activeFontSp else inactiveFontSp,
                                lineHeight = if (isFocused) activeLineHeightSp else inactiveLineHeightSp,
                                letterSpacing = trackingSp,
                                fontWeight = FontWeight.Bold,
                                textAlign = align,
                                modifier = Modifier.fillMaxWidth(),
                            )
                        }
                        if (!line.romanization.isNullOrBlank()) {
                            Text(
                                text = line.romanization!!,
                                color = Color.White.copy(alpha = 0.72f),
                                fontSize = 12.sp,
                                textAlign = align,
                                modifier = Modifier.fillMaxWidth().padding(top = 2.dp),
                            )
                        }
                        if (showTranslation && !line.translation.isNullOrBlank()) {
                            Text(
                                text = line.translation!!,
                                color = Color.White.copy(alpha = if (isFocused) 0.84f else 0.64f),
                                fontSize = if (isFocused) 16.sp else 14.sp,
                                fontWeight = FontWeight.Medium,
                                lineHeight = 22.sp,
                                textAlign = align,
                                modifier = Modifier.fillMaxWidth().padding(top = 4.dp),
                            )
                        }
                    }
                }
            }
        }

        // 歌词视口底部悬浮角标：仅在播控展开态浮现，纯净专注歌词模式下完全隐退不遮挡歌词
        AnimatedVisibility(
            visible = showTools,
            enter = fadeIn(),
            exit = fadeOut(),
            modifier = Modifier
                .align(Alignment.BottomCenter)
                .fillMaxWidth()
                .padding(bottom = 6.dp),
        ) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.SpaceBetween,
            ) {
            if (hasAnyTranslation) {
                Box(
                    modifier = Modifier
                        .size(34.dp)
                        .then(
                            if (showTranslation) {
                                Modifier.clip(CircleShape).background(Color.White.copy(alpha = 0.90f))
                            } else {
                                Modifier.iosLiquidGlass(cornerRadius = 99.dp, tintAlpha = 0.22f, elevation = 4.dp, isLight = false)
                            },
                        )
                        .clickable { showTranslation = !showTranslation },
                    contentAlignment = Alignment.Center,
                ) {
                    CodaSfIcon(
                        glyph = CodaSfGlyph.Translate,
                        contentDescription = "切换歌词翻译",
                        tint = if (showTranslation) Color(0xFF14151B) else Color.White,
                        size = 16.dp,
                    )
                }
            } else {
                Spacer(modifier = Modifier.size(34.dp))
            }

            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(6.dp),
            ) {
                AnimatedVisibility(visible = offsetControlsOpen, enter = fadeIn(), exit = fadeOut()) {
                    Row(
                        modifier = Modifier
                            .iosLiquidGlass(cornerRadius = 99.dp, tintAlpha = 0.24f, elevation = 4.dp, isLight = false)
                            .padding(horizontal = 8.dp, vertical = 4.dp),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(6.dp),
                    ) {
                        Text(
                            text = "-0.5s",
                            color = Color.White,
                            fontSize = 11.sp,
                            fontWeight = FontWeight.SemiBold,
                            maxLines = 1,
                            softWrap = false,
                            modifier = Modifier
                                .clip(IosSquircleShape(99.dp))
                                .clickable { onAdjustLyricOffset(-500L) }
                                .padding(horizontal = 5.dp, vertical = 2.dp),
                        )
                        Text(
                            text = "%.1fs".format(lyricOffsetMs / 1000.0),
                            color = Color.White.copy(alpha = 0.78f),
                            fontSize = 10.5.sp,
                            maxLines = 1,
                            softWrap = false,
                        )
                        Text(
                            text = "+0.5s",
                            color = Color.White,
                            fontSize = 11.sp,
                            fontWeight = FontWeight.SemiBold,
                            maxLines = 1,
                            softWrap = false,
                            modifier = Modifier
                                .clip(IosSquircleShape(99.dp))
                                .clickable { onAdjustLyricOffset(500L) }
                                .padding(horizontal = 5.dp, vertical = 2.dp),
                        )
                    }
                }

                Box(
                    modifier = Modifier
                        .size(34.dp)
                        .iosLiquidGlass(cornerRadius = 99.dp, tintAlpha = 0.22f, elevation = 4.dp, isLight = false)
                        .clickable { alignOverride = !centerAligned },
                    contentAlignment = Alignment.Center,
                ) {
                    CodaSfIcon(
                        glyph = if (centerAligned) CodaSfGlyph.AlignCenter else CodaSfGlyph.AlignLeft,
                        contentDescription = "切换歌词对齐",
                        tint = Color.White,
                        size = 15.dp,
                    )
                }

                Box(
                    modifier = Modifier
                        .size(34.dp)
                        .then(
                            if (offsetControlsOpen || lyricOffsetMs != 0L) {
                                Modifier.clip(CircleShape).background(Color.White.copy(alpha = 0.90f))
                            } else {
                                Modifier.iosLiquidGlass(cornerRadius = 99.dp, tintAlpha = 0.22f, elevation = 4.dp, isLight = false)
                            },
                        )
                        .clickable { offsetControlsOpen = !offsetControlsOpen },
                    contentAlignment = Alignment.Center,
                ) {
                    CodaSfIcon(
                        glyph = CodaSfGlyph.Sliders,
                        contentDescription = "调整歌词偏移",
                        tint = if (offsetControlsOpen || lyricOffsetMs != 0L) Color(0xFF14151B) else Color.White,
                        size = 15.dp,
                    )
                }
            }
            }
        }
    }
}
