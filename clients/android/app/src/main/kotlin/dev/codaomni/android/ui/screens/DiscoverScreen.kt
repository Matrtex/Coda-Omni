// Android 原生「新发现」视图：1:1 对齐 PC Windows 新发现大页（随机热门主题、换一批、热词带、平台筛选与单曲/歌手/专辑三段探索）。

package dev.codaomni.android.ui.screens

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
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
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.codaomni.android.AppFeedState
import dev.codaomni.android.ui.components.DiscoverHeaderMetaRow
import dev.codaomni.android.ui.components.HomeMoreSectionFooter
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
import dev.codaomni.android.ui.components.iosLiquidGlass
import dev.codaomni.android.ui.components.rememberPageScrollPadding
import dev.codaomni.shared.AlbumDetailModel
import dev.codaomni.shared.AlbumItemModel
import dev.codaomni.shared.ArtistDetailModel
import dev.codaomni.shared.BridgeApiClient
import dev.codaomni.shared.PlatformAccountModel
import dev.codaomni.shared.SongModel
import kotlinx.coroutines.launch

@Composable
fun DiscoverScreen(
    bridge: BridgeApiClient,
    feedState: AppFeedState,
    listState: LazyListState,
    authPlatforms: List<PlatformAccountModel>,
    activeSongKey: String?,
    activePlaylistKey: String?,
    isPlaying: Boolean,
    isLight: Boolean,
    onPlayTracks: (List<SongModel>, Int, String?) -> Unit,
    onTogglePlayPause: () -> Unit,
    onEnqueueNext: (SongModel) -> Unit,
    onAddToQueue: (SongModel) -> Unit,
    onShowToast: (String) -> Unit,
    onOpenPlatforms: () -> Unit,
) {
    val spec = LiquidGlassSpec.of(isLight)
    val scope = rememberCoroutineScope()
    val scrollPadding = rememberPageScrollPadding()
    SyncLiquidGlassScroll(listState)

    var expandAllSongs by remember { mutableStateOf(false) }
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

    LaunchedEffect(authPlatforms.size, feedState.discoverInitialized) {
        if (!feedState.discoverInitialized && authPlatforms.any { it.enabled }) {
            feedState.loadDiscover(bridge, authPlatforms)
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

    fun playAlbumDirectly(album: AlbumItemModel) {
        if (activePlaylistKey == album.albumKey) {
            onTogglePlayPause()
            return
        }
        onShowToast("正在加载专辑「${album.name}」…")
        scope.launch {
            val tracks = feedState.fetchAlbumDetailCached(bridge, album.sourceId, album.id, album.name, album.artistName)?.tracks.orEmpty()
            if (tracks.isEmpty()) {
                onShowToast("暂未获取到「${album.name}」的专辑曲目")
            } else {
                onPlayTracks(tracks, 0, album.albumKey)
            }
        }
    }

    val songs = feedState.discoverSongs
    val artists = feedState.discoverArtists
    val albums = feedState.discoverAlbums
    val hasAny = songs.isNotEmpty() || artists.isNotEmpty() || albums.isNotEmpty()
    val enabledCount = remember(authPlatforms) { authPlatforms.count { it.enabled } }

    // 详情页叠加覆盖，保持底层「新发现」滚动与各横向货架状态不丢失
    Box(modifier = Modifier.fillMaxSize()) {
        LazyColumn(
        state = listState,
        modifier = Modifier.fillMaxSize(),
        contentPadding = scrollPadding,
        verticalArrangement = Arrangement.spacedBy(14.dp),
    ) {
        item(key = "discover-meta") {
            DiscoverHeaderMetaRow(
                topic = feedState.discoverTopic,
                loading = feedState.discoverLoading,
                spec = spec,
                onShuffle = {
                    expandAllSongs = false
                    scope.launch {
                        feedState.loadDiscover(bridge, authPlatforms, forceShuffle = true)
                    }
                },
            )
        }

        if (feedState.discoverHotKeywords.isNotEmpty()) {
            item(key = "discover-keywords") {
                HotKeywordStrip(
                    keywords = feedState.discoverHotKeywords,
                    activeKeyword = feedState.discoverTopic,
                    spec = spec,
                    onSelectKeyword = { kw ->
                        expandAllSongs = false
                        scope.launch {
                            feedState.loadDiscover(bridge, authPlatforms, topicOverride = kw, forceShuffle = true)
                        }
                    },
                    persistKey = "discover:keywords",
                )
            }
        }

        if (enabledCount > 0) {
            item(key = "discover-platforms") {
                PlatformFilterChipRow(
                    authPlatforms = authPlatforms,
                    selectedSourceId = feedState.discoverSourceId,
                    spec = spec,
                    onSelectSource = { sid ->
                        expandAllSongs = false
                        scope.launch {
                            feedState.loadDiscover(bridge, authPlatforms, sourceId = sid, forceShuffle = true)
                        }
                    },
                    persistKey = "discover:platforms",
                )
            }
        }

        if (enabledCount == 0) {
            item(key = "discover-no-plugins") {
                Column(
                    modifier = Modifier
                        .fillMaxWidth()
                        .iosLiquidGlass(
                            cornerRadius = 20.dp,
                            tintAlpha = if (isLight) 0.80f else 0.36f,
                            elevation = if (isLight) 10.dp else 8.dp,
                            isLight = isLight,
                        )
                        .padding(22.dp),
                    horizontalAlignment = Alignment.CenterHorizontally,
                    verticalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    Text("下载音乐平台插件即可探索新发现", color = spec.foregroundInk, fontSize = 15.5.sp, fontWeight = FontWeight.SemiBold)
                    Text("前往平台中心按需安装任意音乐平台扩展后，此处将自动呈现热门主题单曲、歌手与专辑。", color = spec.secondaryInk, fontSize = 12.5.sp)
                    Spacer(modifier = Modifier.height(4.dp))
                    Button(
                        onClick = onOpenPlatforms,
                        shape = IosSquircleShape(99.dp),
                        colors = ButtonDefaults.buttonColors(containerColor = spec.primaryCtaBg, contentColor = spec.primaryCtaFg),
                    ) {
                        Text("前往平台中心", fontWeight = FontWeight.SemiBold)
                    }
                }
            }
        } else if (feedState.discoverLoading && !hasAny) {
            item(key = "discover-loading") {
                TrackListSkeleton(count = 6, isLight = isLight, modifier = Modifier.padding(top = 6.dp))
            }
        } else if (!hasAny) {
            item(key = "discover-empty") {
                Column(
                    modifier = Modifier.fillMaxWidth().padding(vertical = 42.dp),
                    horizontalAlignment = Alignment.CenterHorizontally,
                    verticalArrangement = Arrangement.spacedBy(10.dp),
                ) {
                    Text("暂未拉取到探索内容", color = spec.secondaryInk, fontSize = 13.sp)
                    Button(
                        onClick = { scope.launch { feedState.loadDiscover(bridge, authPlatforms, forceShuffle = true) } },
                        shape = IosSquircleShape(99.dp),
                        colors = ButtonDefaults.buttonColors(containerColor = spec.primaryCtaBg, contentColor = spec.primaryCtaFg),
                    ) { Text("重试探索", fontWeight = FontWeight.SemiBold) }
                }
            }
        } else {
            val isAggregate = feedState.discoverSourceId == "aggregate"
            val platformMap = authPlatforms.associateBy { it.sourceId }
            // 1. 单曲 >（默认展示 6 首让歌手与专辑轻松同屏可达，点击可展开全部）
            if (songs.isNotEmpty()) {
                val displayed = if (expandAllSongs) songs else songs.take(6)
                item(key = "discover-songs-header") {
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.SpaceBetween,
                    ) {
                        HomeSectionHeader("单曲", null, spec) {
                            if (songs.size > 6) expandAllSongs = !expandAllSongs
                        }
                        if (songs.size > 6) {
                            Text(
                                text = if (expandAllSongs) "收起" else "全部 ${songs.size} 首",
                                color = spec.secondaryInk,
                                fontSize = 12.sp,
                                fontWeight = FontWeight.Medium,
                                modifier = Modifier
                                    .clickable { expandAllSongs = !expandAllSongs }
                                    .padding(horizontal = 6.dp, vertical = 4.dp),
                            )
                        }
                    }
                }

                itemsIndexed(displayed, key = { idx, s -> "disc-song-${s.songKey}-$idx" }) { idx, song ->
                    TrackItemRow(
                        song = song,
                        isActive = activeSongKey == song.songKey,
                        isPlaying = isPlaying,
                        isLight = isLight,
                        onPlay = { onPlayTracks(songs, idx, null) },
                        onEnqueueNext = { onEnqueueNext(song) },
                        onOpenArtist = {
                            openArtistDetail(song.sourceId, song.artistId, song.artistText.substringBefore('/').trim())
                        },
                        showDivider = idx + 1 < displayed.size,
                        sourceBadge = platformMap[song.sourceId],
                        showSourceBadge = isAggregate,
                    )
                }

                if (!expandAllSongs && songs.size > 6) {
                    item(key = "discover-songs-expand") {
                        HomeMoreSectionFooter(
                            label = "展开全部 ${songs.size} 首单曲",
                            spec = spec,
                            onClick = { expandAllSongs = true },
                        )
                    }
                }
            }

            // 2. 歌手 >（圆形肖像横向精选带，点击直达完整歌手主页）
            if (artists.isNotEmpty()) {
                item(key = "discover-artists") {
                    Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                        HomeSectionHeader("歌手", artists.size.toString(), spec) {
                            artists.firstOrNull()?.let { openArtistDetail(it.sourceId, it.id, it.name) }
                        }
                        HorizontalArtistShelf(
                            artists = artists,
                            isLight = isLight,
                            onOpenArtist = { ar -> openArtistDetail(ar.sourceId, ar.id, ar.name) },
                            persistKey = "discover:shelf:artists",
                            platformLookup = platformMap,
                            showSourceBadge = isAggregate,
                        )
                    }
                }
            }

            // 3. 专辑 >（1:1 方形圆角专辑唱片横向货架，点击直达完整专辑详情页）
            if (albums.isNotEmpty()) {
                item(key = "discover-albums") {
                    Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                        HomeSectionHeader("专辑", albums.size.toString(), spec) {
                            albums.firstOrNull()?.let { openAlbumDetail(it) }
                        }
                        HorizontalAlbumRow(
                            albums = albums,
                            activeAlbumKey = activePlaylistKey,
                            isPlaying = isPlaying,
                            isLight = isLight,
                            onOpenAlbum = { openAlbumDetail(it) },
                            onPlayAlbum = { playAlbumDirectly(it) },
                            persistKey = "discover:shelf:albums",
                            platformLookup = platformMap,
                            showSourceBadge = isAggregate,
                        )
                    }
                }
            }
        }
        if (hasAny && feedState.discoverLoading) item("discover-tail") {
            dev.codaomni.android.ui.components.LoadingTail(spec)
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
                onRetry = { openAlbumDetail(activeAlbum) },
                onOpenArtist = { src, aid, aname -> openArtistDetail(src, aid, aname) },
                onPlayTracks = { list, idx -> onPlayTracks(list, idx, activeAlbum.albumKey) },
                onAddAllToQueue = { list ->
                    list.forEach { onAddToQueue(it) }
                    onShowToast("已将 ${list.size} 首专辑曲目加入播放列表")
                },
                onEnqueueNext = onEnqueueNext,
            )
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
                onPlayTracks = { list, idx -> onPlayTracks(list, idx, null) },
                onEnqueueNext = onEnqueueNext,
            )
        }
    }
}
