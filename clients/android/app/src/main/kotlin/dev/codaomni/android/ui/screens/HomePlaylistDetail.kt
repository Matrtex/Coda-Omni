// Android 歌单详情视图，按封面、歌单介绍与曲目共同决定整页主题。

package dev.codaomni.android.ui.screens

import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.codaomni.android.ui.components.CodaSfGlyph
import dev.codaomni.android.ui.components.SyncLiquidGlassScroll
import dev.codaomni.android.ui.components.TrackItemRow
import dev.codaomni.android.ui.components.TrackListSkeleton
import dev.codaomni.android.ui.components.rememberCachedArtwork
import dev.codaomni.android.ui.components.rememberPageBottomInset
import dev.codaomni.android.ui.components.rememberPersistentLazyListState
import dev.codaomni.shared.PlaylistItemModel
import dev.codaomni.shared.SongModel

@Composable
fun HomePlaylistDetail(
    playlist: PlaylistItemModel,
    tracks: List<SongModel>,
    loading: Boolean,
    activeSongKey: String?,
    isPlaying: Boolean,
    isLight: Boolean,
    backLabel: String = "返回主页",
    onBack: () -> Unit,
    onRetry: () -> Unit,
    onPlayAll: () -> Unit,
    onAddAllToQueue: () -> Unit,
    onPlayTrackIndex: (Int) -> Unit,
    onEnqueueNext: (SongModel) -> Unit,
    referer: String?,
    tail: @Composable () -> Unit,
) {
    val coverBmp = rememberCachedArtwork(playlist.coverUrl, playlist.playlistKey, 360, referer)
    val playlistTone = rememberDetailTonePalette(
        coverBmp = coverBmp,
        entityKey = playlist.playlistKey,
        title = playlist.name,
        kind = DetailEntityKind.PLAYLIST,
        isLight = isLight,
        metadata = remember(playlist, tracks) { playlistThemeMetadata(playlist, tracks) },
    )
    var infoExpanded by remember(playlist.playlistKey) { mutableStateOf(false) }
    var artisticTitleEnabled by remember(playlist.playlistKey) { mutableStateOf(shouldEnableArtisticTitle(playlist.name)) }

    val listState = rememberPersistentLazyListState("playlist:${playlist.playlistKey}")
    SyncLiquidGlassScroll(listState)
    val bottomInset = rememberPageBottomInset()
    val (portrait, portraitIsLight) = rememberImmersivePortraitState(listState, playlistTone)

    val resolvedCount = playlist.trackCount.takeIf { it > 0 } ?: tracks.size
    val metaLine = buildString {
        if (playlist.sourceName.isNotBlank()) append(playlist.sourceName)
        if (resolvedCount > 0) {
            if (isNotEmpty()) append(" · ")
            append("$resolvedCount 首曲目")
        }
    }

    LazyColumn(
        state = listState,
        modifier = Modifier
            .fillMaxSize()
            .immersiveDetailBackdrop(playlistTone, portrait, portraitIsLight)
            .clickable(interactionSource = remember { MutableInteractionSource() }, indication = null, onClick = {}),
        contentPadding = PaddingValues(top = 0.dp, bottom = bottomInset),
        verticalArrangement = Arrangement.spacedBy(14.dp),
    ) {
        item(key = "playlist-cinematic-hero") {
            Column(modifier = Modifier.fillMaxWidth()) {
                CinematicDetailHero(
                    title = playlist.name,
                    coverBmp = coverBmp,
                    placeholderGlyph = CodaSfGlyph.MusicNote,
                    tone = playlistTone,
                    artisticTitleEnabled = artisticTitleEnabled,
                    canPlay = tracks.isNotEmpty(),
                    infoExpanded = infoExpanded,
                    rightOrbGlyph = CodaSfGlyph.PlaylistAdd,
                    rightOrbDescription = "加入播放队列",
                    rightOrbEnabled = tracks.isNotEmpty(),
                    infoDescription = "歌单简介",
                    playDescription = "播放歌单",
                    metaLine = metaLine,
                    onBack = onBack,
                    onToggleArtisticTitle = { artisticTitleEnabled = !artisticTitleEnabled },
                    onToggleInfo = { infoExpanded = !infoExpanded },
                    onPlayAll = onPlayAll,
                    onRightOrbClick = onAddAllToQueue,
                )
                DetailInfoCollapsibleCard(
                    visible = infoExpanded,
                    heading = "歌单简介",
                    badgeText = metaLine,
                    bodyText = playlist.copywriter.ifBlank { "暂未收录该歌单的简介说明。" },
                    tone = playlistTone,
                    modifier = Modifier.padding(horizontal = 18.dp),
                )
            }
        }

        if (loading && tracks.isEmpty()) {
            item(key = "playlist-loading") {
                TrackListSkeleton(
                    count = 7,
                    isLight = playlistTone.contrast.isBrightBackdrop,
                    modifier = Modifier.padding(horizontal = 18.dp, vertical = 6.dp),
                )
            }
        } else if (tracks.isEmpty()) {
            item(key = "playlist-empty") {
                Text(
                    text = "暂未获取到该歌单曲目，请检查账号后点按重试。",
                    color = playlistTone.contrast.inkSecondary,
                    fontSize = 13.sp,
                    modifier = Modifier.clickable(onClick = onRetry).padding(horizontal = 18.dp, vertical = 24.dp),
                )
            }
        } else {
            item(key = "playlist-tracks-header") {
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(horizontal = 18.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.SpaceBetween,
                ) {
                    Text("歌单曲目", color = playlistTone.contrast.inkPrimary, fontSize = 18.sp, fontWeight = FontWeight.Bold)
                    if (resolvedCount > 0) {
                        Text(
                            text = "共 $resolvedCount 首",
                            color = playlistTone.contrast.inkSecondary,
                            fontSize = 12.sp,
                            fontWeight = FontWeight.Medium,
                        )
                    }
                }
            }
            itemsIndexed(tracks, key = { idx, song -> "pl-${song.songKey}-$idx" }) { idx, song ->
                Box(modifier = Modifier.padding(horizontal = 18.dp)) {
                    TrackItemRow(
                        song = song,
                        isActive = activeSongKey == song.songKey,
                        isPlaying = isPlaying,
                        isLight = playlistTone.contrast.isBrightBackdrop,
                        onPlay = { onPlayTrackIndex(idx) },
                        onEnqueueNext = { onEnqueueNext(song) },
                        showDivider = idx + 1 < tracks.size,
                        contrastOverride = playlistTone.contrast,
                    )
                }
            }
        }
        item {
            Box(modifier = Modifier.padding(horizontal = 18.dp)) {
                tail()
            }
        }
    }
}
