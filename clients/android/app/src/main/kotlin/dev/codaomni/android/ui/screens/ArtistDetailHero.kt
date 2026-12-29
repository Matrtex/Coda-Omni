// 详情页统一电影级 Hero、顶部液态玻璃胶囊与三正圆主操区（歌手/专辑/歌单共用）。

package dev.codaomni.android.ui.screens

import android.content.Context
import android.graphics.RenderEffect
import android.graphics.Shader
import android.os.Build
import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.spring
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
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
import dev.codaomni.android.ui.components.LocalLiquidGlassBackdrop
import dev.codaomni.android.ui.components.LocalMotion
import dev.codaomni.android.ui.components.iosLiquidGlass

internal val ArtistPortraitHeight = 452.dp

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

/** 歌手、专辑和歌单的通顶封面、艺术字及播放控制共享同一主题色板。 */
@Composable
internal fun CinematicDetailHero(
    title: String,
    coverBmp: ImageBitmap?,
    placeholderGlyph: CodaSfGlyph,
    tone: ArtistTonePalette,
    artisticTitleEnabled: Boolean,
    canPlay: Boolean,
    infoExpanded: Boolean,
    rightOrbGlyph: CodaSfGlyph,
    rightOrbDescription: String,
    rightOrbTintOverride: Color? = null,
    rightOrbEnabled: Boolean = true,
    infoDescription: String = "查看详情",
    playDescription: String = "播放全部",
    subtitleText: String = "",
    subtitleClickable: (() -> Unit)? = null,
    metaLine: String = "",
    onBack: () -> Unit,
    onToggleArtisticTitle: () -> Unit = {},
    onToggleInfo: () -> Unit,
    onPlayAll: () -> Unit,
    onRightOrbClick: () -> Unit,
) {
    val canvasLight = tone.contrast.isBrightBackdrop
    val controls: @Composable () -> Unit = {
        HeroActionOrbsRow(
            tone = tone,
            canvasLight = canvasLight,
            canPlay = canPlay,
            infoExpanded = infoExpanded,
            infoDescription = infoDescription,
            playDescription = playDescription,
            rightOrbGlyph = rightOrbGlyph,
            rightOrbDescription = rightOrbDescription,
            rightOrbTintOverride = rightOrbTintOverride,
            rightOrbEnabled = rightOrbEnabled,
            onToggleInfo = onToggleInfo,
            onPlayAll = onPlayAll,
            onRightOrbClick = onRightOrbClick,
        )
    }
    if (dev.codaomni.android.LocalPane.current.landscape) {
        LandscapeDetailHero(
            title, coverBmp, placeholderGlyph, tone, artisticTitleEnabled, subtitleText, subtitleClickable,
            onBack, onToggleArtisticTitle, controls,
        )
        return
    }
    val allowBlur = LocalMotion.current
    val heroBgLayer = rememberGraphicsLayer()
    val heroBackdropHost = remember(heroBgLayer) { LiquidGlassBackdropHost(heroBgLayer) }
    val topLight = tone.portraitTopLuminance >= AdaptiveContrast.BRIGHT_BACKDROP_THRESHOLD

    LaunchedEffect(coverBmp, title, tone) {
        heroBackdropHost.notifyChanged()
    }

    val dissolveBrush = remember(tone) {
        Brush.verticalGradient(
            0.00f to Color.Black.copy(alpha = if (topLight) 0.10f else 0.24f),
            0.18f to Color.Transparent,
            0.44f to Color.Transparent,
            0.64f to tone.canvasTop.copy(alpha = 0.62f),
            0.82f to tone.canvasTop.copy(alpha = 0.94f),
            0.95f to tone.canvasTop,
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
        // 1. 全幅封面底景录制层（供悬浮液态玻璃按钮实时取景折射）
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
            if (coverBmp != null) {
                Image(
                    bitmap = coverBmp,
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
                    bitmap = coverBmp,
                    contentDescription = title,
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
                        glyph = placeholderGlyph,
                        tint = tone.contrast.inkPrimary.copy(alpha = 0.16f),
                        size = 104.dp,
                        modifier = Modifier.offset(y = (-24).dp),
                    )
                }
            }
        }

        // 2. 全局统一播放胶囊同款液态玻璃悬浮交互层
        CompositionLocalProvider(LocalLiquidGlassBackdrop provides heroBackdropHost) {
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
                if (tone.wordmarkPlan != null) {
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
                            tint = if (artisticTitleEnabled) {
                                if (tone.accentLinked) tone.accentColor else topInk
                            } else {
                                topInk.copy(alpha = 0.52f)
                            },
                            size = 16.dp,
                        )
                    }
                }
                Box(
                    modifier = Modifier
                        .size(32.dp)
                        .clip(CircleShape)
                        .semantics { contentDescription = infoDescription }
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

            Column(
                modifier = Modifier
                    .align(Alignment.BottomCenter)
                    .fillMaxWidth()
                    .padding(start = 20.dp, end = 20.dp, bottom = 18.dp),
                horizontalAlignment = Alignment.CenterHorizontally,
                verticalArrangement = Arrangement.spacedBy(7.dp),
            ) {
                ArtistHeroTitleText(
                    artistName = title,
                    tone = tone,
                    artisticEnabled = artisticTitleEnabled,
                )

                if (subtitleText.isNotBlank() || metaLine.isNotBlank()) {
                    Column(
                        horizontalAlignment = Alignment.CenterHorizontally,
                        verticalArrangement = Arrangement.spacedBy(2.dp),
                    ) {
                        if (subtitleText.isNotBlank()) {
                            val subInk = if (tone.accentLinked) tone.accentColor else tone.contrast.inkPrimary
                            Row(
                                verticalAlignment = Alignment.CenterVertically,
                                horizontalArrangement = Arrangement.spacedBy(3.dp),
                                modifier = Modifier
                                    .clip(IosSquircleShape(99.dp))
                                    .then(
                                        if (subtitleClickable != null) Modifier.clickable(onClick = subtitleClickable)
                                        else Modifier,
                                    )
                                    .padding(horizontal = 8.dp, vertical = 2.dp),
                            ) {
                                Text(
                                    text = subtitleText,
                                    color = subInk,
                                    fontSize = 13.5.sp,
                                    fontWeight = FontWeight.SemiBold,
                                    maxLines = 1,
                                    overflow = TextOverflow.Ellipsis,
                                )
                                if (subtitleClickable != null) {
                                    CodaSfIcon(glyph = CodaSfGlyph.ChevronRight, tint = subInk, size = 11.dp)
                                }
                            }
                        }
                        if (metaLine.isNotBlank()) {
                            Text(
                                text = metaLine,
                                color = tone.contrast.inkSecondary,
                                fontSize = 11.5.sp,
                                fontWeight = FontWeight.Medium,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                            )
                        }
                    }
                }

                controls()
            }
        }
    }
}

@Composable
private fun HeroActionOrbsRow(
    tone: ArtistTonePalette,
    canvasLight: Boolean,
    canPlay: Boolean,
    infoExpanded: Boolean,
    infoDescription: String,
    playDescription: String,
    rightOrbGlyph: CodaSfGlyph,
    rightOrbDescription: String,
    rightOrbTintOverride: Color?,
    rightOrbEnabled: Boolean,
    onToggleInfo: () -> Unit,
    onPlayAll: () -> Unit,
    onRightOrbClick: () -> Unit,
) {
    val sideTint = tone.sideOrbIconTint
    Row(
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(20.dp),
    ) {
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
                CodaSfIcon(glyph = CodaSfGlyph.Info, tint = tone.primaryButtonFg, size = 16.dp, contentDescription = infoDescription)
            }
        } else {
            LiquidGlassOrbButton(size = 38.dp, isLight = canvasLight, onClick = onToggleInfo) {
                CodaSfIcon(glyph = CodaSfGlyph.Info, tint = sideTint, size = 16.dp, contentDescription = infoDescription)
            }
        }

        val playInteraction = remember { MutableInteractionSource() }
        val playPressed by playInteraction.collectIsPressedAsState()
        val playScale by animateFloatAsState(
            targetValue = if (playPressed) 0.92f else 1f,
            animationSpec = spring(dampingRatio = Spring.DampingRatioMediumBouncy, stiffness = Spring.StiffnessMedium),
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
            CodaSfIcon(glyph = CodaSfGlyph.Play, tint = tone.primaryButtonFg, size = 23.dp, contentDescription = playDescription)
        }

        LiquidGlassOrbButton(size = 38.dp, isLight = canvasLight, onClick = { if (rightOrbEnabled) onRightOrbClick() }) {
            val effectiveTint = (rightOrbTintOverride ?: sideTint).copy(alpha = if (rightOrbEnabled) 1f else 0.44f)
            CodaSfIcon(glyph = rightOrbGlyph, tint = effectiveTint, size = 16.dp, contentDescription = rightOrbDescription)
        }
    }
}

/** 歌手详情页电影级 Hero 包装入口（兼容既有签名并委托至统一 CinematicDetailHero）。 */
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
    CinematicDetailHero(
        title = artistName,
        coverBmp = avatarBmp,
        placeholderGlyph = CodaSfGlyph.Person,
        tone = tone,
        artisticTitleEnabled = artisticTitleEnabled,
        canPlay = canPlay,
        infoExpanded = infoExpanded,
        rightOrbGlyph = if (followed) CodaSfGlyph.StarFill else CodaSfGlyph.StarOutline,
        rightOrbDescription = if (followed) "取消关注" else "关注歌手",
        rightOrbTintOverride = if (followed) Color(0xFFFFD60A) else null,
        infoDescription = "歌手简介",
        playDescription = "播放热门单曲",
        onBack = onBack,
        onToggleArtisticTitle = onToggleArtisticTitle,
        onToggleInfo = onToggleInfo,
        onPlayAll = onPlayAll,
        onRightOrbClick = onToggleFollow,
    )
}
