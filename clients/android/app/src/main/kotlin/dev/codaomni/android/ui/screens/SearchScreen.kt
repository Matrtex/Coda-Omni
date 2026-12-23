// Android 聚合搜索页视图：支持跨平台检索单曲、歌手与专辑三段结果，点击歌手/专辑可直达详情页。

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
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.IconButton
import androidx.compose.material3.LinearProgressIndicator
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
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.codaomni.android.AppFeedState
import dev.codaomni.android.ui.components.CodaIcon
import dev.codaomni.android.ui.components.CodaIconKind
import dev.codaomni.android.ui.components.CodaSfGlyph
import dev.codaomni.android.ui.components.CodaSfIcon
import dev.codaomni.android.ui.components.HomeSectionHeader
import dev.codaomni.android.ui.components.HorizontalAlbumRow
import dev.codaomni.android.ui.components.HorizontalArtistShelf
import dev.codaomni.android.ui.components.HotKeywordStrip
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

@Composable
fun SearchScreen(
    bridge: BridgeApiClient,
    feedState: AppFeedState,
    authPlatforms: List<PlatformAccountModel> = emptyList(),
    keyword: String,
    onKeywordChange: (String) -> Unit,
    selectedSourceId: String,
    onSelectSourceId: (String) -> Unit,
    results: List<SongModel>,
    artistResults: List<ArtistItemModel>,
    albumResults: List<AlbumItemModel>,
    searching: Boolean,
    streamingMore: Boolean = false,
    activeSongKey: String?,
    activePlaylistKey: String?,
    isPlaying: Boolean,
    isLight: Boolean,
    onSearch: (String) -> Unit,
    onPlayList: (List<SongModel>, Int, String?) -> Unit,
    onTogglePlayPause: () -> Unit,
    onEnqueueNext: (SongModel) -> Unit,
    onAddToQueue: (SongModel) -> Unit,
    onShowToast: (String) -> Unit,
) {
    val spec = LiquidGlassSpec.of(isLight)
    val inputShape = IosSquircleShape(16.dp)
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
            if (openedArtistReq?.third == artistName) {
                artistDetail = loaded
                detailLoading = false
            }
        }
    }

    // 详情页采用叠加层覆盖：底层搜索结果与所有横/纵向 LazyRow 完整保活，返回零重刷零回顶
    Box(modifier = Modifier.fillMaxSize()) {
        Column(modifier = Modifier.fillMaxSize().padding(top = topInset)) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            Row(
                modifier = Modifier
                    .weight(1f)
                    .height(46.dp)
                    .clip(inputShape)
                    .background(spec.inputBg)
                    .then(if (!spec.isLight) Modifier.border(0.75.dp, spec.inputBorder, inputShape) else Modifier)
                    .padding(start = 14.dp, end = 6.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                CodaIcon(kind = CodaIconKind.Search, tint = spec.mutedInk, size = 18.dp)
                Box(modifier = Modifier.weight(1f), contentAlignment = Alignment.CenterStart) {
                    if (keyword.isEmpty()) {
                        Text(text = "搜索歌曲、歌手或专辑…", color = spec.mutedInk, fontSize = 14.sp)
                    }
                    BasicTextField(
                        value = keyword,
                        onValueChange = onKeywordChange,
                        singleLine = true,
                        textStyle = TextStyle(color = spec.foregroundInk, fontSize = 14.sp),
                        cursorBrush = SolidColor(spec.foregroundInk),
                        keyboardOptions = KeyboardOptions(imeAction = ImeAction.Search),
                        keyboardActions = KeyboardActions(onSearch = { onSearch(selectedSourceId) }),
                        modifier = Modifier.fillMaxWidth(),
                    )
                }
                if (keyword.isNotEmpty()) {
                    IconButton(onClick = { onKeywordChange("") }, modifier = Modifier.size(30.dp)) {
                        CodaSfIcon(
                            glyph = CodaSfGlyph.Close,
                            tint = spec.mutedInk,
                            size = 13.dp,
                            contentDescription = "清空",
                        )
                    }
                }
            }

            Box(
                modifier = Modifier
                    .height(46.dp)
                    .clip(IosSquircleShape(16.dp))
                    .background(spec.primaryCtaBg)
                    .clickable { onSearch(selectedSourceId) }
                    .padding(horizontal = 18.dp),
                contentAlignment = Alignment.Center,
            ) {
                Text(text = "搜索", color = spec.primaryCtaFg, fontSize = 14.sp, fontWeight = FontWeight.SemiBold)
            }
        }

        if (keyword.isBlank() && hotKeywords.isNotEmpty()) {
            Spacer(modifier = Modifier.height(10.dp))
            HotKeywordStrip(
                keywords = hotKeywords,
                spec = spec,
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
            spec = spec,
            onSelectSource = { sid ->
                onSelectSourceId(sid)
                if (keyword.isNotBlank()) onSearch(sid)
            },
            persistKey = "search:platforms",
        )

        Spacer(modifier = Modifier.height(12.dp))

        val hasResults = results.isNotEmpty() || artistResults.isNotEmpty() || albumResults.isNotEmpty()
        if (streamingMore && hasResults) {
            LinearProgressIndicator(
                color = spec.foregroundInk.copy(alpha = 0.72f),
                trackColor = spec.surfaceCardBg,
                modifier = Modifier.fillMaxWidth().padding(bottom = 8.dp).height(2.dp).clip(IosSquircleShape(99.dp)),
            )
        }
        if (searching) {
            TrackListSkeleton(count = 6, isLight = isLight, modifier = Modifier.padding(top = 6.dp))
        } else if (!hasResults) {
            Text(
                text = if (keyword.isBlank()) "轻点上方热门搜索词，或输入关键词检索单曲、歌手与专辑" else "暂无匹配结果，请尝试更换关键词",
                color = spec.secondaryInk,
                fontSize = 13.sp,
                modifier = Modifier.padding(top = 18.dp, start = 4.dp),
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
                                            val tracks = feedState.fetchAlbumDetailCached(bridge, alb.sourceId, alb.id, alb.name, alb.artistName)?.tracks.orEmpty()
                                            if (tracks.isEmpty()) onShowToast("暂未获取到专辑曲目") else onPlayList(tracks, 0, alb.albumKey)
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
                                openArtistDetail(song.sourceId, song.artistId, song.artistText.substringBefore('/').trim())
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

        openedAlbum?.let { activeAlbum ->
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
