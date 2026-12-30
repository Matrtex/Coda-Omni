// 竖屏封面与沉浸歌词的连续转场舞台。
package dev.codaomni.android.ui.nowplaying

import androidx.compose.animation.Crossfade
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.wrapContentWidth
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.lerp
import androidx.compose.ui.unit.sp
import dev.codaomni.android.ui.components.CodaSfGlyph
import dev.codaomni.android.ui.components.CodaSfIcon
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.selected
import dev.codaomni.android.ui.components.iosTactileClickable
import dev.codaomni.android.ui.components.IosSquircleShape
import dev.codaomni.android.ui.components.LocalForeground
import dev.codaomni.shared.LyricCursorModel
import dev.codaomni.shared.LyricLineModel
import dev.codaomni.shared.LyricStatus
import dev.codaomni.shared.SongModel

@Composable
internal fun PortraitNowPlayingStage(
    song: SongModel, artwork: ImageBitmap?, compact: Boolean, isLyricsMode: Boolean,
    p: Float, showLyrics: Boolean, playScale: () -> Float, isLiked: Boolean,
    accentPalette: NowPlayingAccentPalette, grabberDismissModifier: Modifier, artworkGestureModifier: Modifier,
    lyrics: List<LyricLineModel>, activeCursor: LyricCursorModel, lyricStatus: LyricStatus,
    isPlaying: Boolean, lyricOffsetMs: Long, displayedPos: Long,
    onAdjustLyricOffset: (Long) -> Unit, onSeek: (Long) -> Unit, onDismiss: () -> Unit,
    onToggleLike: () -> Unit, onLyrics: (Boolean) -> Unit, onMore: () -> Unit, deck: @Composable () -> Unit,
) {
    val density = LocalDensity.current
    val pane = dev.codaomni.android.LocalPane.current
    val deckAlpha = computeCoverDeckAlpha(p)
    val showDeck = !isLyricsMode || deckAlpha > 0.01f
    Column(
        modifier = Modifier
            .fillMaxSize()
            .safeDrawingPadding()
            .wrapContentWidth(Alignment.CenterHorizontally)
            .widthIn(max = 520.dp)
            .fillMaxWidth()
            .padding(horizontal = if (compact) 10.dp else if (pane.isCompactSmall) 18.dp else 24.dp)
            .padding(top = if (compact) 0.dp else 4.dp, bottom = if (compact) 4.dp else 14.dp),
    ) {
        // 顶部轻抓手条：支持轻点或下拉收起播放大屏
        Box(
            modifier = Modifier
                .fillMaxWidth()
                .semantics { contentDescription = "收起播放大屏" }
                .then(grabberDismissModifier)
                .clickable(
                    interactionSource = remember { MutableInteractionSource() },
                    indication = null,
                    onClick = onDismiss,
                )
                .padding(vertical = lerp(8.dp, 4.dp, p)),
            contentAlignment = Alignment.Center,
        ) {
            Box(
                modifier = Modifier
                    .width(42.dp)
                    .height(4.5.dp)
                    .clip(IosSquircleShape(99.dp))
                    .background(Color.White.copy(alpha = 0.38f)),
            )
        }

        // 核心连贯变形舞台：居中圆角大封面 <-> 收起至左上小封面 + 全高左对齐沉浸歌词
        BoxWithConstraints(
            modifier = Modifier
                .weight(1f)
                .fillMaxWidth()
                .then(artworkGestureModifier),
        ) {
            val titleSpace = (62 * density.fontScale + 18).dp
            val inline = maxHeight < titleSpace + 88.dp
            val bigCoverSize = if (inline) {
                52.dp
            } else {
                minOf(maxWidth - 8.dp, maxHeight - titleSpace - 18.dp).coerceIn(112.dp, 336.dp)
            }
            val smallCoverSize = 52.dp

            val coverStartX = if (inline) 0.dp else (maxWidth - bigCoverSize) * 0.5f
            val coverStartY = if (inline) 2.dp else ((maxHeight - bigCoverSize - titleSpace) * 0.48f).coerceAtLeast(8.dp)
            val coverEndX = 0.dp
            val coverEndY = 4.dp

            val curCoverSize = lerp(bigCoverSize, smallCoverSize, p)
            val curCoverX = lerp(coverStartX, coverEndX, p)
            val curCoverY = lerp(coverStartY, coverEndY, p)
            val curCoverCorner = lerp(22.dp, 12.dp, p)

            val titleStartY = if (inline) 6.dp else (coverStartY + bigCoverSize + 20.dp).coerceAtMost(maxHeight - 54.dp)
            val titleEndX = smallCoverSize + 12.dp
            val titleEndY = 8.dp

            val curTitleX = if (inline) titleEndX else lerp(0.dp, titleEndX, p)
            val curTitleY = lerp(titleStartY, titleEndY, p)
            // 三点菜单移至右下角后，顶部收起态歌名与歌手信息享有完整右展宽度
            val curTitleWidth = (maxWidth - curTitleX).coerceAtLeast(0.dp)
            val curTitleSp = if (inline) 16.sp else (21f + (16f - 21f) * p).sp
            val curArtistSp = if (inline) 13.sp else (15f + (13f - 15f) * p).sp

            // 1. 歌词主舞台（随封面收起至上方顺滑升起并占据下方全高视野）
            if (p > 0.02f && showLyrics && LocalForeground.current) {
                val lyricsAlpha = ((p - 0.14f) / 0.86f).coerceIn(0f, 1f)
                val lyricsSlidePx = with(density) { (1f - p) * 42.dp.toPx() }
                val lyricsTop = maxOf(smallCoverSize + 16.dp, (42 * density.fontScale + 18).dp)
                Box(
                    modifier = Modifier
                        .fillMaxSize()
                        .padding(top = lyricsTop)
                        .graphicsLayer {
                            alpha = lyricsAlpha
                            translationY = lyricsSlidePx
                        },
                ) {
                    NowPlayingLyricsPanel(
                        lyrics = lyrics,
                        cursor = activeCursor,
                        status = lyricStatus,
                        isPlaying = isPlaying,
                        lyricOffsetMs = lyricOffsetMs,
                        positionMs = displayedPos,
                        onAdjustLyricOffset = onAdjustLyricOffset,
                        onSeek = onSeek,
                        showInlineTools = false,
                        onExitLyrics = { onLyrics(false) },
                    )
                }
            }

            // 2. 连贯形变圆角专辑封面卡片（点击平滑收起至上方进入歌词 / 再点恢复大封面）
            val coverShape = IosSquircleShape(curCoverCorner)
            Box(
                modifier = Modifier
                    .offset(x = curCoverX, y = curCoverY)
                    .size(curCoverSize)
                    .graphicsLayer {
                        val ps = playScale()
                        val s = ps + (1f - ps) * p
                        scaleX = s
                        scaleY = s
                    }
                    .shadow(
                        elevation = lerp(24.dp, 8.dp, p),
                        shape = coverShape,
                        clip = false,
                        ambientColor = Color.Black.copy(alpha = 0.44f),
                        spotColor = Color.Black.copy(alpha = 0.48f),
                    )
                    .clip(coverShape)
                    .background(Color(0xFF1A1C24))
                    .semantics { contentDescription = if (isLyricsMode) "返回专辑封面" else "进入歌词" }
                    .clickable(
                        interactionSource = remember { MutableInteractionSource() },
                        indication = null,
                    ) {
                        onLyrics(!isLyricsMode)
                    },
                contentAlignment = Alignment.Center,
            ) {
                if (artwork != null) {
                    key(song.songKey) {
                        Crossfade(artwork, label = "coverArtworkCrossfade") { frame ->
                            Image(
                                bitmap = frame,
                                contentDescription = song.title,
                                contentScale = ContentScale.Crop,
                                modifier = Modifier.fillMaxSize(),
                            )
                        }
                    }
                } else {
                    CodaSfIcon(
                        glyph = CodaSfGlyph.MusicNote,
                        tint = Color.White.copy(alpha = 0.40f),
                        size = lerp(64.dp, 24.dp, p),
                    )
                }
            }

            // 歌名与右侧操作保持相同的总占宽，歌词态由封面接管返回。
            Row(
                modifier = Modifier
                    .offset(x = curTitleX, y = curTitleY)
                    .width(curTitleWidth)
                    .clickable(
                        interactionSource = remember { MutableInteractionSource() },
                        indication = null,
                        enabled = isLyricsMode,
                        onClick = { onLyrics(false) },
                    ),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                Column(modifier = Modifier.weight(1f)) {
                    Text(
                        text = song.title,
                        color = Color.White,
                        fontSize = curTitleSp,
                        fontWeight = FontWeight.Bold,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                    dev.codaomni.android.SongLinks(
                        song,
                        accentPalette.subtitleAccent,
                        curArtistSp,
                    )
                }
                if (deckAlpha > 0.02f) {
                    Row(
                        modifier = Modifier.graphicsLayer { alpha = deckAlpha },
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        val ink = accentPalette.deckInk
                        PlayerFavoriteButton(isLiked, ink, onToggleLike)
                        Box(
                            Modifier.size(41.dp, 44.dp)
                                .semantics { contentDescription = "更多选项" }
                                .iosTactileClickable(role = Role.Button, pressedScale = .88f, onClick = onMore),
                            contentAlignment = Alignment.Center,
                        ) {
                            CodaSfIcon(CodaSfGlyph.More, ink, 28.dp)
                        }
                    }
                }
            }
        }

        // 底部播控台：封面态完整呈现，进入纯歌词态平滑淡出卸载让位全高歌词
        if (showDeck) {
            Box(
                modifier = Modifier
                    .fillMaxWidth()
                    .graphicsLayer {
                        alpha = deckAlpha
                        translationY = with(density) { (p * 24.dp.toPx()) }
                    },
            ) {
                deck()
            }
        }
    }
}

@Composable
internal fun PlayerFavoriteButton(isLiked: Boolean, ink: Color, onClick: () -> Unit, modifier: Modifier = Modifier) {
    Box(
        modifier.size(41.dp, 44.dp)
            .semantics { contentDescription = "喜欢"; selected = isLiked }
            .iosTactileClickable(role = Role.Button, pressedScale = .86f, onClick = onClick),
        contentAlignment = Alignment.Center,
    ) {
        CodaSfIcon(if (isLiked) CodaSfGlyph.HeartFill else CodaSfGlyph.HeartOutline, ink, 29.dp)
    }
}
