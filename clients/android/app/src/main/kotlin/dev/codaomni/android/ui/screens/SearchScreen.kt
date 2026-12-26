// Android 聚合搜索与无限二维唱片墙页：空态全幅纯封面唱片墙 + 悬浮胶囊搜索 + 单曲/歌手/专辑结果与详情叠加层。

package dev.codaomni.android.ui.screens

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.material3.LinearProgressIndicator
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
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.codaomni.android.AppFeedState
import dev.codaomni.android.SearchSession
import dev.codaomni.android.ui.components.AlbumWallFilter
import dev.codaomni.android.ui.components.HomeSectionHeader
import dev.codaomni.android.ui.components.HorizontalAlbumRow
import dev.codaomni.android.ui.components.HorizontalArtistShelf
import dev.codaomni.android.ui.components.InfiniteAlbumWall
import dev.codaomni.android.ui.components.IosSquircleShape
import dev.codaomni.android.ui.components.LiquidGlassSpec
import dev.codaomni.android.ui.components.PlatformFilterChipRow
import dev.codaomni.android.ui.components.SyncLiquidGlassScroll
import dev.codaomni.android.ui.components.TrackItemRow
import dev.codaomni.android.ui.components.TrackListSkeleton
import dev.codaomni.android.ui.components.rememberPageBottomInset
import dev.codaomni.android.ui.components.rememberPageTopInset
import dev.codaomni.android.ui.components.rememberPersistentLazyListState
import dev.codaomni.shared.AlbumDetailModel
import dev.codaomni.shared.AlbumItemModel
import dev.codaomni.shared.ArtistDetailModel
import dev.codaomni.shared.BridgeApiClient
import dev.codaomni.shared.PlatformAccountModel
import dev.codaomni.shared.PlaylistItemModel
import dev.codaomni.shared.SongModel
import kotlin.random.Random
import kotlinx.coroutines.launch

internal fun LiquidGlassSpec.overAlbumWall(): LiquidGlassSpec {
    val surface = pageCanvas.copy(alpha = 0.74f)
    return copy(
        inputBg = surface,
        surfaceCardBg = surface,
        mutedInk = foregroundInk.copy(alpha = 0.78f),
        secondaryInk = foregroundInk.copy(alpha = 0.86f),
    )
}

@Composable
internal fun SearchScreen(
    bridge: BridgeApiClient,
    feedState: AppFeedState,
    authPlatforms: List<PlatformAccountModel> = emptyList(),
    localTracks: List<SongModel> = emptyList(),
    keyword: String,
    onKeywordChange: (String) -> Unit,
    selectedSourceId: String,
    onSelectSourceId: (String) -> Unit,
    session: SearchSession,
    activeSongKey: String?,
    activePlaylistKey: String?,
    isPlaying: Boolean,
    isLight: Boolean,
    onSearch: (String) -> Unit,
    onClearSearch: () -> Unit,
    onPlayList: (List<SongModel>, Int, String?) -> Unit,
    onTogglePlayPause: () -> Unit,
    onEnqueueNext: (SongModel) -> Unit,
    onAddToQueue: (SongModel) -> Unit,
    onShowToast: (String) -> Unit,
) {
    val spec = LiquidGlassSpec.of(isLight)
    val scope = rememberCoroutineScope()
    val results = session.result.songs
    val artistResults = session.result.artists
    val albumResults = session.result.albums
    val searching = session.searching
    val streamingMore = session.streaming
    val listState = key(session.generation) { rememberPersistentLazyListState("search:main:${session.generation}") }
    val focus = LocalFocusManager.current
    var focused by remember { mutableStateOf(false) }
    var composing by remember { mutableStateOf(false) }
    fun submit(source: String) {
        if (composing) return
        focus.clearFocus()
        onSearch(source)
    }
    BackHandler(enabled = focused) { focus.clearFocus() }
    SyncLiquidGlassScroll(listState)
    val topInset = rememberPageTopInset()
    val bottomInset = rememberPageBottomInset()

    var hotKeywords by remember(selectedSourceId) {
        mutableStateOf(feedState.getCachedHotKeywords(selectedSourceId).orEmpty())
    }
    var openedAlbum by remember { mutableStateOf<AlbumItemModel?>(null) }
    var albumDetail by remember { mutableStateOf<AlbumDetailModel?>(null) }
    var openedArtistReq by remember { mutableStateOf<Triple<String, String, String>?>(null) }
    var artistDetail by remember { mutableStateOf<ArtistDetailModel?>(null) }
    var detailLoading by remember { mutableStateOf(false) }

    var openedPlaylist by remember(feedState.accountRevision) { mutableStateOf<PlaylistItemModel?>(null) }
    val hasResults = session.playlists.isNotEmpty() || results.isNotEmpty() || artistResults.isNotEmpty() || albumResults.isNotEmpty()
    val showWallBrowse = !searching && !hasResults && keyword.isBlank()

    // 真实音乐专辑池：优先使用正规专辑目录，严剔个人歌单/UGC/电台及重复封面；仅在真实专辑不足时补充带真实专辑信息的曲目
    val wallAlbums = remember(
        feedState.homeBundle.albums,
        feedState.discoverAlbums,
        feedState.searchWallExtraAlbums,
        feedState.homeBundle.tracks,
        localTracks.size,
        feedState.library.likes,
        selectedSourceId,
        feedState.searchWallSeed,
    ) {
        val rawCatalog = feedState.homeBundle.albums + feedState.discoverAlbums + feedState.searchWallExtraAlbums
        val scopedCatalog = if (selectedSourceId == "aggregate") {
            rawCatalog
        } else {
            rawCatalog.filter { it.sourceId.equals(selectedSourceId, ignoreCase = true) }
        }
        val direct = AlbumWallFilter.filterRealAlbums(scopedCatalog)
        val merged = run {
            val songs = if (selectedSourceId == "library") localTracks + feedState.library.likes
            else feedState.homeBundle.tracks + localTracks
            val fromSongs = songs.mapNotNull {
                AlbumWallFilter.extractRealAlbumFromSong(it)
            }
            val scopedSongs = if (selectedSourceId == "aggregate" || selectedSourceId == "library") {
                fromSongs
            } else {
                fromSongs.filter { it.sourceId.equals(selectedSourceId, ignoreCase = true) }
            }
            AlbumWallFilter.filterRealAlbums(direct + scopedSongs)
        }
        if (merged.size <= 1) merged else merged.shuffled(Random(feedState.searchWallSeed * 7919 + 42))
    }

    BackHandler(enabled = openedPlaylist != null || openedArtistReq != null || openedAlbum != null) {
        when {
            openedArtistReq != null -> openedArtistReq = null
            openedAlbum != null -> openedAlbum = null
            openedPlaylist != null -> openedPlaylist = null
        }
    }

    LaunchedEffect(focused, selectedSourceId, authPlatforms.size) {
        if (focused && selectedSourceId != "library") {
            hotKeywords = feedState.fetchSearchHotKeywordsCached(bridge, selectedSourceId)
        }
    }

    LaunchedEffect(showWallBrowse, selectedSourceId, authPlatforms.size) {
        if (selectedSourceId != "library" && showWallBrowse && wallAlbums.size < 24 && authPlatforms.any { it.enabled }) {
            feedState.loadMoreSearchWallAlbums(bridge, selectedSourceId, hotKeywords, force = true)
        }
    }

    fun openAlbumDetail(album: AlbumItemModel) {
        focus.clearFocus()
        openedArtistReq = null
        openedAlbum = album
        val cached = feedState.getCachedAlbumDetail(album.sourceId, album.id, album.name)
        albumDetail = cached
        if (cached != null) {
            detailLoading = false
            return
        }
        detailLoading = true
        scope.launch {
            val loaded = feedState.fetchAlbumDetailCached(bridge, album.sourceId, album.id, album.name, album.artistName)
            if (openedAlbum?.albumKey == album.albumKey) {
                albumDetail = loaded
                detailLoading = false
            }
        }
    }

    fun openArtistDetail(sourceId: String, artistId: String, artistName: String) {
        if (artistName.isBlank()) return
        focus.clearFocus()
        openedAlbum = null
        openedArtistReq = Triple(sourceId, artistId, artistName)
        val cached = feedState.getCachedArtistDetail(sourceId, artistId, artistName)
        artistDetail = cached
        if (cached != null) {
            detailLoading = false
            return
        }
        detailLoading = true
        scope.launch {
            val loaded = feedState.fetchArtistDetailCached(bridge, sourceId, artistId, artistName)
            if (openedArtistReq?.third == artistName) {
                artistDetail = loaded
                detailLoading = false
            }
        }
    }

    val wallVisible = showWallBrowse && wallAlbums.isNotEmpty()
    val controls = remember(spec, wallVisible) {
        if (wallVisible) spec.overAlbumWall() else spec
    }

    // 底层全幅通顶通边无限唱片墙 + 悬浮顶栏搜索胶囊 + 结果与详情叠加层
    Box(modifier = Modifier.fillMaxSize()) {
        if (wallVisible) {
            key(selectedSourceId) {
                InfiniteAlbumWall(
                    position = feedState.wallPosition(selectedSourceId),
                    paused = openedAlbum != null || openedArtistReq != null,
                    albums = wallAlbums,
                    layoutSeed = feedState.searchWallSeed,
                    isLight = isLight,
                    onAlbumClick = { openAlbumDetail(it) },
                    onExploreMore = {
                        scope.launch {
                            feedState.loadMoreSearchWallAlbums(bridge, selectedSourceId, hotKeywords)
                        }
                    },
                    modifier = Modifier.fillMaxSize(),
                )
            }
        } else if (!showWallBrowse) {
            Box(modifier = Modifier.fillMaxSize().background(spec.pageCanvas))
        }

        Column(modifier = Modifier.fillMaxSize()) {
            // 标题栏已有渐变，仅在输入框和标签内衬底，保留控件之间的封面。
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(top = topInset, start = 18.dp, end = 18.dp, bottom = if (showWallBrowse) 16.dp else 8.dp),
            ) {
                AlbumSearchBar(
                    keyword = keyword,
                    hasResults = hasResults,
                    showRefresh = wallVisible && openedAlbum == null && openedArtistReq == null,
                    spec = controls,
                    onKeywordChange = onKeywordChange,
                    onClearSearch = {
                        composing = false
                        focus.clearFocus()
                        onClearSearch()
                    },
                    onFocus = { focused = it },
                    onComposing = { composing = it },
                    onSearch = { submit(selectedSourceId) },
                    onRefresh = {
                        feedState.shuffleWall()
                        scope.launch {
                            feedState.loadMoreSearchWallAlbums(bridge, selectedSourceId, hotKeywords, force = true)
                        }
                    },
                )

                if (focused) {
                    SearchSuggestions(keyword, hotKeywords, localTracks, feedState, controls) { kw ->
                        if (!composing) {
                            onKeywordChange(kw)
                            submit(selectedSourceId)
                        }
                    }
                }

                Spacer(modifier = Modifier.height(10.dp))

                PlatformFilterChipRow(
                    authPlatforms = authPlatforms,
                    selectedSourceId = selectedSourceId,
                    spec = controls,
                    onSelectSource = { sid ->
                        onSelectSourceId(sid)
                        if (keyword.isNotBlank()) submit(sid)
                    },
                    persistKey = "search:platforms",
                    primarySource = feedState.primarySearchSource,
                    onSetPrimary = { id ->
                        feedState.setSearchPriority(id)
                        onShowToast(if (feedState.primarySearchSource.isEmpty()) "已取消搜索主源" else "已设为搜索主源")
                        if (session.submitted && selectedSourceId == "aggregate") submit(selectedSourceId)
                    },
                )
            }

            if (!showWallBrowse) {
                Box(modifier = Modifier.fillMaxSize().padding(horizontal = 18.dp)) {
                    Column(modifier = Modifier.fillMaxSize()) {
                        if (streamingMore && hasResults) {
                            LinearProgressIndicator(
                                color = spec.foregroundInk.copy(alpha = 0.72f),
                                trackColor = spec.surfaceCardBg,
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .padding(bottom = 8.dp)
                                    .height(2.dp)
                                    .clip(IosSquircleShape(99.dp)),
                            )
                        }
                        if (!streamingMore && hasResults) Spacer(Modifier.height(10.dp))
                        if (searching) {
                            TrackListSkeleton(count = 6, isLight = isLight, modifier = Modifier.padding(top = 6.dp))
                        } else if (!session.submitted) {
                            Spacer(Modifier.height(8.dp))
                        } else if (!hasResults) {
                            Text(
                                text = "暂无匹配结果，请尝试更换关键词",
                                color = spec.secondaryInk,
                                fontSize = 13.sp,
                                modifier = Modifier.padding(top = 18.dp, start = 4.dp),
                            )
                        } else {
                            val isAggregate = selectedSourceId == "aggregate" || selectedSourceId == "library"
                            val platformMap = remember(authPlatforms) { authPlatforms.associateBy { it.sourceId } }
                            LazyColumn(
                                state = listState,
                                modifier = Modifier.fillMaxSize(),
                                contentPadding = PaddingValues(bottom = bottomInset),
                                verticalArrangement = Arrangement.spacedBy(12.dp),
                            ) {
                                if (session.playlists.isNotEmpty()) {
                                    item(key = "search-playlists") { HomeSectionHeader("歌单", session.playlists.size.toString(), spec) {} }
                                    itemsIndexed(session.playlists, key = { _, it -> "playlist-${it.playlistKey}" }) { _, playlist ->
                                        Text(
                                            "${playlist.name} · ${playlist.resolvedSourceName}",
                                            color = spec.foregroundInk,
                                            modifier = Modifier.fillMaxWidth().clickable { openedPlaylist = playlist }.padding(12.dp),
                                        )
                                    }
                                }
                                if (artistResults.isNotEmpty()) {
                                    item(key = "search-artists") {
                                        Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                                            HomeSectionHeader("歌手", artistResults.size.toString(), spec) {
                                                artistResults.firstOrNull()?.let { openArtistDetail(it.sourceId, it.id, it.name) }
                                            }
                                            HorizontalArtistShelf(
                                                artists = artistResults,
                                                isLight = isLight,
                                                onOpenArtist = { ar -> openArtistDetail(ar.sourceId, ar.id, ar.name) },
                                                persistKey = "search:shelf:artists",
                                                platformLookup = platformMap,
                                                showSourceBadge = isAggregate,
                                            )
                                        }
                                    }
                                }
                                if (albumResults.isNotEmpty()) {
                                    item(key = "search-albums") {
                                        Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                                            HomeSectionHeader("专辑", albumResults.size.toString(), spec) {
                                                albumResults.firstOrNull()?.let { openAlbumDetail(it) }
                                            }
                                            HorizontalAlbumRow(
                                                albums = albumResults,
                                                activeAlbumKey = activePlaylistKey,
                                                isPlaying = isPlaying,
                                                isLight = isLight,
                                                onOpenAlbum = { openAlbumDetail(it) },
                                                onPlayAlbum = { alb ->
                                                    if (activePlaylistKey == alb.albumKey) {
                                                        onTogglePlayPause()
                                                    } else {
                                                        onShowToast("正在加载专辑「${alb.name}」…")
                                                        scope.launch {
                                                            val tracks = feedState.fetchAlbumDetailCached(
                                                                bridge,
                                                                alb.sourceId,
                                                                alb.id,
                                                                alb.name,
                                                                alb.artistName,
                                                            )?.tracks.orEmpty()
                                                            if (tracks.isEmpty()) {
                                                                onShowToast("暂未获取到专辑曲目")
                                                            } else {
                                                                onPlayList(tracks, 0, alb.albumKey)
                                                            }
                                                        }
                                                    }
                                                },
                                                persistKey = "search:shelf:albums",
                                                platformLookup = platformMap,
                                                showSourceBadge = isAggregate,
                                            )
                                        }
                                    }
                                }
                                if (results.isNotEmpty()) {
                                    item(key = "search-songs-hdr") {
                                        HomeSectionHeader("单曲", results.size.toString(), spec) {}
                                    }
                                    itemsIndexed(results, key = { _, song -> "sr-${song.songKey}" }) { idx, song ->
                                        TrackItemRow(
                                            song = song,
                                            isActive = activeSongKey == song.songKey,
                                            isPlaying = isPlaying,
                                            isLight = isLight,
                                            onPlay = { onPlayList(results, idx, null) },
                                            onEnqueueNext = { onEnqueueNext(song) },
                                            onOpenArtist = {
                                                openArtistDetail(
                                                    song.sourceId,
                                                    song.artistId,
                                                    song.artistText.substringBefore('/').trim(),
                                                )
                                            },
                                            showDivider = idx + 1 < results.size,
                                            sourceBadge = platformMap[song.sourceId],
                                            showSourceBadge = isAggregate,
                                        )
                                    }
                                }
                            }
                        }
                    }
                }
            } else if (wallAlbums.isEmpty()) {
                Box(
                    modifier = Modifier.fillMaxSize().padding(horizontal = 24.dp),
                    contentAlignment = Alignment.Center,
                ) {
                    Text(
                        text = "轻点上方热门搜索词，或输入关键词检索单曲、歌手与专辑",
                        color = spec.secondaryInk,
                        fontSize = 13.sp,
                    )
                }
            }
        }

        openedPlaylist?.let { playlist ->
            var tracks by remember(playlist.playlistKey) { mutableStateOf<List<SongModel>?>(null) }
            LaunchedEffect(playlist.playlistKey) {
                tracks = feedState.fetchPlaylistDetailCached(bridge, playlist.sourceId, playlist.id, playlist.name)
            }
            Box(Modifier.fillMaxSize().background(spec.pageCanvas).padding(horizontal = 18.dp)) {
                val songs = tracks.orEmpty()
                HomePlaylistDetail(
                    playlist, songs, tracks == null, activeSongKey, isPlaying, isLight,
                    backLabel = "返回搜索", onBack = { openedPlaylist = null },
                    onPlayAll = { if (songs.isNotEmpty()) onPlayList(songs, 0, playlist.playlistKey) },
                    onAddAllToQueue = { songs.forEach(onAddToQueue) },
                    onPlayTrackIndex = { onPlayList(songs, it, playlist.playlistKey) },
                    onEnqueueNext = onEnqueueNext,
                )
            }
        }

        openedAlbum?.let { activeAlbum ->
            Box(
                modifier = Modifier
                    .fillMaxSize()
                    .background(spec.pageCanvas)
                    .padding(horizontal = 18.dp),
            ) {
                AlbumDetailScreen(
                    title = activeAlbum.name,
                    subtitle = activeAlbum.artistName,
                    fallbackCoverUrl = activeAlbum.coverUrl,
                    detail = albumDetail,
                    loading = detailLoading,
                    activeSongKey = activeSongKey,
                    isPlaying = isPlaying,
                    isLight = isLight,
                    onBack = { openedAlbum = null },
                    onOpenArtist = { src, aid, aname -> openArtistDetail(src, aid, aname) },
                    onPlayTracks = { list, idx -> onPlayList(list, idx, activeAlbum.albumKey) },
                    onAddAllToQueue = { list ->
                        list.forEach { onAddToQueue(it) }
                        onShowToast("已将 ${list.size} 首专辑曲目加入播放列表")
                    },
                    onEnqueueNext = onEnqueueNext,
                )
            }
        }

        openedArtistReq?.let { (_, _, artistName) ->
            ArtistDetailScreen(
                artistName = artistName,
                detail = artistDetail,
                loading = detailLoading,
                activeSongKey = activeSongKey,
                isPlaying = isPlaying,
                isLight = isLight,
                onBack = { openedArtistReq = null },
                onOpenAlbum = { openAlbumDetail(it) },
                onPlayTracks = { list, idx -> onPlayList(list, idx, null) },
                onEnqueueNext = onEnqueueNext,
            )
        }
    }
}
