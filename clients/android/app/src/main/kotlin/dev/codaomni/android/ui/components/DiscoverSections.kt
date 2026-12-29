// Android 新发现与聚合搜索共享组件：热门词横滑带、动态平台筛选与圆形歌手肖像横向精选带。

package dev.codaomni.android.ui.components

import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.codaomni.shared.ArtistItemModel
import dev.codaomni.shared.PlatformAccountModel

/** 新发现页顶部主题副标题 + 右侧「换一批」液态胶囊操作行。 */
@Composable
fun DiscoverHeaderMetaRow(
    topic: String,
    loading: Boolean,
    spec: LiquidGlassSpec,
    onShuffle: () -> Unit,
    modifier: Modifier = Modifier,
) {
    Row(
        modifier = modifier.fillMaxWidth(),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.SpaceBetween,
    ) {
        Text(
            text = when {
                loading && topic.isBlank() -> "正在加载…"
                topic.isNotBlank() -> topic
                else -> "热门推荐"
            },
            color = spec.secondaryInk,
            fontSize = 14.sp,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
            modifier = Modifier.weight(1f),
        )
        Spacer(modifier = Modifier.width(10.dp))
        PlatformButton("换一批", spec, !loading, glyph = FolioGlyph.Shuffle, onClick = onShuffle)
    }
}

@Composable
fun HotKeywordStrip(
    keywords: List<String>,
    activeKeyword: String = "",
    spec: LiquidGlassSpec,
    onSelectKeyword: (String) -> Unit,
    modifier: Modifier = Modifier,
    persistKey: String? = null,
    overArtwork: Boolean = false,
) {
    if (keywords.isEmpty()) return
    val rowState = rememberPersistentLazyListState(persistKey)
    LazyRow(
        state = rowState,
        modifier = modifier
            .fillMaxWidth()
            .then(if (overArtwork) Modifier.menuGlass(spec, 14.dp) else Modifier)
            .trailingEdgeFade(0.10f),
        contentPadding = PaddingValues(end = 28.dp),
        horizontalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        items(keywords, key = { it }) { kw ->
            val selected = activeKeyword.isNotBlank() && activeKeyword.equals(kw, ignoreCase = true)
            Box(
                modifier = Modifier
                    .iosTactileClickable { onSelectKeyword(kw) }
                    .padding(vertical = 5.dp).clip(IosSquircleShape(11.dp))
                    .background(if (selected) spec.activePillBg else Color.Transparent)
                    .heightIn(min = 38.dp).padding(horizontal = 11.dp, vertical = 7.dp),
                contentAlignment = Alignment.Center,
            ) {
                Text(
                    text = kw,
                    color = if (selected) spec.foregroundInk else spec.secondaryInk,
                    fontSize = 14.sp,
                    fontWeight = if (selected) FontWeight.SemiBold else FontWeight.Medium,
                    maxLines = 1,
                    softWrap = false,
                )
            }
        }
    }
}

/** 动态已启用平台筛选行（综合 + 各已下载平台官方 Logo）。 */
@Composable
@OptIn(androidx.compose.foundation.ExperimentalFoundationApi::class)
fun PlatformFilterChipRow(
    authPlatforms: List<PlatformAccountModel>,
    selectedSourceId: String,
    spec: LiquidGlassSpec,
    onSelectSource: (String) -> Unit,
    modifier: Modifier = Modifier,
    persistKey: String? = null,
    primarySource: String = "",
    onSetPrimary: ((String) -> Unit)? = null,
    overArtwork: Boolean = false,
) {
    val enabledPlatforms = remember(authPlatforms) { authPlatforms.filter { it.enabled } }
    if (enabledPlatforms.isEmpty() && onSetPrimary == null) return
    val rowState = rememberPersistentLazyListState(persistKey)
    LazyRow(
        state = rowState,
        modifier = modifier
            .fillMaxWidth()
            .then(if (overArtwork) Modifier.menuGlass(spec, 14.dp) else Modifier)
            .trailingEdgeFade(0.08f),
        contentPadding = PaddingValues(end = 20.dp),
        horizontalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        val scopes = if (onSetPrimary == null) listOf("aggregate" to "综合")
        else listOf("aggregate" to "全部", "library" to "资料库")
        items(scopes, key = { "filter-${it.first}" }) { (id, title) ->
            val active = selectedSourceId == id
            Row(
                verticalAlignment = Alignment.CenterVertically,
                modifier = Modifier
                    .iosTactileClickable { onSelectSource(id) }
                    .padding(vertical = 5.dp).clip(IosSquircleShape(11.dp))
                    .background(if (active) spec.activePillBg else Color.Transparent)
                    .heightIn(min = 38.dp).padding(horizontal = 11.dp, vertical = 7.dp),
            ) {
                Text(
                    text = title,
                    color = if (active) spec.foregroundInk else spec.secondaryInk,
                    fontSize = 13.sp,
                    fontWeight = if (active) FontWeight.SemiBold else FontWeight.Medium,
                    maxLines = 1,
                    softWrap = false,
                )
            }
        }
        items(enabledPlatforms, key = { it.sourceId }) { pf ->
            val active = selectedSourceId == pf.sourceId
            val label = pf.shortName.ifBlank { pf.name }
            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(6.dp),
                modifier = Modifier
                    .iosTactileClickable(
                        onClick = { onSelectSource(pf.sourceId) },
                        onLongClickLabel = "设为或取消搜索主源",
                        onLongClick = onSetPrimary?.let { change -> { change(pf.sourceId) } },
                    )
                    .padding(vertical = 5.dp).clip(IosSquircleShape(11.dp))
                    .background(if (active) spec.activePillBg else Color.Transparent)
                    .heightIn(min = 38.dp).padding(horizontal = 11.dp, vertical = 7.dp),
            ) {
                PlatformLogoIcon(
                    sourceId = pf.sourceId,
                    name = label,
                    size = 15.dp,
                    radius = 4.dp,
                    iconUrl = pf.iconUrl,
                    brandColorHex = pf.brandColor,
                    glyph = pf.glyph,
                )
                Text(
                    text = if (primarySource == pf.sourceId) "$label · 主源" else label,
                    color = if (active) spec.foregroundInk else spec.secondaryInk,
                    fontSize = 13.sp,
                    fontWeight = if (active) FontWeight.SemiBold else FontWeight.Medium,
                    maxLines = 1,
                    softWrap = false,
                )
            }
        }
    }
}

/** 圆形歌手肖像横向精选带（1:1 对齐 Windows 新发现页「歌手 >」区域，聚合态右下角叠加 iOS 平台微角标）。 */
@Composable
fun HorizontalArtistShelf(
    artists: List<ArtistItemModel>,
    isLight: Boolean,
    onOpenArtist: (ArtistItemModel) -> Unit,
    modifier: Modifier = Modifier,
    persistKey: String? = null,
    platformLookup: Map<String, PlatformAccountModel> = emptyMap(),
    showSourceBadge: Boolean = false,
) {
    if (artists.isEmpty()) return
    val spec = LiquidGlassSpec.of(isLight)
    val badgeCutout = if (isLight) Color(0xFFF5F5F7) else Color(0xFF0E0F12)
    val rowState = rememberPersistentLazyListState(persistKey)
    LazyRow(
        state = rowState,
        modifier = modifier
            .fillMaxWidth()
            .trailingEdgeFade(0.09f),
        contentPadding = PaddingValues(end = 20.dp),
        horizontalArrangement = Arrangement.spacedBy(14.dp),
    ) {
        itemsIndexed(artists.distinctBy { it.artistKey }, key = { _, ar -> ar.artistKey }) { _, artist ->
            val avatarBmp = rememberCachedArtwork(artist.avatarUrl, "artist-card-${artist.artistKey}", 96)
            val pf = platformLookup[artist.sourceId]
            val badgeLabel = pf?.shortName?.ifBlank { pf.name } ?: artist.sourceName.ifBlank { artist.sourceId }
            Column(
                modifier = Modifier
                    .width(84.dp)
                    .iosTactileClickable(pressedScale = 0.93f) { onOpenArtist(artist) },
                horizontalAlignment = Alignment.CenterHorizontally,
            ) {
                Box(modifier = Modifier.size(78.dp)) {
                    Box(
                        modifier = Modifier
                            .fillMaxSize()
                            .clip(CircleShape)
                            .background(spec.inputBg),
                        contentAlignment = Alignment.Center,
                    ) {
                        if (avatarBmp != null) {
                            Image(
                                bitmap = avatarBmp,
                                contentDescription = artist.name,
                                contentScale = ContentScale.Crop,
                                modifier = Modifier.fillMaxSize(),
                            )
                        } else {
                            Text(
                                text = artist.name.trim().take(1).uppercase().ifEmpty { "♪" },
                                color = spec.secondaryInk,
                                fontSize = 24.sp,
                                fontWeight = FontWeight.Bold,
                            )
                        }
                    }
                    if (showSourceBadge && badgeLabel.isNotBlank()) {
                        val badgeShape = IosSquircleShape(7.dp)
                        Box(
                            modifier = Modifier
                                .align(Alignment.BottomEnd)
                                .size(22.dp)
                                .clip(badgeShape)
                                .background(badgeCutout)
                                .border(0.6.dp, spec.surfaceBorder, badgeShape)
                                .padding(2.dp),
                            contentAlignment = Alignment.Center,
                        ) {
                            PlatformLogoIcon(
                                sourceId = artist.sourceId,
                                name = badgeLabel,
                                size = 18.dp,
                                radius = 5.dp,
                                iconUrl = pf?.iconUrl,
                                brandColorHex = pf?.brandColor,
                                glyph = pf?.glyph,
                            )
                        }
                    }
                }
                Spacer(modifier = Modifier.height(7.dp))
                Text(
                    text = artist.name,
                    color = spec.foregroundInk,
                    fontSize = 13.sp,
                    fontWeight = FontWeight.Medium,
                    textAlign = TextAlign.Center,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.fillMaxWidth(),
                )
                if (showSourceBadge && badgeLabel.isNotBlank()) {
                    Text(
                        text = badgeLabel,
                        color = spec.mutedInk,
                        fontSize = 10.sp,
                        textAlign = TextAlign.Center,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                        modifier = Modifier.fillMaxWidth().padding(top = 1.dp),
                    )
                }
            }
        }
    }
}
