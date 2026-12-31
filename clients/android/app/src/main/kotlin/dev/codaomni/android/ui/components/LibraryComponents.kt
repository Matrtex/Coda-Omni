// Android 共享发现货架、歌单横滑列、曲目行与听歌报告统计卡片组件（全面适配深浅液态玻璃与连续圆角）。

package dev.codaomni.android.ui.components

import androidx.compose.foundation.Image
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
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.codaomni.shared.MusicFormatters
import dev.codaomni.shared.PlatformAccountModel
import dev.codaomni.shared.PlaylistItemModel
import dev.codaomni.shared.SongModel

private val EDITORIAL_PALETTES_DARK = listOf(
    listOf(Color(0xFF1E2B44), Color(0xFF131927)),
    listOf(Color(0xFF213138), Color(0xFF151C21)),
    listOf(Color(0xFF38232E), Color(0xFF191318)),
    listOf(Color(0xFF1E2D26), Color(0xFF111815)),
    listOf(Color(0xFF2A273D), Color(0xFF161521)),
)
private val EDITORIAL_PALETTES_LIGHT = listOf(
    listOf(Color(0xFFE1E8F5), Color(0xFFCFD9EC)),
    listOf(Color(0xFFDEECEF), Color(0xFFCADFE4)),
    listOf(Color(0xFFF2E2EA), Color(0xFFE5CFD9)),
    listOf(Color(0xFFDFECE4), Color(0xFFCCE0D4)),
    listOf(Color(0xFFE7E4F4), Color(0xFFD6D1EA)),
)

/** 横向货架保持完整右侧边缘展示（不再施加右侧渐隐/模糊遮罩）。 */
fun Modifier.trailingEdgeFade(fadeRatio: Float = 0.09f): Modifier = this

/** 横向歌单货架（含自适应微边框封面、右下角液态玻璃播放钮与三柱律动声波，去除冗余封面浮标）。 */
@Composable
fun HorizontalPlaylistRow(
    playlists: List<PlaylistItemModel>,
    activePlaylistKey: String?,
    isPlaying: Boolean,
    isLight: Boolean,
    onOpenPlaylist: (PlaylistItemModel) -> Unit,
    onPlayPlaylist: (PlaylistItemModel) -> Unit,
    persistKey: String? = null,
) {
    val spec = LiquidGlassSpec.of(isLight)
    val palettes = if (isLight) EDITORIAL_PALETTES_LIGHT else EDITORIAL_PALETTES_DARK
    val coverStroke = if (isLight) Color(0x12000000) else Color(0x18FFFFFF)
    val subtitleColor = spec.subtitleInk
    val rowState = rememberPersistentLazyListState(persistKey)
    val pane = dev.codaomni.android.LocalPane.current
    val card = if (pane.landscape) (pane.height - 218.dp).coerceIn(108.dp, 160.dp) else 148.dp
    LazyRow(
        state = rowState,
        modifier = Modifier
            .fillMaxWidth()
            .trailingEdgeFade(),
        contentPadding = PaddingValues(end = 20.dp),
        horizontalArrangement = Arrangement.spacedBy(14.dp),
    ) {
        itemsIndexed(playlists, key = { idx, pl -> "${pl.playlistKey}-$idx" }) { idx, pl ->
            val thumb = rememberCachedArtwork(pl.coverUrl, pl.playlistKey, 152)
            val shape = IosSquircleShape(14.dp)
            Column(
                modifier = Modifier
                    .width(card)
                    .iosTactileClickable(pressedScale = 0.96f) { onOpenPlaylist(pl) },
            ) {
                GlassCoverBox(
                    thumb,
                    modifier = Modifier
                        .size(card)
                        .clip(shape)
                        .background(Brush.linearGradient(palettes[idx % palettes.size]))
                        .border(0.5.dp, coverStroke, shape),
                    contentAlignment = Alignment.Center,
                ) { capture ->
                    if (thumb != null) {
                        Image(
                            bitmap = thumb,
                            contentDescription = pl.name,
                            contentScale = ContentScale.Crop,
                            modifier = capture.fillMaxSize(),
                        )
                    } else {
                        CodaSfIcon(
                            glyph = CodaSfGlyph.MusicNote,
                            tint = spec.mutedInk,
                            size = 32.dp,
                        )
                    }
                    CardPlayOrbButton(
                        isPlayingActive = activePlaylistKey == pl.playlistKey && isPlaying,
                        isLight = isLight,
                        onClick = { onPlayPlaylist(pl) },
                        size = 32.dp,
                        modifier = Modifier
                            .align(Alignment.BottomEnd)
                            .padding(8.dp),
                    )
                }
                Spacer(modifier = Modifier.height(8.dp))
                Text(
                    text = pl.name,
                    color = spec.foregroundInk,
                    fontSize = 15.5.sp,
                    lineHeight = 20.sp,
                    letterSpacing = (-0.2).sp,
                    fontWeight = FontWeight.SemiBold,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                Spacer(modifier = Modifier.height(2.dp))
                val subtitle = pl.copywriter.ifBlank {
                    when {
                        pl.trackCount > 0 -> "${pl.trackCount} 首歌曲"
                        pl.sourceName.isNotBlank() -> pl.sourceName
                        else -> "云端歌单"
                    }
                }
                Text(
                    text = subtitle,
                    color = subtitleColor,
                    fontSize = 13.5.sp,
                    lineHeight = 18.sp,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        }
    }
}

/** Apple Music 风格横向 4:5 竖版编辑精选大卡货架（使用真实专辑/歌手眉标与四段柔和护字遮罩）。 */
@Composable
fun AppleMusicEditorialRow(
    songs: List<SongModel>,
    activeSongKey: String?,
    isPlaying: Boolean,
    isLight: Boolean,
    onPlay: (Int) -> Unit,
    persistKey: String? = null,
) {
    val spec = LiquidGlassSpec.of(isLight)
    val palettes = if (isLight) EDITORIAL_PALETTES_LIGHT else EDITORIAL_PALETTES_DARK
    val coverStroke = if (isLight) Color(0x14141518) else Color(0x1AFFFFFF)
    val eyebrowColor = if (isLight) spec.mutedInk else spec.mutedInk.copy(alpha = 0.76f)
    val rowState = rememberPersistentLazyListState(persistKey)
    LazyRow(
        state = rowState,
        modifier = Modifier
            .fillMaxWidth()
            .trailingEdgeFade(),
        contentPadding = PaddingValues(end = 20.dp),
        horizontalArrangement = Arrangement.spacedBy(14.dp),
    ) {
        itemsIndexed(songs.take(16)) { idx, song ->
            val thumb = rememberCachedArtwork(song.coverUrl, song.songKey, 172, song.coverReferer)
            val shape = IosSquircleShape(16.dp)
            val eyebrow = song.albumName.takeIf { it.isNotBlank() && !it.equals(song.title, ignoreCase = true) }
                ?: song.artistText.substringBefore('/').trim().ifBlank { "精选单曲" }
            Column(
                modifier = Modifier
                    .width(172.dp)
                    .iosTactileClickable(pressedScale = 0.96f) { onPlay(idx) },
            ) {
                Text(
                    text = eyebrow,
                    color = spec.subtitleInk,
                    fontSize = 12.5.sp,
                    letterSpacing = 0.05.sp,
                    fontWeight = FontWeight.Medium,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                Spacer(modifier = Modifier.height(6.dp))
                GlassCoverBox(
                    thumb,
                    modifier = Modifier
                        .width(172.dp)
                        .height(212.dp)
                        .clip(shape)
                        .background(Brush.linearGradient(palettes[idx % palettes.size]))
                        .border(0.5.dp, coverStroke, shape),
                ) { capture ->
                    if (thumb != null) {
                        Image(
                            bitmap = thumb,
                            contentDescription = song.title,
                            contentScale = ContentScale.Crop,
                            modifier = capture.fillMaxSize(),
                        )
                    }
                    Box(
                        modifier = Modifier
                            .fillMaxWidth()
                            .height(116.dp)
                            .align(Alignment.BottomCenter)
                            .background(
                                Brush.verticalGradient(
                                    0.0f to Color.Transparent,
                                    0.28f to Color.Black.copy(alpha = 0.14f),
                                    0.64f to Color.Black.copy(alpha = 0.50f),
                                    1.0f to Color.Black.copy(alpha = 0.80f),
                                ),
                            ),
                    )
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .align(Alignment.BottomStart)
                            .padding(horizontal = 12.dp, vertical = 12.dp),
                        verticalAlignment = Alignment.Bottom,
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                    ) {
                        Column(modifier = Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                            Text(
                                text = song.title,
                                color = Color.White,
                                fontSize = 15.sp,
                                lineHeight = 19.sp,
                                letterSpacing = (-0.2).sp,
                                fontWeight = FontWeight.Bold,
                                maxLines = 2,
                                overflow = TextOverflow.Ellipsis,
                            )
                            dev.codaomni.android.SongLinks(song, Color.White.copy(alpha = 0.78f), 12.sp)
                        }
                        CardPlayOrbButton(
                            isPlayingActive = activeSongKey == song.songKey && isPlaying,
                            isLight = isLight,
                            onClick = { onPlay(idx) },
                            size = 32.dp,
                        )
                    }
                }
            }
        }
    }
}

/** Apple Music / Coda 风格横向 1:1 方形唱片发现货架（深浅自适应微边框 + 液态玻璃播放钮）。 */
@Composable
fun AppleMusicSquareDiscoveryRow(
    songs: List<SongModel>,
    activeSongKey: String?,
    isPlaying: Boolean,
    isLight: Boolean,
    onPlay: (Int) -> Unit,
    persistKey: String? = null,
) {
    val spec = LiquidGlassSpec.of(isLight)
    val palettes = if (isLight) EDITORIAL_PALETTES_LIGHT else EDITORIAL_PALETTES_DARK
    val coverStroke = if (isLight) Color(0x12000000) else Color(0x18FFFFFF)
    val subtitleColor = spec.subtitleInk
    val rowState = rememberPersistentLazyListState(persistKey)
    LazyRow(
        state = rowState,
        modifier = Modifier
            .fillMaxWidth()
            .trailingEdgeFade(),
        contentPadding = PaddingValues(end = 20.dp),
        horizontalArrangement = Arrangement.spacedBy(14.dp),
    ) {
        itemsIndexed(songs.take(16)) { idx, song ->
            val thumb = rememberCachedArtwork(song.coverUrl, song.songKey, 144, song.coverReferer)
            val shape = IosSquircleShape(14.dp)
            Column(
                modifier = Modifier
                    .width(144.dp)
                    .iosTactileClickable(pressedScale = 0.96f) { onPlay(idx) },
            ) {
                GlassCoverBox(
                    thumb,
                    modifier = Modifier
                        .size(144.dp)
                        .clip(shape)
                        .background(Brush.linearGradient(palettes[idx % palettes.size]))
                        .border(0.5.dp, coverStroke, shape),
                    contentAlignment = Alignment.Center,
                ) { capture ->
                    if (thumb != null) {
                        Image(
                            bitmap = thumb,
                            contentDescription = song.title,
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
                        isPlayingActive = activeSongKey == song.songKey && isPlaying,
                        isLight = isLight,
                        onClick = { onPlay(idx) },
                        size = 32.dp,
                        modifier = Modifier
                            .align(Alignment.BottomEnd)
                            .padding(8.dp),
                    )
                }
                Spacer(modifier = Modifier.height(8.dp))
                Text(
                    text = song.title,
                    color = spec.foregroundInk,
                    fontSize = 15.5.sp,
                    lineHeight = 20.sp,
                    letterSpacing = (-0.2).sp,
                    fontWeight = FontWeight.SemiBold,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                Spacer(modifier = Modifier.height(2.dp))
                dev.codaomni.android.SongLinks(song, subtitleColor, 13.5.sp)
            }
        }
    }
}

@Composable
fun ReportStatCard(
    label: String,
    value: String,
    isLight: Boolean = false,
    modifier: Modifier = Modifier,
) {
    val spec = LiquidGlassSpec.of(isLight)
    Column(
        modifier = modifier
            .iosLiquidGlass(
                cornerRadius = 18.dp,
                tintAlpha = if (isLight) 0.80f else 0.34f,
                elevation = if (isLight) 8.dp else 6.dp,
                isLight = isLight,
            )
            .padding(vertical = 14.dp, horizontal = 8.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Text(
            text = value,
            color = spec.foregroundInk,
            fontSize = 20.sp,
            fontWeight = FontWeight.Bold,
            style = TextStyle(fontFeatureSettings = "tnum"),
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
        Text(
            text = label,
            color = spec.secondaryInk,
            fontSize = 11.5.sp,
        )
    }
}

/** 统一曲目行组件：支持深浅主题、等宽时长、歌手主色自动反色、在播声波指示与“下一首播放”快捷操作。 */
@Composable
fun TrackItemRow(
    song: SongModel,
    isActive: Boolean,
    isPlaying: Boolean,
    isLight: Boolean,
    onPlay: () -> Unit,
    onEnqueueNext: (() -> Unit)? = null,
    onOpenArtist: (() -> Unit)? = null,
    showDivider: Boolean = false,
    sourceBadge: PlatformAccountModel? = null,
    showSourceBadge: Boolean = false,
    contrastOverride: AdaptiveContrastPalette? = null,
    albumActions: Boolean = false,
) {
    val spec = LiquidGlassSpec.of(isLight)
    val inkPrimary = contrastOverride?.inkPrimary ?: spec.foregroundInk
    val inkSecondary = contrastOverride?.inkSecondary ?: spec.subtitleInk
    val inkMuted = contrastOverride?.inkMuted ?: spec.subtitleInk
    val activeBg = contrastOverride?.surface ?: spec.activePillBg
    val dividerTint = contrastOverride?.border ?: spec.dividerColor
    val coverStroke = if (isLight) Color(0x12141518) else Color(0x16FFFFFF)
    val thumb = rememberCachedArtwork(song.coverUrl, song.songKey, referer = song.coverReferer)
    val thumbShape = IosSquircleShape(10.dp)
    Column {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .heightIn(min = 62.dp)
                .clip(IosSquircleShape(12.dp))
                .background(if (isActive) activeBg else Color.Transparent)
                .clickable(onClick = onPlay)
                .padding(horizontal = 4.dp, vertical = 7.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Box(
                modifier = Modifier
                    .size(48.dp)
                    .clip(thumbShape)
                    .background(spec.inputBg)
                    .border(0.5.dp, coverStroke, thumbShape),
                contentAlignment = Alignment.Center,
            ) {
                if (thumb != null) {
                    Image(
                        bitmap = thumb,
                        contentDescription = song.title,
                        contentScale = ContentScale.Crop,
                        modifier = Modifier.fillMaxSize(),
                    )
                } else {
                    CodaSfIcon(
                        glyph = CodaSfGlyph.MusicNote,
                        tint = spec.mutedInk,
                        size = 20.dp,
                    )
                }
                if (isActive && isPlaying) {
                    Box(
                        modifier = Modifier
                            .fillMaxSize()
                            .background(Color.Black.copy(alpha = 0.44f)),
                        contentAlignment = Alignment.Center,
                    ) {
                        AnimatedEqualizerWave(color = Color.White, size = 15.dp)
                    }
                }
            }
            Spacer(modifier = Modifier.width(12.dp))
            Column(modifier = Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                Text(
                    text = song.title,
                    color = inkPrimary,
                    fontSize = 15.5.sp,
                    lineHeight = 20.5.sp,
                    letterSpacing = (-0.2).sp,
                    fontWeight = FontWeight.SemiBold,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                dev.codaomni.android.SongLinks(song, inkSecondary, 13.5.sp, fallback = onOpenArtist)
            }
            if (showSourceBadge) {
                val badgeLabel = if (song.sourceId == "local") {
                    "本地"
                } else {
                    sourceBadge?.shortName?.ifBlank { sourceBadge.name } ?: song.sourceId
                }
                if (badgeLabel.isNotBlank()) {
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(3.5.dp),
                        modifier = Modifier
                            .padding(start = 6.dp)
                            .clip(IosSquircleShape(6.dp))
                            .background(spec.surfaceCardBg)
                            .padding(horizontal = 5.dp, vertical = 2.dp),
                    ) {
                        if (song.sourceId != "local") {
                            PlatformLogoIcon(
                                sourceId = song.sourceId,
                                name = badgeLabel,
                                size = 11.dp,
                                radius = 2.5.dp,
                                iconUrl = sourceBadge?.iconUrl,
                                brandColorHex = sourceBadge?.brandColor,
                                glyph = sourceBadge?.glyph,
                            )
                        }
                        Text(text = badgeLabel, color = spec.secondaryInk, fontSize = 9.5.sp, fontWeight = FontWeight.Medium, maxLines = 1, softWrap = false)
                    }
                }
            }
            if (song.popularity != null || song.durationMs > 0L) {
                Column(
                    horizontalAlignment = Alignment.End,
                    verticalArrangement = Arrangement.spacedBy(4.dp),
                ) {
                    song.popularity?.let { pop ->
                        PopularityMicroBars(
                            popularity = pop,
                            litColor = inkSecondary,
                            unlitColor = inkMuted.copy(alpha = 0.26f),
                        )
                    }
                    if (song.durationMs > 0L) {
                        Text(
                            text = MusicFormatters.formatDuration(song.durationMs),
                            color = inkMuted,
                            fontSize = 11.5.sp,
                            style = TextStyle(fontFeatureSettings = "tnum"),
                            maxLines = 1,
                            lineHeight = 14.sp,
                            textAlign = TextAlign.End,
                        )
                    }
                }
            }
            if (onEnqueueNext != null && albumActions) {
                AlbumAction(CodaSfGlyph.PlaylistAdd, "下一首播放", inkPrimary, onEnqueueNext, compact = true)
            } else if (onEnqueueNext != null) {
                LiquidGlassOrbButton(30.dp, onEnqueueNext, isLight = isLight, touchSize = 40.dp) {
                    CodaSfIcon(
                        glyph = CodaSfGlyph.PlaylistAdd,
                        tint = inkSecondary,
                        size = 17.dp,
                        contentDescription = "下一首播放",
                    )
                }
            }
            val actions = dev.codaomni.android.LocalActions.current
            if (actions != null) {
                val liked = song.songKey in actions.library.cloudKeys
                val glyph = if (liked) CodaSfGlyph.HeartFill else CodaSfGlyph.More
                val open = { actions.store.actions = song }
                if (albumActions) {
                    AlbumAction(glyph, "曲目操作", inkPrimary, open, compact = true)
                } else LiquidGlassOrbButton(
                    size = 30.dp, isLight = isLight, onClick = open,
                    touchSize = 40.dp, modifier = Modifier.semantics { contentDescription = "曲目操作" },
                ) {
                    CodaSfIcon(glyph, if (liked) IOS27_ACCENT_RED else inkSecondary, 16.dp)
                }
            }
        }
        if (showDivider) {
            HorizontalDivider(
                modifier = Modifier.padding(start = 64.dp),
                thickness = 0.5.dp,
                color = dividerTint,
            )
        }
    }
}

@Composable
fun TrackLazyList(
    songs: List<SongModel>,
    activeSongKey: String?,
    isPlaying: Boolean = false,
    isLight: Boolean = false,
    onPlay: (Int) -> Unit,
    onEnqueueNext: ((SongModel) -> Unit)? = null,
) {
    val listState = rememberLazyListState()
    SyncLiquidGlassScroll(listState)
    val bottomPad = rememberPageBottomInset()
    LazyColumn(
        state = listState,
        contentPadding = PaddingValues(bottom = bottomPad),
    ) {
        itemsIndexed(songs, key = { idx, song -> "${song.songKey}-$idx" }) { idx, song ->
            TrackItemRow(
                song = song,
                isActive = activeSongKey == song.songKey,
                isPlaying = isPlaying,
                isLight = isLight,
                onPlay = { onPlay(idx) },
                onEnqueueNext = onEnqueueNext?.let { cb -> { cb(song) } },
                showDivider = idx + 1 < songs.size,
            )
        }
    }
}
