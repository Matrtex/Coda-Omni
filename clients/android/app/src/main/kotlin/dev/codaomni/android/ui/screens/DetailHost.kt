// 管理详情返回栈、完整作品列表和各自的尾页加载状态。
package dev.codaomni.android.ui.screens

import androidx.activity.compose.BackHandler
import androidx.compose.animation.AnimatedContent
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import dev.codaomni.android.DetailNavigation
import dev.codaomni.android.DetailRows
import dev.codaomni.android.ui.components.*
import dev.codaomni.shared.*
import kotlinx.coroutines.launch

@Composable
internal fun DetailTail(rows: DetailRows, spec: LiquidGlassSpec) {
    val offset = rows.next ?: return
    val scope = rememberCoroutineScope()
    if (offset == 0 && !rows.error) return
    Box(Modifier.fillMaxWidth().padding(10.dp), contentAlignment = Alignment.Center) {
        if (rows.error) {
            TextButton(onClick = { scope.launch { rows.load(offset) } }) {
                Text("加载失败，点此重试", color = spec.activeAccent)
            }
        } else {
            LaunchedEffect(rows, offset) { rows.load(offset) }
            CircularProgressIndicator(Modifier.size(20.dp), color = spec.activeAccent, strokeWidth = 2.dp)
        }
    }
}

private data class DetailRouteState(
    val entry: dev.codaomni.android.DetailEntry?,
    val depth: Int,
)

@Composable
internal fun DetailHost(nav: DetailNavigation, isLight: Boolean, frame: Modifier) {
    val activeEntry = nav.stack.lastOrNull()
    val routeState = DetailRouteState(activeEntry, nav.stack.size)
    val motion = LocalMotion.current
    val parentHeroSetter = LocalImmersiveHeroSetter.current
    BackHandler(enabled = activeEntry != null) { nav.back() }
    AnimatedContent(
        targetState = routeState,
        contentKey = { it.entry },
        transitionSpec = {
            appPageTransition(
                motion = motion,
                isPush = targetState.depth > initialState.depth,
                hasInitialContent = initialState.entry != null,
                hasTargetContent = targetState.entry != null,
            )
        },
        label = "detailStackNav",
    ) { state ->
        val entry = state.entry ?: return@AnimatedContent
        val isActive = entry == activeEntry
        val playback = nav.playback
        val twoColumns = useTwoColumns()
        val spec = LiquidGlassSpec.of(isLight)
        val rows = entry.rows
        val t = rows.target
        val m = rows.meta
        val albums = entry.albums
        val name = m?.name ?: t.name
        val active = playback.currentSong?.songKey
        val playing = playback.isPlaying
        val loading = rows.next == 0 && !rows.error
        val scope = rememberCoroutineScope()
        val retry: () -> Unit = {
            scope.launch {
                rows.retryEmpty()
                if (albums != null) rows.fillArtist()
            }
        }
        LaunchedEffect(rows) {
            if (t.kind != DetailKind.ALBUM && rows.next == 0 && !rows.error) {
                rows.load(0)
            }
            if (albums != null) rows.fillArtist()
        }
        LaunchedEffect(albums) { if (albums?.next == 0 && !albums.error) albums.load(0) }
        val fullBleedDetail = !entry.expanded
        CompositionLocalProvider(
            LocalDetailFrame provides frame,
            LocalImmersiveHeroSetter provides if (isActive) parentHeroSetter else null,
        ) {
            Box(Modifier.fillMaxSize().pageBackground(spec).then(if (fullBleedDetail) Modifier else frame.padding(horizontal = 18.dp))) {
                when {
                    entry.expanded -> {
                        val state = rememberPersistentLazyListState("all:${t.kind}:${t.key}")
                        val label = if (t.kind == DetailKind.ARTIST_ALBUMS) "专辑" else "歌曲"
                        LazyColumn(
                            state = state, contentPadding = detailScrollPadding(),
                            modifier = Modifier.fillMaxSize().clickable { },
                        ) {
                            item {
                                TextButton(onClick = nav::back) { Text("‹  $name · 全部$label", color = spec.activeAccent) }
                            }
                            adaptiveRows(rows.songs, twoColumns, key = { _, song -> song.songKey }) { i, song ->
                                TrackItemRow(song, active == song.songKey, playing, isLight,
                                    { nav.play(rows, i) }, { playback.enqueueNext(song) })
                            }
                            itemsIndexed(rows.albums, key = { _, album -> album.albumKey }) { _, album ->
                                ArtistLatestReleaseCard(album, isLight, spec, nav::album, Modifier.padding(vertical = 6.dp), showLabel = false)
                            }
                            item { DetailTail(rows, spec) }
                        }
                    }
                    albums != null -> {
                        val meta = m ?: albums.meta
                        ArtistDetailScreen(
                            name, ArtistDetailModel(t.id, t.source, meta?.name ?: name,
                                avatarUrl = meta?.cover ?: albums.meta?.cover ?: t.cover,
                                briefDesc = meta?.description.orEmpty().ifBlank { albums.meta?.description.orEmpty() },
                                aliases = (m?.aliases.orEmpty() + albums.meta?.aliases.orEmpty()).distinct(),
                                music = (meta?.music ?: DetailMusicInfo()).copy(
                                    genres = (m?.music?.genres.orEmpty() + albums.meta?.music?.genres.orEmpty()).distinct(),
                                    tags = (m?.music?.tags.orEmpty() + albums.meta?.music?.tags.orEmpty()).distinct(),
                                    subtitle = meta?.music?.subtitle.orEmpty().ifBlank { albums.meta?.music?.subtitle.orEmpty() },
                                ),
                                musicSize = rows.total, albumSize = albums.total, hotSongs = rows.songs, albums = albums.albums),
                            loading && albums.albums.isEmpty(), active, playing, isLight, nav::back, retry, nav::album,
                            { _, i -> nav.play(rows, i) }, playback::enqueueNext,
                            { nav.expand(rows) }, { nav.expand(albums) }, meta?.referer ?: albums.meta?.referer,
                            { if (rows.error && rows.songs.isNotEmpty()) DetailTail(rows, spec) },
                            { if (albums.error || albums.next == 0) DetailTail(albums, spec) },
                            checkNotNull(entry.titleEntry), rows.artistReady && (albums.meta != null || albums.error),
                            !rows.error && !albums.error && !rows.supplementFailed,
                            m?.songs.orEmpty().take(50).map { it.title } +
                                albums.meta?.albums.orEmpty().take(30).map { it.name } + meta?.aliases.orEmpty(),
                            listOfNotNull(m?.description, albums.meta?.description).distinct().joinToString("。"),
                        )
                    }
                    t.kind == DetailKind.ALBUM -> AlbumDetailScreen(
                        name, t.artist, t.cover,
                        AlbumDetailModel(t.id, t.source, name, m?.artist ?: t.artist, m?.artistId ?: t.artistId,
                            m?.cover, m?.publishDate ?: t.publishDate, m?.company.orEmpty(), m?.description.orEmpty(),
                            rows.songs, music = m?.music ?: DetailMusicInfo()),
                        loading, active, playing, isLight, nav::back, retry, nav::artist, { _, i -> nav.play(rows, i) },
                        { nav.play(rows, append = true) }, playback::enqueueNext, rows.total, m?.referer,
                    ) { if (isActive && rows.songs.isNotEmpty()) DetailTail(rows, spec) }
                    else -> HomePlaylistDetail(
                        (t.playlist ?: PlaylistItemModel(t.id, t.source, sourceName = t.source, name = name)).copy(
                            name = name, coverUrl = m?.cover ?: t.cover, trackCount = rows.total,
                            sourceName = t.playlist?.sourceName.orEmpty().ifBlank { t.source },
                            copywriter = m?.description ?: t.playlist?.copywriter.orEmpty(),
                            music = m?.music ?: t.playlist?.music ?: DetailMusicInfo(),
                        ),
                        rows.songs, loading, active, playing, isLight, "返回", nav::back, retry, { nav.play(rows) },
                        { nav.play(rows, append = true) }, { nav.play(rows, it) }, playback::enqueueNext, m?.referer,
                    ) { if (rows.songs.isNotEmpty()) DetailTail(rows, spec) }
                }
            }
        }
    }
}
