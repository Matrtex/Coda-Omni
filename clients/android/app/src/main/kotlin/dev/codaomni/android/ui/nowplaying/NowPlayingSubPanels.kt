// Android 正在播放页 Apple Music 级大字歌词舞台：视口比例黄金焦带、水波级联弹簧滚动、触控即清光学景深与折叠工具角标。

package dev.codaomni.android.ui.nowplaying

import androidx.compose.runtime.compositionLocalOf
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.CubicBezierEasing
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.animateScrollBy
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.interaction.collectIsDraggedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.graphics.BlendMode
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.CompositingStrategy
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.codaomni.android.ui.components.CodaSfGlyph
import dev.codaomni.android.ui.components.CodaSfIcon
import dev.codaomni.android.ui.components.IosSquircleShape
import dev.codaomni.android.ui.components.iosLiquidGlass
import dev.codaomni.shared.LyricCursorModel
import dev.codaomni.shared.LyricLineModel
import dev.codaomni.shared.LyricParser
import dev.codaomni.shared.LyricStatus
import kotlin.math.abs
import kotlin.math.roundToInt
import kotlinx.coroutines.delay

private val AppleScrollEase = CubicBezierEasing(0.22f, 1.0f, 0.36f, 1.0f)

// 规范定稿：歌词默认严格采用统一左对齐（Apple Music 风格），仅在用户手动切换时才切居中。
internal const val DEFAULT_LYRICS_CENTER_ALIGNED = false

// 横竖舞台切换会更换组合位置，手动浏览进度和行对齐选择随歌曲保留。
internal class LyricViewport {
    val list = LazyListState()
    val focus = mutableStateOf<Int?>(null)
    val browsing = mutableStateOf(false)
    val translation = mutableStateOf(true)
    val alignment = mutableStateOf<Boolean?>(null)
}

internal val LocalLyricViewport = compositionLocalOf<LyricViewport?> { null }

/** Apple Music 风格大字滚动歌词舞台：视口比例黄金焦带、等字号零重排 GPU 缩放、水波级联弹簧与触控即清景深。 */
@Composable
internal fun NowPlayingLyricsPanel(
    lyrics: List<LyricLineModel>,
    status: LyricStatus,
    cursor: LyricCursorModel,
    isPlaying: Boolean,
    lyricOffsetMs: Long,
    positionMs: Long = -1L,
    onAdjustLyricOffset: (Long) -> Unit,
    onSeek: (Long) -> Unit,
    showInlineTools: Boolean = true,
    onExitLyrics: (() -> Unit)? = null,
) {
    val density = LocalDensity.current
    val viewport = LocalLyricViewport.current ?: remember(lyrics) { LyricViewport() }
    val listState = viewport.list
    val isUserDragging by listState.interactionSource.collectIsDraggedAsState()
    var viewportHeightPx by remember { mutableIntStateOf(0) }
    var manualFocusIndex by viewport.focus
    var userScrollActive by viewport.browsing
    var isProgrammaticScroll by remember { mutableStateOf(false) }
    var hasInitialPositioned by remember(lyrics) { mutableStateOf(false) }
    var lastAutoScrolledIndex by remember(lyrics) { mutableIntStateOf(-1) }
    var waveNonce by remember(lyrics) { mutableIntStateOf(0) }
    var waveTargetIndex by remember(lyrics) { mutableIntStateOf(-1) }
    var waveStepDelta by remember(lyrics) { mutableIntStateOf(0) }
    var showTranslation by viewport.translation
    var offsetControlsOpen by remember { mutableStateOf(false) }

    var alignOverride by viewport.alignment
    val centerAligned = alignOverride ?: DEFAULT_LYRICS_CENTER_ALIGNED
    val hasAnyTranslation = remember(lyrics) { lyrics.any { !it.translation.isNullOrBlank() } }
    val resolvedPlaybackFocus = remember(lyrics, cursor.lineIndex, positionMs, lyricOffsetMs) {
        LyricParser.resolveFocusIndex(lyrics, cursor.lineIndex, positionMs, lyricOffsetMs)
    }

    // 黄金聚焦带：位于视口顶部 27% 处（严格按真实屏幕高度比例适配所有 DPI，告别硬编码像素偏移）
    val focalOffsetPx = remember(viewportHeightPx, density) {
        if (viewportHeightPx > 0) (viewportHeightPx * 0.27f).roundToInt()
        else with(density) { 128.dp.roundToPx() }
    }
    val topPadDp = remember(viewportHeightPx, density) {
        with(density) { (if (viewportHeightPx > 0) viewportHeightPx * 0.24f else 110.dp.toPx()).toDp().coerceIn(72.dp, 180.dp) }
    }
    val bottomPadDp = remember(viewportHeightPx, density) {
        with(density) { (if (viewportHeightPx > 0) viewportHeightPx * 0.73f else 180.dp.toPx()).toDp().coerceAtLeast(100.dp) }
    }

    // LazyColumn 的项坐标不含顶部留白，手动与自动定位使用同一个基准。
    val focalInList = focalOffsetPx - with(density) { topPadDp.roundToPx() }
    suspend fun scrollLineToFocal(targetIdx: Int, instant: Boolean) {
        if (targetIdx !in lyrics.indices) return
        val layoutInfo = listState.layoutInfo
        val visibleTarget = layoutInfo.visibleItemsInfo.firstOrNull { it.index == targetIdx }
        isProgrammaticScroll = true
        try {
            if (instant) {
                listState.scrollToItem(index = targetIdx, scrollOffset = -focalInList)
            } else if (visibleTarget != null) {
                val delta = (visibleTarget.offset - focalInList).toFloat()
                if (abs(delta) > 2f) {
                    listState.animateScrollBy(
                        value = delta,
                        animationSpec = tween(durationMillis = 600, easing = AppleScrollEase),
                    )
                }
            } else {
                val firstVisible = layoutInfo.visibleItemsInfo.firstOrNull()?.index ?: 0
                if (abs(targetIdx - firstVisible) > 10) {
                    listState.scrollToItem(index = targetIdx, scrollOffset = -focalInList)
                } else {
                    listState.animateScrollToItem(index = targetIdx, scrollOffset = -focalInList)
                }
            }
        } finally {
            isProgrammaticScroll = false
        }
    }

    LaunchedEffect(isUserDragging) {
        if (isUserDragging) userScrollActive = true
    }

    LaunchedEffect(listState, lyrics.size, focalOffsetPx) {
        snapshotFlow {
            Triple(
                listState.isScrollInProgress,
                listState.firstVisibleItemIndex,
                listState.firstVisibleItemScrollOffset,
            )
        }.collect { (scrolling, _, _) ->
            if ((isUserDragging || (scrolling && userScrollActive)) && !isProgrammaticScroll && lyrics.isNotEmpty()) {
                val info = listState.layoutInfo
                val targetY = info.viewportStartOffset + focalOffsetPx.toFloat()
                val closest = info.visibleItemsInfo.minByOrNull { item ->
                    abs((item.offset + item.size * 0.35f) - targetY)
                }
                if (closest != null && closest.index in lyrics.indices) {
                    manualFocusIndex = closest.index
                }
            }
        }
    }

    // 停止手动滑动 2.8 秒后丝滑弹回正在演唱行并重新合拢光学景深
    val currentIndex by rememberUpdatedState(resolvedPlaybackFocus)
    LaunchedEffect(listState.isScrollInProgress, isUserDragging, userScrollActive, manualFocusIndex, isPlaying) {
        if (!listState.isScrollInProgress && !isUserDragging && userScrollActive && isPlaying && lyrics.firstOrNull()?.synced == true) {
            delay(2_800L)
            userScrollActive = false
            manualFocusIndex = null
            if (currentIndex in lyrics.indices) {
                lastAutoScrolledIndex = currentIndex
                scrollLineToFocal(currentIndex, instant = false)
            }
        }
    }

    // 首次进入歌词页或切换曲目时立即精准落位，切句时触发 Apple Music 水波级联与丝滑缓出滚动
    val geometry = remember(viewportHeightPx, lyricOffsetMs, showTranslation, centerAligned) { Any() }
    var layoutKey by remember { mutableStateOf<Any?>(null) }
    LaunchedEffect(resolvedPlaybackFocus, lyrics, geometry) {
        if (layoutKey != geometry) {
            layoutKey = geometry
            hasInitialPositioned = false
        }
        val targetIdx = resolvedPlaybackFocus.takeIf { it in lyrics.indices } ?: if (lyrics.isNotEmpty()) 0 else -1
        if (targetIdx < 0 || viewportHeightPx <= 0) return@LaunchedEffect
        if (manualFocusIndex != null || userScrollActive) return@LaunchedEffect

        if (!hasInitialPositioned) {
            hasInitialPositioned = true
            lastAutoScrolledIndex = targetIdx
            scrollLineToFocal(targetIdx, instant = true)
            return@LaunchedEffect
        }
        val prevIdx = lastAutoScrolledIndex
        if (targetIdx == prevIdx) return@LaunchedEffect
        lastAutoScrolledIndex = targetIdx

        val step = targetIdx - prevIdx
        if (step in 1..3 && isPlaying) {
            waveTargetIndex = targetIdx
            waveStepDelta = step
            waveNonce += 1
        }
        scrollLineToFocal(targetIdx, instant = !isPlaying || step !in 1..3)
    }

    val focusIndex = manualFocusIndex ?: resolvedPlaybackFocus
    val isBrowsingClear = userScrollActive || isUserDragging
    // 严格对齐 iOS Apple Music 歌词排版：主字号 29sp（约 28~30sp）、句内紧凑行高 35sp（~1.21x），配合行间 26dp 充足呼吸感
    val baseFontSp = if (centerAligned) 28.5.sp else 29.sp
    val baseLineHeightSp = if (centerAligned) 34.5.sp else 35.sp
    val trackingSp = 0.sp

    val reserveTools = showInlineTools && lyrics.firstOrNull()?.synced == true &&
        dev.codaomni.android.LocalPane.current.landscapePlayer
    val exitLyrics by rememberUpdatedState(onExitLyrics)
    Box(
        modifier = Modifier
            .fillMaxSize()
            .then(
                if (onExitLyrics != null) {
                    Modifier.pointerInput(Unit) {
                        detectTapGestures(onTap = { exitLyrics?.invoke() })
                    }
                } else {
                    Modifier
                },
            ),
    ) {
        LazyColumn(
            state = listState,
            modifier = Modifier
                .fillMaxSize()
                .padding(bottom = if (reserveTools) 44.dp else 0.dp)
                .onSizeChanged { viewportHeightPx = it.height }
                .graphicsLayer(compositingStrategy = CompositingStrategy.Offscreen)
                .drawWithContent {
                    drawContent()
                    drawRect(
                        brush = Brush.verticalGradient(
                            0.0f to Color.Transparent,
                            0.08f to Color.Black,
                            0.84f to Color.Black,
                            1.0f to Color.Transparent,
                        ),
                        blendMode = BlendMode.DstIn,
                    )
                },
            // 左缘与上方小封面严丝合缝对齐（外层已有 24dp 安全边距），右侧预留额外 22dp 缩放安全余量，确保长英文绝不贴边
            contentPadding = PaddingValues(top = topPadDp, bottom = bottomPadDp, start = 0.dp, end = 22.dp),
            verticalArrangement = Arrangement.spacedBy(0.dp),
        ) {
            if (lyrics.isEmpty()) {
                item {
                    Text(
                        text = status.message,
                        color = Color.White.copy(alpha = 0.60f),
                        fontSize = 22.sp,
                        fontWeight = FontWeight.Bold,
                        textAlign = if (centerAligned) TextAlign.Center else TextAlign.Start,
                        modifier = Modifier.fillMaxWidth(),
                    )
                }
            } else {
                itemsIndexed(lyrics, key = { i, item -> "${i}_${item.startMs}" }) { idx, line ->
                    val isBackingActive = manualFocusIndex == null &&
                        LyricParser.isBackingActive(line, positionMs, lyricOffsetMs)
                    AppleMusicLyricRow(
                        idx = idx,
                        line = line,
                        focusIndex = focusIndex,
                        isSingingActive = idx == resolvedPlaybackFocus && manualFocusIndex == null,
                        isBackingActive = isBackingActive,
                        isBrowsingClear = isBrowsingClear,
                        isPlaying = isPlaying,
                        cursor = cursor,
                        positionMs = positionMs,
                        lyricOffsetMs = lyricOffsetMs,
                        centerAligned = centerAligned,
                        showTranslation = showTranslation,
                        baseFontSp = baseFontSp,
                        baseLineHeightSp = baseLineHeightSp,
                        trackingSp = trackingSp,
                        waveNonce = waveNonce,
                        waveTargetIndex = waveTargetIndex,
                        waveStepDelta = waveStepDelta,
                        onTap = {
                            // 主动滚动浏览态点击任意同步句跳转进度；正常听歌态单击歌词页任意处顺滑退回封面大屏（与点封面进歌词对称）
                            if (exitLyrics != null && !isBrowsingClear) {
                                exitLyrics?.invoke()
                            } else {
                                userScrollActive = false
                                manualFocusIndex = null
                                if (line.synced) onSeek((line.startMs - lyricOffsetMs).coerceAtLeast(0L))
                            }
                        },
                    )
                }
            }
        }

        // 歌词视口底部悬浮角标：沉浸纯歌词态由右上角环形黏球菜单接管，独立预览/测试模式保留内联入口
        AnimatedVisibility(
            visible = showInlineTools && lyrics.firstOrNull()?.synced == true,
            enter = fadeIn(),
            exit = fadeOut(),
            modifier = Modifier
                .align(Alignment.BottomCenter)
                .fillMaxWidth()
                .padding(bottom = 6.dp),
        ) {
            Row(
                modifier = Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(12.dp),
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
                } else if (!reserveTools) {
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
