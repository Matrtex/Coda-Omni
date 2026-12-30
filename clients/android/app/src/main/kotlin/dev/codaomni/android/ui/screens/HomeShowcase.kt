// 从同一份真实曲库生成编辑画廊、六格快选与黑胶唱片室，保留原始播放队列索引。
package dev.codaomni.android.ui.screens

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.snapping.rememberSnapFlingBehavior
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.pager.PagerState
import androidx.compose.foundation.pager.HorizontalPager
import androidx.compose.foundation.pager.rememberPagerState
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.key
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.CompositingStrategy
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.codaomni.android.AppFeedState
import dev.codaomni.android.LocalPane
import dev.codaomni.android.target
import dev.codaomni.android.ui.components.*
import dev.codaomni.shared.AlbumItemModel
import dev.codaomni.shared.PlaylistItemModel
import dev.codaomni.shared.SongModel

private class HomePick(
    val title: String,
    val subtitle: String,
    val id: String,
    val cover: String?,
    val active: Boolean = false,
    val referer: String? = null,
    val year: String = "",
    val icon: CodaIconKind? = null,
    val play: (() -> Unit)? = null,
    val open: () -> Unit,
)

@Composable
internal fun HomeShowcase(
    layout: HomeLayout,
    feed: AppFeedState,
    songs: List<SongModel>,
    recent: List<SongModel>,
    playlists: List<PlaylistItemModel>,
    recommendations: List<PlaylistItemModel>,
    spec: LiquidGlassSpec,
    activeSongKey: String?,
    activePlaylistKey: String?,
    isPlaying: Boolean,
    onPlay: (List<SongModel>, Int) -> Unit,
    onOpenAll: () -> Unit,
    onOpenAlbums: () -> Unit,
    onNavigate: (ProfileSubpage) -> Unit,
    fullBleed: Boolean = false,
) {
    val details = feed.details
    fun tracks(rows: List<SongModel>) = trackPicks(rows, activeSongKey, isPlaying) { onPlay(rows, it) }
    val albums = feed.homeBundle.albums.take(24).map { album ->
        albumPick(album, activePlaylistKey, isPlaying, { details.play(album.target()) }, { details.album(album) })
    }
    val lists = (playlists.take(6) + recommendations.take(12)).distinctBy { it.playlistKey }.map { list ->
        HomePick(list.name, list.copywriter.ifBlank { list.resolvedSourceName }, "list:${list.playlistKey}",
            list.coverUrl, isPlaying && activePlaylistKey == list.playlistKey,
            play = { details.play(list.target()) }) { details.playlist(list) }
    }
    val picks = tracks(songs)
    val history = tracks(recent)
    val records = albums.ifEmpty { picks }.ifEmpty { lists }.ifEmpty { history }.distinctBy { it.id }
    fun shortcuts() = listOf(
        Triple("我喜欢的", CodaIconKind.Liked, ProfileSubpage.LIKED),
        Triple("最近播放", CodaIconKind.Report, ProfileSubpage.RECENT),
        Triple("本地音乐", CodaIconKind.LocalMusic, ProfileSubpage.LOCAL),
        Triple("音乐平台", CodaIconKind.AllPlatforms, ProfileSubpage.PLATFORM_MANAGER),
        Triple("设置与关于", CodaIconKind.Settings, ProfileSubpage.SETTINGS),
    ).map { (name, icon, page) -> HomePick(name, "", page.name, null, icon = icon) { onNavigate(page) } } +
        HomePick("我的歌单", "", "lists", null, icon = CodaIconKind.Library, open = onOpenAll)
    val welcome = HomePick("发现好音乐", "连接音乐平台，获取每日推荐", "welcome", null) {
        onNavigate(ProfileSubpage.PLATFORM_MANAGER)
    }
    val pane = LocalPane.current
    val split = pane.pageWidth >= 600.dp && (pane.landscape || pane.height >= 420.dp)
    val vinyl = records.ifEmpty { listOf(welcome) }
    val pager = key(layout, feed.homeSourceId) { rememberPagerState { vinyl.size } }
    val startInset = if (fullBleed) HomeGutter else 0.dp
    val primary: @Composable () -> Unit = {
        when (layout) {
            HomeLayout.E -> {
                val stories = (picks + albums + lists).ifEmpty { history }.sortedBy { it.cover.isNullOrBlank() }
                Box(Modifier.padding(start = startInset)) {
                    StoryGallery(stories.distinctBy { it.id }.ifEmpty { listOf(welcome) }, spec, feed.homeSourceId)
                }
            }
            HomeLayout.F -> Box(Modifier.padding(start = startInset)) {
                QuickGrid((lists + history + picks + albums + shortcuts()).distinctBy { it.id }.take(6), spec)
            }
            HomeLayout.G -> VinylGallery(
                records = vinyl,
                pager = pager,
                spec = spec,
                horizontalBleed = if (split) 14.dp else if (fullBleed) HomeGutter else 12.dp,
            )
        }
    }
    val secondary: @Composable () -> Unit = {
        val secondaryInset = if (split) 0.dp else startInset
        when {
            layout == HomeLayout.E && history.isNotEmpty() ->
                Box(Modifier.padding(start = secondaryInset)) {
                    CoverShelf("最近播放", history, spec, large = false) { onNavigate(ProfileSubpage.RECENT) }
                }
            layout == HomeLayout.E ->
                Box(Modifier.padding(start = secondaryInset)) {
                    MagazinePlaylists(feed, playlists, activePlaylistKey, isPlaying, spec, onOpenAll, onNavigate)
                }
            layout == HomeLayout.F && records.isNotEmpty() ->
                Box(Modifier.padding(start = secondaryInset)) {
                    CoverShelf(if (albums.isNotEmpty()) "新碟上架" else "为你精选", records, spec, large = true,
                        openAll = onOpenAlbums.takeIf { albums.isNotEmpty() })
                }
            layout == HomeLayout.G && records.size > 1 -> {
                val others = records.filterIndexed { index, _ -> index != pager.settledPage }
                Box(Modifier.padding(start = secondaryInset)) {
                    RecordList(if (albums.isNotEmpty()) "新到唱片" else "为你精选", others.take(4), spec)
                }
            }
        }
    }
    key(layout, feed.homeSourceId) {
        if (split) {
            Row(
                Modifier.fillMaxWidth().padding(start = if (layout == HomeLayout.G && fullBleed) HomeGutter - 14.dp else startInset),
                horizontalArrangement = Arrangement.spacedBy(HomeGutter),
            ) {
                Box(Modifier.weight(1f)) { primary() }
                Box(Modifier.weight(1f)) { secondary() }
            }
        } else Column(verticalArrangement = Arrangement.spacedBy(24.dp)) {
            primary()
            secondary()
        }
    }
}

private fun albumPick(
    album: AlbumItemModel, active: String?, playing: Boolean, play: () -> Unit, open: () -> Unit,
) = HomePick(album.name, album.artistName, "album:${album.albumKey}", album.coverUrl,
    playing && active == album.albumKey,
    year = album.publishDate.take(4).takeIf { it.length == 4 && it.all(Char::isDigit) }.orEmpty(),
    play = play, open = open)

private fun trackPicks(rows: List<SongModel>, active: String?, playing: Boolean, play: (Int) -> Unit) =
    rows.take(24).mapIndexed { index, song ->
        HomePick(song.title, song.artistText, "song:${song.songKey}", song.coverUrl,
            playing && active == song.songKey, song.coverReferer) { play(index) }
    }.distinctBy { it.id }

@Composable
internal fun QuickEditorial(
    songs: List<SongModel>, active: String?, playing: Boolean, spec: LiquidGlassSpec, source: String, play: (Int) -> Unit,
) {
    StoryGallery(trackPicks(songs, active, playing, play), spec, source, wide = true)
}

@Composable
private fun StoryGallery(rows: List<HomePick>, spec: LiquidGlassSpec, sourceId: String, wide: Boolean = false) {
    val pane = LocalPane.current
    val state = rememberPersistentLazyListState("home:stories:$wide:$sourceId")
    BoxWithConstraints(Modifier.fillMaxWidth()) {
        val width = if (pane.landscape) minOf(maxWidth - HomeGutter, (pane.height - 146.dp).coerceIn(162.dp, 300.dp))
            else minOf((maxWidth + HomeGutter) * 0.735f, 396.dp)
        val height = when {
            wide -> width * 0.64f
            pane.landscape -> width
            else -> width * 1.33f
        }
        LazyRow(
            state = state,
            flingBehavior = rememberSnapFlingBehavior(state, snapPosition = androidx.compose.foundation.gestures.snapping.SnapPosition.Start),
            contentPadding = PaddingValues(end = HomeGutter), horizontalArrangement = Arrangement.spacedBy(13.dp),
        ) {
            itemsIndexed(rows, key = { _, item -> item.id }, contentType = { _, _ -> "story" }) { index, item ->
                val art = rememberCachedArtwork(item.cover, item.id, maxOf(width, height).value.toInt(), item.referer)
                val shape = IosSquircleShape(19.dp)
                GlassCoverBox(art, Modifier.size(width, height).clip(shape)
                    .iosTactileClickable(pressedScale = 0.985f, onClick = item.open)) { capture ->
                    if (art != null) Image(art, null, capture.fillMaxSize(), contentScale = ContentScale.Crop)
                    else RecordArtwork(index, hero = true)
                    Box(Modifier.matchParentSize().background(Brush.verticalGradient(
                        0.38f to Color.Transparent, 0.7f to Color.Black.copy(alpha = 0.24f),
                        1f to Color.Black.copy(alpha = 0.82f),
                    )))
                    Row(Modifier.align(Alignment.BottomStart).fillMaxWidth().padding(18.dp),
                        verticalAlignment = Alignment.Bottom, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(3.dp)) {
                            val size = minOf(if (item.title.length > 10) 23f else 28f, 32f / LocalDensity.current.fontScale)
                            Text(item.title, color = Color.White, fontWeight = FontWeight.Bold, fontSize = size.sp,
                                lineHeight = (size + 4).sp, maxLines = 2, overflow = TextOverflow.Ellipsis)
                            Text(item.subtitle, color = Color.White.copy(alpha = 0.92f), fontSize = 15.sp,
                                fontWeight = FontWeight.Medium, maxLines = 1, overflow = TextOverflow.Ellipsis)
                        }
                        if (item.id != "welcome") {
                            CardPlayOrbButton(item.active, spec.isLight, item.play ?: item.open, size = 42.dp)
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun QuickGrid(items: List<HomePick>, spec: LiquidGlassSpec) {
    Column(Modifier.padding(end = HomeGutter), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        items.chunked(2).forEachIndexed { row, pair ->
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                pair.forEachIndexed { col, item ->
                    Row(Modifier.weight(1f).clip(IosSquircleShape(9.dp)).background(spec.surfaceCardBg)
                        .iosTactileClickable(onClick = item.open), verticalAlignment = Alignment.CenterVertically) {
                        Box(Modifier.size(55.dp), contentAlignment = Alignment.Center) {
                            if (item.icon != null) CodaIcon(item.icon, spec.platformAccent, 22.dp)
                            else PickCover(item, row * 2 + col, 55.dp)
                        }
                        Text(item.title, Modifier.weight(1f).padding(horizontal = 10.dp),
                            color = if (item.active) spec.platformAccent else spec.foregroundInk,
                            fontSize = 14.sp, lineHeight = 18.sp, fontWeight = FontWeight.Bold,
                            maxLines = 2, overflow = TextOverflow.Ellipsis)
                    }
                }
            }
        }
    }
}

@Composable
private fun CoverShelf(
    title: String, items: List<HomePick>, spec: LiquidGlassSpec, large: Boolean, openAll: (() -> Unit)? = null,
) {
    val pane = LocalPane.current
    Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
        HomeSectionHeader(title, null, spec, Modifier.padding(end = HomeGutter), openAll)
        BoxWithConstraints(Modifier.fillMaxWidth()) {
            val side = if (pane.landscape) (pane.height - 224.dp).coerceIn(106.dp, 172.dp)
                else ((maxWidth + HomeGutter) * if (large) 0.52f else 0.355f).coerceAtMost(288.dp)
            LazyRow(contentPadding = PaddingValues(end = HomeGutter), horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                itemsIndexed(items, key = { _, item -> item.id }, contentType = { _, _ -> "cover" }) { index, item ->
                    Column(Modifier.width(side).iosTactileClickable(onClick = item.open)) {
                        PickCover(item, index, side, 11.dp)
                        Spacer(Modifier.height(8.dp))
                        PickLabel(item, spec, large)
                    }
                }
            }
        }
    }
}

@Composable
private fun PickCover(item: HomePick, index: Int, side: Dp, radius: Dp = 0.dp) {
    val art = rememberCachedArtwork(item.cover, item.id, side.value.toInt(), item.referer)
    Box(Modifier.size(side).clip(IosSquircleShape(radius))) {
        if (art != null) Image(art, null, Modifier.fillMaxSize(), contentScale = ContentScale.Crop)
        else RecordArtwork(index)
    }
}

@Composable
private fun PickLabel(item: HomePick, spec: LiquidGlassSpec, large: Boolean) {
    Text(item.title, color = if (item.active) spec.platformAccent else spec.foregroundInk,
        fontSize = if (large) 16.5.sp else 15.5.sp, lineHeight = 21.sp, letterSpacing = (-0.2).sp,
        fontWeight = FontWeight.SemiBold, maxLines = 1, overflow = TextOverflow.Ellipsis)
    Text(item.subtitle, color = spec.subtitleInk, fontSize = 13.5.sp, lineHeight = 18.sp,
        maxLines = 1, overflow = TextOverflow.Ellipsis)
}

@Composable
private fun VinylGallery(
    records: List<HomePick>,
    pager: PagerState,
    spec: LiquidGlassSpec,
    horizontalBleed: Dp = HomeGutter,
) {
    val pane = LocalPane.current
    val turn = LocalTurn.current
    val locked = turn?.locked == true
    val restingShape = remember { IosSquircleShape(SleeveCornerRadius) }
    if (turn != null) {
        SideEffect { turn.scrolling = pager.isScrollInProgress }
        DisposableEffect(turn, pager) {
            onDispose { turn.scrolling = false; turn.candidate = null }
        }
    }
    // 使用水平 contentPadding 为封套四边留足阴影扩散空间，避免 HorizontalPager 裁切左缘或翻面落影。
    HorizontalPager(
        state = pager,
        modifier = Modifier.fillMaxWidth(),
        contentPadding = PaddingValues(horizontal = horizontalBleed),
        pageSpacing = horizontalBleed + 8.dp,
        key = { records[it].id },
        userScrollEnabled = !locked,
    ) { index ->
        val item = records[index]
        BoxWithConstraints(Modifier.fillMaxWidth()) {
            val side = if (pane.landscape) minOf(maxWidth * 0.84f, (pane.height - 222.dp).coerceIn(145.dp, 288.dp))
                else minOf(maxWidth * 0.84f, (pane.height - 260.dp).coerceIn(220.dp, 360.dp))
            val art = rememberCachedArtwork(item.cover, item.id, side.value.toInt(), item.referer)
            val current = index == pager.settledPage
            val fits = side >= 260.dp && !pane.landscape && LocalDensity.current.fontScale <= 1.2f
            if (current && turn != null) {
                SideEffect { turn.candidate = item.id.takeIf { fits && art != null } }
            }
            Column(Modifier.fillMaxWidth().iosTactileClickable(enabled = !locked, pressedScale = 0.985f, onClick = item.open)) {
                Box(Modifier.width(side / 0.84f).height(side)) {
                    // 将固定的 88 圈唱纹合成一层，横划时只移动这一层。
                    Canvas(Modifier.align(Alignment.CenterEnd).size(side * 0.97f).graphicsLayer {
                        compositingStrategy = CompositingStrategy.Offscreen
                    }) {
                        val r = size.minDimension / 2
                        val black = Color(0xFF0B0B0C)
                        val gleam = Color(0xFF525257)
                        drawCircle(Brush.sweepGradient(
                            0f to gleam, 0.055f to black, 0.35f to black, 0.5f to gleam,
                            0.65f to black, 0.945f to black, 1f to gleam,
                        ))
                        repeat(88) { drawCircle(Color.White.copy(alpha = 0.12f),
                            r * (0.55f + it * 0.005f), style = Stroke(0.65f)) }
                        drawCircle(Color(0xFF424245), r, style = Stroke(1.dp.toPx()))
                    }
                    if (current && fits && turn != null && art != null) RecordSleeve(art, side, spec, turn)
                    else Box(Modifier.size(side)) {
                        SleeveShadowCanvas(
                            shape = restingShape,
                            isLight = spec.isLight,
                            reduced = true,
                            phaseProvider = { 0f },
                            modifier = Modifier.matchParentSize(),
                        )
                        Box(Modifier.matchParentSize().clip(restingShape)) {
                            if (art == null) RecordArtwork(index)
                            else Image(art, null, Modifier.fillMaxSize(), contentScale = ContentScale.Crop)
                        }
                    }
                }
                Spacer(Modifier.height(14.dp))
                Row(verticalAlignment = Alignment.CenterVertically) {
                    val titleSp = if (this@BoxWithConstraints.maxWidth < 340.dp) 25.sp else 30.sp
                    Column(Modifier.weight(1f)) {
                        Text(item.title, color = spec.foregroundInk, fontWeight = FontWeight.ExtraBold,
                            letterSpacing = (-0.75).sp, fontSize = titleSp, maxLines = 1, overflow = TextOverflow.Ellipsis)
                        Text(item.subtitle, color = spec.subtitleInk, fontSize = 15.5.sp,
                            fontWeight = FontWeight.Normal, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    }
                    if (item.play != null) CardPlayOrbButton(item.active, spec.isLight, item.play, size = 42.dp)
                }
            }
        }
    }
}

@Composable
private fun RecordList(title: String, items: List<HomePick>, spec: LiquidGlassSpec) {
    Column(Modifier.fillMaxWidth().padding(end = HomeGutter)) {
        HorizontalDivider(color = spec.foregroundInk.copy(alpha = 0.14f), thickness = 0.7.dp)
        Text(title, Modifier.padding(top = 18.dp, bottom = 10.dp), fontSize = 22.sp, lineHeight = 27.sp,
            letterSpacing = (-0.45).sp, fontWeight = FontWeight.Bold, color = spec.foregroundInk)
        items.forEachIndexed { index, item ->
            RecordRow(item, index, spec)
            HorizontalDivider(color = spec.foregroundInk.copy(alpha = 0.11f), thickness = 0.5.dp)
        }
    }
}

@Composable
internal fun AlbumCollectionRow(
    album: AlbumItemModel, index: Int, spec: LiquidGlassSpec, active: String?, playing: Boolean,
    onPlay: () -> Unit, onOpen: () -> Unit,
) {
    RecordRow(albumPick(album, active, playing, onPlay, onOpen), index, spec, showPlay = true)
}

@Composable
private fun RecordRow(item: HomePick, index: Int, spec: LiquidGlassSpec, showPlay: Boolean = false) {
    Row(Modifier.fillMaxWidth().iosTactileClickable(onClick = item.open).padding(vertical = 11.dp),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(14.dp)) {
        PickCover(item, index, 60.dp, 6.dp)
        Column(Modifier.weight(1f)) { PickLabel(item, spec, true) }
        if (item.year.isNotBlank()) Text(item.year, color = spec.subtitleInk, fontSize = 13.5.sp)
        if (showPlay && item.play != null) CardPlayOrbButton(item.active, spec.isLight, item.play)
    }
}
