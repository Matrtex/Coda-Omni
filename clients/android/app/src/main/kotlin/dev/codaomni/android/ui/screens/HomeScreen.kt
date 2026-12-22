// Android 主页视图：按已下载音乐平台插件动态构建声源轨道、我的歌单、专属推荐、热门新碟、编辑精选与详情。

package dev.codaomni.android.ui.screens

import androidx.activity.compose.BackHandler
import androidx.compose.animation.animateContentSize
import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.spring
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
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.MusicNote
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.graphics.BlendMode
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.CompositingStrategy
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.codaomni.android.ui.components.AppleMusicEditorialRow
import dev.codaomni.android.ui.components.AppleMusicSquareDiscoveryRow
import dev.codaomni.android.ui.components.CodaIcon
import dev.codaomni.android.ui.components.CodaIconKind
import dev.codaomni.android.ui.components.HomeMoreSectionFooter
import dev.codaomni.android.ui.components.HomeSectionHeader
import dev.codaomni.android.ui.components.HomeUserPlaylistsSection
import dev.codaomni.android.ui.components.HorizontalAlbumRow
import dev.codaomni.android.ui.components.HorizontalPlaylistRow
import dev.codaomni.android.ui.components.IosSquircleShape
import dev.codaomni.android.ui.components.LiquidGlassSpec
import dev.codaomni.android.ui.components.PlatformLogoIcon
import dev.codaomni.android.ui.components.SyncLiquidGlassScroll
import dev.codaomni.android.ui.components.TrackItemRow
import dev.codaomni.android.ui.components.iosLiquidGlass
import dev.codaomni.android.ui.components.rememberPageScrollPadding
import dev.codaomni.shared.AlbumDetailModel
import dev.codaomni.shared.AlbumItemModel
import dev.codaomni.shared.ArtistDetailModel
import dev.codaomni.shared.BridgeApiClient
import dev.codaomni.shared.PlatformAccountModel
import dev.codaomni.shared.PlaylistItemModel
import dev.codaomni.shared.RecommendBundleModel
import dev.codaomni.shared.SongModel
import kotlinx.coroutines.launch

@Composable
fun HomeScreen(
    bridge: BridgeApiClient,
    refreshNonce: Int,
    authPlatforms: List<PlatformAccountModel>,
    localTracks: List<SongModel>,
    recommendTracks: List<SongModel>,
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
    onImportLocalAudio: () -> Unit,
) {
    val spec = LiquidGlassSpec.of(isLight)
    var selectedSourceId by remember { mutableStateOf("aggregate") }
    var bundle by remember { mutableStateOf(RecommendBundleModel()) }
    var loadingFeed by remember { mutableStateOf(true) }
    var retryNonce by remember { mutableIntStateOf(0) }
    var userPlaylists by remember { mutableStateOf<List<PlaylistItemModel>>(emptyList()) }
    var openedPlaylist by remember { mutableStateOf<PlaylistItemModel?>(null) }
    var openedAlbum by remember { mutableStateOf<AlbumItemModel?>(null) }
    var albumDetail by remember { mutableStateOf<AlbumDetailModel?>(null) }
    var openedArtistReq by remember { mutableStateOf<Triple<String, String, String>?>(null) }
    var artistDetail by remember { mutableStateOf<ArtistDetailModel?>(null) }
    var openedSection by remember { mutableStateOf<HomeCollectionSection?>(null) }
    var detailTracks by remember { mutableStateOf<List<SongModel>>(emptyList()) }
    var detailLoading by remember { mutableStateOf(false) }

    val railState = rememberLazyListState()
    val homeListState = rememberLazyListState()
    val scope = rememberCoroutineScope()
    SyncLiquidGlassScroll(homeListState)
    val scrollPadding = rememberPageScrollPadding()

    BackHandler(enabled = openedArtistReq != null || openedAlbum != null || openedPlaylist != null || openedSection != null) {
        when {
            openedArtistReq != null -> openedArtistReq = null
            openedAlbum != null -> openedAlbum = null
            openedPlaylist != null -> openedPlaylist = null
            openedSection != null -> openedSection = null
        }
    }

    LaunchedEffect(selectedSourceId, refreshNonce, retryNonce, authPlatforms) {
        loadingFeed = true
        val filterId = if (selectedSourceId == "aggregate") null else selectedSourceId
        bundle = bridge.fetchRecommendBundle(filterId)

        val targetLibs = authPlatforms.filter { pf ->
            pf.loggedIn && pf.hasLibrary &&
                (selectedSourceId == "aggregate" || pf.sourceId.equals(selectedSourceId, ignoreCase = true))
        }
        val fetched = buildList {
            for (pf in targetLibs) {
                addAll(bridge.fetchSourcePlaylists(pf.sourceId))
            }
        }
        userPlaylists = fetched
        loadingFeed = false
    }

    fun openPlaylistDetail(playlist: PlaylistItemModel) {
        openedAlbum = null
        openedArtistReq = null
        openedPlaylist = playlist
        detailTracks = emptyList()
        detailLoading = true
        scope.launch {
            val loaded = bridge.fetchPlaylistDetail(playlist.sourceId, playlist.id, playlist.name)
            if (openedPlaylist?.playlistKey == playlist.playlistKey) {
                detailTracks = loaded
                detailLoading = false
            }
        }
    }

    fun openAlbumDetail(album: AlbumItemModel) {
        openedPlaylist = null
        openedArtistReq = null
        openedAlbum = album
        albumDetail = null
        detailLoading = true
        scope.launch {
            val loaded = bridge.fetchAlbumDetail(album.sourceId, album.id, album.name, album.artistName)
            if (openedAlbum?.albumKey == album.albumKey) {
                albumDetail = loaded
                detailLoading = false
            }
        }
    }

    fun openArtistDetail(sourceId: String, artistId: String, artistName: String) {
        if (artistName.isBlank()) return
        openedPlaylist = null
        openedAlbum = null
        openedArtistReq = Triple(sourceId, artistId, artistName)
        artistDetail = null
        detailLoading = true
        scope.launch {
            val loaded = bridge.fetchArtistDetail(sourceId, artistId, artistName)
            if (openedArtistReq?.third == artistName) {
                artistDetail = loaded
                detailLoading = false
            }
        }
    }

    fun playPlaylistDirectly(playlist: PlaylistItemModel) {
        if (activePlaylistKey == playlist.playlistKey) { onTogglePlayPause(); return }
        onShowToast("正在加载歌单「${playlist.name}」…")
        scope.launch {
            val loaded = bridge.fetchPlaylistDetail(playlist.sourceId, playlist.id, playlist.name)
            if (loaded.isEmpty()) onShowToast("暂未获取到「${playlist.name}」的曲目") else onPlayTracks(loaded, 0, playlist.playlistKey)
        }
    }

    fun playAlbumDirectly(album: AlbumItemModel) {
        if (activePlaylistKey == album.albumKey) { onTogglePlayPause(); return }
        onShowToast("正在加载专辑「${album.name}」…")
        scope.launch {
            val tracks = bridge.fetchAlbumDetail(album.sourceId, album.id, album.name, album.artistName)?.tracks.orEmpty()
            if (tracks.isEmpty()) onShowToast("暂未获取到「${album.name}」的专辑曲目") else onPlayTracks(tracks, 0, album.albumKey)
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
            onPlayTracks = { list, idx -> onPlayTracks(list, idx, null) },
            onEnqueueNext = onEnqueueNext,
        )
        return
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
            onPlayTracks = { list, idx -> onPlayTracks(list, idx, activeAlbum.albumKey) },
            onAddAllToQueue = { list ->
                list.forEach { onAddToQueue(it) }
                onShowToast("已将 ${list.size} 首专辑曲目加入播放列表")
            },
            onEnqueueNext = onEnqueueNext,
        )
        return
    }

    openedPlaylist?.let { activePl ->
        HomePlaylistDetail(
            playlist = activePl,
            tracks = detailTracks,
            loading = detailLoading,
            activeSongKey = activeSongKey,
            isPlaying = isPlaying,
            isLight = isLight,
            onBack = { openedPlaylist = null },
            onPlayAll = { onPlayTracks(detailTracks, 0, activePl.playlistKey) },
            onAddAllToQueue = {
                detailTracks.forEach { onAddToQueue(it) }
                onShowToast("已将 ${detailTracks.size} 首歌曲加入播放列表")
            },
            onPlayTrackIndex = { idx -> onPlayTracks(detailTracks, idx, activePl.playlistKey) },
            onEnqueueNext = onEnqueueNext,
        )
        return
    }

    val remoteTracks = bundle.tracks.ifEmpty { recommendTracks }
    val allMerged = localTracks + remoteTracks

    openedSection?.let { activeSection ->
        val recPl = bundle.playlists
        val sectionTitle = when (activeSection) {
            HomeCollectionSection.MY_PLAYLISTS -> "我的歌单"
            HomeCollectionSection.RECOMMEND_PLAYLISTS -> "为你专属推荐歌单"
            HomeCollectionSection.FEATURED -> "为你精选"
            HomeCollectionSection.DISCOVERY -> "热门唱片与发现"
            HomeCollectionSection.PICKS -> "为你挑选"
        }
        val sectionTracks = if (activeSection == HomeCollectionSection.DISCOVERY && allMerged.size > 4) {
            allMerged.drop(4)
        } else {
            allMerged
        }
        HomeCollectionScreen(
            section = activeSection,
            title = sectionTitle,
            playlists = if (activeSection == HomeCollectionSection.MY_PLAYLISTS) userPlaylists else recPl,
            tracks = sectionTracks,
            activeSongKey = activeSongKey,
            activePlaylistKey = activePlaylistKey,
            isPlaying = isPlaying,
            isLight = isLight,
            onBack = { openedSection = null },
            onOpenPlaylist = { openPlaylistDetail(it) },
            onPlayPlaylist = { playPlaylistDirectly(it) },
            onPlayTrackIndex = { idx -> onPlayTracks(sectionTracks, idx, null) },
            onEnqueueNext = onEnqueueNext,
        )
        return
    }

    val visibleTracks = if (selectedSourceId == "aggregate") {
        allMerged
    } else {
        val filtered = allMerged.filter { it.sourceId.equals(selectedSourceId, ignoreCase = true) }
        if (filtered.isNotEmpty()) filtered else bundle.tracks
    }
    val recommendedPlaylists = remember(bundle.playlists, selectedSourceId) {
        val base = if (selectedSourceId == "aggregate") {
            bundle.playlists
        } else {
            bundle.playlists.filter { it.sourceId.equals(selectedSourceId, ignoreCase = true) }.ifEmpty { bundle.playlists }
        }
        base.sortedByDescending { it.isPersonalized }
    }
    val hasAnyContent = visibleTracks.isNotEmpty() || userPlaylists.isNotEmpty() || recommendedPlaylists.isNotEmpty() || bundle.albums.isNotEmpty()

    val railSpecs = remember(authPlatforms) {
        buildList {
            add(PlatformRailSpec("aggregate", "全部"))
            authPlatforms.filter { it.enabled }.forEach { pf ->
                add(PlatformRailSpec(pf.sourceId, pf.shortName.ifBlank { pf.name }, pf.iconUrl, pf.brandColor, pf.glyph))
            }
        }
    }
    LaunchedEffect(railSpecs) {
        if (selectedSourceId != "aggregate" && railSpecs.none { it.id == selectedSourceId }) {
            selectedSourceId = "aggregate"
        }
    }

    LazyColumn(
        state = homeListState,
        modifier = Modifier.fillMaxSize(),
        contentPadding = scrollPadding,
        verticalArrangement = Arrangement.spacedBy(14.dp),
    ) {
        if (railSpecs.size > 1) {
            item(key = "platform-rail") {
                HomePlatformRail(
                    railState = railState,
                    railSpecs = railSpecs,
                    selectedSourceId = selectedSourceId,
                    spec = spec,
                    onSelect = { idx, id ->
                        selectedSourceId = id
                        scope.launch { railState.animateScrollToItem(idx) }
                    },
                )
            }
        }

        if (loadingFeed && !hasAnyContent) {
            item(key = "home-loading") {
                Column(
                    modifier = Modifier.fillMaxWidth().padding(vertical = 56.dp),
                    horizontalAlignment = Alignment.CenterHorizontally,
                    verticalArrangement = Arrangement.spacedBy(12.dp),
                ) {
                    CircularProgressIndicator(color = spec.foregroundInk, strokeWidth = 2.2.dp, modifier = Modifier.size(28.dp))
                    Text("正在拉取各平台实时音乐推荐…", color = spec.secondaryInk, fontSize = 13.sp)
                }
            }
        } else if (!hasAnyContent) {
            item(key = "home-empty") {
                HomeEmptyStateCard(
                    hasInstalledPlatforms = authPlatforms.isNotEmpty(),
                    isLight = isLight,
                    spec = spec,
                    onOpenPlatforms = onOpenPlatforms,
                    onRetry = { retryNonce += 1 },
                    onImportLocalAudio = onImportLocalAudio,
                )
            }
        } else {
            if (userPlaylists.isNotEmpty()) {
                item(key = "my-playlists-section") {
                    HomeUserPlaylistsSection(
                        playlists = userPlaylists,
                        activePlaylistKey = activePlaylistKey,
                        isPlaying = isPlaying,
                        isLight = isLight,
                        onOpenAll = { openedSection = HomeCollectionSection.MY_PLAYLISTS },
                        onOpenPlaylist = { openPlaylistDetail(it) },
                        onPlayPlaylist = { playPlaylistDirectly(it) },
                    )
                }
            }

            if (recommendedPlaylists.isNotEmpty()) {
                item(key = "recommended-playlists-section") {
                    Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                        HomeSectionHeader("为你专属推荐歌单（含每日推荐）", recommendedPlaylists.size.toString(), spec) {
                            openedSection = HomeCollectionSection.RECOMMEND_PLAYLISTS
                        }
                        HorizontalPlaylistRow(
                            playlists = recommendedPlaylists,
                            activePlaylistKey = activePlaylistKey,
                            isPlaying = isPlaying,
                            isLight = isLight,
                            onOpenPlaylist = { openPlaylistDetail(it) },
                            onPlayPlaylist = { playPlaylistDirectly(it) },
                        )
                    }
                }
            }

            if (visibleTracks.isNotEmpty()) {
                item(key = "editorial-section") {
                    Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                        HomeSectionHeader("为你精选", null, spec) {
                            openedSection = HomeCollectionSection.FEATURED
                        }
                        AppleMusicEditorialRow(
                            songs = visibleTracks,
                            activeSongKey = activeSongKey,
                            isPlaying = isPlaying,
                            isLight = isLight,
                            onPlay = { idx -> onPlayTracks(visibleTracks, idx, null) },
                        )
                    }
                }
            }

            if (bundle.albums.isNotEmpty()) {
                item(key = "albums-section") {
                    Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                        HomeSectionHeader("热门新碟唱片", bundle.albums.size.toString(), spec) {
                            openedSection = HomeCollectionSection.DISCOVERY
                        }
                        HorizontalAlbumRow(
                            albums = bundle.albums,
                            activeAlbumKey = activePlaylistKey,
                            isPlaying = isPlaying,
                            isLight = isLight,
                            onOpenAlbum = { openAlbumDetail(it) },
                            onPlayAlbum = { playAlbumDirectly(it) },
                        )
                    }
                }
            } else if (visibleTracks.isNotEmpty()) {
                item(key = "discovery-section") {
                    val discoveryTracks = if (visibleTracks.size > 4) visibleTracks.drop(4) else visibleTracks
                    Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                        HomeSectionHeader("热门唱片与发现", null, spec) {
                            openedSection = HomeCollectionSection.DISCOVERY
                        }
                        AppleMusicSquareDiscoveryRow(
                            songs = discoveryTracks,
                            activeSongKey = activeSongKey,
                            isPlaying = isPlaying,
                            isLight = isLight,
                            onPlay = { idx ->
                                val targetIdx = if (visibleTracks.size > 4) idx + 4 else idx
                                onPlayTracks(visibleTracks, targetIdx, null)
                            },
                        )
                    }
                }
            }

            if (visibleTracks.isNotEmpty()) {
                val previewPicks = visibleTracks.take(6)
                item(key = "picks-header") {
                    HomeSectionHeader("为你挑选", if (visibleTracks.size > 6) visibleTracks.size.toString() else null, spec) {
                        openedSection = HomeCollectionSection.PICKS
                    }
                }

                itemsIndexed(previewPicks, key = { idx, song -> "pick-${song.songKey}-$idx" }) { idx, song ->
                    TrackItemRow(
                        song = song,
                        isActive = activeSongKey == song.songKey,
                        isPlaying = isPlaying,
                        isLight = isLight,
                        onPlay = { onPlayTracks(visibleTracks, idx, null) },
                        onEnqueueNext = { onEnqueueNext(song) },
                        onOpenArtist = {
                            openArtistDetail(song.sourceId, song.artistId, song.artistText.substringBefore('/').trim())
                        },
                        showDivider = idx + 1 < previewPicks.size,
                    )
                }

                if (visibleTracks.size > previewPicks.size) {
                    item(key = "picks-more-cta") {
                        HomeMoreSectionFooter(
                            label = "查看全部 ${visibleTracks.size} 首精选推荐",
                            spec = spec,
                            onClick = { openedSection = HomeCollectionSection.PICKS },
                        )
                    }
                }
            }
        }
    }
}
