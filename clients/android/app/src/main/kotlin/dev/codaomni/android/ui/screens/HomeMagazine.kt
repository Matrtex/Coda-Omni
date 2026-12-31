// 首页与个人中心共用的歌单画廊、缺图时的唱片占位图。
package dev.codaomni.android.ui.screens

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.runtime.key
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.codaomni.android.AppFeedState
import dev.codaomni.android.LocalActions
import dev.codaomni.android.LocalPane
import dev.codaomni.android.PlaylistCoverCodec
import dev.codaomni.android.ui.components.*
import dev.codaomni.shared.PlaylistItemModel

@Composable
internal fun MagazinePlaylists(
    feed: AppFeedState,
    playlists: List<PlaylistItemModel>,
    activePlaylistKey: String?,
    isPlaying: Boolean,
    spec: LiquidGlassSpec,
    onOpenAll: (() -> Unit)?,
    onNavigate: (ProfileSubpage) -> Unit,
    profile: Boolean = false,
) {
    val actions = LocalActions.current
    val store = actions?.store
    val local = if (profile || feed.homeSourceId == "aggregate") store?.lists.orEmpty() else emptyList()
    val pane = LocalPane.current
    val width = if (pane.landscape) (pane.height - 242.dp).coerceIn(106.dp, 170.dp)
        else (pane.width * 0.376f).coerceIn(126.dp, 192.dp)
    Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
        HomeSectionHeader("我的歌单", null, spec, Modifier.padding(end = HomeGutter), onOpenAll)
        // 云端数据首批抵达后按保存的序号定位，避免左侧新插入的歌单被本地首项挤出视口。
        val galleryKey = if (profile) "profile:gallery" else "home:gallery:${feed.homeSourceId}"
        val galleryState = key(galleryKey, playlists.isEmpty()) { rememberPersistentLazyListState(galleryKey) }
        LazyRow(
            state = galleryState,
            contentPadding = PaddingValues(end = HomeGutter),
            horizontalArrangement = Arrangement.spacedBy(14.dp),
        ) {
            itemsIndexed(playlists, key = { idx, pl -> "cloud:${pl.playlistKey}:$idx" }) { index, pl ->
                val art = rememberCachedArtwork(pl.coverUrl, pl.playlistKey, 168)
                GalleryCard(pl.name, if (pl.trackCount > 0) "${pl.trackCount} 首歌曲" else pl.resolvedSourceName,
                    art, index, width, spec, activePlaylistKey == pl.playlistKey && isPlaying) { feed.details.playlist(pl) }
            }
            itemsIndexed(local, key = { _, list -> "device:${list.id}" }) { index, list ->
                val song = list.songs.firstOrNull { !it.coverUrl.isNullOrBlank() }
                val art = remember(list.coverImage) { PlaylistCoverCodec.decodeForDisplay(list.coverImage) }
                    ?: song?.let { rememberCachedArtwork(it.coverUrl, it.songKey, 168, it.coverReferer) }
                GalleryCard(list.title, "${list.songs.size} 首歌曲", art, index, width, spec,
                    activePlaylistKey == "local:${list.id}" && isPlaying) {
                    store?.openPlaylist(list.id)
                }
            }
            if (local.isEmpty() && playlists.isEmpty()) {
                item {
                    GalleryCard("我喜欢的", "${feed.library.listing.total} 首歌曲", null, 1, width, spec) {
                        onNavigate(ProfileSubpage.LIKED)
                    }
                }
                item {
                    GalleryCard("最近播放", "回顾收听记录", null, 2, width, spec) { onNavigate(ProfileSubpage.RECENT) }
                }
                if (store != null) item {
                    GalleryCard("自建歌单", "新建或导入歌单", null, 3, width, spec) { store.openManager() }
                }
            }
        }
    }
}

@Composable
private fun GalleryCard(
    name: String,
    caption: String,
    art: ImageBitmap?,
    index: Int,
    width: androidx.compose.ui.unit.Dp,
    spec: LiquidGlassSpec,
    active: Boolean = false,
    open: () -> Unit,
) {
    Column(Modifier.width(width).iosTactileClickable(onClick = open)) {
        GlassCoverBox(art.takeIf { active }, Modifier.size(width).clip(IosSquircleShape(16.dp))) { capture ->
            if (art != null) Image(art, null, capture.fillMaxSize(), contentScale = ContentScale.Crop)
            else RecordArtwork(index)
            if (active) Box(Modifier.align(Alignment.BottomEnd).padding(8.dp).size(30.dp)
                .compactGlass(spec.isLight), contentAlignment = Alignment.Center) {
                AnimatedEqualizerWave(spec.foregroundInk)
            }
        }
        Spacer(Modifier.height(7.dp))
        Text(name, color = spec.foregroundInk, fontWeight = FontWeight.SemiBold, fontSize = 15.5.sp,
            lineHeight = 20.sp, letterSpacing = (-0.2).sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
        Text(caption, color = spec.subtitleInk, fontSize = 13.5.sp, lineHeight = 18.sp,
            maxLines = 1, overflow = TextOverflow.Ellipsis)
    }
}

@Composable
internal fun RecordArtwork(index: Int, hero: Boolean = false) {
    Canvas(Modifier.fillMaxSize()) {
        val (sky, base) = when (index % 4) {
            0 -> Color(0xFF96C5CC) to Color(0xFF213C59)
            1 -> Color(0xFFFF9767) to Color(0xFFAE1745)
            2 -> Color(0xFF96CDFF) to Color(0xFF204B9B)
            else -> Color(0xFFF4DE9B) to Color(0xFF247566)
        }
        drawRect(Brush.linearGradient(listOf(sky, base)))
        val origin = Offset(size.width * if (hero) 0.77f else 0.63f, size.height * 0.44f)
        val r = size.minDimension * if (hero) 0.63f else 0.48f
        val black = Color(0xFF10131F)
        val highlight = Color(0xFF505965)
        drawCircle(Brush.sweepGradient(listOf(black, highlight, black, black, highlight, black, black), origin), r, origin)
        repeat(32) { drawCircle(Color.White.copy(alpha = 0.12f), r * (0.38f + it * 0.019f), origin, style = Stroke(1f)) }
        drawCircle(if (hero) IOS27_ACCENT_RED else sky, r * 0.34f, origin)
        drawCircle(black, r * 0.036f, origin)
    }
}
