// Android 专辑详情页与歌手主页视图，共享基于封面和作品信息的主题。

package dev.codaomni.android.ui.screens

import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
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
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.codaomni.android.ui.components.CodaSfGlyph
import dev.codaomni.android.ui.components.CodaSfIcon
import dev.codaomni.android.ui.components.IosSquircleShape
import dev.codaomni.android.ui.components.LiquidGlassSpec
import dev.codaomni.android.ui.components.SyncLiquidGlassScroll
import dev.codaomni.android.ui.components.TrackItemRow
import dev.codaomni.android.ui.components.TrackListSkeleton
import dev.codaomni.android.ui.components.iosTactileClickable
import dev.codaomni.android.ui.components.rememberCachedArtwork
import dev.codaomni.android.ui.components.rememberPageBottomInset
import dev.codaomni.android.ui.components.rememberPersistentLazyListState
import dev.codaomni.android.ui.components.trailingEdgeFade
import dev.codaomni.shared.AlbumDetailModel
import dev.codaomni.shared.AlbumItemModel
import dev.codaomni.shared.ArtistDetailModel
import dev.codaomni.shared.SongModel

@Composable
fun AlbumDetailScreen(
    title: String,
    subtitle: String,
    fallbackCoverUrl: String?,
    detail: AlbumDetailModel?,
    loading: Boolean,
    activeSongKey: String?,
    isPlaying: Boolean,
    isLight: Boolean,
    onBack: () -> Unit,
    onRetry: () -> Unit,
    onOpenArtist: (sourceId: String, artistId: String, artistName: String) -> Unit,
    onPlayTracks: (List<SongModel>, Int) -> Unit,
    onAddAllToQueue: (List<SongModel>) -> Unit,
    onEnqueueNext: (SongModel) -> Unit,
    total: Int,
    referer: String?,
    tail: @Composable () -> Unit,
) {
    val displayTitle = detail?.name?.ifBlank { title } ?: title
    val artistName = detail?.artistName?.ifBlank { subtitle } ?: subtitle
    val albumKey = detail?.let { "${it.sourceId}:${it.id.ifBlank { displayTitle }}" } ?: displayTitle
    val coverUrl = detail?.coverUrl ?: fallbackCoverUrl
    val tracks = detail?.tracks.orEmpty()
    val coverBmp = rememberCachedArtwork(coverUrl, detail?.id ?: title, 360, referer)
    val metadata = remember(detail, artistName, subtitle, total) {
        albumThemeMetadata(detail, artistName, subtitle, total)
    }
    val albumTone = rememberDetailTonePalette(coverBmp, albumKey, displayTitle, DetailEntityKind.ALBUM, isLight, metadata)

    var infoExpanded by remember(albumKey) { mutableStateOf(false) }
    var artisticTitleEnabled by remember(albumKey) { mutableStateOf(shouldEnableArtisticTitle(displayTitle)) }

    val listState = rememberPersistentLazyListState("album:$albumKey:main")
    SyncLiquidGlassScroll(listState)
    val bottomInset = rememberPageBottomInset()
    val (portrait, portraitIsLight) = rememberImmersivePortraitState(listState, albumTone)

    val metaLine = listOfNotNull(
        detail?.publishDate?.takeIf { it.isNotBlank() },
        detail?.company?.takeIf { it.isNotBlank() },
        total.takeIf { it > 0 }?.let { "$it 首曲目" } ?: tracks.size.takeIf { it > 0 }?.let { "$it 首曲目" },
    ).joinToString(" · ")

    LazyColumn(
        state = listState,
        modifier = Modifier
            .fillMaxSize()
            .immersiveDetailBackdrop(albumTone, portrait, portraitIsLight)
            .clickable(interactionSource = remember { MutableInteractionSource() }, indication = null, onClick = {}),
        contentPadding = PaddingValues(top = 0.dp, bottom = bottomInset),
        verticalArrangement = Arrangement.spacedBy(14.dp),
    ) {
        item(key = "album-cinematic-hero") {
            Column(modifier = Modifier.fillMaxWidth()) {
                CinematicDetailHero(
                    title = displayTitle,
                    coverBmp = coverBmp,
                    placeholderGlyph = CodaSfGlyph.MusicNote,
                    tone = albumTone,
                    artisticTitleEnabled = artisticTitleEnabled,
                    canPlay = tracks.isNotEmpty(),
                    infoExpanded = infoExpanded,
                    rightOrbGlyph = CodaSfGlyph.PlaylistAdd,
                    rightOrbDescription = "加入播放队列",
                    rightOrbEnabled = tracks.isNotEmpty(),
                    infoDescription = "专辑介绍",
                    playDescription = "播放专辑",
                    subtitleText = artistName,
                    subtitleClickable = if (artistName.isNotBlank()) {
                        { onOpenArtist(detail?.sourceId.orEmpty(), detail?.artistId.orEmpty(), artistName) }
                    } else {
                        null
                    },
                    metaLine = metaLine,
                    onBack = onBack,
                    onToggleArtisticTitle = { artisticTitleEnabled = !artisticTitleEnabled },
                    onToggleInfo = { infoExpanded = !infoExpanded },
                    onPlayAll = { onPlayTracks(tracks, 0) },
                    onRightOrbClick = { onAddAllToQueue(tracks) },
                )
                DetailInfoCollapsibleCard(
                    visible = infoExpanded,
                    heading = "专辑简介",
                    badgeText = metaLine.ifBlank { detail?.sourceId.orEmpty() },
                    bodyText = detail?.description?.ifBlank { "暂未收录该专辑的文字介绍。" } ?: "暂未收录该专辑的文字介绍。",
                    tone = albumTone,
                    modifier = Modifier.padding(horizontal = 18.dp),
                )
            }
        }

        if (loading && tracks.isEmpty()) {
            item(key = "album-loading") {
                TrackListSkeleton(
                    count = 6,
                    isLight = albumTone.contrast.isBrightBackdrop,
                    modifier = Modifier.padding(horizontal = 18.dp, vertical = 6.dp),
                )
            }
        } else if (tracks.isEmpty()) {
            item(key = "album-empty") {
                Text(
                    text = "暂未获取到该专辑曲目列表，点按重试",
                    color = albumTone.contrast.inkSecondary,
                    fontSize = 13.sp,
                    modifier = Modifier.clickable(onClick = onRetry).padding(horizontal = 18.dp, vertical = 24.dp),
                )
            }
        } else {
            item(key = "album-tracks-header") {
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(horizontal = 18.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.SpaceBetween,
                ) {
                    Text("曲目列表", color = albumTone.contrast.inkPrimary, fontSize = 18.sp, fontWeight = FontWeight.Bold)
                    Text(
                        text = "共 ${total.takeIf { it > 0 } ?: tracks.size} 首",
                        color = albumTone.contrast.inkSecondary,
                        fontSize = 12.sp,
                        fontWeight = FontWeight.Medium,
                    )
                }
            }
            itemsIndexed(tracks, key = { idx, song -> "alb-${song.songKey}-$idx" }) { idx, song ->
                Box(modifier = Modifier.padding(horizontal = 18.dp)) {
                    TrackItemRow(
                        song = song,
                        isActive = activeSongKey == song.songKey,
                        isPlaying = isPlaying,
                        isLight = albumTone.contrast.isBrightBackdrop,
                        onPlay = { onPlayTracks(tracks, idx) },
                        onEnqueueNext = { onEnqueueNext(song) },
                        onOpenArtist = { onOpenArtist(song.sourceId, song.artistId, song.artistText.substringBefore('/').trim()) },
                        showDivider = idx + 1 < tracks.size,
                        contrastOverride = albumTone.contrast,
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

@Composable
fun ArtistDetailScreen(
    artistName: String,
    detail: ArtistDetailModel?,
    loading: Boolean,
    activeSongKey: String?,
    isPlaying: Boolean,
    isLight: Boolean,
    onBack: () -> Unit,
    onRetry: () -> Unit,
    onOpenAlbum: (AlbumItemModel) -> Unit,
    onPlayTracks: (List<SongModel>, Int) -> Unit,
    onEnqueueNext: (SongModel) -> Unit,
    onAllSongs: () -> Unit,
    onAllAlbums: () -> Unit,
    referer: String?,
    songStatus: @Composable () -> Unit,
    albumStatus: @Composable () -> Unit,
) {
    val context = LocalContext.current
    val spec = LiquidGlassSpec.of(isLight)

    val displayName = detail?.name?.ifBlank { artistName } ?: artistName
    val followKey = detail?.let { "${it.sourceId}:${it.id.ifBlank { displayName }}" } ?: displayName
    val hotSongs = detail?.hotSongs.orEmpty()
    val albums = detail?.albums.orEmpty()
    val latestAlbum = albums.firstOrNull()

    val avatarBmp = rememberCachedArtwork(detail?.avatarUrl, "artist-$followKey", 360, referer)
    val metadata = remember(detail) { artistThemeMetadata(detail) }
    val artistTone = rememberDetailTonePalette(avatarBmp, followKey, displayName, DetailEntityKind.ARTIST, isLight, metadata)
    var infoExpanded by remember(followKey) { mutableStateOf(false) }
    var artisticTitleEnabled by remember(followKey) { mutableStateOf(shouldEnableArtisticTitle(displayName)) }
    var followed by remember(followKey) { mutableStateOf(isArtistFollowed(context, followKey)) }

    val listState = rememberPersistentLazyListState("artist:$followKey:main")
    SyncLiquidGlassScroll(listState)
    val bottomInset = rememberPageBottomInset()
    val visibleSongs = hotSongs.take(8)
    val (portrait, portraitIsLight) = rememberImmersivePortraitState(listState, artistTone)

    LazyColumn(
        state = listState,
        modifier = Modifier
            .fillMaxSize()
            .immersiveDetailBackdrop(artistTone, portrait, portraitIsLight)
            .clickable(interactionSource = remember { MutableInteractionSource() }, indication = null, onClick = {}),
        contentPadding = PaddingValues(top = 0.dp, bottom = bottomInset),
        verticalArrangement = Arrangement.spacedBy(16.dp),
    ) {
        item(key = "artist-cinematic-hero") {
            Column(modifier = Modifier.fillMaxWidth()) {
                ArtistDetailHeroCard(
                    artistName = displayName,
                    avatarBmp = avatarBmp,
                    tone = artistTone,
                    artisticTitleEnabled = artisticTitleEnabled,
                    canPlay = hotSongs.isNotEmpty(),
                    infoExpanded = infoExpanded,
                    followed = followed,
                    onBack = onBack,
                    onToggleArtisticTitle = { artisticTitleEnabled = !artisticTitleEnabled },
                    onToggleInfo = { infoExpanded = !infoExpanded },
                    onPlayAll = { onPlayTracks(hotSongs, 0) },
                    onToggleFollow = { followed = toggleArtistFollowed(context, followKey) },
                )
                ArtistBioCollapsibleCard(
                    visible = infoExpanded,
                    detail = detail,
                    tone = artistTone,
                    modifier = Modifier.padding(horizontal = 18.dp),
                )
            }
        }

        if (loading && hotSongs.isEmpty() && albums.isEmpty()) {
            item(key = "artist-loading") {
                TrackListSkeleton(
                    count = 6,
                    isLight = artistTone.contrast.isBrightBackdrop,
                    modifier = Modifier.padding(horizontal = 18.dp, vertical = 6.dp),
                )
            }
        } else {
            if (latestAlbum != null) {
                item(key = "artist-latest-release") {
                    ArtistLatestReleaseCard(
                        album = latestAlbum,
                        isLight = artistTone.contrast.isBrightBackdrop,
                        spec = spec,
                        onOpenAlbum = onOpenAlbum,
                        modifier = Modifier.padding(horizontal = 18.dp),
                        showLabel = false,
                        tone = artistTone,
                    )
                }
            }

            if (hotSongs.isNotEmpty()) {
                item(key = "artist-songs-title") {
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .padding(horizontal = 18.dp)
                            .clip(IosSquircleShape(10.dp))
                            .clickable(onClick = onAllSongs)
                            .padding(vertical = 2.dp),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.SpaceBetween,
                    ) {
                        Row(
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(4.dp),
                        ) {
                            Text("歌曲排行", color = artistTone.contrast.inkPrimary, fontSize = 18.sp, fontWeight = FontWeight.Bold)
                            CodaSfIcon(glyph = CodaSfGlyph.ChevronRight, tint = artistTone.contrast.inkMuted, size = 14.dp)
                        }
                        Text(
                            text = "全部 ${detail?.musicSize?.takeIf { it > 0 } ?: hotSongs.size} 首",
                            color = artistTone.contrast.inkSecondary,
                            fontSize = 12.sp,
                            fontWeight = FontWeight.Medium,
                        )
                    }
                }
                itemsIndexed(visibleSongs, key = { idx, song -> "ar-s-${song.songKey}-$idx" }) { idx, song ->
                    Box(modifier = Modifier.padding(horizontal = 18.dp)) {
                        TrackItemRow(
                            song = song,
                            isActive = activeSongKey == song.songKey,
                            isPlaying = isPlaying,
                            isLight = artistTone.contrast.isBrightBackdrop,
                            onPlay = { onPlayTracks(hotSongs, idx) },
                            onEnqueueNext = { onEnqueueNext(song) },
                            showDivider = idx + 1 < visibleSongs.size,
                            contrastOverride = artistTone.contrast,
                        )
                    }
                }
            } else {
                item(key = "artist-empty") {
                    Text(
                        text = "暂未获取到该歌手的公开热门曲目，点按重试",
                        color = artistTone.contrast.inkSecondary,
                        fontSize = 13.sp,
                        modifier = Modifier.clickable(onClick = onRetry).padding(horizontal = 18.dp, vertical = 24.dp),
                    )
                }
            }

            item { Box(modifier = Modifier.padding(horizontal = 18.dp)) { songStatus() } }
            item { Box(modifier = Modifier.padding(horizontal = 18.dp)) { albumStatus() } }
            if (albums.isNotEmpty()) {
                item(key = "artist-albums") {
                    Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                        Row(
                            modifier = Modifier.clickable(onClick = onAllAlbums).padding(horizontal = 18.dp),
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(4.dp),
                        ) {
                            Text(
                                text = "全部 ${detail?.albumSize?.takeIf { it > 0 } ?: albums.size} 张专辑",
                                color = artistTone.contrast.inkPrimary,
                                fontSize = 18.sp,
                                fontWeight = FontWeight.Bold,
                            )
                            CodaSfIcon(glyph = CodaSfGlyph.ChevronRight, tint = artistTone.contrast.inkMuted, size = 14.dp)
                        }
                        val albumRowState = rememberPersistentLazyListState("artist:$followKey:albums")
                        LazyRow(
                            state = albumRowState,
                            modifier = Modifier.fillMaxWidth().trailingEdgeFade(),
                            contentPadding = PaddingValues(horizontal = 18.dp),
                            horizontalArrangement = Arrangement.spacedBy(12.dp),
                        ) {
                            itemsIndexed(albums, key = { idx, a -> "ar-al-${a.albumKey}-$idx" }) { _, alb ->
                                val thumb = rememberCachedArtwork(alb.coverUrl, alb.albumKey)
                                val shape = IosSquircleShape(14.dp)
                                Column(
                                    modifier = Modifier
                                        .width(132.dp)
                                        .iosTactileClickable(pressedScale = 0.96f) { onOpenAlbum(alb) },
                                ) {
                                    Box(
                                        modifier = Modifier
                                            .size(132.dp)
                                            .clip(shape)
                                            .background(artistTone.contrast.surface),
                                        contentAlignment = Alignment.Center,
                                    ) {
                                        if (thumb != null) {
                                            Image(
                                                bitmap = thumb,
                                                contentDescription = alb.name,
                                                contentScale = ContentScale.Crop,
                                                modifier = Modifier.fillMaxSize(),
                                            )
                                        } else {
                                            CodaSfIcon(glyph = CodaSfGlyph.MusicNote, tint = artistTone.contrast.inkMuted, size = 28.dp)
                                        }
                                    }
                                    Spacer(modifier = Modifier.height(6.dp))
                                    Text(
                                        text = alb.name,
                                        color = artistTone.contrast.inkPrimary,
                                        fontSize = 12.5.sp,
                                        fontWeight = FontWeight.SemiBold,
                                        maxLines = 1,
                                        overflow = TextOverflow.Ellipsis,
                                    )
                                    if (alb.publishDate.isNotBlank()) {
                                        Text(alb.publishDate, color = artistTone.contrast.inkSecondary, fontSize = 11.sp, maxLines = 1)
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
