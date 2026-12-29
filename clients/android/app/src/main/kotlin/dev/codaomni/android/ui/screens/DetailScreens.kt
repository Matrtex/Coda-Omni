// Android 专辑详情页与歌手主页视图：Apple Music 电影级歌手 Hero（三正圆钮 + 最新发行 + 歌曲排行 + 专辑货架）与专辑详情联动。

package dev.codaomni.android.ui.screens

import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.statusBars
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawWithCache
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.codaomni.android.ui.components.AdaptiveContrast
import dev.codaomni.android.ui.components.ArtistHeader
import dev.codaomni.android.ui.components.CodaSfGlyph
import dev.codaomni.android.ui.components.CodaSfIcon
import dev.codaomni.android.ui.components.IosSquircleShape
import dev.codaomni.android.ui.components.LiquidGlassOrbButton
import dev.codaomni.android.ui.components.LiquidGlassSpec
import dev.codaomni.android.ui.components.LocalImmersiveHeroSetter
import dev.codaomni.android.ui.components.SyncLiquidGlassScroll
import dev.codaomni.android.ui.components.TrackItemRow
import dev.codaomni.android.ui.components.TrackListSkeleton
import dev.codaomni.android.ui.components.iosLiquidGlass
import dev.codaomni.android.ui.components.iosTactileClickable
import dev.codaomni.android.ui.components.pageBackground
import dev.codaomni.android.ui.components.rememberCachedArtwork
import dev.codaomni.android.ui.components.rememberPageBottomInset
import dev.codaomni.android.ui.components.rememberPageScrollPadding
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
    val spec = LiquidGlassSpec.of(isLight)
    val coverUrl = detail?.coverUrl ?: fallbackCoverUrl
    val tracks = detail?.tracks.orEmpty()
    val coverBmp = rememberCachedArtwork(coverUrl, detail?.id ?: title, 320, referer)

    val listState = rememberPersistentLazyListState("album:${detail?.sourceId}:${detail?.id ?: title}:main")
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
        item(key = "album-back") {
            DetailBackHeader(label = "返回", spec = spec, isLight = isLight, onBack = onBack)
        }

        item(key = "album-hero") {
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
                            .size(128.dp)
                            .clip(coverShape)
                            .background(spec.inputBg)
                            .then(if (!spec.isLight) Modifier.border(0.75.dp, spec.surfaceBorder, coverShape) else Modifier),
                        contentAlignment = Alignment.Center,
                    ) {
                        if (coverBmp != null) {
                            Image(bitmap = coverBmp!!, contentDescription = title, contentScale = ContentScale.Crop, modifier = Modifier.fillMaxSize())
                        } else {
                            CodaSfIcon(glyph = CodaSfGlyph.MusicNote, tint = spec.mutedInk, size = 32.dp)
                        }
                    }
                    Column(modifier = Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(5.dp)) {
                        Text(
                            text = detail?.name?.ifBlank { title } ?: title,
                            color = spec.foregroundInk,
                            fontSize = 17.sp,
                            fontWeight = FontWeight.Bold,
                            maxLines = 2,
                            overflow = TextOverflow.Ellipsis,
                        )
                        val artistName = detail?.artistName?.ifBlank { subtitle } ?: subtitle
                        if (artistName.isNotBlank()) {
                            Row(
                                verticalAlignment = Alignment.CenterVertically,
                                horizontalArrangement = Arrangement.spacedBy(3.dp),
                                modifier = Modifier.clickable {
                                    onOpenArtist(detail?.sourceId.orEmpty(), detail?.artistId.orEmpty(), artistName)
                                },
                            ) {
                                Text(
                                    text = artistName,
                                    modifier = Modifier.weight(1f, fill = false),
                                    color = spec.activeAccent,
                                    fontSize = 13.sp,
                                    fontWeight = FontWeight.Medium,
                                    maxLines = 1,
                                    overflow = TextOverflow.Ellipsis,
                                )
                                CodaSfIcon(glyph = CodaSfGlyph.ChevronRight, tint = spec.activeAccent, size = 11.dp)
                            }
                        }
                        val meta = listOfNotNull(
                            detail?.publishDate?.takeIf { it.isNotBlank() },
                            detail?.company?.takeIf { it.isNotBlank() },
                            detail?.sourceId,
                            total.takeIf { it > 0 }?.let { "$it 首曲目" },
                        ).joinToString(" · ")
                        if (meta.isNotBlank()) {
                            Text(meta, color = spec.secondaryInk, fontSize = 11.5.sp, maxLines = 2, overflow = TextOverflow.Ellipsis)
                        }
                    }
                }
                DetailActions(tracks.isNotEmpty(), spec, { onPlayTracks(tracks, 0) }, { onAddAllToQueue(tracks) })
            }
        }

        if (!detail?.description.isNullOrBlank()) {
            item(key = "album-desc") {
                Text(
                    text = detail!!.description,
                    color = spec.secondaryInk,
                    fontSize = 12.sp,
                    lineHeight = 18.sp,
                    maxLines = 3,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.padding(horizontal = 4.dp),
                )
            }
        }

        if (loading && tracks.isEmpty()) {
            item(key = "album-loading") { TrackListSkeleton(count = 6, isLight = isLight, modifier = Modifier.padding(top = 6.dp)) }
        } else if (tracks.isEmpty()) {
            item(key = "album-empty") {
                Text("暂未获取到该专辑曲目列表，点按重试", color = spec.secondaryInk, fontSize = 13.sp, modifier = Modifier.clickable(onClick = onRetry).padding(vertical = 24.dp, horizontal = 6.dp))
            }
        } else {
            itemsIndexed(tracks, key = { idx, song -> "alb-${song.songKey}-$idx" }) { idx, song ->
                TrackItemRow(
                    song = song,
                    isActive = activeSongKey == song.songKey,
                    isPlaying = isPlaying,
                    isLight = isLight,
                    onPlay = { onPlayTracks(tracks, idx) },
                    onEnqueueNext = { onEnqueueNext(song) },
                    onOpenArtist = { onOpenArtist(song.sourceId, song.artistId, song.artistText.substringBefore('/').trim()) },
                    showDivider = idx + 1 < tracks.size,
                )
            }
        }
        item { tail() }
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
    val setImmersiveHero = LocalImmersiveHeroSetter.current

    val displayName = detail?.name?.ifBlank { artistName } ?: artistName
    val followKey = detail?.let { "${it.sourceId}:${it.id.ifBlank { displayName }}" } ?: displayName
    val hotSongs = detail?.hotSongs.orEmpty()
    val albums = detail?.albums.orEmpty()
    val latestAlbum = albums.firstOrNull()

    val avatarBmp = rememberCachedArtwork(detail?.avatarUrl, "artist-$followKey", 320, referer)
    val artistTone = rememberArtistTonePalette(avatarBmp, followKey, isLight)
    var infoExpanded by remember(followKey) { mutableStateOf(false) }
    var artisticTitleEnabled by remember(followKey) { mutableStateOf(shouldEnableArtisticTitle(displayName)) }
    var followed by remember(followKey) { mutableStateOf(isArtistFollowed(context, followKey)) }

    val listState = rememberPersistentLazyListState("artist:$followKey:main")
    SyncLiquidGlassScroll(listState)
    val bottomInset = rememberPageBottomInset()
    val visibleSongs = hotSongs.take(8)
    val bars = WindowInsets.statusBars
    val density = LocalDensity.current
    // 顶部头图与下段主色画布各自按背景亮度向系统状态栏上报明暗，确保全屏自动反色清晰易读。
    val threshold = with(density) { (ArtistPortraitHeight * 0.84f).roundToPx() } - bars.getTop(density)
    val portrait by remember(listState, threshold) {
        derivedStateOf { listState.firstVisibleItemIndex == 0 && listState.firstVisibleItemScrollOffset < threshold }
    }
    val portraitIsLight = artistTone.portraitTopLuminance >= AdaptiveContrast.BRIGHT_BACKDROP_THRESHOLD
    val canvasIsLight = artistTone.contrast.isBrightBackdrop
    DisposableEffect(setImmersiveHero, portrait, portraitIsLight, canvasIsLight) {
        val mode = when {
            portrait && portraitIsLight -> ArtistHeader.PortraitLight
            portrait -> ArtistHeader.PortraitDark
            canvasIsLight -> ArtistHeader.CanvasLight
            else -> ArtistHeader.CanvasDark
        }
        setImmersiveHero?.invoke(mode)
        onDispose { setImmersiveHero?.invoke(ArtistHeader.Hidden) }
    }

    LazyColumn(
        state = listState,
        modifier = Modifier
            .fillMaxSize()
            .background(
                Brush.verticalGradient(
                    0.0f to artistTone.canvasTop,
                    0.55f to artistTone.canvasTop,
                    1.0f to artistTone.canvasBottom,
                ),
            )
            .drawWithCache {
                val inset = bars.getTop(this).toFloat()
                val height = inset + 24.dp.toPx()
                val tint = if (portrait) {
                    (if (portraitIsLight) Color.White else Color.Black).copy(alpha = 0.28f)
                } else {
                    artistTone.canvasTop
                }
                val shade = Brush.verticalGradient(
                    0f to tint, (inset / height) to tint, 1f to tint.copy(alpha = 0f), endY = height,
                )
                onDrawWithContent {
                    drawContent()
                    if (inset > 0f) drawRect(shade, size = Size(size.width, height))
                }
            }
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
            item(key = "artist-loading") { TrackListSkeleton(count = 6, isLight = artistTone.contrast.isBrightBackdrop, modifier = Modifier.padding(horizontal = 18.dp, vertical = 6.dp)) }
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
                        if (hotSongs.isNotEmpty()) {
                            Text(
                                text = "全部 ${detail?.musicSize?.takeIf { it > 0 } ?: hotSongs.size} 首",
                                color = artistTone.contrast.inkSecondary,
                                fontSize = 12.sp,
                                fontWeight = FontWeight.Medium,
                            )
                        }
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

            item { songStatus() }
            item { albumStatus() }
            if (albums.isNotEmpty()) {
                item(key = "artist-albums") {
                    Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                        Row(
                            modifier = Modifier.clickable(onClick = onAllAlbums).padding(horizontal = 18.dp),
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(4.dp),
                        ) {
                            Text("全部 ${detail?.albumSize?.takeIf { it > 0 } ?: albums.size} 张专辑", color = artistTone.contrast.inkPrimary, fontSize = 18.sp, fontWeight = FontWeight.Bold)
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
                                            .background(artistTone.cardFill)
                                            .border(0.75.dp, artistTone.cardBorder, shape),
                                        contentAlignment = Alignment.Center,
                                    ) {
                                        if (thumb != null) {
                                            Image(bitmap = thumb!!, contentDescription = alb.name, contentScale = ContentScale.Crop, modifier = Modifier.fillMaxSize())
                                        } else {
                                            CodaSfIcon(glyph = CodaSfGlyph.MusicNote, tint = artistTone.contrast.inkMuted, size = 28.dp)
                                        }
                                    }
                                    Spacer(modifier = Modifier.height(6.dp))
                                    Text(alb.name, color = artistTone.contrast.inkPrimary, fontSize = 12.5.sp, fontWeight = FontWeight.SemiBold, maxLines = 1, overflow = TextOverflow.Ellipsis)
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

@Composable
internal fun DetailBackHeader(label: String, spec: LiquidGlassSpec, isLight: Boolean, onBack: () -> Unit) {
    Row(
        modifier = Modifier.fillMaxWidth(),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        LiquidGlassOrbButton(size = 38.dp, isLight = isLight, onClick = onBack) {
            CodaSfIcon(
                glyph = CodaSfGlyph.ChevronLeft,
                tint = spec.foregroundInk,
                size = 16.dp,
                contentDescription = label,
            )
        }
        Text(
            text = label,
            color = spec.secondaryInk,
            fontSize = 13.5.sp,
            fontWeight = FontWeight.Medium,
            modifier = Modifier.clickable(onClick = onBack),
        )
    }
}

@Composable
internal fun DetailActions(
    enabled: Boolean,
    spec: LiquidGlassSpec,
    play: () -> Unit,
    enqueue: () -> Unit,
) {
    Row(Modifier.fillMaxWidth().height(IntrinsicSize.Min), horizontalArrangement = Arrangement.spacedBy(10.dp)) {
        for (primary in listOf(true, false)) {
            val tint = if (primary) spec.primaryCtaFg else spec.secondaryCtaFg
            Row(
                Modifier.weight(1f).fillMaxHeight().heightIn(min = 48.dp)
                    .clip(IosSquircleShape(99.dp))
                    .background(if (primary) spec.primaryCtaBg else spec.secondaryCtaBg)
                    .clickable(enabled = enabled, onClick = if (primary) play else enqueue)
                    .padding(horizontal = 8.dp, vertical = 8.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.Center,
            ) {
                if (primary) {
                    CodaSfIcon(glyph = CodaSfGlyph.Play, tint = tint, size = 13.dp)
                    Spacer(Modifier.width(6.dp))
                }
                Text(if (primary) "播放全部" else "加入队列", color = tint, fontSize = 13.sp,
                    fontWeight = if (primary) FontWeight.SemiBold else FontWeight.Medium)
            }
        }
    }
}
