// Android 主页内联歌单详情视图：左上角圆形返回钮、歌单信息头、播放全部与完整曲目列表（适配深浅液态玻璃）。

package dev.codaomni.android.ui.screens

import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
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
import dev.codaomni.android.ui.components.CodaSfGlyph
import dev.codaomni.android.ui.components.CodaSfIcon
import dev.codaomni.android.ui.components.IosSquircleShape
import dev.codaomni.android.ui.components.LiquidGlassSpec
import dev.codaomni.android.ui.components.pageBackground
import dev.codaomni.android.ui.components.SyncLiquidGlassScroll
import dev.codaomni.android.ui.components.TrackItemRow
import dev.codaomni.android.ui.components.TrackListSkeleton
import dev.codaomni.android.ui.components.iosLiquidGlass
import dev.codaomni.android.ui.components.rememberPageScrollPadding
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
    val spec = LiquidGlassSpec.of(isLight)
    val coverBmp = rememberCachedArtwork(playlist.coverUrl, playlist.playlistKey, 256, referer)

    val listState = dev.codaomni.android.ui.components.rememberPersistentLazyListState("playlist:${playlist.playlistKey}")
    SyncLiquidGlassScroll(listState)
    val scrollPadding = rememberPageScrollPadding()

    LazyColumn(
        state = listState,
        modifier = Modifier
            .fillMaxSize()
            .pageBackground(spec)
            .clickable(interactionSource = remember { MutableInteractionSource() }, indication = null, onClick = {}),
        contentPadding = scrollPadding,
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        item(key = "playlist-back-bar") {
            DetailBackHeader(backLabel, spec, isLight, onBack)
        }

        item(key = "playlist-hero") {
            val coverShape = IosSquircleShape(16.dp)
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .iosLiquidGlass(
                        cornerRadius = 20.dp,
                        tintAlpha = if (isLight) 0.80f else 0.42f,
                        elevation = if (isLight) 10.dp else 8.dp,
                        isLight = isLight,
                    )
                    .padding(14.dp),
                verticalArrangement = Arrangement.spacedBy(12.dp),
            ) {
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(14.dp),
                ) {
                    Box(
                        modifier = Modifier
                            .size(92.dp)
                            .clip(coverShape)
                            .background(spec.inputBg)
                            .then(
                                if (!spec.isLight) Modifier.border(0.75.dp, spec.surfaceBorder, coverShape) else Modifier,
                            ),
                        contentAlignment = Alignment.Center,
                    ) {
                        if (coverBmp != null) {
                            Image(
                                bitmap = coverBmp,
                                contentDescription = playlist.name,
                                contentScale = ContentScale.Crop,
                                modifier = Modifier.fillMaxSize(),
                            )
                        } else {
                            CodaSfIcon(
                                glyph = CodaSfGlyph.MusicNote,
                                tint = spec.mutedInk,
                                size = 30.dp,
                            )
                        }
                    }
                    Column(modifier = Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(5.dp)) {
                        Text(
                            text = playlist.name,
                            color = spec.foregroundInk,
                            fontSize = 17.sp,
                            fontWeight = FontWeight.Bold,
                            maxLines = 2,
                            overflow = TextOverflow.Ellipsis,
                        )
                        val metaText = buildString {
                            if (playlist.sourceName.isNotBlank()) append(playlist.sourceName)
                            val count = playlist.trackCount
                            if (count > 0) {
                                if (isNotEmpty()) append(" · ")
                                append("$count 首曲目")
                            }
                        }.ifBlank { playlist.copywriter }
                        if (metaText.isNotBlank()) {
                            Text(
                                text = metaText,
                                color = spec.secondaryInk,
                                fontSize = 12.sp,
                                maxLines = 2,
                                overflow = TextOverflow.Ellipsis,
                            )
                        }
                    }
                }
                DetailActions(tracks.isNotEmpty(), spec, onPlayAll, onAddAllToQueue)
            }
        }

        if (playlist.copywriter.isNotBlank()) item {
            Text(playlist.copywriter, color = spec.secondaryInk, fontSize = 12.sp, maxLines = 3)
        }
        if (loading && tracks.isEmpty()) {
            item(key = "playlist-loading") {
                TrackListSkeleton(count = 7, isLight = isLight, modifier = Modifier.padding(top = 6.dp))
            }
        } else if (tracks.isEmpty()) {
            item(key = "playlist-empty") {
                Text(
                    text = "暂未获取到该歌单曲目，请检查账号后点按重试。",
                    color = spec.secondaryInk,
                    fontSize = 13.sp,
                    modifier = Modifier.clickable(onClick = onRetry).padding(vertical = 24.dp, horizontal = 6.dp),
                )
            }
        } else {
            itemsIndexed(tracks, key = { idx, song -> "pl-${song.songKey}-$idx" }) { idx, song ->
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
        item { tail() }
    }
}
