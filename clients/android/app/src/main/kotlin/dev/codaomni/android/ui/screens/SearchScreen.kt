// Android 聚合搜索与无限二维唱片墙页：空态全幅纯封面唱片墙 + 悬浮胶囊搜索 + 单曲/歌手/专辑结果与详情叠加层。

package dev.codaomni.android.ui.screens

import androidx.activity.compose.BackHandler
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
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.wrapContentWidth
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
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
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.codaomni.android.ui.components.LocalLandscapeHeader
import dev.codaomni.android.AppFeedState
import dev.codaomni.android.LocalPane
import dev.codaomni.android.SearchSession
import dev.codaomni.android.target
import dev.codaomni.android.ui.components.AlbumWallFilter
import dev.codaomni.android.ui.components.HomeSectionHeader
import dev.codaomni.android.ui.components.HorizontalAlbumRow
import dev.codaomni.android.ui.components.HorizontalArtistShelf
import dev.codaomni.android.ui.components.InfiniteAlbumWall
import dev.codaomni.android.ui.components.IosSquircleShape
import dev.codaomni.android.ui.components.LiquidGlassSpec
import dev.codaomni.android.ui.components.LoadingTail
import dev.codaomni.android.ui.components.PlatformFilterChipRow
import dev.codaomni.android.ui.components.SyncLiquidGlassScroll
import dev.codaomni.android.ui.components.TrackItemRow
import dev.codaomni.android.ui.components.TrackListSkeleton
import dev.codaomni.android.ui.components.pageBackground
import dev.codaomni.android.ui.components.rememberPageBottomInset
import dev.codaomni.android.ui.components.rememberPageTopInset
import dev.codaomni.android.ui.components.rememberPersistentLazyListState
import dev.codaomni.shared.BridgeApiClient
import dev.codaomni.shared.PlatformAccountModel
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
    onShowToast: (String) -> Unit,
    onClearSearch: () -> Unit,
    onPlayList: (List<SongModel>, Int, String?) -> Unit,

    onEnqueueNext: (SongModel) -> Unit,
    innerFrame: Modifier = Modifier,
) {
    val twoColumns = useTwoColumns()
    val spec = LiquidGlassSpec.of(isLight)
    val scope = rememberCoroutineScope()
    val store = dev.codaomni.android.LocalActions.current?.store
    val results = session.result.songs
    val artistResults = session.result.artists
    val albumResults = session.result.albums
    val searching = session.searching
    val failed = session.failed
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

    val wallVisible = showWallBrowse && wallAlbums.isNotEmpty()
    val controls = remember(spec, wallVisible) {
        if (wallVisible) spec.overAlbumWall() else spec
    }

    val filters: @Composable () -> Unit = {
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
            overArtwork = wallVisible,
            primarySource = feedState.primarySearchSource,
            onSetPrimary = { id ->
                feedState.setSearchPriority(id)
                onShowToast(if (feedState.primarySearchSource.isEmpty()) "已取消搜索主源" else "已设为搜索主源")
                if (session.submitted && selectedSourceId == "aggregate") submit(selectedSourceId)
            },
        )
    }

    val header = LocalLandscapeHeader.current
    @Composable
    fun SearchBarSlot() {
        AlbumSearchBar(
            keyword = keyword,
            hasResults = hasResults,
            showRefresh = wallVisible && feedState.details.stack.isEmpty(),
            spec = controls,
            onKeywordChange = onKeywordChange,
            onClearSearch = {
                composing = false
                focused = false
                onClearSearch()
                focus.clearFocus(force = true)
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
    }

    // 底层全幅通顶通边无限唱片墙 + 悬浮顶栏搜索胶囊 + 结果与详情叠加层
    Box(modifier = Modifier.fillMaxSize()) {
        if (wallVisible) {
            key(selectedSourceId) {
                InfiniteAlbumWall(
                    position = feedState.wallPosition(selectedSourceId),
                    paused = feedState.details.stack.isNotEmpty(),
                    albums = wallAlbums,
                    layoutSeed = feedState.searchWallSeed,
                    isLight = isLight,
                    onAlbumClick = { feedState.details.album(it) },
                    onExploreMore = {
                        scope.launch {
                            feedState.loadMoreSearchWallAlbums(bridge, selectedSourceId, hotKeywords)
                        }
                    },
                    modifier = Modifier.fillMaxSize(),
                )
            }
        } else if (!showWallBrowse) {
            Box(modifier = Modifier.fillMaxSize().pageBackground(spec))
        }

        Column(modifier = Modifier.fillMaxSize()) {
            if (header != null) header { SearchBarSlot() }
            // 标题栏已有渐变，仅在输入框和标签内衬底，保留控件之间的封面；宽屏下居中限宽避免拉伸过长。
            Column(
                modifier = Modifier
                    .fillMaxWidth().then(innerFrame)
                    .wrapContentWidth(Alignment.CenterHorizontally)
                    .widthIn(max = 720.dp)
                    .fillMaxWidth()
                    .padding(top = if (header == null) topInset else 0.dp, start = 18.dp, end = 18.dp, bottom = if (showWallBrowse) 16.dp else 8.dp),
            ) {
                if (header == null) SearchBarSlot()

                if (!hasResults && LocalPane.current.height >= 132.dp) {
                    Column(Modifier.padding(bottom = bottomInset).verticalScroll(rememberScrollState())) {
                        filters()
                        if (searching) {
                            TrackListSkeleton(count = 6, isLight = isLight, modifier = Modifier.padding(top = 6.dp))
                        } else if (session.submitted && !showWallBrowse) {
                            Text(
                                text = if (failed) "加载失败，点按重试" else "暂无匹配结果，点按重新搜索",
                                color = spec.secondaryInk,
                                fontSize = 13.sp,
                                textAlign = TextAlign.Center,
                                modifier = Modifier.fillMaxWidth().clickable { onSearch(selectedSourceId) }
                                    .padding(vertical = 18.dp),
                            )
                        } else if (showWallBrowse && wallAlbums.isEmpty() && !LocalPane.current.short) {
                            Text(
                                text = "轻点上方热门搜索词，或输入关键词检索单曲、歌手与专辑",
                                textAlign = TextAlign.Center,
                                lineHeight = 19.sp,
                                color = spec.secondaryInk,
                                fontSize = 13.sp,
                                modifier = Modifier.padding(top = 18.dp),
                            )
                        }
                    }
                }
            }

            if (hasResults) {
                Column(Modifier.fillMaxSize().then(innerFrame).padding(horizontal = 18.dp)) {
                    if (streamingMore) {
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
                    if (!streamingMore) Spacer(Modifier.height(10.dp))
                    val isAggregate = selectedSourceId == "aggregate" || selectedSourceId == "library"
                    val platformMap = remember(authPlatforms) { authPlatforms.associateBy { it.sourceId } }
                    LazyColumn(
                        state = listState,
                        modifier = Modifier.fillMaxSize(),
                        contentPadding = PaddingValues(bottom = bottomInset),
                        verticalArrangement = Arrangement.spacedBy(12.dp),
                    ) {
                        item("search-filters") { Column { filters() } }
                        if (session.playlists.isNotEmpty()) {
                            item(key = "search-playlists") { HomeSectionHeader("歌单", session.playlists.size.toString(), spec) {} }
                            itemsIndexed(session.playlists, key = { _, it -> "playlist-${it.playlistKey}" }) { _, playlist ->
                                Text(
                                    "${playlist.name} · ${playlist.resolvedSourceName}",
                                    color = spec.foregroundInk,
                                    modifier = Modifier.fillMaxWidth().clickable {
                                        focus.clearFocus()
                                        if (!playlist.isCloud && store != null) {
                                            store.openPlaylist(playlist.id)
                                        } else feedState.details.playlist(playlist)
                                     }.padding(12.dp),
                                )
                            }
                        }
                        if (artistResults.isNotEmpty()) {
                            item(key = "search-artists") {
                                Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                                    HomeSectionHeader("歌手", artistResults.size.toString(), spec) {
                                        artistResults.firstOrNull()?.let { feedState.details.artist(it) }
                                    }
                                    HorizontalArtistShelf(
                                        artists = artistResults,
                                        isLight = isLight,
                                        onOpenArtist = { ar -> feedState.details.artist(ar) },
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
                                        albumResults.firstOrNull()?.let { feedState.details.album(it) }
                                    }
                                    HorizontalAlbumRow(
                                        albums = albumResults,
                                        activeAlbumKey = activePlaylistKey,
                                        isPlaying = isPlaying,
                                        isLight = isLight,
                                        onOpenAlbum = { feedState.details.album(it) },
                                        onPlayAlbum = { feedState.details.play(it.target()) },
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
                            adaptiveRows(results, twoColumns, key = { _, song -> "sr-${song.songKey}" }) { idx, song ->
                                TrackItemRow(
                                    song = song,
                                    isActive = activeSongKey == song.songKey,
                                    isPlaying = isPlaying,
                                    isLight = isLight,
                                    onPlay = { onPlayList(results, idx, null) },
                                    onEnqueueNext = { onEnqueueNext(song) },
                                    onOpenArtist = {
                                        feedState.details.artist(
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
                        if (streamingMore) item("search-tail") { LoadingTail(spec) }
                        if (failed) item("search-retry") {
                            Text("部分内容未能加载，点按重试", Modifier.clickable { onSearch(selectedSourceId) },
                                color = spec.secondaryInk)
                        }
                    }
                }
            }
        }

        if (showWallBrowse && feedState.wallLoading(selectedSourceId)) {
            Box(Modifier.align(Alignment.BottomCenter).padding(bottom = bottomInset)) { LoadingTail(spec) }
        }
    }
}
