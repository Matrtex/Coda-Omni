// 横屏播放页的封面、曲目信息与同步歌词分栏。

package dev.codaomni.android.ui.nowplaying

import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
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
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.material3.IconButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.codaomni.android.ui.components.CodaSfGlyph
import dev.codaomni.android.ui.components.CodaSfIcon
import dev.codaomni.android.ui.components.IosSquircleShape
import dev.codaomni.shared.LyricCursorModel
import dev.codaomni.shared.LyricLineModel
import dev.codaomni.shared.LyricStatus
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
    lyricStatus: LyricStatus,
    positionMs: Long,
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
                .padding(top = 16.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
            verticalArrangement = Arrangement.Center,
        ) {
            val coverShape = IosSquircleShape(18.dp)
            Box(
                modifier = Modifier
                    .weight(1f, fill = false).size(148.dp)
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
                .fillMaxHeight(),
        ) {
            NowPlayingLyricsPanel(
                lyrics = lyrics,
                cursor = cursor,
                status = lyricStatus,
                positionMs = positionMs,
                isPlaying = isPlaying,
                lyricOffsetMs = lyricOffsetMs,
                onAdjustLyricOffset = onAdjustLyricOffset,
                onSeek = onSeek,
            )
        }
    }
}
