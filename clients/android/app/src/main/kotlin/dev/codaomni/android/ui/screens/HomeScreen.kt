// Android 主页视图：真实官方平台 Logo 声源轨道、我的歌单与每日推荐货架、编辑精选、唱片发现、内联歌单详情与曲目清单。

package dev.codaomni.android.ui.screens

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
import androidx.compose.material.icons.automirrored.rounded.KeyboardArrowRight
import androidx.compose.material.icons.rounded.MusicNote
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Icon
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
import dev.codaomni.android.ui.components.HorizontalPlaylistRow
import dev.codaomni.android.ui.components.IosSquircleShape
import dev.codaomni.android.ui.components.LiquidGlassSpec
import dev.codaomni.android.ui.components.PlatformLogoIcon
import dev.codaomni.android.ui.components.TrackItemRow
import dev.codaomni.android.ui.components.iosLiquidGlass
import dev.codaomni.shared.BridgeApiClient
import dev.codaomni.shared.PlatformAccountModel
import dev.codaomni.shared.PlaylistItemModel
import dev.codaomni.shared.RecommendBundleModel
import dev.codaomni.shared.SongModel
import kotlinx.coroutines.launch

private data class PlatformRailSpec(val id: String, val label: String)

private val PLATFORM_RAIL_SPECS = listOf(
    PlatformRailSpec("aggregate", "全部"),
    PlatformRailSpec("netease", "网易云"),
    PlatformRailSpec("qqmusic", "QQ音乐"),
    PlatformRailSpec("kugou", "酷狗"),
    PlatformRailSpec("kuwo", "酷我"),
    PlatformRailSpec("qishui", "汽水"),
    PlatformRailSpec("itunes", "Apple"),
    PlatformRailSpec("bilibili", "哔哩哔哩"),
)

@Composable
fun HomeScreen(
    bridge: BridgeApiClient,
    bridgeOnline: Boolean,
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
    var userPlaylists by remember { mutableStateOf<List<PlaylistItemModel>>(emptyList()) }
    var openedPlaylist by remember { mutableStateOf<PlaylistItemModel?>(null) }
    var openedSection by remember { mutableStateOf<HomeCollectionSection?>(null) }
    var detailTracks by remember { mutableStateOf<List<SongModel>>(emptyList()) }
    var detailLoading by remember { mutableStateOf(false) }

    val railState = rememberLazyListState()
    val scope = rememberCoroutineScope()

    LaunchedEffect(selectedSourceId, bridgeOnline, authPlatforms) {
        if (!bridgeOnline) {
            bundle = RecommendBundleModel()
            userPlaylists = emptyList()
            return@LaunchedEffect
        }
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
    }

    fun openPlaylistDetail(playlist: PlaylistItemModel) {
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

    fun playPlaylistDirectly(playlist: PlaylistItemModel) {
        if (activePlaylistKey == playlist.playlistKey) {
            onTogglePlayPause()
            return
        }
        onShowToast("正在加载歌单「${playlist.name}」…")
        scope.launch {
            val loaded = bridge.fetchPlaylistDetail(playlist.sourceId, playlist.id, playlist.name)
            if (loaded.isEmpty()) {
                onShowToast("暂未获取到「${playlist.name}」的曲目")
            } else {
                onPlayTracks(loaded, 0, playlist.playlistKey)
            }
        }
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
    val hasAnyContent = allMerged.isNotEmpty() || userPlaylists.isNotEmpty() || recommendedPlaylists.isNotEmpty()

    LazyColumn(
        modifier = Modifier.fillMaxSize(),
        contentPadding = PaddingValues(top = 4.dp, bottom = 18.dp),
        verticalArrangement = Arrangement.spacedBy(14.dp),
    ) {
        if (bridgeOnline || hasAnyContent) {
            item(key = "platform-rail") {
                LazyRow(
                    state = railState,
                    contentPadding = PaddingValues(horizontal = 4.dp),
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                    modifier = Modifier
                        .fillMaxWidth()
                        .graphicsLayer(compositingStrategy = CompositingStrategy.Offscreen)
                        .drawWithContent {
                            drawContent()
                            drawRect(
                                brush = Brush.horizontalGradient(
                                    0.0f to Color.Transparent,
                                    0.04f to Color.Black,
                                    0.91f to Color.Black,
                                    1.0f to Color.Transparent,
                                ),
                                blendMode = BlendMode.DstIn,
                            )
                        },
                ) {
                    itemsIndexed(PLATFORM_RAIL_SPECS) { idx, railItem ->
                        val active = selectedSourceId == railItem.id
                        val chipShape = IosSquircleShape(13.dp)
                        Row(
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(6.dp),
                            modifier = Modifier
                                .height(36.dp)
                                .clip(chipShape)
                                .background(if (active) spec.activePillBg else spec.surfaceCardBg)
                                .then(
                                    if (active && !spec.isLight) {
                                        Modifier.border(0.75.dp, spec.activePillBorder, chipShape)
                                    } else {
                                        Modifier
                                    },
                                )
                                .clickable {
                                    selectedSourceId = railItem.id
                                    scope.launch { railState.animateScrollToItem(idx) }
                                }
                                .animateContentSize(
                                    animationSpec = spring(
                                        dampingRatio = Spring.DampingRatioLowBouncy,
                                        stiffness = Spring.StiffnessMediumLow,
                                    ),
                                )
                                .padding(horizontal = if (active) 12.dp else 10.dp),
                        ) {
                            if (railItem.id == "aggregate") {
                                CodaIcon(
                                    kind = CodaIconKind.AllPlatforms,
                                    tint = if (active) spec.foregroundInk else spec.secondaryInk,
                                    size = 17.dp,
                                    active = active,
                                )
                            } else {
                                PlatformLogoIcon(
                                    sourceId = railItem.id,
                                    name = railItem.label,
                                    size = 18.dp,
                                    radius = 5.dp,
                                )
                            }
                            if (active) {
                                Text(
                                    text = railItem.label,
                                    color = spec.foregroundInk,
                                    fontSize = 12.5.sp,
                                    fontWeight = FontWeight.SemiBold,
                                )
                            }
                        }
                    }
                }
            }
        }

        if (!hasAnyContent) {
            item(key = "home-empty") {
                Column(
                    modifier = Modifier
                        .fillMaxWidth()
                        .iosLiquidGlass(
                            cornerRadius = 22.dp,
                            tintAlpha = if (isLight) 0.80f else 0.36f,
                            elevation = if (isLight) 10.dp else 8.dp,
                            isLight = isLight,
                        )
                        .padding(horizontal = 24.dp, vertical = 38.dp),
                    horizontalAlignment = Alignment.CenterHorizontally,
                ) {
                    Icon(
                        imageVector = Icons.Rounded.MusicNote,
                        contentDescription = null,
                        tint = spec.mutedInk,
                        modifier = Modifier.size(34.dp),
                    )
                    Spacer(modifier = Modifier.height(10.dp))
                    Text(
                        text = "选择你要接入的音乐平台",
                        color = spec.foregroundInk,
                        fontSize = 16.sp,
                        fontWeight = FontWeight.SemiBold,
                    )
                    Spacer(modifier = Modifier.height(6.dp))
                    Text(
                        text = "接入后即可免登录使用访客音源，也可扫码登录同步歌单或导入本机无损音频",
                        color = spec.secondaryInk,
                        fontSize = 12.5.sp,
                    )
                    Spacer(modifier = Modifier.height(18.dp))
                    Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                        Button(
                            onClick = onOpenPlatforms,
                            shape = IosSquircleShape(99.dp),
                            colors = ButtonDefaults.buttonColors(
                                containerColor = spec.primaryCtaBg,
                                contentColor = spec.primaryCtaFg,
                            ),
                        ) {
                            Text("平台与账号", fontWeight = FontWeight.SemiBold)
                        }
                        Button(
                            onClick = onImportLocalAudio,
                            shape = IosSquircleShape(99.dp),
                            colors = ButtonDefaults.buttonColors(
                                containerColor = spec.secondaryCtaBg,
                                contentColor = spec.secondaryCtaFg,
                            ),
                        ) {
                            Text("导入本地音频")
                        }
                    }
                }
            }
        } else {
            if (userPlaylists.isNotEmpty()) {
                item(key = "my-playlists-section") {
                    Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                        ClickableSectionHeader("我的歌单", userPlaylists.size.toString(), spec) {
                            openedSection = HomeCollectionSection.MY_PLAYLISTS
                        }
                        HorizontalPlaylistRow(
                            playlists = userPlaylists,
                            activePlaylistKey = activePlaylistKey,
                            isPlaying = isPlaying,
                            isLight = isLight,
                            onOpenPlaylist = { openPlaylistDetail(it) },
                            onPlayPlaylist = { playPlaylistDirectly(it) },
                        )
                    }
                }
            }

            if (recommendedPlaylists.isNotEmpty()) {
                item(key = "recommended-playlists-section") {
                    Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                        ClickableSectionHeader("为你专属推荐歌单（含每日推荐）", recommendedPlaylists.size.toString(), spec) {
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
                        ClickableSectionHeader("为你精选", null, spec) {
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

                item(key = "discovery-section") {
                    val discoveryTracks = if (visibleTracks.size > 4) visibleTracks.drop(4) else visibleTracks
                    Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                        ClickableSectionHeader("热门唱片与发现", null, spec) {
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

                item(key = "picks-header") {
                    ClickableSectionHeader("为你挑选", null, spec) {
                        openedSection = HomeCollectionSection.PICKS
                    }
                }

                itemsIndexed(visibleTracks, key = { idx, song -> "pick-${song.songKey}-$idx" }) { idx, song ->
                    TrackItemRow(
                        song = song,
                        isActive = activeSongKey == song.songKey,
                        isPlaying = isPlaying,
                        isLight = isLight,
                        onPlay = { onPlayTracks(visibleTracks, idx, null) },
                        onEnqueueNext = { onEnqueueNext(song) },
                        showDivider = idx + 1 < visibleTracks.size,
                    )
                }
            } else if (userPlaylists.isEmpty() && recommendedPlaylists.isEmpty()) {
                item(key = "platform-empty-hint") {
                    Column(
                        modifier = Modifier
                            .fillMaxWidth()
                            .iosLiquidGlass(
                                cornerRadius = 18.dp,
                                tintAlpha = if (isLight) 0.80f else 0.34f,
                                elevation = if (isLight) 8.dp else 6.dp,
                                isLight = isLight,
                            )
                            .padding(horizontal = 18.dp, vertical = 22.dp),
                        verticalArrangement = Arrangement.spacedBy(6.dp),
                    ) {
                        Text(
                            text = "当前平台暂无推荐内容",
                            color = spec.foregroundInk,
                            fontSize = 15.sp,
                            fontWeight = FontWeight.SemiBold,
                        )
                        Text(
                            text = "可切换到其他音乐平台，或在「平台与账号」页登录账号以同步专属歌单。",
                            color = spec.secondaryInk,
                            fontSize = 12.5.sp,
                        )
                    }
                }
            }
        }
    }
}

@Composable
private fun ClickableSectionHeader(
    title: String,
    countBadge: String?,
    spec: LiquidGlassSpec,
    onClick: () -> Unit,
) {
    Row(
        modifier = Modifier
            .clip(IosSquircleShape(10.dp))
            .clickable(onClick = onClick)
            .padding(vertical = 2.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(4.dp),
    ) {
        Text(
            text = title,
            color = spec.foregroundInk,
            fontSize = 19.sp,
            fontWeight = FontWeight.Bold,
        )
        Icon(
            imageVector = Icons.AutoMirrored.Rounded.KeyboardArrowRight,
            contentDescription = "查看全部",
            tint = spec.mutedInk,
            modifier = Modifier.size(20.dp),
        )
        if (!countBadge.isNullOrBlank()) {
            Text(
                text = countBadge,
                color = spec.mutedInk,
                fontSize = 12.5.sp,
                fontWeight = FontWeight.Medium,
            )
        }
    }
}
