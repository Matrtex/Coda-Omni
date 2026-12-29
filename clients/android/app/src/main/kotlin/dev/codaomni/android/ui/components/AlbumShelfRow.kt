// Android 横向 1:1 热门新碟唱片发现货架、分区标题头与查看更多引导组件。

package dev.codaomni.android.ui.components

import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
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
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.codaomni.shared.AlbumItemModel
import dev.codaomni.shared.PlatformAccountModel

@Composable
fun HorizontalAlbumRow(
    albums: List<AlbumItemModel>,
    activeAlbumKey: String?,
    isPlaying: Boolean,
    isLight: Boolean,
    onOpenAlbum: (AlbumItemModel) -> Unit,
    onPlayAlbum: (AlbumItemModel) -> Unit,
    persistKey: String? = null,
    platformLookup: Map<String, PlatformAccountModel> = emptyMap(),
    showSourceBadge: Boolean = false,
) {
    val spec = LiquidGlassSpec.of(isLight)
    val coverStroke = if (isLight) Color(0x12141518) else Color(0x18FFFFFF)
    val subtitleColor = if (isLight) spec.mutedInk else spec.mutedInk.copy(alpha = 0.80f)
    val pane = dev.codaomni.android.LocalPane.current
    val card = if (pane.landscape) (pane.height - 218.dp).coerceIn(108.dp, 160.dp) else 144.dp
    val rowState = rememberPersistentLazyListState(persistKey)
    LazyRow(
        state = rowState,
        modifier = Modifier
            .fillMaxWidth()
            .trailingEdgeFade(),
        contentPadding = PaddingValues(end = 20.dp),
        horizontalArrangement = Arrangement.spacedBy(14.dp),
    ) {
        itemsIndexed(albums.distinctBy { it.albumKey }, key = { _, al -> al.albumKey }) { _, album ->
            val thumb = rememberCachedArtwork(album.coverUrl, album.albumKey, 156)
            val pf = platformLookup[album.sourceId]
            val badgeLabel = pf?.shortName?.ifBlank { pf.name } ?: album.sourceId
            val shape = IosSquircleShape(14.dp)
            Column(
                modifier = Modifier
                    .width(card)
                    .iosTactileClickable(pressedScale = 0.96f) { onOpenAlbum(album) },
            ) {
                GlassCoverBox(
                    thumb,
                    modifier = Modifier
                        .size(card)
                        .clip(shape)
                        .background(spec.surfaceCardBg)
                        .border(0.5.dp, coverStroke, shape),
                    contentAlignment = Alignment.Center,
                ) { capture ->
                    if (thumb != null) {
                        Image(
                            bitmap = thumb,
                            contentDescription = album.name,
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
                    if (showSourceBadge && badgeLabel.isNotBlank()) {
                        val pillShape = IosSquircleShape(8.dp)
                        Row(
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(4.dp),
                            modifier = Modifier
                                .align(Alignment.TopStart)
                                .padding(7.dp)
                                .clip(pillShape)
                                .background(Color(0x9A0B0D14))
                                .border(0.5.dp, Color.White.copy(alpha = 0.16f), pillShape)
                                .padding(horizontal = 5.5.dp, vertical = 2.5.dp),
                        ) {
                            PlatformLogoIcon(
                                sourceId = album.sourceId,
                                name = badgeLabel,
                                size = 12.dp,
                                radius = 3.dp,
                                iconUrl = pf?.iconUrl,
                                brandColorHex = pf?.brandColor,
                                glyph = pf?.glyph,
                            )
                            Text(
                                text = badgeLabel,
                                color = Color.White.copy(alpha = 0.94f),
                                fontSize = 9.5.sp,
                                fontWeight = FontWeight.SemiBold,
                                maxLines = 1,
                                softWrap = false,
                            )
                        }
                    }
                    CardPlayOrbButton(
                        isPlayingActive = activeAlbumKey == album.albumKey && isPlaying,
                        isLight = isLight,
                        onClick = { onPlayAlbum(album) },
                        size = 32.dp,
                        modifier = Modifier
                            .align(Alignment.BottomEnd)
                            .padding(8.dp),
                    )
                }
                Spacer(modifier = Modifier.height(8.dp))
                Text(
                    text = album.name,
                    color = spec.foregroundInk,
                    fontSize = 13.5.sp,
                    lineHeight = 18.sp,
                    letterSpacing = (-0.1).sp,
                    fontWeight = FontWeight.SemiBold,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                Spacer(modifier = Modifier.height(2.dp))
                val sub = if (album.publishDate.isNotBlank()) "${album.artistName} · ${album.publishDate}" else album.artistName
                Text(
                    text = sub,
                    color = subtitleColor,
                    fontSize = 12.sp,
                    lineHeight = 16.sp,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        }
    }
}

/** 主页分区标题头：Apple Music 21sp 粗标题 + 轻盈右箭头 + 尾部对齐等宽计数。 */
@Composable
fun HomeSectionHeader(
    title: String,
    countBadge: String?,
    spec: LiquidGlassSpec,
    modifier: Modifier = Modifier,
    onClick: (() -> Unit)? = null,
) {
    Row(
        modifier = modifier
            .fillMaxWidth()
            .then(if (onClick != null) Modifier.iosTactileClickable(pressedScale = 0.985f, onClick = onClick) else Modifier)
            .padding(vertical = 2.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.SpaceBetween,
    ) {
        Row(
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(5.dp),
            modifier = Modifier.weight(1f, fill = false),
        ) {
            Text(
                text = title,
                color = spec.foregroundInk,
                fontSize = 21.sp,
                lineHeight = 26.sp,
                letterSpacing = (-0.35).sp,
                fontWeight = FontWeight.Bold,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            if (onClick != null) {
                CodaSfIcon(
                    glyph = CodaSfGlyph.ChevronRight,
                    tint = spec.mutedInk.copy(alpha = 0.72f),
                    size = 14.dp,
                    contentDescription = "查看全部",
                )
            }
        }
        if (!countBadge.isNullOrBlank()) {
            Text(
                text = countBadge,
                color = spec.mutedInk.copy(alpha = if (spec.isLight) 0.85f else 0.72f),
                fontSize = 13.sp,
                fontWeight = FontWeight.Medium,
                style = TextStyle(fontFeatureSettings = "tnum"),
                maxLines = 1,
                softWrap = false,
                modifier = Modifier.padding(start = 8.dp),
            )
        }
    }
}

/** 移动端「为你挑选」底部的克制查看更多引导行。 */
@Composable
fun HomeMoreSectionFooter(
    label: String,
    spec: LiquidGlassSpec,
    onClick: () -> Unit,
) {
    val shape = IosSquircleShape(14.dp)
    val fill = if (spec.isLight) Color(0x09141518) else Color(0x10FFFFFF)
    val stroke = if (spec.isLight) Color(0x10141518) else Color(0x14FFFFFF)
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .clip(shape)
            .background(fill)
            .border(0.5.dp, stroke, shape)
            .iosTactileClickable(pressedScale = 0.985f, onClick = onClick)
            .padding(horizontal = 16.dp, vertical = 12.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(4.dp, Alignment.CenterHorizontally),
    ) {
        Text(
            text = label,
            color = spec.secondaryInk,
            fontSize = 13.5.sp,
            letterSpacing = (-0.1).sp,
            fontWeight = FontWeight.SemiBold,
        )
        CodaSfIcon(
            glyph = CodaSfGlyph.ChevronRight,
            tint = spec.mutedInk.copy(alpha = 0.75f),
            size = 13.dp,
            contentDescription = label,
        )
    }
}
