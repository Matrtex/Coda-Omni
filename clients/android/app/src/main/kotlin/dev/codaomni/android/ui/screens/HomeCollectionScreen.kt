// Android 主页分区「查看全部」完整浏览页：我的歌单支持按平台与创建/收藏分组大屏展示，其他分区全量展示曲目与歌单。

package dev.codaomni.android.ui.screens

import androidx.compose.runtime.getValue
import androidx.compose.runtime.setValue
import dev.codaomni.android.ui.components.GlassAction
import dev.codaomni.android.ui.components.platformAccent
import dev.codaomni.android.ui.components.GlassCoverBox
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.codaomni.android.ui.components.rememberCachedArtwork
import dev.codaomni.android.ui.components.CardPlayOrbButton
import dev.codaomni.android.ui.components.CodaSfGlyph
import dev.codaomni.android.ui.components.CodaSfIcon
import dev.codaomni.android.ui.components.IosSquircleShape
import dev.codaomni.android.ui.components.iosTactileClickable
import dev.codaomni.android.ui.components.LiquidGlassOrbButton
import dev.codaomni.android.ui.components.LiquidGlassSpec
import dev.codaomni.android.ui.components.pageBackground
import dev.codaomni.android.ui.components.PlaylistGroupFilterBar
import dev.codaomni.android.ui.components.PlaylistGroupSectionHeader
import dev.codaomni.android.ui.components.SyncLiquidGlassScroll
import dev.codaomni.android.ui.components.TrackItemRow
import dev.codaomni.android.ui.components.rememberPageScrollPadding
import dev.codaomni.shared.AlbumItemModel
import dev.codaomni.shared.PlaylistItemModel
import dev.codaomni.shared.SongModel
import dev.codaomni.shared.groupUserPlaylistsByPlatform

enum class HomeCollectionSection {
    MY_PLAYLISTS,
    RECOMMEND_PLAYLISTS,
    FEATURED,
    DISCOVERY,
    ALBUMS,
    PICKS,
}

@Composable
fun HomeCollectionScreen(
    section: HomeCollectionSection,
    title: String,
    playlists: List<PlaylistItemModel>,
    tracks: List<SongModel>,
    activeSongKey: String?,
    activePlaylistKey: String?,
    isPlaying: Boolean,
    isLight: Boolean,
    onBack: () -> Unit,
    onOpenPlaylist: (PlaylistItemModel) -> Unit,
    onPlayPlaylist: (PlaylistItemModel) -> Unit,
    onPlayTrackIndex: (Int) -> Unit,
    onEnqueueNext: (SongModel) -> Unit,
    albums: List<AlbumItemModel> = emptyList(),
    onOpenAlbum: (AlbumItemModel) -> Unit = {},
    onPlayAlbum: (AlbumItemModel) -> Unit = {},
) {
    val spec = LiquidGlassSpec.of(isLight)
    val listState = rememberLazyListState()
    SyncLiquidGlassScroll(listState)
    val pane = dev.codaomni.android.LocalPane.current
    val columns = pane.playlistColumns
    val scrollPadding = rememberPageScrollPadding(if (pane.landscape) 4.dp else 68.dp)
    val isPlaylists = section == HomeCollectionSection.MY_PLAYLISTS ||
        section == HomeCollectionSection.RECOMMEND_PLAYLISTS
    val groupedSections = remember(section, playlists) {
        if (section == HomeCollectionSection.MY_PLAYLISTS) groupUserPlaylistsByPlatform(playlists) else emptyList()
    }
    var selectedGroupKey by remember(section) { mutableStateOf("all") }

    LaunchedEffect(groupedSections) {
        if (selectedGroupKey != "all" && groupedSections.none { it.key == selectedGroupKey }) {
            selectedGroupKey = "all"
        }
    }

    val filters: @Composable () -> Unit = {
        PlaylistGroupFilterBar(
            groups = groupedSections,
            totalCount = playlists.size,
            selectedGroupKey = selectedGroupKey,
            spec = spec,
            onSelectGroup = { selectedGroupKey = it },
        )
    }
    val inlineFilter = pane.landscape && groupedSections.isNotEmpty()
    val twoColumns = useTwoColumns()
    LazyColumn(
        state = listState,
        modifier = Modifier
            .fillMaxSize()
            .pageBackground(spec)
            .padding(horizontal = HomeGutter)
            .clickable(interactionSource = remember { MutableInteractionSource() }, indication = null, onClick = {}),
        contentPadding = scrollPadding,
        verticalArrangement = Arrangement.spacedBy(if (pane.landscape) 5.dp else 12.dp),
    ) {
        item(key = "collection-header") {
            Row(
                modifier = Modifier.fillMaxWidth(),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(12.dp),
            ) {
                LiquidGlassOrbButton(size = 38.dp, isLight = isLight, onClick = onBack) {
                    CodaSfIcon(
                        glyph = CodaSfGlyph.ChevronLeft,
                        tint = spec.foregroundInk,
                        size = 16.dp,
                        contentDescription = "返回主页",
                    )
                }
                Text(
                    text = title,
                    color = spec.foregroundInk,
                    fontSize = 22.sp,
                    fontWeight = FontWeight.Bold,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    modifier = if (inlineFilter) Modifier else Modifier.weight(1f),
                )
                if (inlineFilter) Box(Modifier.weight(1f)) { filters() }
                if (!isPlaylists && section != HomeCollectionSection.ALBUMS && tracks.isNotEmpty()) {
                    GlassAction(
                        onClick = { onPlayTrackIndex(0) },
                        spec = spec,
                        contentPadding = PaddingValues(horizontal = 14.dp, vertical = 6.dp),
                    ) {
                        CodaSfIcon(glyph = CodaSfGlyph.Play, tint = spec.platformAccent, size = 13.dp)
                        Spacer(modifier = Modifier.size(4.dp))
                        Text("播放全部", fontSize = 12.sp, fontWeight = FontWeight.SemiBold)
                    }
                }
            }
        }

        if (section == HomeCollectionSection.MY_PLAYLISTS && groupedSections.isNotEmpty()) {
            if (!pane.landscape) item(key = "my-playlists-group-filter") {
                filters()
            }

            val visibleGroups = if (selectedGroupKey == "all") {
                groupedSections
            } else {
                groupedSections.filter { it.key == selectedGroupKey }
            }

            visibleGroups.forEach { group ->
                item(key = "pl-group-hdr-${group.key}") {
                    PlaylistGroupSectionHeader(section = group, spec = spec)
                }
                val rows = group.playlists.chunked(columns)
                itemsIndexed(rows, key = { idx, _ -> "pl-g-${group.key}-row-$idx" }) { _, pair ->
                    PlaylistGridRow(
                        playlists = pair, columns = columns,
                        activePlaylistKey = activePlaylistKey,
                        isPlaying = isPlaying,
                        isLight = isLight,
                        onOpenPlaylist = onOpenPlaylist,
                        onPlayPlaylist = onPlayPlaylist,
                    )
                }
            }
        } else if (isPlaylists) {
            val rows = playlists.chunked(columns)
            itemsIndexed(rows, key = { idx, _ -> "pl-row-$idx" }) { _, pair ->
                PlaylistGridRow(
                    playlists = pair, columns = columns,
                    activePlaylistKey = activePlaylistKey,
                    isPlaying = isPlaying,
                    isLight = isLight,
                    onOpenPlaylist = onOpenPlaylist,
                    onPlayPlaylist = onPlayPlaylist,
                )
            }
        } else if (section == HomeCollectionSection.ALBUMS) {
            adaptiveRows(albums, twoColumns, key = { idx, album -> "album-${album.albumKey}-$idx" }) { idx, album ->
                AlbumCollectionRow(album, idx, spec, activePlaylistKey, isPlaying,
                    onPlay = { onPlayAlbum(album) }, onOpen = { onOpenAlbum(album) })
            }
        } else {
            adaptiveRows(tracks, twoColumns, key = { idx, song -> "col-track-${song.songKey}-$idx" }) { idx, song ->
                TrackItemRow(
                    song = song,
                    isActive = activeSongKey == song.songKey,
                    isPlaying = isPlaying,
                    isLight = isLight,
                    onPlay = { onPlayTrackIndex(idx) },
                    onEnqueueNext = { onEnqueueNext(song) },
                    showDivider = idx + 1 < tracks.size,
                )
            }
        }
    }
}

@Composable
private fun PlaylistGridRow(
    playlists: List<PlaylistItemModel>,
    columns: Int,
    activePlaylistKey: String?,
    isPlaying: Boolean,
    isLight: Boolean,
    onOpenPlaylist: (PlaylistItemModel) -> Unit,
    onPlayPlaylist: (PlaylistItemModel) -> Unit,
) {
    Row(
        modifier = Modifier.fillMaxWidth(),
        horizontalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        playlists.forEach { playlist ->
            CollectionPlaylistGridCard(
                playlist = playlist,
                isPlayingThis = isPlaying && activePlaylistKey == playlist.playlistKey,
                isLight = isLight,
                onOpen = { onOpenPlaylist(playlist) },
                onPlay = { onPlayPlaylist(playlist) },
                modifier = Modifier.weight(1f),
            )
        }
        repeat(columns - playlists.size) {
            Spacer(modifier = Modifier.weight(1f))
        }
    }
}

@Composable
private fun CollectionPlaylistGridCard(
    playlist: PlaylistItemModel,
    isPlayingThis: Boolean,
    isLight: Boolean,
    onOpen: () -> Unit,
    onPlay: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val spec = LiquidGlassSpec.of(isLight)
    val cardShape = IosSquircleShape(14.dp)
    val coverStroke = if (isLight) androidx.compose.ui.graphics.Color(0x12141518) else androidx.compose.ui.graphics.Color(0x18FFFFFF)
    val cover = rememberCachedArtwork(playlist.coverUrl, playlist.playlistKey, 168)

    Column(
        modifier = modifier.iosTactileClickable(pressedScale = 0.96f, onClick = onOpen),
    ) {
        GlassCoverBox(
            cover,
            modifier = Modifier
                .fillMaxWidth()
                .aspectRatio(1f)
                .clip(cardShape)
                .background(spec.surfaceCardBg)
                .border(0.5.dp, coverStroke, cardShape),
            contentAlignment = Alignment.Center,
        ) { capture ->
            if (cover != null) {
                Image(
                    bitmap = cover,
                    contentDescription = playlist.name,
                    contentScale = ContentScale.Crop,
                    modifier = capture.fillMaxSize(),
                )
            } else {
                CodaSfIcon(
                    glyph = CodaSfGlyph.MusicNote,
                    tint = spec.mutedInk,
                    size = 30.dp,
                )
            }
            CardPlayOrbButton(
                isPlayingActive = isPlayingThis,
                isLight = isLight,
                size = 34.dp,
                onClick = onPlay,
                modifier = Modifier
                    .align(Alignment.BottomEnd)
                    .padding(8.dp),
            )
        }
        Spacer(modifier = Modifier.height(7.dp))
        Text(
            text = playlist.name,
            color = spec.foregroundInk,
            fontSize = 13.sp,
            fontWeight = FontWeight.SemiBold,
            maxLines = if (dev.codaomni.android.LocalPane.current.landscape) 1 else 2,
            overflow = TextOverflow.Ellipsis,
        )
        if (playlist.copywriter.isNotBlank() || playlist.trackCount > 0) {
            Text(
                text = playlist.copywriter.ifBlank { "${playlist.trackCount} 首曲目" },
                color = spec.secondaryInk,
                fontSize = 11.sp,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
        }
    }
}
