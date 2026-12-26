// 横屏播放舞台共用核心播控，支持封面流切歌和分栏歌词。

package dev.codaomni.android.ui.nowplaying

import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.spring
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectHorizontalDragGestures
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.displayCutoutPadding
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.blur
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.BlendMode
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.CompositingStrategy
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.TransformOrigin
import androidx.compose.ui.graphics.drawscope.withTransform
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.zIndex
import dev.codaomni.android.ui.components.CodaSfGlyph
import dev.codaomni.android.ui.components.CodaSfIcon
import dev.codaomni.android.ui.components.IosSquircleShape
import dev.codaomni.android.ui.components.rememberCachedArtwork
import dev.codaomni.shared.LyricCursorModel
import dev.codaomni.shared.LyricLineModel
import dev.codaomni.shared.LyricStatus
import dev.codaomni.shared.SongModel
import kotlin.math.abs
import kotlin.math.ceil
import kotlin.math.roundToInt
import kotlinx.coroutines.launch

/** 横屏正在播放舞台：封面流与分栏歌词共用底部播放台。 */
@Composable
internal fun LandscapeNowPlayingStage(
    song: SongModel,
    artwork: ImageBitmap?,
    queue: List<SongModel>,
    currentQueueIndex: Int,
    isPlaying: Boolean,
    isLiked: Boolean,
    isLyricsMode: Boolean,
    lyricStatus: LyricStatus,
    positionMs: Long,
    deck: @Composable () -> Unit,
    lyrics: List<LyricLineModel>,
    cursor: LyricCursorModel,
    lyricOffsetMs: Long,
    onDismiss: () -> Unit,
    onSelectQueueIndex: (Int) -> Unit,
    onToggleLike: () -> Unit,
    onToggleLyrics: () -> Unit,
    onAdjustLyricOffset: (Long) -> Unit,
    onSeek: (Long) -> Unit,
) {
    val tracks = remember(queue, song) { if (queue.isNotEmpty()) queue else listOf(song) }
    val activeIdx = currentQueueIndex.coerceIn(0, tracks.lastIndex)

    Column(Modifier.fillMaxSize().statusBarsPadding().navigationBarsPadding().displayCutoutPadding()) {
        Box(Modifier.weight(1f).fillMaxWidth()) {
            if (isLyricsMode) {
                LandscapeSplitLyricsStage(
                    song, artwork, isPlaying, isLiked, lyrics, cursor, lyricOffsetMs, lyricStatus, positionMs,
                    onToggleLike, onToggleLyrics, onAdjustLyricOffset, onSeek,
                )
            } else {
                LandscapePlaylistCoverFlow(
                    tracks, activeIdx, artwork, onToggleLyrics,
                    onSelectTrack = { index -> if (index in tracks.indices && index != activeIdx) onSelectQueueIndex(index) },
                )
                Box(
                    Modifier.align(Alignment.TopEnd).padding(10.dp).size(44.dp).clickable(onClick = onToggleLike),
                    contentAlignment = Alignment.Center,
                ) {
                    CodaSfIcon(
                        if (isLiked) CodaSfGlyph.HeartFill else CodaSfGlyph.HeartOutline,
                        contentDescription = "喜欢", tint = if (isLiked) Color(0xFFFA2D48) else Color.White, size = 22.dp,
                    )
                }
            }
            Box(
                Modifier.align(Alignment.TopStart).padding(8.dp).size(44.dp).clickable(onClick = onDismiss),
                contentAlignment = Alignment.Center,
            ) {
                CodaSfIcon(CodaSfGlyph.ChevronDown, contentDescription = "收起播放大屏", tint = Color.White, size = 18.dp)
            }
        }
        Box(Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 4.dp), contentAlignment = Alignment.Center) {
            deck()
        }
    }
}

/** 横屏 3D 播放列表封面流核心舞台：专辑自屏幕最左右边缘出发无缝环绕铺满全宽，90° 垂直玻璃镜面反射底板对齐 Windows 终版光学。 */
@Composable
private fun LandscapePlaylistCoverFlow(
    tracks: List<SongModel>,
    activeIdx: Int,
    activeArtwork: ImageBitmap?,
    onToggleLyrics: () -> Unit,
    onSelectTrack: (Int) -> Unit,
) {
    val scope = rememberCoroutineScope()
    val density = LocalDensity.current
    val wrapEnabled = tracks.size >= 3
    val visualIndex = remember { Animatable(activeIdx.toFloat()) }
    var isDraggingFlow by remember { mutableStateOf(false) }

    fun normalizeTrackIdx(slot: Int): Int =
        if (wrapEnabled) Math.floorMod(slot, tracks.size) else slot.coerceIn(0, tracks.lastIndex)

    // 外部切歌时沿环形最短路径平滑过渡，杜绝首尾回弹跳帧
    LaunchedEffect(activeIdx, tracks.size) {
        if (!isDraggingFlow && tracks.isNotEmpty()) {
            val cur = visualIndex.value
            val target = if (wrapEnabled) {
                val n = tracks.size
                val curMod = Math.floorMod(cur.roundToInt(), n)
                var delta = activeIdx - curMod
                if (delta > n / 2) delta -= n
                if (delta < -n / 2) delta += n
                (cur.roundToInt() + delta).toFloat()
            } else {
                activeIdx.toFloat()
            }
            visualIndex.animateTo(target, spring(dampingRatio = 0.80f, stiffness = 240f))
        }
    }

    BoxWithConstraints(
        modifier = Modifier
            .fillMaxSize()
            .pointerInput(tracks.size, activeIdx) {
                detectTapGestures(onTap = { onToggleLyrics() })
            }
            .pointerInput(tracks.size, wrapEnabled) {
                var lastDragDelta = 0f
                detectHorizontalDragGestures(
                    onDragStart = { isDraggingFlow = true; lastDragDelta = 0f },
                    onHorizontalDrag = { change, dragAmount ->
                        change.consume()
                        lastDragDelta = dragAmount
                        val stepPx = (size.width * 0.22f).coerceAtLeast(140f)
                        val rawNext = visualIndex.value - dragAmount / stepPx
                        val next = if (wrapEnabled) rawNext else rawNext.coerceIn(-0.35f, tracks.lastIndex + 0.35f)
                        scope.launch { visualIndex.snapTo(next) }
                    },
                    onDragEnd = {
                        isDraggingFlow = false
                        val momentum = (-lastDragDelta * 0.012f).coerceIn(-0.65f, 0.65f)
                        val rawSlot = (visualIndex.value + momentum).roundToInt()
                        val targetSlot = if (wrapEnabled) rawSlot else rawSlot.coerceIn(0, tracks.lastIndex)
                        scope.launch {
                            visualIndex.animateTo(targetSlot.toFloat(), spring(dampingRatio = 0.78f, stiffness = 280f))
                        }
                        onSelectTrack(normalizeTrackIdx(targetSlot))
                    },
                    onDragCancel = {
                        isDraggingFlow = false
                        val rawSlot = visualIndex.value.roundToInt()
                        val targetSlot = if (wrapEnabled) rawSlot else rawSlot.coerceIn(0, tracks.lastIndex)
                        scope.launch {
                            visualIndex.animateTo(targetSlot.toFloat(), spring(dampingRatio = 0.80f, stiffness = 280f))
                        }
                    },
                )
            },
    ) {
        val coverSize = minOf(maxHeight * 0.57f, maxWidth * 0.255f).coerceIn(64.dp, 238.dp)
        val reflectionHeight = coverSize * 0.36f
        val coverSizePx = with(density) { coverSize.toPx() }
        val maxWidthPx = with(density) { maxWidth.toPx() }
        val firstStepPx = coverSizePx * 0.70f
        val sideStepPx = coverSizePx * 0.33f
        val floorPivotY = coverSize.value / (coverSize.value + reflectionHeight.value)

        // 动态计算覆盖屏幕最左到最右边界（含边缘溢出 1 槽）的可见侧卡数，彻底消除左右留空
        val halfSpanPx = maxWidthPx * 0.5f + coverSizePx * 0.45f
        val sideCount = (ceil(((halfSpanPx - firstStepPx).coerceAtLeast(0f)) / sideStepPx).toInt() + 1).coerceIn(5, 11)

        val stageTopY = ((maxHeight - coverSize - reflectionHeight) * 0.42f).coerceAtLeast(18.dp)
        val floorTop = stageTopY + coverSize

        // 通宽 100% 水平暗面玻璃反光台面微光带（零左右缩进断缝）
        Box(
            modifier = Modifier
                .fillMaxWidth()
                .height((maxHeight - floorTop).coerceAtLeast(reflectionHeight + 24.dp))
                .offset(y = floorTop)
                .background(
                    Brush.verticalGradient(
                        0.0f to Color.White.copy(alpha = 0.055f),
                        0.16f to Color.Black.copy(alpha = 0.16f),
                        1.0f to Color.Transparent,
                    ),
                ),
        )

        val centerFloat = visualIndex.value
        val centerSlot = centerFloat.roundToInt()
        val visibleSlots = if (wrapEnabled) {
            (centerSlot - sideCount)..(centerSlot + sideCount)
        } else {
            (centerSlot - sideCount).coerceAtLeast(0)..(centerSlot + sideCount).coerceAtMost(tracks.lastIndex)
        }
        val drawOrder = visibleSlots.sortedByDescending { abs(it - centerFloat) }

        Box(
            modifier = Modifier
                .fillMaxSize()
                .padding(top = stageTopY),
            contentAlignment = Alignment.TopCenter,
        ) {
            drawOrder.forEach { slot ->
                val rel = slot - centerFloat
                val absRel = abs(rel)
                val trackIdx = normalizeTrackIdx(slot)
                val track = tracks[trackIdx]
                val sign = if (rel >= 0f) 1f else -1f
                val rawBlend = (absRel / 0.85f).coerceIn(0f, 1f)
                val smoothBlend = rawBlend * rawBlend * (3f - 2f * rawBlend)
                val rotY = -sign * smoothBlend * 54f
                val cardScale = (1f - smoothBlend * 0.14f - (absRel - 1f).coerceAtLeast(0f) * 0.022f).coerceAtLeast(0.72f)
                val tx = sign * (smoothBlend * firstStepPx + (absRel - 1f).coerceAtLeast(0f) * sideStepPx)
                val edgeFade = (1f - (absRel - (sideCount - 0.8f)).coerceAtLeast(0f) * 0.75f).coerceIn(0f, 1f)
                val isCenter = absRel < 0.32f
                val shadeAlpha = (smoothBlend * 0.24f + (absRel - 1f).coerceAtLeast(0f) * 0.038f).coerceIn(0f, 0.46f)

                CoverFlowAlbumCard(
                    track = track,
                    overrideArtwork = if (trackIdx == activeIdx) activeArtwork else null,
                    coverSize = coverSize,
                    reflectionHeight = reflectionHeight,
                    floorPivotY = floorPivotY,
                    rotationYDeg = rotY,
                    scale = cardScale,
                    translationX = tx,
                    alpha = edgeFade,
                    shadeAlpha = shadeAlpha,
                    isCenter = isCenter,
                    zOrder = 20f - absRel,
                    onTap = {
                        if (trackIdx == activeIdx && absRel < 0.45f) {
                            onToggleLyrics()
                        } else {
                            scope.launch {
                                visualIndex.animateTo(slot.toFloat(), spring(dampingRatio = 0.78f, stiffness = 260f))
                            }
                            onSelectTrack(trackIdx)
                        }
                    },
                )
            }
        }

        // 居中当前曲目标题、歌手与曲目序号
        val focusedIdx = normalizeTrackIdx(centerSlot)
        val centeredTrack = tracks[focusedIdx]
        key(focusedIdx) {
            Column(
                modifier = Modifier
                    .align(Alignment.BottomCenter)
                    .padding(horizontal = 36.dp, vertical = 4.dp),
                horizontalAlignment = Alignment.CenterHorizontally,
                verticalArrangement = Arrangement.spacedBy(2.dp),
            ) {
                Text(
                    text = centeredTrack.title,
                    color = Color.White,
                    fontSize = 18.sp,
                    fontWeight = FontWeight.Bold,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    textAlign = TextAlign.Center,
                )
                Text(
                    text = "${centeredTrack.artistText}  ·  ${focusedIdx + 1} / ${tracks.size}",
                    color = Color.White.copy(alpha = 0.72f),
                    fontSize = 12.5.sp,
                    fontWeight = FontWeight.Medium,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    textAlign = TextAlign.Center,
                )
            }
        }
    }
}

@Composable
private fun CoverFlowAlbumCard(
    track: SongModel,
    overrideArtwork: ImageBitmap?,
    coverSize: Dp,
    reflectionHeight: Dp,
    floorPivotY: Float,
    rotationYDeg: Float,
    scale: Float,
    translationX: Float,
    alpha: Float,
    shadeAlpha: Float,
    isCenter: Boolean,
    zOrder: Float,
    onTap: () -> Unit,
) {
    val cachedArtwork = if (overrideArtwork == null) rememberCachedArtwork(track.coverUrl, track.songKey) else null
    val bmp = overrideArtwork ?: cachedArtwork
    val coverShape = IosSquircleShape(18.dp)

    Column(
        modifier = Modifier
            .zIndex(zOrder)
            .width(coverSize)
            .graphicsLayer {
                this.translationX = translationX
                scaleX = scale
                scaleY = scale
                rotationY = rotationYDeg
                cameraDistance = 14f * density
                transformOrigin = TransformOrigin(0.5f, floorPivotY)
                this.alpha = alpha
            },
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Box(
            modifier = Modifier
                .size(coverSize)
                .shadow(
                    elevation = if (isCenter) 22.dp else 10.dp,
                    shape = coverShape,
                    clip = false,
                    ambientColor = Color.Black.copy(alpha = 0.45f),
                    spotColor = Color.Black.copy(alpha = 0.50f),
                )
                .clip(coverShape)
                .background(Color(0xFF1A1C24))
                .then(if (isCenter) Modifier.border(0.85.dp, Color.White.copy(alpha = 0.24f), coverShape) else Modifier)
                .clickable(interactionSource = remember { MutableInteractionSource() }, indication = null, onClick = onTap),
            contentAlignment = Alignment.Center,
        ) {
            if (bmp != null) {
                Image(bitmap = bmp, contentDescription = track.title, contentScale = ContentScale.Crop, modifier = Modifier.fillMaxSize())
            } else {
                CodaSfIcon(glyph = CodaSfGlyph.MusicNote, tint = Color.White.copy(alpha = 0.36f), size = coverSize * 0.28f)
            }
            if (shadeAlpha > 0.01f) {
                Box(modifier = Modifier.fillMaxSize().background(Color.Black.copy(alpha = shadeAlpha)))
            }
        }

        // 真正 90° 镜面玻璃台面倒影：Canvas 将原正方形封面底缘（y = coverSizePx）精确垂直镜像贴合到 y = 0（保留左右朝向），杜绝 180° 错切与布局裁切偏差
        Box(
            modifier = Modifier
                .width(coverSize)
                .height(reflectionHeight)
                .clip(coverShape)
                .clipToBounds()
                .graphicsLayer(compositingStrategy = CompositingStrategy.Offscreen)
                .drawWithContent {
                    drawContent()
                    drawRect(
                        brush = Brush.verticalGradient(
                            0.00f to Color.Black.copy(alpha = 0.42f),
                            0.22f to Color.Black.copy(alpha = 0.26f),
                            0.55f to Color.Black.copy(alpha = 0.09f),
                            0.85f to Color.Black.copy(alpha = 0.02f),
                            1.00f to Color.Transparent,
                        ),
                        blendMode = BlendMode.DstIn,
                    )
                },
        ) {
            if (bmp != null) {
                Canvas(modifier = Modifier.fillMaxSize().blur(2.5.dp)) {
                    val coverPx = size.width
                    val side = minOf(bmp.width, bmp.height).coerceAtLeast(1)
                    val srcX = (bmp.width - side) / 2
                    val srcY = (bmp.height - side) / 2
                    withTransform({
                        scale(scaleX = 1f, scaleY = -1f, pivot = Offset(coverPx * 0.5f, 0f))
                        translate(left = 0f, top = -coverPx)
                    }) {
                        drawImage(
                            image = bmp,
                            srcOffset = IntOffset(srcX, srcY),
                            srcSize = IntSize(side, side),
                            dstOffset = IntOffset.Zero,
                            dstSize = IntSize(coverPx.roundToInt(), coverPx.roundToInt()),
                        )
                    }
                    if (shadeAlpha > 0.01f) {
                        drawRect(color = Color.Black.copy(alpha = shadeAlpha))
                    }
                    // 底边 90° 台面接缝极细接触阴影（AO 锚定，对齐 Windows SharedContactShadowBrush）
                    drawRect(
                        brush = Brush.verticalGradient(
                            0.0f to Color.Black.copy(alpha = 0.26f),
                            0.14f to Color.Transparent,
                        ),
                    )
                }
            } else {
                Box(modifier = Modifier.fillMaxSize().background(Color.White.copy(alpha = 0.08f)))
            }
        }
    }
}
