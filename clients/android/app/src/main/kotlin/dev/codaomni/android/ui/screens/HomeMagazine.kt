// 首屏封面故事与个人歌单画廊，缺图时用本地绘制的唱片图形占位。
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
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.codaomni.android.AppFeedState
import dev.codaomni.android.LocalActions
import dev.codaomni.android.LocalPane
import dev.codaomni.android.PlaylistCoverCodec
import dev.codaomni.android.target
import dev.codaomni.android.ui.components.*
import dev.codaomni.shared.PlaylistItemModel
import dev.codaomni.shared.SongModel

@Composable
internal fun HomeMagazine(
    feed: AppFeedState,
    songs: List<SongModel>,
    playlists: List<PlaylistItemModel>,
    recommendations: List<PlaylistItemModel>,
    spec: LiquidGlassSpec,
    activeSongKey: String?,
    activePlaylistKey: String?,
    isPlaying: Boolean,
    onPlay: (Int) -> Unit,
    onOpenAll: () -> Unit,
    onNavigate: (ProfileSubpage) -> Unit,
) {
    val pane = LocalPane.current
    val split = pane.landscape && pane.pageWidth >= 600.dp
    val story: @Composable () -> Unit = {
        Box(Modifier.padding(end = HomeGutter)) {
            val index = songs.indexOfFirst { !it.coverUrl.isNullOrBlank() }.coerceAtLeast(0)
            val song = songs.getOrNull(index)
            val album = feed.homeBundle.albums.firstOrNull()
            val playlist = recommendations.firstOrNull() ?: playlists.firstOrNull()
            val details = feed.details
            when {
                song != null -> CoverStory(song.title, listOf(song.artistText, song.albumName).filter { it.isNotBlank() }
                    .joinToString(" · "), rememberCachedArtwork(song.coverUrl, song.songKey, 420, song.coverReferer),
                    spec, activeSongKey == song.songKey && isPlaying,
                    companions = remember(songs, song.coverUrl) {
                        songs.asSequence().filter { !it.coverUrl.isNullOrBlank() && it.coverUrl != song.coverUrl }
                            .distinctBy { it.coverUrl }.take(2).toList()
                    },
                    onPlay = { onPlay(index) })
                album != null -> CoverStory(album.name, album.artistName, rememberCachedArtwork(album.coverUrl, album.albumKey, 420),
                    spec, activePlaylistKey == album.albumKey && isPlaying,
                    onOpen = { details.album(album) }, onPlay = { details.play(album.target()) })
                playlist != null -> CoverStory(playlist.name, playlist.copywriter.ifBlank { playlist.resolvedSourceName },
                    rememberCachedArtwork(playlist.coverUrl, playlist.playlistKey, 420), spec,
                    activePlaylistKey == playlist.playlistKey && isPlaying,
                    onOpen = { details.playlist(playlist) }, onPlay = { details.play(playlist.target()) })
                else -> CoverStory("发现好音乐", "添加音源", null, spec, false,
                    onOpen = { onNavigate(ProfileSubpage.PLATFORM_MANAGER) })
            }
        }
    }
    val gallery: @Composable () -> Unit = {
        MagazinePlaylists(feed, playlists, activePlaylistKey, isPlaying, spec, onOpenAll, onNavigate)
    }
    if (split) {
        Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
            Box(Modifier.weight(1.12f)) { story() }
            Box(Modifier.weight(1f)) { gallery() }
        }
    } else {
        Column(verticalArrangement = Arrangement.spacedBy(22.dp)) {
            story()
            gallery()
        }
    }
}

@Composable
private fun CoverStory(
    title: String,
    subtitle: String,
    art: ImageBitmap?,
    spec: LiquidGlassSpec,
    active: Boolean,
    companions: List<SongModel> = emptyList(),
    onOpen: (() -> Unit)? = null,
    onPlay: (() -> Unit)? = null,
) {
    val pane = LocalPane.current
    if (!pane.landscape) {
        Column(Modifier.fillMaxWidth().iosTactileClickable(onClick = requireNotNull(onOpen ?: onPlay))) {
            BoxWithConstraints(Modifier.fillMaxWidth(), contentAlignment = Alignment.Center) {
                val edge = (maxWidth * .64f).coerceAtMost(320.dp)
                val shape = IosSquircleShape(edge * .12f)
                // 后排只用不同的真实封面。左右同时就绪后出现，缺图时仍以完整主封面居中。
                val sides = companions.map { rememberCachedArtwork(it.coverUrl, it.songKey, 224, it.coverReferer) }
                if (art != null && sides.size == 2 && sides.all { it != null }) {
                    sides.forEachIndexed { i, side ->
                        val sign = if (i == 0) -1f else 1f
                        Image(requireNotNull(side), null, Modifier.offset(x = edge * .31f * sign)
                            .rotate(sign * 9f).size(edge * .80f).clip(shape), contentScale = ContentScale.Crop)
                    }
                }
                Box(Modifier.size(edge).clip(shape)) {
                    if (art != null) Image(art, null, Modifier.fillMaxSize(), contentScale = ContentScale.Crop)
                    else RecordArtwork(0, hero = true)
                }
            }
            Row(Modifier.fillMaxWidth().padding(top = 14.dp), verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(3.dp)) {
                    Text(title, color = spec.foregroundInk, fontSize = 22.sp, lineHeight = 28.sp,
                        fontWeight = FontWeight.Bold, maxLines = 2, overflow = TextOverflow.Ellipsis)
                    if (subtitle.isNotBlank()) Text(subtitle, color = spec.secondaryInk, fontSize = 13.sp,
                        lineHeight = 18.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
                }
                if (onPlay != null) GlassAction(spec, onPlay, contentPadding = PaddingValues(horizontal = 16.dp)) {
                    if (active) AnimatedEqualizerWave(spec.spark, modifier = Modifier.semantics { contentDescription = "正在播放" })
                    else CodaSfIcon(CodaSfGlyph.Play, spec.spark, 14.dp, contentDescription = "播放")
                } else CodaSfIcon(CodaSfGlyph.ChevronRight, spec.secondaryInk, 16.dp)
            }
        }
        return
    }
    val fontScale = LocalDensity.current.fontScale
    val frame = Modifier.height((pane.height - 142.dp).coerceIn(168.dp, 306.dp))
    GlassCoverBox(art, Modifier.fillMaxWidth().then(frame).clip(IosSquircleShape(23.dp))
        .iosTactileClickable(pressedScale = 0.986f, onClick = requireNotNull(onOpen ?: onPlay))) { capture ->
        if (art != null) Image(art, null, capture.fillMaxSize(), contentScale = ContentScale.Crop)
        else RecordArtwork(0, hero = true)
        Box(Modifier.fillMaxSize().background(Brush.verticalGradient(
            0f to Color.Black.copy(alpha = 0.38f), 0.32f to Color.Transparent,
            0.56f to Color.Black.copy(alpha = 0.20f), 1f to Color(0xDB050916),
        )))
        val inset = 15.dp
        Text("今日推荐", Modifier.padding(inset), color = Color.White, fontWeight = FontWeight.Bold,
            fontSize = minOf(14f, 16f / fontScale).sp, letterSpacing = 1.sp)
        Row(Modifier.align(Alignment.BottomStart).fillMaxWidth().padding(inset),
            verticalAlignment = Alignment.Bottom, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
            Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                val titleSize = 25f
                Text(title, color = Color.White, fontSize = minOf(titleSize, 38f / fontScale).sp,
                    lineHeight = minOf(titleSize + 6, 44f / fontScale).sp, letterSpacing = (-0.7).sp,
                    fontWeight = FontWeight.Bold, maxLines = 1,
                    overflow = TextOverflow.Ellipsis)
                Text(subtitle, color = Color.White, fontWeight = FontWeight.Medium, maxLines = 1,
                    fontSize = minOf(14f, 18f / fontScale).sp, overflow = TextOverflow.Ellipsis)
            }
            if (onPlay != null) CardPlayOrbButton(active, spec.isLight, onPlay, size = 46.dp)
            else CodaSfIcon(CodaSfGlyph.ChevronRight, Color.White, 21.dp)
        }
    }
}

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
    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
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
                GalleryCard(pl.name, if (pl.trackCount > 0) "${pl.trackCount} 首" else pl.resolvedSourceName,
                    art, index, width, spec, activePlaylistKey == pl.playlistKey && isPlaying) { feed.details.playlist(pl) }
            }
            itemsIndexed(local, key = { _, list -> "device:${list.id}" }) { index, list ->
                val song = list.songs.firstOrNull { !it.coverUrl.isNullOrBlank() }
                val art = remember(list.coverImage) { PlaylistCoverCodec.decodeForDisplay(list.coverImage) }
                    ?: song?.let { rememberCachedArtwork(it.coverUrl, it.songKey, 168, it.coverReferer) }
                GalleryCard(list.title, "${list.songs.size} 首", art, index, width, spec,
                    activePlaylistKey == "local:${list.id}" && isPlaying) {
                    store?.selected = list.id
                    store?.open = true
                }
            }
            if (local.isEmpty() && playlists.isEmpty()) {
                item {
                    GalleryCard("我喜欢的", "${feed.library.listing.total} 首", null, 1, width, spec) {
                        onNavigate(ProfileSubpage.LIKED)
                    }
                }
                item {
                    GalleryCard("最近播放", "回顾收听记录", null, 2, width, spec) { onNavigate(ProfileSubpage.RECENT) }
                }
                if (store != null) item {
                    GalleryCard("自建歌单", "新建或导入歌单", null, 3, width, spec) { store.open = true }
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
        GlassCoverBox(art.takeIf { active }, Modifier.size(width).clip(IosSquircleShape(width * .12f))) { capture ->
            if (art != null) Image(art, null, capture.fillMaxSize(), contentScale = ContentScale.Crop)
            else RecordArtwork(index)
            if (active) Box(Modifier.align(Alignment.BottomEnd).padding(8.dp).size(30.dp)
                .compactGlass(spec.isLight), contentAlignment = Alignment.Center) {
                AnimatedEqualizerWave(spec.signalInk)
            }
        }
        Spacer(Modifier.height(7.dp))
        Text(name, color = spec.foregroundInk, fontWeight = FontWeight.SemiBold, fontSize = 15.sp,
            maxLines = 1, overflow = TextOverflow.Ellipsis)
        Text(caption, color = spec.mutedInk, fontSize = 13.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
    }
}

@Composable
private fun RecordArtwork(index: Int, hero: Boolean = false) {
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
        drawCircle(sky, r * 0.34f, origin)
        drawCircle(black, r * 0.036f, origin)
    }
}
