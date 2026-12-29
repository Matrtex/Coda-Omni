// 横屏播放页的封面、曲目信息与同步歌词分栏。

package dev.codaomni.android.ui.nowplaying

import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.wrapContentWidth
import androidx.compose.ui.platform.LocalDensity
import dev.codaomni.android.ui.components.IOS27_ACCENT_RED
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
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
import dev.codaomni.shared.SongModel

@Composable
internal fun LandscapeSplitLyricsStage(
    song: SongModel,
    artwork: ImageBitmap?,
    isLiked: Boolean,
    palette: NowPlayingAccentPalette,
    artworkGesture: Modifier,
    onDismiss: () -> Unit,
    onToggleLike: () -> Unit,
    onQueue: () -> Unit,
    queueOpen: Boolean,
    deck: @Composable () -> Unit,
    lyrics: @Composable () -> Unit,
) {
    Row(
        Modifier.fillMaxSize().safeDrawingPadding().padding(horizontal = 12.dp, vertical = 4.dp),
        horizontalArrangement = Arrangement.spacedBy(16.dp),
    ) {
        Column(
            Modifier.weight(0.46f).fillMaxHeight().wrapContentWidth().widthIn(max = 480.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
        ) {
            BoxWithConstraints(
                Modifier.weight(1f).fillMaxWidth().then(artworkGesture),
                contentAlignment = Alignment.Center,
            ) {
                val side = minOf(maxWidth - 96.dp, maxHeight - 6.dp, 340.dp).coerceAtLeast(0.dp)
                val shape = IosSquircleShape(minOf(20.dp, side * 0.14f))
                Box(
                    Modifier.size(side).shadow(16.dp, shape, clip = false).clip(shape)
                        .background(Color(0xFF1A1C24)),
                    contentAlignment = Alignment.Center,
                ) {
                    if (artwork != null) {
                        Image(artwork, song.title, Modifier.fillMaxSize(), contentScale = ContentScale.Crop)
                    } else {
                        CodaSfIcon(CodaSfGlyph.MusicNote, tint = Color.White.copy(alpha = 0.40f), size = side * 0.32f)
                    }
                }
                NowPlayingGlassIconOrb(
                    CodaSfGlyph.ChevronDown, "收起播放大屏", palette, onDismiss, Modifier.align(Alignment.TopStart),
                )
                NowPlayingGlassIconOrb(
                    if (isLiked) CodaSfGlyph.HeartFill else CodaSfGlyph.HeartOutline,
                    "喜欢", palette, onToggleLike, Modifier.align(Alignment.TopEnd),
                    active = isLiked, tintOverride = if (isLiked) IOS27_ACCENT_RED else palette.iconTint,
                )
            }
            val scale = LocalDensity.current.fontScale
            Text(
                song.title, color = Color.White, fontWeight = FontWeight.Bold,
                maxLines = 1, overflow = TextOverflow.Ellipsis, fontSize = minOf(18f, 22f / scale).sp,
            )
            dev.codaomni.android.SongLinks(song, palette.subtitleAccent, minOf(13f, 16f / scale).sp, centered = true)
            deck()
        }
        Column(Modifier.weight(0.54f).fillMaxHeight()) {
            if (queueOpen) return@Column
            Row(
                Modifier.fillMaxWidth().padding(horizontal = 4.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.SpaceBetween,
            ) {
                Text("歌词", color = Color.White, fontSize = 17.sp, fontWeight = FontWeight.Bold)
                NowPlayingGlassIconOrb(CodaSfGlyph.Queue, "打开待播队列", palette, onQueue)
            }
            Box(Modifier.weight(1f).fillMaxWidth().padding(start = 4.dp)) { lyrics() }
        }
    }
}
