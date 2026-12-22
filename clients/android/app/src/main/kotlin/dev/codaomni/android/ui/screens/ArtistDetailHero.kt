// Android 歌手详情页 Apple Music 电影级肖像 Hero、三正圆操作钮（i/播放/星标）、可展开简介卡与最新发行卡片。

package dev.codaomni.android.ui.screens

import android.content.Context
import android.graphics.RenderEffect
import android.graphics.Shader
import android.os.Build
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.expandVertically
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.shrinkVertically
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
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
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.Shadow
import androidx.compose.ui.graphics.asComposeRenderEffect
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.codaomni.android.ui.components.ArtworkCache
import dev.codaomni.android.ui.components.CodaSfGlyph
import dev.codaomni.android.ui.components.CodaSfIcon
import dev.codaomni.android.ui.components.IosSquircleShape
import dev.codaomni.android.ui.components.LiquidGlassSpec
import dev.codaomni.android.ui.components.iosLiquidGlass
import dev.codaomni.shared.AlbumItemModel
import dev.codaomni.shared.ArtistDetailModel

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

/** Apple Music 电影级歌手肖像 Hero：氛围虚化底 + 清晰人脸主体 + 居中大艺名 + 严格三正圆操作钮（i · 纯白正圆播放 · 星标）。 */
@Composable
internal fun ArtistDetailHeroCard(
    artistName: String,
    avatarBmp: ImageBitmap?,
    canPlay: Boolean,
    infoExpanded: Boolean,
    followed: Boolean,
    onBack: () -> Unit,
    onToggleInfo: () -> Unit,
    onPlayAll: () -> Unit,
    onToggleFollow: () -> Unit,
) {
    val heroShape = IosSquircleShape(26.dp)
    Box(
        modifier = Modifier
            .fillMaxWidth()
            .height(332.dp)
            .clip(heroShape)
            .background(
                Brush.linearGradient(
                    listOf(Color(0xFF1E2230), Color(0xFF12151E), Color(0xFF0A0B0F)),
                ),
            ),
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
                        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
                            renderEffect = RenderEffect.createBlurEffect(36f, 36f, Shader.TileMode.CLAMP)
                                .asComposeRenderEffect()
                        }
                    },
            )
            // 清晰人像主体（顶对齐居中裁切，防止头部被裁）
            Image(
                bitmap = avatarBmp,
                contentDescription = artistName,
                contentScale = ContentScale.Crop,
                alignment = Alignment.TopCenter,
                modifier = Modifier.fillMaxSize(),
            )
        } else {
            Box(modifier = Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                CodaSfIcon(
                    glyph = CodaSfGlyph.Person,
                    tint = Color.White.copy(alpha = 0.14f),
                    size = 96.dp,
                    modifier = Modifier.offset(y = (-24).dp),
                )
            }
        }

        // 电影级底部融底遮罩（上方完整透出脸部，下方保证大艺名与三圆钮清晰可读）
        Box(
            modifier = Modifier
                .fillMaxSize()
                .background(
                    Brush.verticalGradient(
                        0.00f to Color.Black.copy(alpha = 0.18f),
                        0.38f to Color.Transparent,
                        0.68f to Color(0x9A0B0D14),
                        1.00f to Color(0xEB090A0F),
                    ),
                ),
        )

        // 左上角悬浮液态玻璃返回正圆钮
        Box(
            modifier = Modifier
                .align(Alignment.TopStart)
                .padding(14.dp)
                .size(36.dp)
                .clip(CircleShape)
                .background(Color.Black.copy(alpha = 0.36f))
                .border(0.85.dp, Color.White.copy(alpha = 0.24f), CircleShape)
                .clickable(onClick = onBack),
            contentAlignment = Alignment.Center,
        ) {
            CodaSfIcon(
                glyph = CodaSfGlyph.ChevronLeft,
                tint = Color.White.copy(alpha = 0.94f),
                size = 15.dp,
                contentDescription = "返回",
            )
        }

        // 居中底部视觉焦点：超大艺名 + 严格三正圆钮（左 i · 中 54dp 纯白正圆播放 · 右星标）
        Column(
            modifier = Modifier
                .align(Alignment.BottomCenter)
                .fillMaxWidth()
                .padding(horizontal = 20.dp, vertical = 20.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
            verticalArrangement = Arrangement.spacedBy(14.dp),
        ) {
            Text(
                text = artistName,
                style = TextStyle(
                    color = Color(0xFAFFFFFF),
                    fontSize = 30.sp,
                    fontWeight = FontWeight.Bold,
                    textAlign = TextAlign.Center,
                    shadow = Shadow(
                        color = Color.Black.copy(alpha = 0.52f),
                        offset = Offset(0f, 3f),
                        blurRadius = 16f,
                    ),
                ),
                maxLines = 2,
                overflow = TextOverflow.Ellipsis,
            )

            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(18.dp),
            ) {
                // 左：歌手简介切换正圆钮（38dp CircleShape）
                Box(
                    modifier = Modifier
                        .size(38.dp)
                        .clip(CircleShape)
                        .background(
                            if (infoExpanded) Color.White.copy(alpha = 0.90f) else Color.White.copy(alpha = 0.22f),
                        )
                        .border(0.85.dp, Color.White.copy(alpha = 0.30f), CircleShape)
                        .clickable(onClick = onToggleInfo),
                    contentAlignment = Alignment.Center,
                ) {
                    CodaSfIcon(
                        glyph = CodaSfGlyph.Info,
                        tint = if (infoExpanded) Color(0xFF101218) else Color(0xF6FFFFFF),
                        size = 16.dp,
                        contentDescription = "歌手简介",
                    )
                }

                // 中：100% 数学正圆纯白播放大钮（54dp CircleShape）
                Box(
                    modifier = Modifier
                        .size(54.dp)
                        .shadow(14.dp, CircleShape, clip = false, spotColor = Color.Black.copy(alpha = 0.55f))
                        .clip(CircleShape)
                        .background(Color(0xFAFFFFFF).copy(alpha = if (canPlay) 0.98f else 0.56f))
                        .clickable(enabled = canPlay, onClick = onPlayAll),
                    contentAlignment = Alignment.Center,
                ) {
                    CodaSfIcon(
                        glyph = CodaSfGlyph.Play,
                        tint = Color(0xFF101218),
                        size = 22.dp,
                        contentDescription = "播放热门单曲",
                        modifier = Modifier.offset(x = 1.8.dp),
                    )
                }

                // 右：星标关注 / 取消关注正圆钮（38dp CircleShape）
                Box(
                    modifier = Modifier
                        .size(38.dp)
                        .clip(CircleShape)
                        .background(
                            if (followed) Color(0x52FFD60A) else Color.White.copy(alpha = 0.22f),
                        )
                        .border(
                            0.85.dp,
                            if (followed) Color(0xAAFFD60A) else Color.White.copy(alpha = 0.30f),
                            CircleShape,
                        )
                        .clickable(onClick = onToggleFollow),
                    contentAlignment = Alignment.Center,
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

/** 点击「i」正圆钮平滑展开的歌手简介与曲库统计液态玻璃卡。 */
@Composable
internal fun ArtistBioCollapsibleCard(
    visible: Boolean,
    detail: ArtistDetailModel?,
    isLight: Boolean,
    spec: LiquidGlassSpec,
) {
    AnimatedVisibility(
        visible = visible && detail != null,
        enter = expandVertically() + fadeIn(),
        exit = shrinkVertically() + fadeOut(),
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

/** Apple Music 风格「最新发行」精选专辑横卡。 */
@Composable
internal fun ArtistLatestReleaseCard(
    album: AlbumItemModel,
    isLight: Boolean,
    spec: LiquidGlassSpec,
    onOpenAlbum: (AlbumItemModel) -> Unit,
) {
    var thumb by remember(album.coverUrl) { mutableStateOf<ImageBitmap?>(null) }
    LaunchedEffect(album.coverUrl) {
        if (!album.coverUrl.isNullOrBlank()) {
            thumb = ArtworkCache.loadBitmapAndPalette(album.coverUrl, album.albumKey).first
        }
    }
    val coverShape = IosSquircleShape(14.dp)
    Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
        Text("最新发行", color = spec.foregroundInk, fontSize = 18.sp, fontWeight = FontWeight.Bold)
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .iosLiquidGlass(
                    cornerRadius = 18.dp,
                    tintAlpha = if (isLight) 0.84f else 0.40f,
                    elevation = if (isLight) 8.dp else 6.dp,
                    isLight = isLight,
                )
                .clickable { onOpenAlbum(album) }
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
