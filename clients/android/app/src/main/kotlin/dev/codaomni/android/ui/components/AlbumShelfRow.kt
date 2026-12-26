// Android 横向 1:1 热门新碟唱片发现货架组件：支持点击进入专辑详情页与一键液态玻璃播放。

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
    val rowState = rememberPersistentLazyListState(persistKey)
    LazyRow(
        state = rowState,
        modifier = Modifier
            .fillMaxWidth()
            .trailingEdgeFade(),
        contentPadding = PaddingValues(end = 20.dp),
        horizontalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        itemsIndexed(albums.distinctBy { it.albumKey }, key = { _, al -> al.albumKey }) { _, album ->
            val thumb = rememberCachedArtwork(album.coverUrl, album.albumKey, 156)
            val pf = platformLookup[album.sourceId]
            val badgeLabel = pf?.shortName?.ifBlank { pf.name } ?: album.sourceId
            val shape = IosSquircleShape(14.dp)
            Column(
                modifier = Modifier
                    .width(142.dp)
                    .iosTactileClickable(pressedScale = 0.96f) { onOpenAlbum(album) },
            ) {
                Box(
                    modifier = Modifier
                        .size(142.dp)
                        .clip(shape)
                        .background(spec.surfaceCardBg)
                        .then(if (!spec.isLight) Modifier.border(0.75.dp, spec.surfaceBorder, shape) else Modifier),
                    contentAlignment = Alignment.Center,
                ) {
                    if (thumb != null) {
                        Image(
                            bitmap = thumb!!,
                            contentDescription = album.name,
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
                Spacer(modifier = Modifier.height(6.dp))
                Text(
                    text = album.name,
                    color = spec.foregroundInk,
                    fontSize = 13.sp,
                    fontWeight = FontWeight.SemiBold,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                val sub = if (album.publishDate.isNotBlank()) "${album.artistName} · ${album.publishDate}" else album.artistName
                Text(
                    text = sub,
                    color = spec.secondaryInk,
                    fontSize = 11.5.sp,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        }
    }
}

/** 主页分区标题头：标题 + 可选箭头（传入 onClick 时显示）+ 可选数量角标。 */
@Composable
fun HomeSectionHeader(
    title: String,
    countBadge: String?,
    spec: LiquidGlassSpec,
    onClick: (() -> Unit)? = null,
) {
    Row(
        modifier = Modifier
            .clip(IosSquircleShape(10.dp))
            .then(if (onClick != null) Modifier.clickable(onClick = onClick) else Modifier)
            .padding(vertical = 2.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(4.dp),
    ) {
        Text(text = title, color = spec.foregroundInk, fontSize = 19.sp, fontWeight = FontWeight.Bold)
        if (onClick != null) {
            CodaSfIcon(
                glyph = CodaSfGlyph.ChevronRight,
                tint = spec.mutedInk,
                size = 15.dp,
                contentDescription = "查看全部",
            )
        }
        if (!countBadge.isNullOrBlank()) {
            Text(text = countBadge, color = spec.mutedInk, fontSize = 12.5.sp, fontWeight = FontWeight.Medium)
        }
    }
}

/** 移动端「为你挑选」底部的查看更多引导胶囊卡片。 */
@Composable
fun HomeMoreSectionFooter(
    label: String,
    spec: LiquidGlassSpec,
    onClick: () -> Unit,
) {
    val shape = IosSquircleShape(14.dp)
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .clip(shape)
            .background(spec.surfaceCardBg)
            .then(if (!spec.isLight) Modifier.border(0.75.dp, spec.surfaceBorder, shape) else Modifier)
            .clickable(onClick = onClick)
            .padding(horizontal = 16.dp, vertical = 12.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.Center,
    ) {
        Text(text = label, color = spec.secondaryInk, fontSize = 13.sp, fontWeight = FontWeight.SemiBold)
        CodaSfIcon(
            glyph = CodaSfGlyph.ChevronRight,
            tint = spec.mutedInk,
            size = 14.dp,
            contentDescription = label,
        )
    }
}
