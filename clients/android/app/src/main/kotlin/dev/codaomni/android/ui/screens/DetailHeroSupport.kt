// 详情页状态栏自动反色同步、全屏主色画布与统一液态玻璃简介/最新发行卡片组件。

package dev.codaomni.android.ui.screens

import dev.codaomni.android.ui.components.compactGlass
import androidx.compose.animation.AnimatedVisibility
import androidx.core.text.HtmlCompat
import androidx.compose.animation.expandVertically
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.shrinkVertically
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBars
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawWithCache
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.codaomni.android.ui.components.AdaptiveContrast
import dev.codaomni.android.ui.components.ArtistHeader
import dev.codaomni.android.ui.components.CodaSfGlyph
import dev.codaomni.android.ui.components.CodaSfIcon
import dev.codaomni.android.ui.components.IosSquircleShape
import dev.codaomni.android.ui.components.LiquidGlassSpec
import dev.codaomni.android.ui.components.LocalImmersiveHeroSetter
import dev.codaomni.android.ui.components.iosLiquidGlass
import dev.codaomni.android.ui.components.iosTactileClickable
import dev.codaomni.android.ui.components.rememberCachedArtwork
import dev.codaomni.shared.AlbumItemModel
import dev.codaomni.shared.ArtistDetailModel

// 仅解码数据源返回的字符实体，保留简介中的换行和字面尖括号。
private val detailEntity = Regex("""&(?:#[0-9]{1,7}|#[xX][a-fA-F0-9]{1,6}|[a-zA-Z]{2,10});""")

internal fun detailDescription(text: String): String = detailEntity.replace(text) {
    HtmlCompat.fromHtml(it.value, HtmlCompat.FROM_HTML_MODE_COMPACT).toString()
}

/** 详情页统一系统状态栏明暗上报（歌手/专辑/歌单共用）。 */
@Composable
internal fun rememberImmersivePortraitState(
    listState: LazyListState,
    tone: ArtistTonePalette,
    fullBleedCover: Boolean = true,
): Pair<Boolean, Boolean> {
    val setImmersiveHero = LocalImmersiveHeroSetter.current
    val bars = WindowInsets.statusBars
    val density = LocalDensity.current
    val layout = currentHeroLayout()
    val top = bars.getTop(density)
    val estimate = with(density) { layout.height.dp.roundToPx() }
    val showingCover by remember(listState, estimate, top) {
        derivedStateOf {
            val first = listState.layoutInfo.visibleItemsInfo.firstOrNull()
            val anchor = first?.takeIf { it.index == 0 }?.size?.coerceAtMost(estimate) ?: estimate
            listState.firstVisibleItemIndex == 0 && listState.firstVisibleItemScrollOffset < anchor * .84f - top
        }
    }
    val portraitIsLight = if (layout.image > 0) tone.contrast.isBrightBackdrop
        else tone.portraitTopLuminance >= AdaptiveContrast.BRIGHT_BACKDROP_THRESHOLD
    val portrait = fullBleedCover && !dev.codaomni.android.LocalPane.current.splitDetail && showingCover
    val canvasIsLight = tone.contrast.isBrightBackdrop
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
    return portrait to portraitIsLight
}

/** 详情页全屏主色渐变画布与状态栏顶缘轻阴影（歌手/专辑/歌单统一底色语言）。 */
@Composable
internal fun Modifier.immersiveDetailBackdrop(
    tone: ArtistTonePalette,
    portrait: Boolean,
    portraitIsLight: Boolean,
): Modifier {
    val bars = WindowInsets.statusBars
    return this
        .background(
            Brush.verticalGradient(
                0.0f to tone.canvasTop,
                0.55f to tone.canvasTop,
                1.0f to tone.canvasBottom,
            ),
        )
        .drawWithCache {
            val inset = bars.getTop(this).toFloat()
            val height = inset + 24.dp.toPx()
            val tint = if (portrait) {
                (if (portraitIsLight) Color.White else Color.Black).copy(alpha = 0.28f)
            } else {
                tone.canvasTop
            }
            val shade = Brush.verticalGradient(
                0f to tint,
                (inset / height) to tint,
                1f to tint.copy(alpha = 0f),
                endY = height,
            )
            onDrawWithContent {
                drawContent()
                if (inset > 0f) drawRect(shade, size = Size(size.width, height))
            }
        }
}

/** 歌手/专辑/歌单统一可折叠简介卡片（严格复用全局统一液态玻璃材质 iosLiquidGlass）。 */
@Composable
internal fun DetailInfoCollapsibleCard(
    visible: Boolean,
    heading: String,
    badgeText: String,
    bodyText: String,
    tone: ArtistTonePalette,
    modifier: Modifier = Modifier,
) {
    val canvasLight = tone.contrast.isBrightBackdrop
    val glassSpec = LiquidGlassSpec.of(canvasLight)
    AnimatedVisibility(
        visible = visible,
        enter = expandVertically() + fadeIn(),
        exit = shrinkVertically() + fadeOut(),
        modifier = modifier,
    ) {
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .padding(top = 6.dp)
                .iosLiquidGlass(
                    cornerRadius = 20.dp,
                    tintAlpha = if (canvasLight) 0.80f else 0.50f,
                    elevation = if (canvasLight) 8.dp else 10.dp,
                    isLight = canvasLight,
                )
                .padding(horizontal = 18.dp, vertical = 16.dp),
            verticalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Text(heading, color = glassSpec.foregroundInk, fontSize = 15.sp, fontWeight = FontWeight.Bold)
                if (badgeText.isNotBlank()) {
                    Text(
                        text = badgeText,
                        color = glassSpec.secondaryInk,
                        fontSize = 11.5.sp,
                        fontWeight = FontWeight.Medium,
                        modifier = Modifier
                            .clip(IosSquircleShape(99.dp))
                            .background(glassSpec.activePillBg)
                            .padding(horizontal = 9.dp, vertical = 3.dp),
                    )
                }
            }
            Text(
                text = remember(bodyText) { detailDescription(bodyText) },
                color = glassSpec.secondaryInk,
                fontSize = 13.sp,
                lineHeight = 20.sp,
            )
        }
    }
}

/** 歌手简介折叠卡片（委托统一 DetailInfoCollapsibleCard）。 */
@Composable
internal fun ArtistBioCollapsibleCard(
    visible: Boolean,
    detail: ArtistDetailModel?,
    tone: ArtistTonePalette,
    modifier: Modifier = Modifier,
) {
    val d = detail ?: return
    val stats = buildString {
        if (d.musicSize > 0) append("${d.musicSize} 首歌曲")
        if (d.albumSize > 0) {
            if (isNotEmpty()) append(" · ")
            append("${d.albumSize} 张专辑")
        }
    }
    DetailInfoCollapsibleCard(
        visible = visible,
        heading = "简介",
        badgeText = stats,
        bodyText = d.briefDesc.ifBlank { "暂未收录该歌手的详细介绍。" },
        tone = tone,
        modifier = modifier,
    )
}

/** 最新发行精选专辑液态玻璃横卡（严格复用全局统一 iosLiquidGlass 材质）。 */
@Composable
internal fun ArtistLatestReleaseCard(
    album: AlbumItemModel,
    isLight: Boolean,
    spec: LiquidGlassSpec,
    onOpenAlbum: (AlbumItemModel) -> Unit,
    modifier: Modifier = Modifier,
    showLabel: Boolean = true,
    tone: ArtistTonePalette? = null,
) {
    val thumb = rememberCachedArtwork(album.coverUrl, album.albumKey, 156)
    val coverShape = IosSquircleShape(14.dp)
    val glassLight = tone?.contrast?.isBrightBackdrop ?: isLight
    val cardSpec = LiquidGlassSpec.of(glassLight)
    val labelInk = tone?.contrast?.inkPrimary ?: spec.foregroundInk

    Column(modifier = modifier, verticalArrangement = Arrangement.spacedBy(10.dp)) {
        if (showLabel) {
            Text("最新发行", color = labelInk, fontSize = 18.sp, fontWeight = FontWeight.Bold)
        }
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .iosTactileClickable(pressedScale = 0.97f) { onOpenAlbum(album) }
                .iosLiquidGlass(
                    cornerRadius = 20.dp,
                    tintAlpha = if (glassLight) 0.82f else 0.50f,
                    elevation = if (glassLight) 8.dp else 10.dp,
                    isLight = glassLight,
                )
                .padding(12.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(14.dp),
        ) {
            Box(
                modifier = Modifier
                    .size(84.dp)
                    .clip(coverShape)
                    .background(cardSpec.inputBg),
                contentAlignment = Alignment.Center,
            ) {
                if (thumb != null) {
                    Image(
                        bitmap = thumb,
                        contentDescription = album.name,
                        contentScale = ContentScale.Crop,
                        modifier = Modifier.fillMaxSize(),
                    )
                } else {
                    CodaSfIcon(glyph = CodaSfGlyph.MusicNote, tint = cardSpec.mutedInk, size = 28.dp)
                }
            }
            Column(modifier = Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(3.dp)) {
                if (album.publishDate.isNotBlank()) {
                    Text(album.publishDate, color = cardSpec.mutedInk, fontSize = 11.5.sp, maxLines = 1)
                }
                Text(
                    text = album.name,
                    color = cardSpec.foregroundInk,
                    fontSize = 15.sp,
                    fontWeight = FontWeight.Bold,
                    maxLines = 2,
                    overflow = TextOverflow.Ellipsis,
                )
                if (album.trackCount > 0) {
                    Text("${album.trackCount} 首歌曲", color = cardSpec.secondaryInk, fontSize = 12.sp)
                }
            }
            Box(
                modifier = Modifier
                    .size(32.dp)
                    .compactGlass(cardSpec.isLight),
                contentAlignment = Alignment.Center,
            ) {
                CodaSfIcon(glyph = CodaSfGlyph.Plus, tint = cardSpec.foregroundInk, size = 14.dp)
            }
        }
    }
}
