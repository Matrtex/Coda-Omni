// Android 歌手详情页 Apple Music 通顶通边电影级肖像大屏 Hero、统一真折射液态玻璃三正圆钮（i/播放/星标）、可展开简介卡与最新发行卡片。

package dev.codaomni.android.ui.screens

import dev.codaomni.android.ui.components.LocalMotion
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
import androidx.compose.runtime.setValue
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
import androidx.compose.ui.graphics.Shadow
import androidx.compose.ui.graphics.asComposeRenderEffect
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.layer.drawLayer
import androidx.compose.ui.graphics.rememberGraphicsLayer
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.positionInRoot
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.codaomni.android.ui.components.CodaSfGlyph
import dev.codaomni.android.ui.components.CodaSfIcon
import dev.codaomni.android.ui.components.IosSquircleShape
import dev.codaomni.android.ui.components.LiquidGlassBackdropHost
import dev.codaomni.android.ui.components.LiquidGlassOrbButton
import dev.codaomni.android.ui.components.LiquidGlassSpec
import dev.codaomni.android.ui.components.LocalLiquidGlassBackdrop
import dev.codaomni.android.ui.components.iosLiquidGlass
import dev.codaomni.android.ui.components.iosTactileClickable
import dev.codaomni.android.ui.components.rememberCachedArtwork
import dev.codaomni.shared.AlbumItemModel
import dev.codaomni.shared.ArtistDetailModel

internal val ArtistPortraitHeight = 420.dp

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

/** Apple Music / Windows 同款通顶通边电影级歌手肖像大屏：无卡片裁边、底缘丝滑消融进页面画布、三正圆钮统一走物理液态玻璃真折射。 */
@Composable
internal fun ArtistDetailHeroCard(
    artistName: String,
    avatarBmp: ImageBitmap?,
    canPlay: Boolean,
    infoExpanded: Boolean,
    followed: Boolean,
    isLight: Boolean,
    onBack: () -> Unit,
    onToggleInfo: () -> Unit,
    onPlayAll: () -> Unit,
    onToggleFollow: () -> Unit,
) {
    val spec = LiquidGlassSpec.of(isLight)
    val allowBlur = LocalMotion.current
    val heroBgLayer = rememberGraphicsLayer()
    val heroBackdropHost = remember(heroBgLayer) { LiquidGlassBackdropHost(heroBgLayer) }

    LaunchedEffect(avatarBmp, artistName, isLight) {
        heroBackdropHost.notifyChanged()
    }

    // 1:1 对齐 Windows CodaTheme / CodaThemeLight 的 ArtistHeroBottomFadeBrush 无缝融底遮罩（末段 0.96~1.00 全实杜绝 1px 纹理缝）
    val dissolveBrush = remember(isLight) {
        if (isLight) {
            Brush.verticalGradient(
                0.00f to Color(0x28000000),
                0.22f to Color.Transparent,
                0.56f to Color.Transparent,
                0.72f to Color(0x4E080A10),
                0.88f to Color(0xDCFAFAFB),
                0.96f to Color(0xFFFAFAFB),
                1.00f to Color(0xFFFAFAFB),
            )
        } else {
            Brush.verticalGradient(
                0.00f to Color(0x280B0B0D),
                0.22f to Color.Transparent,
                0.56f to Color.Transparent,
                0.72f to Color(0x640B0B0D),
                0.88f to Color(0xDC0B0B0D),
                0.96f to Color(0xFF0B0B0D),
                1.00f to Color(0xFF0B0B0D),
            )
        }
    }

    Box(
        modifier = Modifier
            .fillMaxWidth()
            .height(ArtistPortraitHeight)
            .background(spec.pageCanvas)
            .clipToBounds(),
    ) {
        // 1. 全幅通顶通边人像底景录制层：供卡片内所有悬浮液态玻璃正圆钮实时取景折射（零自递归、零硬白圈）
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
                    // 兜底覆盖最底 2px 亚像素抗锯齿边界，杜绝任意 DPI 屏幕上出现 1px 接缝线
                    drawRect(
                        color = spec.pageCanvas,
                        topLeft = Offset(0f, size.height - 2f),
                        size = Size(size.width, 4f),
                    )
                },
        ) {
            if (avatarBmp != null) {
                // 氛围柔焦延展底层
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
                // 清晰人像主体（顶对齐居中裁切，完整保留人脸与发际线）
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
                        .background(
                            Brush.linearGradient(
                                listOf(Color(0xFF1E2230), Color(0xFF12151E), Color(0xFF0A0B0F)),
                            ),
                        ),
                    contentAlignment = Alignment.Center,
                ) {
                    CodaSfIcon(
                        glyph = CodaSfGlyph.Person,
                        tint = Color.White.copy(alpha = 0.14f),
                        size = 104.dp,
                        modifier = Modifier.offset(y = (-24).dp),
                    )
                }
            }
        }

        // 2. 悬浮交互层：全量注入局部人像光学取景宿主，与全应用液态玻璃物理折射 100% 统一
        CompositionLocalProvider(LocalLiquidGlassBackdrop provides heroBackdropHost) {
            // 左上角统一物理液态玻璃返回正圆钮（紧贴状态栏安全区下方）
            LiquidGlassOrbButton(
                size = 38.dp,
                isLight = false,
                onClick = onBack,
                modifier = Modifier
                    .align(Alignment.TopStart)
                    .statusBarsPadding()
                    .padding(start = 18.dp, top = 12.dp),
            ) {
                CodaSfIcon(
                    glyph = CodaSfGlyph.ChevronLeft,
                    tint = Color.White.copy(alpha = 0.94f),
                    size = 15.dp,
                    contentDescription = "返回",
                )
            }

            // 居中底部视觉焦点：超大艺名 + 严格三正圆钮（左液态玻璃 i · 中 54dp 纯白正圆播放 · 右液态玻璃星标）
            Column(
                modifier = Modifier
                    .align(Alignment.BottomCenter)
                    .fillMaxWidth()
                    .padding(horizontal = 24.dp)
                    .padding(bottom = 22.dp),
                horizontalAlignment = Alignment.CenterHorizontally,
                verticalArrangement = Arrangement.spacedBy(14.dp),
            ) {
                Text(
                    text = artistName,
                    style = TextStyle(
                        color = Color(0xFAFFFFFF),
                        fontSize = 34.sp,
                        fontWeight = FontWeight.Bold,
                        textAlign = TextAlign.Center,
                        shadow = Shadow(
                            color = Color.Black.copy(alpha = 0.54f),
                            offset = Offset(0f, 3f),
                            blurRadius = 18f,
                        ),
                    ),
                    maxLines = 2,
                    overflow = TextOverflow.Ellipsis,
                )

                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(18.dp),
                ) {
                    // 左：歌手简介切换正圆钮（收起走统一真折射液态玻璃球，展开翻转为纯白激活态）
                    if (infoExpanded) {
                        Box(
                            modifier = Modifier
                                .size(38.dp)
                                .shadow(10.dp, CircleShape, clip = false, spotColor = Color.Black.copy(alpha = 0.42f))
                                .clip(CircleShape)
                                .background(Color.White.copy(alpha = 0.94f))
                                .clickable(onClick = onToggleInfo),
                            contentAlignment = Alignment.Center,
                        ) {
                            CodaSfIcon(
                                glyph = CodaSfGlyph.Info,
                                tint = Color(0xFF101218),
                                size = 16.dp,
                                contentDescription = "歌手简介",
                            )
                        }
                    } else {
                        LiquidGlassOrbButton(
                            size = 38.dp,
                            isLight = false,
                            onClick = onToggleInfo,
                        ) {
                            CodaSfIcon(
                                glyph = CodaSfGlyph.Info,
                                tint = Color(0xF6FFFFFF),
                                size = 16.dp,
                                contentDescription = "歌手简介",
                            )
                        }
                    }

                    // 中：100% 数学正圆纯白播放大钮（54dp CircleShape + 弹簧按压反馈）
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
                            .size(54.dp)
                            .graphicsLayer(scaleX = playScale, scaleY = playScale)
                            .shadow(16.dp, CircleShape, clip = false, spotColor = Color.Black.copy(alpha = if (isLight) 0.34f else 0.55f))
                            .clip(CircleShape)
                            .background(Color(0xFAFFFFFF).copy(alpha = if (canPlay) 0.98f else 0.56f))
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
                            tint = Color(0xFF101218),
                            size = 22.dp,
                            contentDescription = "播放热门单曲",
                        )
                    }

                    // 右：统一物理液态玻璃星标正圆钮（零生硬边框，关注后内嵌流光金星）
                    LiquidGlassOrbButton(
                        size = 38.dp,
                        isLight = false,
                        onClick = onToggleFollow,
                    ) {
                        CodaSfIcon(
                            glyph = if (followed) CodaSfGlyph.StarFill else CodaSfGlyph.StarOutline,
                            tint = if (followed) Color(0xFFFFD60A) else Color(0xF6FFFFFF),
                            size = 16.dp,
                            contentDescription = if (followed) "取消关注" else "关注歌手",
                        )
                    }
                }
            }
        }
    }
}

/** 点击「i」正圆钮平滑展开的歌手简介与曲库统计液态玻璃卡。 */
@Composable
internal fun ArtistBioCollapsibleCard(
    visible: Boolean,
    detail: ArtistDetailModel?,
    isLight: Boolean,
    spec: LiquidGlassSpec,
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
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .padding(top = 12.dp)
                .iosLiquidGlass(
                    cornerRadius = 18.dp,
                    tintAlpha = if (isLight) 0.84f else 0.42f,
                    elevation = if (isLight) 8.dp else 6.dp,
                    isLight = isLight,
                )
                .padding(horizontal = 16.dp, vertical = 14.dp),
            verticalArrangement = Arrangement.spacedBy(6.dp),
        ) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Text("关于歌手", color = spec.foregroundInk, fontSize = 14.sp, fontWeight = FontWeight.SemiBold)
                if (stats.isNotBlank()) {
                    Text(stats, color = spec.mutedInk, fontSize = 11.5.sp)
                }
            }
            Text(
                text = d.briefDesc.ifBlank { "暂未收录该歌手的详细介绍。" },
                color = spec.secondaryInk,
                fontSize = 12.5.sp,
                lineHeight = 19.sp,
            )
        }
    }
}

/** Apple Music 风格「最新发行」精选专辑横卡（iOS 弹性按压，零矩形灰框）。 */
@Composable
internal fun ArtistLatestReleaseCard(
    album: AlbumItemModel,
    isLight: Boolean,
    spec: LiquidGlassSpec,
    onOpenAlbum: (AlbumItemModel) -> Unit,
    modifier: Modifier = Modifier,
    showLabel: Boolean = true,
) {
    val thumb = rememberCachedArtwork(album.coverUrl, album.albumKey, 156)
    val coverShape = IosSquircleShape(14.dp)
    Column(modifier = modifier, verticalArrangement = Arrangement.spacedBy(10.dp)) {
        if (showLabel) Text("最新发行", color = spec.foregroundInk, fontSize = 18.sp, fontWeight = FontWeight.Bold)
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .iosTactileClickable(pressedScale = 0.97f) { onOpenAlbum(album) }
                .iosLiquidGlass(
                    cornerRadius = 18.dp,
                    tintAlpha = if (isLight) 0.84f else 0.40f,
                    elevation = if (isLight) 8.dp else 6.dp,
                    isLight = isLight,
                )
                .padding(12.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(14.dp),
        ) {
            Box(
                modifier = Modifier
                    .size(88.dp)
                    .clip(coverShape)
                    .background(spec.inputBg)
                    .then(if (!spec.isLight) Modifier.border(0.75.dp, spec.surfaceBorder, coverShape) else Modifier),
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
                    CodaSfIcon(glyph = CodaSfGlyph.MusicNote, tint = spec.mutedInk, size = 28.dp)
                }
            }
            Column(modifier = Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                if (album.publishDate.isNotBlank()) {
                    Text(album.publishDate, color = spec.mutedInk, fontSize = 11.5.sp, maxLines = 1)
                }
                Text(
                    text = album.name,
                    color = spec.foregroundInk,
                    fontSize = 15.sp,
                    fontWeight = FontWeight.SemiBold,
                    maxLines = 2,
                    overflow = TextOverflow.Ellipsis,
                )
                if (album.trackCount > 0) {
                    Text("${album.trackCount} 首歌曲", color = spec.secondaryInk, fontSize = 12.sp)
                }
            }
            CodaSfIcon(glyph = CodaSfGlyph.ChevronRight, tint = spec.mutedInk, size = 14.dp)
        }
    }
}
