// Android 聚合搜索与无限二维唱片墙页：空态全幅纯封面唱片墙 + 悬浮胶囊搜索 + 单曲/歌手/专辑结果与详情叠加层。

package dev.codaomni.android.ui.screens

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.IconButton
import dev.codaomni.android.ui.components.LoadingTail
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.codaomni.android.AppFeedState
import dev.codaomni.android.ui.components.AlbumWallFilter
import dev.codaomni.android.ui.components.CodaIcon
import dev.codaomni.android.ui.components.CodaIconKind
import dev.codaomni.android.ui.components.CodaSfGlyph
import dev.codaomni.android.ui.components.CodaSfIcon
import dev.codaomni.android.ui.components.HomeSectionHeader
import dev.codaomni.android.ui.components.HorizontalAlbumRow
import dev.codaomni.android.ui.components.HorizontalArtistShelf
import dev.codaomni.android.ui.components.HotKeywordStrip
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
import dev.codaomni.shared.ArtistItemModel
import dev.codaomni.shared.BridgeApiClient
import dev.codaomni.shared.PlatformAccountModel
import dev.codaomni.shared.SongModel
import kotlinx.coroutines.launch
import kotlin.random.Random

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
internal fun AlbumSearchBar(
    keyword: String,
    hasResults: Boolean,
    showRefresh: Boolean,
    spec: LiquidGlassSpec,
    onKeywordChange: (String) -> Unit,
    onClearSearch: () -> Unit,
    onSearch: () -> Unit,
    onRefresh: () -> Unit,
) {
    val inputShape = IosSquircleShape(18.dp)
    Row(
        modifier = Modifier.fillMaxWidth(),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Row(
            modifier = Modifier
                .weight(1f)
                .clip(inputShape)
                .background(spec.inputBg)
                .border(0.75.dp, spec.inputBorder, inputShape),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            BasicTextField(
                value = keyword,
                onValueChange = onKeywordChange,
                singleLine = true,
                textStyle = TextStyle(color = spec.foregroundInk, fontSize = 14.sp),
                cursorBrush = SolidColor(spec.foregroundInk),
                keyboardOptions = KeyboardOptions(imeAction = ImeAction.Search),
                keyboardActions = KeyboardActions(onSearch = { onSearch() }),
                modifier = Modifier.weight(1f).height(48.dp),
                decorationBox = { innerTextField ->
                    Row(
                        modifier = Modifier.padding(start = 14.dp, end = 8.dp),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                    ) {
                        CodaIcon(kind = CodaIconKind.Search, tint = spec.mutedInk, size = 18.dp)
                        Box(modifier = Modifier.weight(1f), contentAlignment = Alignment.CenterStart) {
                            if (keyword.isEmpty()) {
                                Text(
                                    text = "搜索歌曲、歌手或专辑…",
                                    color = spec.mutedInk,
                                    fontSize = 14.sp,
                                    maxLines = 1,
                                    overflow = TextOverflow.Ellipsis,
                                )
                            }
                            innerTextField()
                        }
                    }
                },
            )
            if (keyword.isNotEmpty() || hasResults) {
                IconButton(onClick = onClearSearch) {
                    CodaSfIcon(
                        glyph = CodaSfGlyph.Close,
                        tint = spec.mutedInk,
                        size = 13.dp,
                        contentDescription = "清空并返回唱片墙",
                    )
                }
            } else if (showRefresh) {
                IconButton(onClick = onRefresh) {
                    CodaSfIcon(
                        glyph = CodaSfGlyph.Refresh,
                        contentDescription = "唱片墙换一批",
                        tint = spec.secondaryInk,
                        size = 17.dp,
                    )
                }
            }
        }
        if (keyword.isNotBlank()) {
            Box(
                modifier = Modifier
                    .height(48.dp)
                    .clip(inputShape)
                    .background(spec.primaryCtaBg)
                    .clickable(onClick = onSearch)
                    .padding(horizontal = 18.dp),
                contentAlignment = Alignment.Center,
            ) {
                Text(text = "搜索", color = spec.primaryCtaFg, fontSize = 14.sp, fontWeight = FontWeight.SemiBold)
            }
        }
    }
}

@Composable
fun SearchScreen(
    bridge: BridgeApiClient,
    feedState: AppFeedState,
    authPlatforms: List<PlatformAccountModel> = emptyList(),
    localTracks: List<SongModel> = emptyList(),
    keyword: String,
    onKeywordChange: (String) -> Unit,
    selectedSourceId: String,
    onSelectSourceId: (String) -> Unit,
    results: List<SongModel>,
    artistResults: List<ArtistItemModel>,
    albumResults: List<AlbumItemModel>,
    searching: Boolean,
    streamingMore: Boolean = false,
    failed: Boolean = false,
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
    val listState = rememberPersistentLazyListState("search:main")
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

    val hasResults = results.isNotEmpty() || artistResults.isNotEmpty() || albumResults.isNotEmpty()
    val showWallBrowse = !searching && !hasResults && keyword.isBlank()

    // 真实音乐专辑池：优先使用正规专辑目录，严剔个人歌单/UGC/电台及重复封面；仅在真实专辑不足时补充带真实专辑信息的曲目
    val wallAlbums = remember(
        feedState.homeBundle.albums,
        feedState.discoverAlbums,
        feedState.searchWallExtraAlbums,
        feedState.homeBundle.tracks,
        localTracks.size,
        selectedSourceId,
        feedState.searchWallSeed,
    ) {
        val rawCatalog = feedState.homeBundle.albums + feedState.discoverAlbums + feedState.searchWallExtraAlbums
        val scopedCatalog = if (selectedSourceId == "aggregate") {
            rawCatalog
        } else {
            rawCatalog.filter { it.sourceId.equals(selectedSourceId, ignoreCase = true) }.ifEmpty { rawCatalog }
        }
        val direct = AlbumWallFilter.filterRealAlbums(scopedCatalog)
        val merged = if (direct.size >= 16) {
            direct
        } else {
            val fromSongs = (feedState.homeBundle.tracks + localTracks).mapNotNull {
                AlbumWallFilter.extractRealAlbumFromSong(it)
            }
            val scopedSongs = if (selectedSourceId == "aggregate") {
                fromSongs
            } else {
                fromSongs.filter { it.sourceId.equals(selectedSourceId, ignoreCase = true) }.ifEmpty { fromSongs }
            }
            AlbumWallFilter.filterRealAlbums(direct + scopedSongs)
        }
        if (merged.size <= 1) merged else merged.shuffled(Random(feedState.searchWallSeed * 7919 + 42))
    }

    BackHandler(enabled = openedArtistReq != null || openedAlbum != null) {
        when {
            openedArtistReq != null -> openedArtistReq = null
            openedAlbum != null -> openedAlbum = null
        }
    }

    LaunchedEffect(selectedSourceId, authPlatforms.size) {
        if (hotKeywords.isEmpty()) {
            hotKeywords = feedState.fetchSearchHotKeywordsCached(bridge, selectedSourceId)
        }
    }

    LaunchedEffect(showWallBrowse, selectedSourceId, authPlatforms.size, wallAlbums.size) {
        if (showWallBrowse && wallAlbums.size < 24 && authPlatforms.any { it.enabled }) {
            feedState.loadMoreSearchWallAlbums(bridge, selectedSourceId, hotKeywords, force = true)
        }
    }

    fun openAlbumDetail(album: AlbumItemModel) {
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
            if (openedArtistReq == Triple(sourceId, artistId, artistName)) {
                artistDetail = loaded
                detailLoading = false
            }
        }
    }

    val wallVisible = showWallBrowse && wallAlbums.isNotEmpty() && openedAlbum == null && openedArtistReq == null
    val controls = remember(spec, wallVisible) {
        if (wallVisible) spec.overAlbumWall() else spec
    }

    // 底层全幅通顶通边无限唱片墙 + 悬浮顶栏搜索胶囊 + 结果与详情叠加层
    Box(modifier = Modifier.fillMaxSize()) {
        if (wallVisible) {
            InfiniteAlbumWall(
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
                    onClearSearch = onClearSearch,
                    onSearch = { onSearch(selectedSourceId) },
                    onRefresh = {
                        feedState.searchWallSeed += 1
                        scope.launch {
                            feedState.loadMoreSearchWallAlbums(bridge, selectedSourceId, hotKeywords, force = true)
                        }
                    },
                )

                if (keyword.isBlank() && hotKeywords.isNotEmpty()) {
                    Spacer(modifier = Modifier.height(10.dp))
                    HotKeywordStrip(
                        keywords = hotKeywords,
                        spec = controls,
                        onSelectKeyword = { kw ->
                            onKeywordChange(kw)
                            onSearch(selectedSourceId)
                        },
                        persistKey = "search:keywords",
                    )
                }

                Spacer(modifier = Modifier.height(10.dp))

                PlatformFilterChipRow(
                    authPlatforms = authPlatforms,
                    selectedSourceId = selectedSourceId,
                    spec = controls,
                    onSelectSource = { sid ->
                        onSelectSourceId(sid)
                        if (keyword.isNotBlank()) onSearch(sid)
                    },
                    persistKey = "search:platforms",
                )
            }

            if (!showWallBrowse) {
                Box(modifier = Modifier.fillMaxSize().padding(horizontal = 18.dp)) {
                    Column(modifier = Modifier.fillMaxSize()) {
                        if (searching && !hasResults) {
                            TrackListSkeleton(count = 6, isLight = isLight, modifier = Modifier.padding(top = 6.dp))
                        } else if (!hasResults) {
                            Text(
                                text = if (failed) "加载失败，点按重试" else "暂无匹配结果，点按重新搜索",
                                color = spec.secondaryInk,
                                fontSize = 13.sp,
                                modifier = Modifier.clickable { onSearch(selectedSourceId) }.padding(top = 18.dp, start = 4.dp),
                            )
                        } else {
                            val isAggregate = selectedSourceId == "aggregate"
                            val platformMap = remember(authPlatforms) { authPlatforms.associateBy { it.sourceId } }
                            LazyColumn(
                                state = listState,
                                modifier = Modifier.fillMaxSize(),
                                contentPadding = PaddingValues(bottom = bottomInset),
                                verticalArrangement = Arrangement.spacedBy(12.dp),
                            ) {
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
                                    itemsIndexed(results, key = { idx, song -> "sr-${song.songKey}-$idx" }) { idx, song ->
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
                                if (streamingMore) item("search-tail") { LoadingTail(spec) }
                                if (failed) item("search-retry") {
                                    Text("部分内容未能加载，点按重试", Modifier.clickable { onSearch(selectedSourceId) },
                                        color = spec.secondaryInk)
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

        if (showWallBrowse && feedState.searchWallLoadingMore) {
            Box(Modifier.align(Alignment.BottomCenter).padding(bottom = bottomInset)) { LoadingTail(spec) }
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
                    onRetry = { openAlbumDetail(activeAlbum) },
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

        openedArtistReq?.let { (sourceId, artistId, artistName) ->
            ArtistDetailScreen(
                artistName = artistName,
                detail = artistDetail,
                loading = detailLoading,
                activeSongKey = activeSongKey,
                isPlaying = isPlaying,
                isLight = isLight,
                onBack = { openedArtistReq = null },
                onRetry = { openArtistDetail(sourceId, artistId, artistName) },
                onOpenAlbum = { openAlbumDetail(it) },
                onPlayTracks = { list, idx -> onPlayList(list, idx, null) },
                onEnqueueNext = onEnqueueNext,
            )
        }
    }
}
