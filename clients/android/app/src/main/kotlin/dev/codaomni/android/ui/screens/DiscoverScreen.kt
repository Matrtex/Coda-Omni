// Android 原生「新发现」视图：1:1 对齐 PC Windows 新发现大页（随机热门主题、换一批、热词带、平台筛选与单曲/歌手/专辑三段探索）。

package dev.codaomni.android.ui.screens

import androidx.compose.runtime.getValue
import androidx.compose.runtime.setValue
import dev.codaomni.android.ui.components.GlassAction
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
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.codaomni.android.ui.components.LocalLandscapeHeader
import dev.codaomni.android.AppFeedState
import dev.codaomni.android.target
import dev.codaomni.android.ui.components.DiscoverHeaderMetaRow
import dev.codaomni.android.ui.components.HomeSectionHeader
import dev.codaomni.android.ui.components.HorizontalAlbumRow
import dev.codaomni.android.ui.components.HorizontalArtistShelf
import dev.codaomni.android.ui.components.HotKeywordStrip
import dev.codaomni.android.ui.components.LiquidGlassSpec
import dev.codaomni.android.ui.components.PlatformFilterChipRow
import dev.codaomni.android.ui.components.SyncLiquidGlassScroll
import dev.codaomni.android.ui.components.TrackItemRow
import dev.codaomni.android.ui.components.TrackListSkeleton
import dev.codaomni.android.ui.components.rememberPageScrollPadding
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

    onEnqueueNext: (SongModel) -> Unit,

    onOpenPlatforms: () -> Unit,
) {
    val twoColumns = useTwoColumns()
    val spec = LiquidGlassSpec.of(isLight)
    val scope = rememberCoroutineScope()
    val scrollPadding = rememberPageScrollPadding()
    SyncLiquidGlassScroll(listState)

    var expandAllSongs by remember { mutableStateOf(false) }
    LaunchedEffect(authPlatforms.size, feedState.discoverInitialized) {
        if (!feedState.discoverInitialized && authPlatforms.any { it.enabled }) {
            feedState.loadDiscover(bridge, authPlatforms)
        }
    }

    val songs = feedState.discoverSongs
    val artists = feedState.discoverArtists
    val albums = feedState.discoverAlbums
    val hasAny = songs.isNotEmpty() || artists.isNotEmpty() || albums.isNotEmpty()
    val enabledCount = remember(authPlatforms) { authPlatforms.count { it.enabled } }

    val header = LocalLandscapeHeader.current
    val meta: @Composable () -> Unit = {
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
    // 详情页叠加覆盖，保持底层「新发现」滚动与各横向货架状态不丢失
    Box(modifier = Modifier.fillMaxSize()) {
        LazyColumn(
        state = listState,
        modifier = Modifier.fillMaxSize(),
        contentPadding = scrollPadding,
        verticalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        item(key = "discover-meta") {
            if (header == null) meta() else Box(Modifier.height(1.dp))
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
                        .padding(22.dp),
                    horizontalAlignment = Alignment.CenterHorizontally,
                    verticalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    Text("添加音源", color = spec.foregroundInk, fontSize = 15.5.sp, fontWeight = FontWeight.SemiBold)
                    Text("发现热门单曲、歌手与专辑", color = spec.secondaryInk, fontSize = 12.5.sp)
                    Spacer(modifier = Modifier.height(4.dp))
                    GlassAction(
                        onClick = onOpenPlatforms,
                        spec = spec,
                    ) {
                        Text("插件商店", fontWeight = FontWeight.SemiBold)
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
                    Text("暂无推荐", color = spec.secondaryInk, fontSize = 13.sp)
                    GlassAction(
                        onClick = { scope.launch { feedState.loadDiscover(bridge, authPlatforms, forceShuffle = true) } },
                        spec = spec,
                    ) { Text("重试", fontWeight = FontWeight.SemiBold) }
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
                        HomeSectionHeader("单曲", null, spec, Modifier.weight(1f))
                        if (songs.size > 6) {
                            Text(
                                text = if (expandAllSongs) "收起" else "全部 ${songs.size} 首",
                                color = spec.secondaryInk,
                                maxLines = 1,
                                fontSize = 12.sp,
                                fontWeight = FontWeight.Medium,
                                modifier = Modifier
                                    .clickable { expandAllSongs = !expandAllSongs }
                                    .padding(horizontal = 6.dp, vertical = 4.dp),
                            )
                        }
                    }
                }

                adaptiveRows(displayed, twoColumns, key = { idx, s -> "disc-song-${s.songKey}-$idx" }) { idx, song ->
                    TrackItemRow(
                        song = song,
                        isActive = activeSongKey == song.songKey,
                        isPlaying = isPlaying,
                        isLight = isLight,
                        onPlay = { onPlayTracks(songs, idx, null) },
                        onEnqueueNext = { onEnqueueNext(song) },
                        onOpenArtist = {
                            feedState.details.artist(song.sourceId, song.artistId, song.artistText.substringBefore('/').trim())
                        },
                        sourceBadge = platformMap[song.sourceId],
                        showSourceBadge = isAggregate && enabledCount > 1,
                    )
                }

            }

            // 2. 歌手 >（圆形肖像横向精选带，点击直达完整歌手主页）
            if (artists.isNotEmpty()) {
                item(key = "discover-artists") {
                    Column(Modifier.padding(top = 16.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                        HomeSectionHeader("歌手", artists.size.toString(), spec)
                        HorizontalArtistShelf(
                            artists = artists,
                            isLight = isLight,
                            onOpenArtist = { ar -> feedState.details.artist(ar) },
                            persistKey = "discover:shelf:artists",
                            platformLookup = platformMap,
                            showSourceBadge = isAggregate && enabledCount > 1,
                        )
                    }
                }
            }

            // 3. 专辑 >（1:1 方形圆角专辑唱片横向货架，点击直达完整专辑详情页）
            if (albums.isNotEmpty()) {
                item(key = "discover-albums") {
                    Column(Modifier.padding(top = 16.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                        HomeSectionHeader("专辑", albums.size.toString(), spec)
                        HorizontalAlbumRow(
                            albums = albums,
                            activeAlbumKey = activePlaylistKey,
                            isPlaying = isPlaying,
                            isLight = isLight,
                            onOpenAlbum = { feedState.details.album(it) },
                            onPlayAlbum = { feedState.details.play(it.target()) },
                            persistKey = "discover:shelf:albums",
                            platformLookup = platformMap,
                            showSourceBadge = isAggregate && enabledCount > 1,
                        )
                    }
                }
            }
        }
        if (hasAny && feedState.discoverLoading) item("discover-tail") {
            dev.codaomni.android.ui.components.LoadingTail(spec)
        }
        }
        if (header != null) header(meta)
    }
}
