// Android 主页视图：零跳动复用全局原子缓存态、动态声源轨道、分组我的歌单、为你专属推荐歌单与编辑精选。

package dev.codaomni.android.ui.screens

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.unit.dp
import dev.codaomni.android.AppFeedState
import dev.codaomni.android.target
import dev.codaomni.android.ui.components.AppleMusicEditorialRow
import dev.codaomni.android.ui.components.AppleMusicSquareDiscoveryRow
import dev.codaomni.android.ui.components.HomeFeedSkeleton
import dev.codaomni.android.ui.components.HomeMoreSectionFooter
import dev.codaomni.android.ui.components.HomeSectionHeader
import dev.codaomni.android.ui.components.HomeUserPlaylistsSection
import dev.codaomni.android.ui.components.HorizontalAlbumRow
import dev.codaomni.android.ui.components.HorizontalPlaylistRow
import dev.codaomni.android.ui.components.IosSquircleShape
import dev.codaomni.android.ui.components.LiquidGlassSpec
import dev.codaomni.android.ui.components.SyncLiquidGlassScroll
import dev.codaomni.android.ui.components.TrackItemRow
import dev.codaomni.android.ui.components.rememberPageScrollPadding
import dev.codaomni.shared.PlatformAccountModel
import dev.codaomni.shared.SongModel

internal val HomeGutter = 18.dp

// 首页横向列表一直延伸到安全区末端。只有非横滚行需要固定的尾侧边距。
private fun LazyListScope.insetItem(key: String, content: @Composable () -> Unit) {
    item(key = key) { Box(Modifier.padding(end = HomeGutter)) { content() } }
}

@Composable
fun HomeScreen(
    feedState: AppFeedState,
    homeListState: LazyListState,
    authPlatforms: List<PlatformAccountModel>,
    localTracks: List<SongModel>,
    activeSongKey: String?,
    activePlaylistKey: String?,
    isPlaying: Boolean,
    isLight: Boolean,
    onSelectSource: (String) -> Unit,
    onRetry: () -> Unit,
    onPlayTracks: (List<SongModel>, Int, String?) -> Unit,

    onEnqueueNext: (SongModel) -> Unit,

    onOpenPlatforms: () -> Unit,
    onImportLocalAudio: () -> Unit,
) {
    val spec = LiquidGlassSpec.of(isLight)
    val selectedSourceId = feedState.homeSourceId
    val bundle = feedState.homeBundle
    val userPlaylists = feedState.homeUserPlaylists
    val loadingFeed = feedState.homeLoading

    var openedSection by remember { mutableStateOf<HomeCollectionSection?>(null) }
    SyncLiquidGlassScroll(homeListState)
    val scrollPadding = rememberPageScrollPadding()

    BackHandler(enabled = openedSection != null) { openedSection = null }

    val allMerged = if (selectedSourceId == "aggregate") localTracks + bundle.tracks else bundle.tracks
    val recommendedPlaylists = remember(bundle.playlists, selectedSourceId) {
        val base = if (selectedSourceId == "aggregate") {
            bundle.playlists
        } else {
            bundle.playlists.filter { it.sourceId.equals(selectedSourceId, ignoreCase = true) }
        }
        base.sortedByDescending { it.isPersonalized }
    }
    val hasPersonalized = recommendedPlaylists.any { it.isPersonalized } ||
        authPlatforms.any { it.loggedIn && (selectedSourceId == "aggregate" || it.sourceId.equals(selectedSourceId, true)) }
    val recommendPlaylistTitle = if (hasPersonalized) "为你专属推荐歌单" else "推荐歌单"

    val visibleTracks = allMerged
    val hasAnyContent = visibleTracks.isNotEmpty() || userPlaylists.isNotEmpty() || recommendedPlaylists.isNotEmpty() || bundle.albums.isNotEmpty()

    val railSpecs = remember(authPlatforms) {
        buildList {
            add(PlatformRailSpec("aggregate", "全部"))
            authPlatforms.filter { it.enabled }.forEach { pf ->
                add(PlatformRailSpec(pf.sourceId, pf.shortName.ifBlank { pf.name }, pf.iconUrl, pf.brandColor, pf.glyph))
            }
        }
    }

    // 详情与分组全屏均采用叠加层：主页纵向及全部横向货架状态 100% 保活，返回零重刷
    Box(modifier = Modifier.fillMaxSize()) {
        LazyColumn(
            state = homeListState,
            modifier = Modifier.fillMaxSize().padding(start = HomeGutter),
            contentPadding = scrollPadding,
            verticalArrangement = Arrangement.spacedBy(14.dp),
        ) {
        // 无数据和刷新时仍保留同一个选择条，进度线只占用标签下方原有的间距。
        if (railSpecs.size > 1) {
            item(key = "platform-rail") {
                Box(Modifier.fillMaxWidth().height(36.dp)) {
                    HomePlatformRail(
                        railSpecs = railSpecs,
                        selectedSourceId = selectedSourceId,
                        spec = spec,
                        onSelect = onSelectSource,
                    )
                    if (feedState.homeRefreshing) {
                        LinearProgressIndicator(
                            color = spec.foregroundInk.copy(alpha = 0.72f),
                            trackColor = spec.surfaceCardBg,
                            modifier = Modifier.padding(end = HomeGutter).fillMaxWidth()
                                .offset(y = 40.dp).height(2.dp).clip(IosSquircleShape(99.dp)),
                        )
                    }
                }
            }
        }
        if (selectedSourceId == "aggregate") {
            insetItem(key = "home-local") {
                TextButton(onClick = onImportLocalAudio) {
                    Text("导入本机音乐", color = spec.foregroundInk)
                }
            }
        }
        if (feedState.home.failed) {
            insetItem(key = "home-retry") {
                TextButton(onClick = onRetry) { Text("部分推荐加载失败，点此重试", color = spec.foregroundInk) }
            }
        }
        if (feedState.library.syncing || loadingFeed) {
            insetItem(key = "home-library-sync") {
                LibrarySyncStatus(true, spec, loading = authPlatforms.none { it.enabled && it.loggedIn && it.hasLibrary })
            }
        }
        if (loadingFeed && !hasAnyContent) {
            insetItem(key = "home-loading") {
                HomeFeedSkeleton(isLight = isLight)
            }
        } else {
            if (!hasAnyContent) {
                insetItem(key = "home-empty") {
                    HomeEmptyStateCard(
                        hasInstalledPlatforms = authPlatforms.isNotEmpty(),
                        isLight = isLight,
                        spec = spec,
                        onOpenPlatforms = onOpenPlatforms,
                        onRetry = onRetry,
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
                            onOpenPlaylist = { feedState.details.playlist(it) },
                            onPlayPlaylist = { feedState.details.play(it.target()) },
                        )
                    }
                }

                if (recommendedPlaylists.isNotEmpty()) {
                    item(key = "recommended-playlists-section") {
                        Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                            HomeSectionHeader(recommendPlaylistTitle, recommendedPlaylists.size.toString(), spec) {
                                openedSection = HomeCollectionSection.RECOMMEND_PLAYLISTS
                            }
                            HorizontalPlaylistRow(
                                playlists = recommendedPlaylists,
                                activePlaylistKey = activePlaylistKey,
                                isPlaying = isPlaying,
                                isLight = isLight,
                                onOpenPlaylist = { feedState.details.playlist(it) },
                                onPlayPlaylist = { feedState.details.play(it.target()) },
                                persistKey = "home:rec-playlists",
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
                                persistKey = "home:featured",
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
                                onOpenAlbum = { feedState.details.album(it) },
                                onPlayAlbum = { feedState.details.play(it.target()) },
                                persistKey = "home:albums",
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
                                persistKey = "home:discovery",
                            )
                        }
                    }
                }

                if (visibleTracks.isNotEmpty()) {
                    val previewPicks = visibleTracks.take(6)
                    insetItem(key = "picks-header") {
                        HomeSectionHeader("为你挑选", if (visibleTracks.size > 6) visibleTracks.size.toString() else null, spec) {
                            openedSection = HomeCollectionSection.PICKS
                        }
                    }

                    itemsIndexed(previewPicks, key = { idx, song -> "pick-${song.songKey}-$idx" }) { idx, song ->
                        Box(Modifier.padding(end = HomeGutter)) {
                            TrackItemRow(
                                song = song,
                                isActive = activeSongKey == song.songKey,
                                isPlaying = isPlaying,
                                isLight = isLight,
                                onPlay = { onPlayTracks(visibleTracks, idx, null) },
                                onEnqueueNext = { onEnqueueNext(song) },
                                onOpenArtist = {
                                    feedState.details.artist(song.sourceId, song.artistId, song.artistText.substringBefore('/').trim())
                                },
                                showDivider = idx + 1 < previewPicks.size,
                            )
                        }
                    }

                    if (visibleTracks.size > previewPicks.size) {
                        insetItem(key = "picks-more-cta") {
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

        openedSection?.let { activeSection ->
            val sectionTitle = when (activeSection) {
                HomeCollectionSection.MY_PLAYLISTS -> "我的歌单"
                HomeCollectionSection.RECOMMEND_PLAYLISTS -> recommendPlaylistTitle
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
                playlists = if (activeSection == HomeCollectionSection.MY_PLAYLISTS) userPlaylists else recommendedPlaylists,
                tracks = sectionTracks,
                activeSongKey = activeSongKey,
                activePlaylistKey = activePlaylistKey,
                isPlaying = isPlaying,
                isLight = isLight,
                onBack = { openedSection = null },
                onOpenPlaylist = { feedState.details.playlist(it) },
                onPlayPlaylist = { feedState.details.play(it.target()) },
                onPlayTrackIndex = { idx -> onPlayTracks(sectionTracks, idx, null) },
                onEnqueueNext = onEnqueueNext,
            )
        }
    }
}
