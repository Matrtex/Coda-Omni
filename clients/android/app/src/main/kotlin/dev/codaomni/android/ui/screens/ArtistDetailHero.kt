// Android 歌手详情页 iOS 27 电影级肖像大屏 Hero（主色无缝融底 + 艺术字体歌手名 + 自动反色 + 三正圆钮 + 简介与最新发行磨砂卡）。

package dev.codaomni.android.ui.screens

import android.content.Context
import android.graphics.RenderEffect
import android.graphics.Shader
import android.os.Build
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.spring
import androidx.compose.animation.expandVertically
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.shrinkVertically
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asComposeRenderEffect
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.layer.drawLayer
import androidx.compose.ui.graphics.rememberGraphicsLayer
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.positionInRoot
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.codaomni.android.ui.components.AdaptiveContrast
import dev.codaomni.android.ui.components.CodaSfGlyph
import dev.codaomni.android.ui.components.CodaSfIcon
import dev.codaomni.android.ui.components.IosSquircleShape
import dev.codaomni.android.ui.components.LiquidGlassBackdropHost
import dev.codaomni.android.ui.components.LiquidGlassOrbButton
import dev.codaomni.android.ui.components.LiquidGlassSpec
import dev.codaomni.android.ui.components.LocalLiquidGlassBackdrop
import dev.codaomni.android.ui.components.LocalMotion
import dev.codaomni.android.ui.components.iosLiquidGlass
import dev.codaomni.android.ui.components.iosTactileClickable
import dev.codaomni.android.ui.components.rememberCachedArtwork
import dev.codaomni.shared.AlbumItemModel
import dev.codaomni.shared.ArtistDetailModel

internal val ArtistPortraitHeight = 436.dp

private const val FOLLOW_PREFS_NAME = "coda_omni_followed_artists"
private const val FOLLOW_PREFS_KEY = "artist_keys"

internal fun isArtistFollowed(context: Context, key: String): Boolean {
    if (key.isBlank()) return false
    val prefs = context.getSharedPreferences(FOLLOW_PREFS_NAME, Context.MODE_PRIVATE)
    return prefs.getStringSet(FOLLOW_PREFS_KEY, emptySet()).orEmpty().contains(key)
}

internal fun toggleArtistFollowed(context: Context, key: String): Boolean {
    if (key.isBlank()) return false
    val prefs = context.getSharedPreferences(FOLLOW_PREFS_NAME, Context.MODE_PRIVATE)
    val next = prefs.getStringSet(FOLLOW_PREFS_KEY, emptySet()).orEmpty().toMutableSet()
    val nowFollowed = if (next.contains(key)) {
        next.remove(key)
        false
    } else {
        next.add(key)
        true
    }
    prefs.edit().putStringSet(FOLLOW_PREFS_KEY, next).apply()
    return nowFollowed
}

/** iOS 27 通顶通边歌手肖像 Hero：底缘丝滑溶入歌手主色全屏画布、支持艺术字体艺名与右上角功能胶囊。 */
@Composable
internal fun ArtistDetailHeroCard(
    artistName: String,
    avatarBmp: ImageBitmap?,
    tone: ArtistTonePalette,
    artisticTitleEnabled: Boolean,
    canPlay: Boolean,
    infoExpanded: Boolean,
    followed: Boolean,
    onBack: () -> Unit,
    onToggleArtisticTitle: () -> Unit,
    onToggleInfo: () -> Unit,
    onPlayAll: () -> Unit,
    onToggleFollow: () -> Unit,
) {
    val allowBlur = LocalMotion.current
    val heroBgLayer = rememberGraphicsLayer()
    val heroBackdropHost = remember(heroBgLayer) { LiquidGlassBackdropHost(heroBgLayer) }
    val topLight = tone.portraitTopLuminance >= AdaptiveContrast.BRIGHT_BACKDROP_THRESHOLD
    val canvasLight = tone.contrast.isBrightBackdrop

    LaunchedEffect(avatarBmp, artistName, tone) {
        heroBackdropHost.notifyChanged()
    }

    // 无缝融底至歌手主色画布（与图 3 / 4 / 5 / 6 / 7 / 8 一致，彻底告别黑白硬断层）
    val dissolveBrush = remember(tone) {
        Brush.verticalGradient(
            0.00f to Color.Black.copy(alpha = if (topLight) 0.10f else 0.24f),
            0.18f to Color.Transparent,
            0.46f to Color.Transparent,
            0.66f to tone.canvasTop.copy(alpha = 0.62f),
            0.84f to tone.canvasTop.copy(alpha = 0.94f),
            0.96f to tone.canvasTop,
            1.00f to tone.canvasTop,
        )
    }

    Box(
        modifier = Modifier
            .fillMaxWidth()
            .height(ArtistPortraitHeight)
            .background(tone.canvasTop)
            .clipToBounds(),
    ) {
        // 1. 全幅人像底景录制层
        Box(
            modifier = Modifier
                .fillMaxSize()
                .onGloballyPositioned { coords ->
                    heroBackdropHost.originInRoot = coords.positionInRoot()
                    heroBackdropHost.sizePx = coords.size
                    heroBackdropHost.notifyChanged()
                }
                .drawWithContent {
                    heroBgLayer.record {
                        this@drawWithContent.drawContent()
                        drawRect(brush = dissolveBrush)
                    }
                    drawLayer(heroBgLayer)
                    drawRect(
                        color = tone.canvasTop,
                        topLeft = Offset(0f, size.height - 2f),
                        size = Size(size.width, 4f),
                    )
                },
        ) {
            if (avatarBmp != null) {
                Image(
                    bitmap = avatarBmp,
                    contentDescription = null,
                    contentScale = ContentScale.Crop,
                    modifier = Modifier
                        .fillMaxSize()
                        .graphicsLayer {
                            scaleX = 1.18f
                            scaleY = 1.18f
                            alpha = 0.72f
                            if (allowBlur && Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
                                renderEffect = RenderEffect.createBlurEffect(36f, 36f, Shader.TileMode.CLAMP)
                                    .asComposeRenderEffect()
                            }
                        },
                )
                Image(
                    bitmap = avatarBmp,
                    contentDescription = artistName,
                    contentScale = ContentScale.Crop,
                    alignment = Alignment.TopCenter,
                    modifier = Modifier.fillMaxSize(),
                )
            } else {
                Box(
                    modifier = Modifier
                        .fillMaxSize()
                        .background(Brush.linearGradient(listOf(tone.canvasTop, tone.canvasBottom))),
                    contentAlignment = Alignment.Center,
                ) {
                    CodaSfIcon(
                        glyph = CodaSfGlyph.Person,
                        tint = tone.contrast.inkPrimary.copy(alpha = 0.16f),
                        size = 104.dp,
                        modifier = Modifier.offset(y = (-24).dp),
                    )
                }
            }
        }

        // 2. 悬浮液态玻璃交互层（对齐图 3 / 6 / 7 / 8）
        CompositionLocalProvider(LocalLiquidGlassBackdrop provides heroBackdropHost) {
            // 左上角液态玻璃返回正圆钮
            LiquidGlassOrbButton(
                size = 38.dp,
                isLight = topLight,
                onClick = onBack,
                modifier = Modifier
                    .align(Alignment.TopStart)
                    .statusBarsPadding()
                    .padding(start = 18.dp, top = 12.dp),
            ) {
                CodaSfIcon(
                    glyph = CodaSfGlyph.ChevronLeft,
                    tint = if (topLight) Color(0xE8141518) else Color(0xF6FFFFFF),
                    size = 15.dp,
                    contentDescription = "返回",
                )
            }

            // 右上角 iOS 27 磨砂胶囊（切换艺术字体 / 关注状态快捷切换）
            Row(
                modifier = Modifier
                    .align(Alignment.TopEnd)
                    .statusBarsPadding()
                    .padding(end = 18.dp, top = 12.dp)
                    .height(38.dp)
                    .iosLiquidGlass(
                        cornerRadius = 99.dp,
                        tintAlpha = if (topLight) 0.64f else 0.50f,
                        elevation = 10.dp,
                        isLight = topLight,
                    )
                    .padding(horizontal = 6.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(2.dp),
            ) {
                val topInk = if (topLight) Color(0xE8141518) else Color(0xF6FFFFFF)
                Box(
                    modifier = Modifier
                        .size(32.dp)
                        .clip(CircleShape)
                        .semantics { contentDescription = "切换艺术字体" }
                        .clickable(onClick = onToggleArtisticTitle),
                    contentAlignment = Alignment.Center,
                ) {
                    CodaSfIcon(
                        glyph = CodaSfGlyph.Sparkles,
                        tint = if (artisticTitleEnabled) tone.artisticColor else topInk.copy(alpha = 0.85f),
                        size = 16.dp,
                    )
                }
                Box(
                    modifier = Modifier
                        .size(32.dp)
                        .clip(CircleShape)
                        .semantics { contentDescription = "歌手简介切换" }
                        .clickable(onClick = onToggleInfo),
                    contentAlignment = Alignment.Center,
                ) {
                    CodaSfIcon(
                        glyph = CodaSfGlyph.More,
                        tint = topInk,
                        size = 16.dp,
                    )
                }
            }

            // 居中底部焦点：艺术字体艺名 + 三正圆钮（i · 主圆播放 · 星标）
            Column(
                modifier = Modifier
                    .align(Alignment.BottomCenter)
                    .fillMaxWidth()
                    .padding(horizontal = 20.dp)
                    .padding(bottom = 18.dp),
                horizontalAlignment = Alignment.CenterHorizontally,
                verticalArrangement = Arrangement.spacedBy(14.dp),
            ) {
                ArtistHeroTitleText(
                    artistName = artistName,
                    tone = tone,
                    artisticEnabled = artisticTitleEnabled,
                )

                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(20.dp),
                ) {
                    val sideInk = tone.contrast.inkPrimary
                    // 左：歌手简介正圆钮（参考图 3 / 4 / 5 点击查看歌手个人信息）
                    if (infoExpanded) {
                        Box(
                            modifier = Modifier
                                .size(38.dp)
                                .shadow(10.dp, CircleShape, clip = false, spotColor = Color.Black.copy(alpha = 0.36f))
                                .clip(CircleShape)
                                .background(tone.primaryButtonBg)
                                .clickable(onClick = onToggleInfo),
                            contentAlignment = Alignment.Center,
                        ) {
                            CodaSfIcon(
                                glyph = CodaSfGlyph.Info,
                                tint = tone.primaryButtonFg,
                                size = 16.dp,
                                contentDescription = "歌手简介",
                            )
                        }
                    } else {
                        LiquidGlassOrbButton(
                            size = 38.dp,
                            isLight = canvasLight,
                            onClick = onToggleInfo,
                        ) {
                            CodaSfIcon(
                                glyph = CodaSfGlyph.Info,
                                tint = sideInk,
                                size = 16.dp,
                                contentDescription = "歌手简介",
                            )
                        }
                    }

                    // 中：56dp 数学正圆自适应反色播放大钮
                    val playInteraction = remember { MutableInteractionSource() }
                    val playPressed by playInteraction.collectIsPressedAsState()
                    val playScale by animateFloatAsState(
                        targetValue = if (playPressed) 0.92f else 1f,
                        animationSpec = spring(
                            dampingRatio = Spring.DampingRatioMediumBouncy,
                            stiffness = Spring.StiffnessMedium,
                        ),
                        label = "heroPlayScale",
                    )
                    Box(
                        modifier = Modifier
                            .size(56.dp)
                            .graphicsLayer(scaleX = playScale, scaleY = playScale)
                            .shadow(16.dp, CircleShape, clip = false, spotColor = Color.Black.copy(alpha = 0.42f))
                            .clip(CircleShape)
                            .background(tone.primaryButtonBg.copy(alpha = if (canPlay) 0.98f else 0.56f))
                            .clickable(
                                interactionSource = playInteraction,
                                indication = null,
                                enabled = canPlay,
                                onClick = onPlayAll,
                            ),
                        contentAlignment = Alignment.Center,
                    ) {
                        CodaSfIcon(
                            glyph = CodaSfGlyph.Play,
                            tint = tone.primaryButtonFg,
                            size = 23.dp,
                            contentDescription = "播放热门单曲",
                        )
                    }

                    // 右：关注星标正圆钮
                    LiquidGlassOrbButton(
                        size = 38.dp,
                        isLight = canvasLight,
                        onClick = onToggleFollow,
                    ) {
                        CodaSfIcon(
                            glyph = if (followed) CodaSfGlyph.StarFill else CodaSfGlyph.StarOutline,
                            tint = if (followed) Color(0xFFFFD60A) else sideInk,
                            size = 16.dp,
                            contentDescription = if (followed) "取消关注" else "关注歌手",
                        )
                    }
                }
            }
        }
    }
}

/** 点击「i」后在歌手主色调画布上直接铺展的自适应反色歌手简介面板（参考图 4 / 5）。 */
@Composable
internal fun ArtistBioCollapsibleCard(
    visible: Boolean,
    detail: ArtistDetailModel?,
    tone: ArtistTonePalette,
    modifier: Modifier = Modifier,
) {
    AnimatedVisibility(
        visible = visible && detail != null,
        enter = expandVertically() + fadeIn(),
        exit = shrinkVertically() + fadeOut(),
        modifier = modifier,
    ) {
        val d = detail ?: return@AnimatedVisibility
        val stats = buildString {
            if (d.musicSize > 0) append("${d.musicSize} 首歌曲")
            if (d.albumSize > 0) {
                if (isNotEmpty()) append(" · ")
                append("${d.albumSize} 张专辑")
            }
        }
        val shape = IosSquircleShape(20.dp)
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .padding(top = 6.dp)
                .clip(shape)
                .background(tone.cardFill)
                .border(0.75.dp, tone.cardBorder, shape)
                .padding(horizontal = 18.dp, vertical = 16.dp),
            verticalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Text("简介", color = tone.contrast.inkPrimary, fontSize = 15.sp, fontWeight = FontWeight.Bold)
                if (stats.isNotBlank()) {
                    Text(
                        text = stats,
                        color = tone.contrast.inkSecondary,
                        fontSize = 11.5.sp,
                        fontWeight = FontWeight.Medium,
                        modifier = Modifier
                            .clip(IosSquircleShape(99.dp))
                            .background(tone.contrast.surface)
                            .padding(horizontal = 9.dp, vertical = 3.dp),
                    )
                }
            }
            Text(
                text = d.briefDesc.ifBlank { "暂未收录该歌手的详细介绍。" },
                color = tone.contrast.inkSecondary,
                fontSize = 13.sp,
                lineHeight = 20.sp,
            )
        }
    }
}

/** iOS 27 风格「最新发行」精选专辑磨砂横卡（参考图 3 / 6 / 7 / 8：左方封面 · 中发行日期/专辑名/曲数 · 右侧加号按钮）。 */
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
    val cardShape = IosSquircleShape(20.dp)
    val primaryInk = tone?.contrast?.inkPrimary ?: spec.foregroundInk
    val secondaryInk = tone?.contrast?.inkSecondary ?: spec.secondaryInk
    val mutedInk = tone?.contrast?.inkMuted ?: spec.mutedInk

    Column(modifier = modifier, verticalArrangement = Arrangement.spacedBy(10.dp)) {
        if (showLabel) {
            Text("最新发行", color = primaryInk, fontSize = 18.sp, fontWeight = FontWeight.Bold)
        }
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .iosTactileClickable(pressedScale = 0.97f) { onOpenAlbum(album) }
                .then(
                    if (tone != null) {
                        Modifier
                            .clip(cardShape)
                            .background(tone.cardFill)
                            .border(0.75.dp, tone.cardBorder, cardShape)
                    } else {
                        Modifier.iosLiquidGlass(
                            cornerRadius = 18.dp,
                            tintAlpha = if (isLight) 0.84f else 0.48f,
                            elevation = if (isLight) 8.dp else 6.dp,
                            isLight = isLight,
                        )
                    },
                )
                .padding(12.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(14.dp),
        ) {
            Box(
                modifier = Modifier
                    .size(84.dp)
                    .clip(coverShape)
                    .background(tone?.contrast?.surface ?: spec.inputBg),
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
                    CodaSfIcon(glyph = CodaSfGlyph.MusicNote, tint = mutedInk, size = 28.dp)
                }
            }
            Column(modifier = Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(3.dp)) {
                if (album.publishDate.isNotBlank()) {
                    Text(album.publishDate, color = mutedInk, fontSize = 11.5.sp, maxLines = 1)
                }
                Text(
                    text = album.name,
                    color = primaryInk,
                    fontSize = 15.sp,
                    fontWeight = FontWeight.Bold,
                    maxLines = 2,
                    overflow = TextOverflow.Ellipsis,
                )
                if (album.trackCount > 0) {
                    Text("${album.trackCount} 首歌曲", color = secondaryInk, fontSize = 12.sp)
                }
            }
            Box(
                modifier = Modifier
                    .size(32.dp)
                    .clip(CircleShape)
                    .background(tone?.contrast?.surface ?: spec.activePillBg),
                contentAlignment = Alignment.Center,
            ) {
                CodaSfIcon(glyph = CodaSfGlyph.Plus, tint = primaryInk, size = 14.dp)
            }
        }
    }
}
