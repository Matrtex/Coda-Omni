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
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.KeyboardArrowRight
import androidx.compose.material.icons.rounded.Album
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.codaomni.shared.AlbumItemModel

@Composable
fun HorizontalAlbumRow(
    albums: List<AlbumItemModel>,
    activeAlbumKey: String?,
    isPlaying: Boolean,
    isLight: Boolean,
    onOpenAlbum: (AlbumItemModel) -> Unit,
    onPlayAlbum: (AlbumItemModel) -> Unit,
) {
    val spec = LiquidGlassSpec.of(isLight)
    LazyRow(
        modifier = Modifier
            .fillMaxWidth()
            .trailingEdgeFade(),
        contentPadding = PaddingValues(end = 20.dp),
        horizontalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        itemsIndexed(albums, key = { idx, al -> "${al.albumKey}-$idx" }) { _, album ->
            var thumb by remember(album.coverUrl) { mutableStateOf<ImageBitmap?>(null) }
            LaunchedEffect(album.coverUrl) {
                if (!album.coverUrl.isNullOrBlank()) {
                    thumb = ArtworkCache.loadBitmapAndPalette(album.coverUrl, album.albumKey).first
                }
            }
            val shape = IosSquircleShape(14.dp)
            Column(
                modifier = Modifier
                    .width(142.dp)
                    .clickable { onOpenAlbum(album) },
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
                        Icon(
                            imageVector = Icons.Rounded.Album,
                            contentDescription = null,
                            tint = spec.mutedInk,
                            modifier = Modifier.size(30.dp),
                        )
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

/** 主页分区可点击标题头：标题 + 箭头 + 可选数量角标。 */
@Composable
fun HomeSectionHeader(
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
        Text(text = title, color = spec.foregroundInk, fontSize = 19.sp, fontWeight = FontWeight.Bold)
        Icon(
            imageVector = Icons.AutoMirrored.Rounded.KeyboardArrowRight,
            contentDescription = "查看全部",
            tint = spec.mutedInk,
            modifier = Modifier.size(20.dp),
        )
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
        Icon(
            imageVector = Icons.AutoMirrored.Rounded.KeyboardArrowRight,
            contentDescription = label,
            tint = spec.mutedInk,
            modifier = Modifier.size(18.dp),
        )
    }
}
