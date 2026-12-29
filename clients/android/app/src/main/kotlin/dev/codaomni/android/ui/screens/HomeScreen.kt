// Android 主页视图：Apple HIG 大标题与平台切换、清晰视觉节奏的歌单与精选货架、零跳动全局缓存态。

package dev.codaomni.android.ui.screens

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.codaomni.android.AppFeedState
import dev.codaomni.android.hidePageHeader
import dev.codaomni.android.target
import dev.codaomni.android.ui.components.AppleMusicEditorialRow
import dev.codaomni.android.ui.components.AppleMusicSquareDiscoveryRow
import dev.codaomni.android.ui.components.CodaSfGlyph
import dev.codaomni.android.ui.components.CodaSfIcon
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
import dev.codaomni.android.ui.components.iosTactileClickable
import dev.codaomni.android.ui.components.rememberPageScrollPadding
import dev.codaomni.shared.PlatformAccountModel
import dev.codaomni.shared.SongModel

internal val HomeGutter = 18.dp
private val HomeSectionGap = 28.dp
private val HomeShelfHeaderGap = 12.dp

/** 计算首页顶部大标题滚动吸顶收起进度（0 = 展开大标题，1 = 收起为顶栏紧凑标题）。 */
internal fun homeHeaderCollapseProgress(
    firstVisibleItemIndex: Int,
    firstVisibleItemScrollOffsetPx: Int,
    collapseRangePx: Float,
): Float {
    if (firstVisibleItemIndex > 0) return 1f
    if (collapseRangePx <= 1f) return if (firstVisibleItemScrollOffsetPx > 0) 1f else 0f
    return (firstVisibleItemScrollOffsetPx.toFloat() / collapseRangePx).coerceIn(0f, 1f)
}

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
    val scrollPadding = rememberPageScrollPadding(extraTop = 58.dp)
    val collapseRangePx = with(LocalDensity.current) { 52.dp.toPx() }
    val collapseProgress by remember(homeListState, collapseRangePx) {
        derivedStateOf {
            homeHeaderCollapseProgress(
                firstVisibleItemIndex = homeListState.firstVisibleItemIndex,
                firstVisibleItemScrollOffsetPx = homeListState.firstVisibleItemScrollOffset,
                collapseRangePx = collapseRangePx,
            )
        }
    }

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

    // 详情与分组全屏均采用叠加层：主页纵向及全部横向货架状态 100% 保活，返回零重刷。
    Box(modifier = Modifier.fillMaxSize()) {
        LazyColumn(
            state = homeListState,
            modifier = Modifier.fillMaxSize().padding(start = HomeGutter),
            contentPadding = scrollPadding,
            verticalArrangement = Arrangement.spacedBy(0.dp),
        ) {
            item(key = "home-large-header") {
                Column(
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(bottom = 22.dp),
                ) {
                    if (!hidePageHeader()) {
                        val titleAlpha = (1f - collapseProgress * 1.45f).coerceIn(0f, 1f)
                        Row(
                            modifier = Modifier
                                .fillMaxWidth()
                                .padding(end = HomeGutter, top = 4.dp),
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.SpaceBetween,
                        ) {
                            Text(
                                text = "主页",
                                color = spec.foregroundInk,
                                fontSize = 34.sp,
                                lineHeight = 40.sp,
                                letterSpacing = (-0.65).sp,
                                fontWeight = FontWeight.Bold,
                                maxLines = 1,
                                modifier = Modifier.graphicsLayer { alpha = titleAlpha },
                            )
                            if (selectedSourceId == "aggregate") {
                                HomeImportPill(spec = spec, onClick = onImportLocalAudio)
                            }
                        }
                    }

                    // 无数据和刷新时仍保留同一个平台切换条，自然紧贴大标题下方形成导航作用域。
                    if (railSpecs.size > 1) {
                        Box(
                            modifier = Modifier
                                .fillMaxWidth()
                                .padding(top = 12.dp),
                        ) {
                            HomePlatformRail(
                                railSpecs = railSpecs,
                                selectedSourceId = selectedSourceId,
                                spec = spec,
                                onSelect = onSelectSource,
                            )
                        }
                    }

                    if (feedState.homeRefreshing) {
                        LinearProgressIndicator(
                            color = spec.foregroundInk.copy(alpha = 0.64f),
                            trackColor = spec.surfaceCardBg,
                            modifier = Modifier
                                .fillMaxWidth()
                                .padding(top = 10.dp, end = HomeGutter)
                                .height(2.dp)
                                .clip(IosSquircleShape(99.dp)),
                        )
                    }
                }
            }

            if (feedState.home.failed) {
                insetItem(key = "home-retry") {
                    HomeRetryBanner(spec = spec, onRetry = onRetry)
                }
            }

            if (feedState.library.syncing || loadingFeed) {
                insetItem(key = "home-library-sync") {
                    Box(modifier = Modifier.padding(bottom = 12.dp)) {
                        LibrarySyncStatus(
                            syncing = true,
                            spec = spec,
                            loading = authPlatforms.none { it.enabled && it.loggedIn && it.hasLibrary },
                        )
                    }
                }
            }

            if (loadingFeed && !hasAnyContent) {
                insetItem(key = "home-loading") {
                    HomeFeedSkeleton(isLight = isLight)
                }
            } else if (!hasAnyContent) {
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
                        Box(modifier = Modifier.padding(bottom = HomeSectionGap)) {
                            HomeUserPlaylistsSection(
                                playlists = userPlaylists,
                                activePlaylistKey = activePlaylistKey,
                                isPlaying = isPlaying,
                                isLight = isLight,
                                headerEndPadding = HomeGutter,
                                onOpenAll = { openedSection = HomeCollectionSection.MY_PLAYLISTS },
                                onOpenPlaylist = { feedState.details.playlist(it) },
                                onPlayPlaylist = { feedState.details.play(it.target()) },
                            )
                        }
                    }
                }

                if (recommendedPlaylists.isNotEmpty()) {
                    item(key = "recommended-playlists-section") {
                        Column(
                            modifier = Modifier.padding(bottom = HomeSectionGap),
                            verticalArrangement = Arrangement.spacedBy(HomeShelfHeaderGap),
                        ) {
                            HomeSectionHeader(
                                title = recommendPlaylistTitle,
                                countBadge = recommendedPlaylists.size.toString(),
                                spec = spec,
                                modifier = Modifier.padding(end = HomeGutter),
                            ) {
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
                        Column(
                            modifier = Modifier.padding(bottom = HomeSectionGap),
                            verticalArrangement = Arrangement.spacedBy(HomeShelfHeaderGap),
                        ) {
                            HomeSectionHeader(
                                title = "为你精选",
                                countBadge = null,
                                spec = spec,
                                modifier = Modifier.padding(end = HomeGutter),
                            ) {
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
                        Column(
                            modifier = Modifier.padding(bottom = HomeSectionGap),
                            verticalArrangement = Arrangement.spacedBy(HomeShelfHeaderGap),
                        ) {
                            HomeSectionHeader(
                                title = "热门新碟唱片",
                                countBadge = bundle.albums.size.toString(),
                                spec = spec,
                                modifier = Modifier.padding(end = HomeGutter),
                            ) {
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
                        Column(
                            modifier = Modifier.padding(bottom = HomeSectionGap),
                            verticalArrangement = Arrangement.spacedBy(HomeShelfHeaderGap),
                        ) {
                            HomeSectionHeader(
                                title = "热门唱片与发现",
                                countBadge = null,
                                spec = spec,
                                modifier = Modifier.padding(end = HomeGutter),
                            ) {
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
                        Box(modifier = Modifier.padding(bottom = 8.dp)) {
                            HomeSectionHeader(
                                title = "为你挑选",
                                countBadge = if (visibleTracks.size > 6) "${visibleTracks.size} 首" else null,
                                spec = spec,
                            ) {
                                openedSection = HomeCollectionSection.PICKS
                            }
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
                            Box(modifier = Modifier.padding(top = 12.dp, bottom = 8.dp)) {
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

@Composable
private fun HomeImportPill(spec: LiquidGlassSpec, onClick: () -> Unit) {
    val shape = IosSquircleShape(99.dp)
    val fill = if (spec.isLight) Color(0x0A141518) else Color(0x14FFFFFF)
    val stroke = if (spec.isLight) Color(0x12141518) else Color(0x18FFFFFF)
    Row(
        modifier = Modifier
            .clip(shape)
            .background(fill)
            .border(0.5.dp, stroke, shape)
            .iosTactileClickable(pressedScale = 0.96f, onClick = onClick)
            .padding(horizontal = 11.dp, vertical = 6.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(5.dp),
    ) {
        CodaSfIcon(glyph = CodaSfGlyph.Plus, tint = spec.secondaryInk, size = 11.dp)
        Text(
            text = "导入本地",
            color = spec.secondaryInk,
            fontSize = 12.sp,
            fontWeight = FontWeight.Medium,
            letterSpacing = (-0.1).sp,
            maxLines = 1,
            softWrap = false,
        )
    }
}

@Composable
private fun HomeRetryBanner(spec: LiquidGlassSpec, onRetry: () -> Unit) {
    val shape = IosSquircleShape(14.dp)
    val fill = if (spec.isLight) Color(0x08141518) else Color(0x12FFFFFF)
    val stroke = if (spec.isLight) Color(0x10141518) else Color(0x16FFFFFF)
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .padding(bottom = 14.dp)
            .clip(shape)
            .background(fill)
            .border(0.5.dp, stroke, shape)
            .iosTactileClickable(pressedScale = 0.98f, onClick = onRetry)
            .padding(horizontal = 14.dp, vertical = 10.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        CodaSfIcon(glyph = CodaSfGlyph.Refresh, tint = spec.secondaryInk, size = 14.dp)
        Text(
            text = "部分推荐加载失败，轻点重试",
            color = spec.secondaryInk,
            fontSize = 13.sp,
            fontWeight = FontWeight.Medium,
            modifier = Modifier.weight(1f),
        )
    }
}
