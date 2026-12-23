// Android 横屏正在播放页悬浮播控胶囊与左右分栏歌词视图：轻点自底部滑出、包含进度条/音质/音频输出/播控与独立子面板入口。

package dev.codaomni.android.ui.nowplaying

import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.spring
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.displayCutoutPadding
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.IconButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.codaomni.android.ui.components.CodaSfGlyph
import dev.codaomni.android.ui.components.CodaSfIcon
import dev.codaomni.android.ui.components.IosSquircleShape
import dev.codaomni.android.ui.components.iosLiquidGlass
import dev.codaomni.shared.LoopMode
import dev.codaomni.shared.LyricCursorModel
import dev.codaomni.shared.LyricLineModel
import dev.codaomni.shared.MusicFormatters
import dev.codaomni.shared.SongModel

/** 横屏切入歌词模式时的左右分栏 Apple Music 风格舞台。 */
@Composable
internal fun LandscapeSplitLyricsStage(
    song: SongModel,
    artwork: ImageBitmap?,
    isPlaying: Boolean,
    isLiked: Boolean,
    lyrics: List<LyricLineModel>,
    cursor: LyricCursorModel,
    lyricOffsetMs: Long,
    controlsVisible: Boolean,
    onToggleControls: () -> Unit,
    onToggleLike: () -> Unit,
    onBackToCoverFlow: () -> Unit,
    onAdjustLyricOffset: (Long) -> Unit,
    onSeek: (Long) -> Unit,
) {
    Row(
        modifier = Modifier
            .fillMaxSize()
            .displayCutoutPadding()
            .padding(horizontal = 24.dp, vertical = 14.dp),
        horizontalArrangement = Arrangement.spacedBy(24.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Column(
            modifier = Modifier
                .weight(0.38f)
                .fillMaxHeight()
                .clickable(
                    interactionSource = remember { MutableInteractionSource() },
                    indication = null,
                    onClick = onToggleControls,
                ),
            horizontalAlignment = Alignment.CenterHorizontally,
            verticalArrangement = Arrangement.Center,
        ) {
            val coverShape = IosSquircleShape(18.dp)
            Box(
                modifier = Modifier
                    .size(168.dp)
                    .shadow(18.dp, coverShape, clip = false, spotColor = Color.Black.copy(alpha = 0.45f))
                    .clip(coverShape)
                    .background(Color(0xFF1A1C24))
                    .clickable(onClick = onBackToCoverFlow),
                contentAlignment = Alignment.Center,
            ) {
                if (artwork != null) {
                    Image(bitmap = artwork, contentDescription = song.title, contentScale = ContentScale.Crop, modifier = Modifier.fillMaxSize())
                } else {
                    CodaSfIcon(glyph = CodaSfGlyph.MusicNote, tint = Color.White.copy(alpha = 0.40f), size = 48.dp)
                }
            }
            Spacer(modifier = Modifier.height(12.dp))
            Row(
                modifier = Modifier.fillMaxWidth(),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.Center,
            ) {
                Column(modifier = Modifier.weight(1f, fill = false), horizontalAlignment = Alignment.CenterHorizontally) {
                    Text(song.title, color = Color.White, fontSize = 17.sp, fontWeight = FontWeight.Bold, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    Text(song.artistText, color = Color.White.copy(alpha = 0.72f), fontSize = 13.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
                }
                IconButton(onClick = onToggleLike, modifier = Modifier.size(34.dp)) {
                    CodaSfIcon(
                        glyph = if (isLiked) CodaSfGlyph.HeartFill else CodaSfGlyph.HeartOutline,
                        contentDescription = "喜欢",
                        tint = if (isLiked) Color(0xFFFA2D48) else Color.White.copy(alpha = 0.88f),
                        size = 19.dp,
                    )
                }
            }
        }

        Box(
            modifier = Modifier
                .weight(0.62f)
                .fillMaxHeight()
                .padding(bottom = if (controlsVisible) 88.dp else 0.dp),
        ) {
            NowPlayingLyricsPanel(
                lyrics = lyrics,
                cursor = cursor,
                isPlaying = isPlaying,
                lyricOffsetMs = lyricOffsetMs,
                onAdjustLyricOffset = onAdjustLyricOffset,
                onSeek = onSeek,
            )
        }
    }
}

/** 横屏悬浮液态玻璃底部播控胶囊：点击舞台时自底部浮现，集齐进度条、音质、输出设备、播控与歌词/评论/队列。 */
@Composable
internal fun LandscapeFloatingControlDock(
    shownFraction: Float,
    displayedPos: Long,
    remainMs: Long,
    qualityLabel: String,
    qualityMenuOpen: Boolean,
    audioOutputLabel: String,
    audioOutputMenuOpen: Boolean,
    isPlaying: Boolean,
    isLiked: Boolean,
    loopMode: LoopMode,
    isLyricsMode: Boolean,
    commentBadge: String,
    commentsActive: Boolean,
    queueActive: Boolean,
    onScrubStartOrMove: (Float) -> Unit,
    onScrubEnd: (Float) -> Unit,
    onToggleQualityMenu: () -> Unit,
    onToggleAudioOutput: () -> Unit,
    onCycleLoopMode: () -> Unit,
    onPrev: () -> Unit,
    onTogglePlay: () -> Unit,
    onNext: () -> Unit,
    onToggleLike: () -> Unit,
    onToggleLyrics: () -> Unit,
    onToggleComments: () -> Unit,
    onToggleQueue: () -> Unit,
) {
    val outputInteraction = remember { MutableInteractionSource() }
    val outputPressed by outputInteraction.collectIsPressedAsState()
    val outputGlow by animateFloatAsState(
        targetValue = if (outputPressed) 1f else 0f,
        animationSpec = spring(dampingRatio = 0.80f, stiffness = 420f),
        label = "landscapeAudioGlow",
    )
    val outputChevron by animateFloatAsState(
        targetValue = if (audioOutputMenuOpen) 180f else 0f,
        animationSpec = spring(dampingRatio = Spring.DampingRatioMediumBouncy, stiffness = Spring.StiffnessMedium),
        label = "landscapeAudioChevron",
    )

    Column(
        modifier = Modifier
            .widthIn(max = 680.dp)
            .fillMaxWidth()
            .iosLiquidGlass(cornerRadius = 24.dp, tintAlpha = 0.36f, elevation = 18.dp, isLight = false)
            .clickable(interactionSource = remember { MutableInteractionSource() }, indication = null, onClick = {})
            .padding(horizontal = 16.dp, vertical = 10.dp),
        verticalArrangement = Arrangement.spacedBy(4.dp),
    ) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(10.dp),
        ) {
            Text(
                text = MusicFormatters.formatDuration(displayedPos),
                color = Color.White.copy(alpha = 0.72f),
                fontSize = 11.sp,
                maxLines = 1,
                softWrap = false,
            )
            Box(modifier = Modifier.weight(1f)) {
                FluidThinScrubber(
                    fraction = shownFraction,
                    trackBgColor = Color.White.copy(alpha = 0.24f),
                    trackFillColor = Color.White.copy(alpha = 0.95f),
                    onScrubStartOrMove = onScrubStartOrMove,
                    onScrubEnd = onScrubEnd,
                )
            }
            Text(
                text = "-${MusicFormatters.formatDuration(remainMs)}",
                color = Color.White.copy(alpha = 0.72f),
                fontSize = 11.sp,
                maxLines = 1,
                softWrap = false,
            )
        }

        Row(
            modifier = Modifier.fillMaxWidth(),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.SpaceBetween,
        ) {
            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(6.dp),
                modifier = Modifier.weight(1f, fill = false),
            ) {
                QualityPillTrigger(
                    qualityLabel = qualityLabel,
                    expanded = qualityMenuOpen,
                    onClick = onToggleQualityMenu,
                )
                Row(
                    modifier = Modifier
                        .widthIn(max = 148.dp)
                        .iosLiquidGlass(
                            cornerRadius = 99.dp,
                            tintAlpha = if (audioOutputMenuOpen) 0.42f else 0.22f,
                            elevation = 4.dp,
                            isLight = false,
                            pressGlow = outputGlow,
                        )
                        .clickable(interactionSource = outputInteraction, indication = null, onClick = onToggleAudioOutput)
                        .padding(start = 9.dp, end = 7.dp, top = 4.dp, bottom = 4.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(4.dp),
                ) {
                    CodaSfIcon(glyph = CodaSfGlyph.Headphones, tint = Color.White.copy(alpha = 0.88f), size = 12.dp)
                    Text(
                        text = audioOutputLabel,
                        color = Color.White.copy(alpha = 0.90f),
                        fontSize = 10.5.sp,
                        fontWeight = FontWeight.Medium,
                        maxLines = 1,
                        softWrap = false,
                        overflow = TextOverflow.Ellipsis,
                        modifier = Modifier.weight(1f, fill = false),
                    )
                    CodaSfIcon(
                        glyph = CodaSfGlyph.ChevronDown,
                        tint = Color.White.copy(alpha = 0.76f),
                        size = 9.5.dp,
                        modifier = Modifier.graphicsLayer { rotationZ = outputChevron },
                    )
                }
            }

            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(4.dp),
            ) {
                IconButton(onClick = onCycleLoopMode, modifier = Modifier.size(34.dp)) {
                    val glyph = when (loopMode) {
                        LoopMode.SHUFFLE -> CodaSfGlyph.Shuffle
                        LoopMode.REPEAT_ONE -> CodaSfGlyph.RepeatOne
                        LoopMode.SEQUENCE -> CodaSfGlyph.Sequence
                        LoopMode.REPEAT_ALL -> CodaSfGlyph.RepeatAll
                    }
                    CodaSfIcon(glyph = glyph, contentDescription = "循环模式", tint = Color.White.copy(alpha = 0.84f), size = 17.dp)
                }
                IconButton(onClick = onPrev, modifier = Modifier.size(36.dp)) {
                    CodaSfIcon(glyph = CodaSfGlyph.Backward, contentDescription = "上一首", tint = Color.White, size = 23.dp)
                }
                IconButton(onClick = onTogglePlay, modifier = Modifier.size(44.dp)) {
                    CodaSfIcon(
                        glyph = if (isPlaying) CodaSfGlyph.Pause else CodaSfGlyph.Play,
                        contentDescription = "播放暂停",
                        tint = Color.White,
                        size = 28.dp,
                        modifier = Modifier.offset(x = if (isPlaying) 0.dp else 1.5.dp),
                    )
                }
                IconButton(onClick = onNext, modifier = Modifier.size(36.dp)) {
                    CodaSfIcon(glyph = CodaSfGlyph.Forward, contentDescription = "下一首", tint = Color.White, size = 23.dp)
                }
                IconButton(onClick = onToggleLike, modifier = Modifier.size(34.dp)) {
                    CodaSfIcon(
                        glyph = if (isLiked) CodaSfGlyph.HeartFill else CodaSfGlyph.HeartOutline,
                        contentDescription = "喜欢",
                        tint = if (isLiked) Color(0xFFFA2D48) else Color.White.copy(alpha = 0.88f),
                        size = 18.dp,
                    )
                }
            }

            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(6.dp),
            ) {
                LandscapeMiniOrb(glyph = CodaSfGlyph.Lyrics, active = isLyricsMode, onClick = onToggleLyrics)
                LandscapeMiniOrb(glyph = CodaSfGlyph.Comments, active = commentsActive, badge = commentBadge, onClick = onToggleComments)
                LandscapeMiniOrb(glyph = CodaSfGlyph.Queue, active = queueActive, onClick = onToggleQueue)
            }
        }
    }
}

@Composable
private fun LandscapeMiniOrb(
    glyph: CodaSfGlyph,
    active: Boolean,
    badge: String = "",
    onClick: () -> Unit,
) {
    Box(contentAlignment = Alignment.Center) {
        Box(
            modifier = Modifier
                .size(34.dp)
                .clip(CircleShape)
                .background(if (active) Color.White.copy(alpha = 0.90f) else Color.White.copy(alpha = 0.14f))
                .clickable(onClick = onClick),
            contentAlignment = Alignment.Center,
        ) {
            CodaSfIcon(
                glyph = glyph,
                tint = if (active) Color(0xFF14151B) else Color.White.copy(alpha = 0.90f),
                size = 15.dp,
            )
        }
        if (badge.isNotEmpty()) {
            Box(
                modifier = Modifier
                    .align(Alignment.TopEnd)
                    .offset(x = 4.dp, y = (-3).dp)
                    .clip(IosSquircleShape(99.dp))
                    .background(Color(0xE0181A22))
                    .padding(horizontal = 4.dp, vertical = 0.5.dp),
            ) {
                Text(
                    text = badge,
                    color = Color.White,
                    fontSize = 8.sp,
                    fontWeight = FontWeight.Bold,
                    maxLines = 1,
                    softWrap = false,
                )
            }
        }
    }
}
