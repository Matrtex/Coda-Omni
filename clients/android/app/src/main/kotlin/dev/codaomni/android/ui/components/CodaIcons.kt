// Android 原生统一 Apple SF Symbols 24×24 精细贝塞尔核心图标（1:1 对齐 core/src/design/icons.ts 与 Windows）及动态平台 Logo。

package dev.codaomni.android.ui.components

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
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
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.drawscope.withTransform
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import java.util.concurrent.ConcurrentHashMap
import kotlin.math.min

enum class CodaIconKind {
    Home,
    Search,
    Explore,
    NowPlaying,
    Liked,
    Report,
    AllPlatforms,
    Library,
    CoverFlow,
    Platforms,
    LocalMusic,
    DesktopLyrics,
    Settings,
    ThemeLight,
    ThemeDark,
}

private val CORE_ICON_PATH_CACHE = ConcurrentHashMap<CodaIconKind, Path>()

private fun coreIconPaths(kind: CodaIconKind): List<String> = when (kind) {
    CodaIconKind.Home -> listOf(
        "M 11.3,3.8 L 3.8,10.3 C 3.2,10.8 3.6,11.8 4.4,11.8 H 5.6 V 18.6 C 5.6,19.6 6.4,20.4 7.4,20.4 H 9.8 V 15.2 C 9.8,14.4 10.4,13.8 11.2,13.8 H 12.8 C 13.6,13.8 14.2,14.4 14.2,15.2 V 20.4 H 16.6 C 17.6,20.4 18.4,19.6 18.4,18.6 V 11.8 H 19.6 C 20.4,11.8 20.8,10.8 20.2,10.3 L 12.7,3.8 C 12.3,3.4 11.7,3.4 11.3,3.8 Z",
    )
    CodaIconKind.Search -> listOf(
        "M 10.4,3.5 A 6.9,6.9 0 1 0 10.4,17.3 A 6.9,6.9 0 1 0 10.4,3.5 Z M 10.4,6.1 A 4.3,4.3 0 1 1 10.4,14.7 A 4.3,4.3 0 1 1 10.4,6.1 Z",
        "M 16.05,14.15 L 20.45,18.55 A 1.35,1.35 0 0 1 18.55,20.45 L 14.15,16.05 A 1.35,1.35 0 0 1 16.05,14.15 Z",
    )
    CodaIconKind.Explore -> listOf(
        "M 12,3.5 A 8.5,8.5 0 1 0 12,20.5 A 8.5,8.5 0 1 0 12,3.5 Z M 15.6,8.4 L 13.7,13.7 L 8.4,15.6 L 10.3,10.3 Z",
    )
    CodaIconKind.NowPlaying -> listOf(
        "M 6.8,9.6 A 1.5,1.5 0 0 1 8.3,11.1 V 17.9 A 1.5,1.5 0 0 1 5.3,17.9 V 11.1 A 1.5,1.5 0 0 1 6.8,9.6 Z",
        "M 12.0,5.2 A 1.5,1.5 0 0 1 13.5,6.7 V 17.9 A 1.5,1.5 0 0 1 10.5,17.9 V 6.7 A 1.5,1.5 0 0 1 12.0,5.2 Z",
        "M 17.2,8.0 A 1.5,1.5 0 0 1 18.7,9.5 V 17.9 A 1.5,1.5 0 0 1 15.7,17.9 V 9.5 A 1.5,1.5 0 0 1 17.2,8.0 Z",
    )
    CodaIconKind.Liked -> listOf(
        "M 12,20.3 C 12,20.3 3.8,15.1 3.8,9.3 C 3.8,6.2 6.2,4.0 9.0,4.0 C 10.7,4.0 12,5.1 12,5.1 C 12,5.1 13.3,4.0 15.0,4.0 C 17.8,4.0 20.2,6.2 20.2,9.3 C 20.2,15.1 12,20.3 12,20.3 Z",
    )
    CodaIconKind.Report -> listOf(
        "M 12,3.5 A 8.5,8.5 0 1 0 12,20.5 A 8.5,8.5 0 1 0 12,3.5 Z M 11.0,7.4 C 11.0,6.8 11.4,6.4 12.0,6.4 C 12.6,6.4 13.0,6.8 13.0,7.4 V 11.5 L 15.7,13.1 C 16.2,13.4 16.3,14.0 16.0,14.5 C 15.7,15.0 15.1,15.1 14.6,14.8 L 11.5,12.9 C 11.2,12.7 11.0,12.4 11.0,12.0 Z",
    )
    CodaIconKind.AllPlatforms -> listOf(
        "M 5.6,3.8 H 9.0 A 1.8,1.8 0 0 1 10.8,5.6 V 9.0 A 1.8,1.8 0 0 1 9.0,10.8 H 5.6 A 1.8,1.8 0 0 1 3.8,9.0 V 5.6 A 1.8,1.8 0 0 1 5.6,3.8 Z",
        "M 15.0,3.8 H 18.4 A 1.8,1.8 0 0 1 20.2,5.6 V 9.0 A 1.8,1.8 0 0 1 18.4,10.8 H 15.0 A 1.8,1.8 0 0 1 13.2,9.0 V 5.6 A 1.8,1.8 0 0 1 15.0,3.8 Z",
        "M 5.6,13.2 H 9.0 A 1.8,1.8 0 0 1 10.8,15.0 V 18.4 A 1.8,1.8 0 0 1 9.0,20.2 H 5.6 A 1.8,1.8 0 0 1 3.8,18.4 V 15.0 A 1.8,1.8 0 0 1 5.6,13.2 Z",
        "M 15.0,13.2 H 18.4 A 1.8,1.8 0 0 1 20.2,15.0 V 18.4 A 1.8,1.8 0 0 1 18.4,20.2 H 15.0 A 1.8,1.8 0 0 1 13.2,18.4 V 15.0 A 1.8,1.8 0 0 1 15.0,13.2 Z",
    )
    CodaIconKind.Library -> listOf(
        "M 6.6,3.8 H 17.4 A 2.8,2.8 0 0 1 20.2,6.6 V 17.4 A 2.8,2.8 0 0 1 17.4,20.2 H 6.6 A 2.8,2.8 0 0 1 3.8,17.4 V 6.6 A 2.8,2.8 0 0 1 6.6,3.8 Z M 15.2,7.5 L 10.3,8.6 V 14.0 A 1.9,1.9 0 1 0 11.8,15.8 V 10.5 L 14.4,9.9 V 13.1 A 1.9,1.9 0 1 0 15.9,14.9 V 8.3 C 15.9,7.8 15.6,7.4 15.2,7.5 Z",
    )
    CodaIconKind.CoverFlow -> listOf(
        "M 9.2,4.8 H 14.8 A 2.0,2.0 0 0 1 16.8,6.8 V 17.2 A 2.0,2.0 0 0 1 14.8,19.2 H 9.2 A 2.0,2.0 0 0 1 7.2,17.2 V 6.8 A 2.0,2.0 0 0 1 9.2,4.8 Z",
        "M 4.3,6.8 A 1.3,1.3 0 0 1 5.6,8.1 V 15.9 A 1.3,1.3 0 0 1 3.0,15.9 V 8.1 A 1.3,1.3 0 0 1 4.3,6.8 Z",
        "M 19.7,6.8 A 1.3,1.3 0 0 1 21.0,8.1 V 15.9 A 1.3,1.3 0 0 1 18.4,15.9 V 8.1 A 1.3,1.3 0 0 1 19.7,6.8 Z",
    )
    CodaIconKind.Platforms -> listOf(
        "M 12,4.0 A 3.8,3.8 0 1 0 12,11.6 A 3.8,3.8 0 1 0 12,4.0 Z",
        "M 4.8,19.4 C 5.3,15.5 8.3,13.5 12,13.5 C 15.7,13.5 18.7,15.5 19.2,19.4 C 19.3,20.0 18.8,20.4 18.2,20.4 H 5.8 C 5.2,20.4 4.7,20.0 4.8,19.4 Z",
    )
    CodaIconKind.LocalMusic -> listOf(
        "M 12,3.5 A 8.5,8.5 0 1 0 12,20.5 A 8.5,8.5 0 1 0 12,3.5 Z M 11.0,7.5 C 11.0,6.9 11.4,6.5 12.0,6.5 C 12.6,6.5 13.0,6.9 13.0,7.5 V 12.9 L 14.8,11.1 C 15.2,10.7 15.8,10.7 16.2,11.1 C 16.6,11.5 16.6,12.1 16.2,12.5 L 12.7,16.0 C 12.3,16.4 11.7,16.4 11.3,16.0 L 7.8,12.5 C 7.4,12.1 7.4,11.5 7.8,11.1 C 8.2,10.7 8.8,10.7 9.2,11.1 L 11.0,12.9 Z",
    )
    CodaIconKind.DesktopLyrics -> listOf(
        "M 6.0,4.6 H 18.0 A 2.8,2.8 0 0 1 20.8,7.4 V 14.8 A 2.8,2.8 0 0 1 18.0,17.6 H 10.8 L 6.4,20.6 C 5.9,20.9 5.3,20.6 5.3,20.0 V 17.6 C 4.0,17.3 3.2,16.2 3.2,14.8 V 7.4 A 2.8,2.8 0 0 1 6.0,4.6 Z M 8.1,8.9 H 15.9 A 0.9,0.9 0 0 1 15.9,10.7 H 8.1 A 0.9,0.9 0 0 1 8.1,8.9 Z M 8.1,12.1 H 12.9 A 0.9,0.9 0 0 1 12.9,13.9 H 8.1 A 0.9,0.9 0 0 1 8.1,12.1 Z",
    )
    CodaIconKind.Settings -> listOf(
        "M 19.4,15.0 A 1.65,1.65 0 0 0 19.7,16.8 L 19.8,16.9 A 2.0,2.0 0 0 1 16.9,19.8 L 16.8,19.7 A 1.65,1.65 0 0 0 15.0,19.4 A 1.65,1.65 0 0 0 14.0,20.9 V 21.1 A 2.0,2.0 0 0 1 10.0,21.1 V 21.0 A 1.65,1.65 0 0 0 8.9,19.5 A 1.65,1.65 0 0 0 7.1,19.8 L 7.0,19.9 A 2.0,2.0 0 0 1 4.1,17.0 L 4.2,16.9 A 1.65,1.65 0 0 0 4.5,15.1 A 1.65,1.65 0 0 0 3.0,14.1 H 2.9 A 2.0,2.0 0 0 1 2.9,10.1 H 3.0 A 1.65,1.65 0 0 0 4.5,9.0 A 1.65,1.65 0 0 0 4.2,7.2 L 4.1,7.1 A 2.0,2.0 0 0 1 7.0,4.2 L 7.1,4.3 A 1.65,1.65 0 0 0 8.9,4.6 H 9.0 A 1.65,1.65 0 0 0 10.0,3.1 V 2.9 A 2.0,2.0 0 0 1 14.0,2.9 V 3.0 A 1.65,1.65 0 0 0 15.0,4.5 A 1.65,1.65 0 0 0 16.8,4.2 L 16.9,4.1 A 2.0,2.0 0 0 1 19.8,7.0 L 19.7,7.1 A 1.65,1.65 0 0 0 19.4,8.9 V 9.0 A 1.65,1.65 0 0 0 20.9,10.0 H 21.1 A 2.0,2.0 0 0 1 21.1,14.0 H 21.0 A 1.65,1.65 0 0 0 19.4,15.0 Z M 12,8.7 A 3.3,3.3 0 1 1 12,15.3 A 3.3,3.3 0 1 1 12,8.7 Z",
    )
    CodaIconKind.ThemeLight -> listOf(
        "M 12,7.8 A 4.2,4.2 0 1 0 12,16.2 A 4.2,4.2 0 1 0 12,7.8 Z",
        "M 12,2.8 A 1.0,1.0 0 0 1 13.0,3.8 V 5.2 A 1.0,1.0 0 0 1 11.0,5.2 V 3.8 A 1.0,1.0 0 0 1 12,2.8 Z",
        "M 12,17.8 A 1.0,1.0 0 0 1 13.0,18.8 V 20.2 A 1.0,1.0 0 0 1 11.0,20.2 V 18.8 A 1.0,1.0 0 0 1 12,17.8 Z",
        "M 2.8,12 A 1.0,1.0 0 0 1 3.8,11.0 H 5.2 A 1.0,1.0 0 0 1 5.2,13.0 H 3.8 A 1.0,1.0 0 0 1 2.8,12 Z",
        "M 17.8,12 A 1.0,1.0 0 0 1 18.8,11.0 H 20.2 A 1.0,1.0 0 0 1 20.2,13.0 H 18.8 A 1.0,1.0 0 0 1 17.8,12 Z",
        "M 6.21,4.79 L 7.61,6.19 A 1.0,1.0 0 0 1 6.19,7.61 L 4.79,6.21 A 1.0,1.0 0 0 1 6.21,4.79 Z",
        "M 17.81,16.39 L 19.21,17.79 A 1.0,1.0 0 0 1 17.79,19.21 L 16.39,17.81 A 1.0,1.0 0 0 1 17.81,16.39 Z",
        "M 16.39,6.19 L 17.79,4.79 A 1.0,1.0 0 0 1 19.21,6.21 L 17.81,7.61 A 1.0,1.0 0 0 1 16.39,6.19 Z",
        "M 4.79,17.79 L 6.19,16.39 A 1.0,1.0 0 0 1 7.61,17.81 L 6.21,19.21 A 1.0,1.0 0 0 1 4.79,17.79 Z",
    )
    CodaIconKind.ThemeDark -> listOf(
        "M 19.4,14.6 A 7.6,7.6 0 1 1 9.4,4.6 A 6.1,6.1 0 0 0 19.4,14.6 Z",
    )
}

/** 纯原生 Jetpack Compose Canvas Apple SF Symbols 纯实心核心导航图标（1:1 对齐 core/src/design/icons.ts）。 */
@Composable
fun CodaIcon(
    kind: CodaIconKind,
    tint: Color,
    size: Dp = 20.dp,
    @Suppress("UNUSED_PARAMETER") active: Boolean = false,
    modifier: Modifier = Modifier,
) {
    val cachedPath = remember(kind) {
        CORE_ICON_PATH_CACHE.getOrPut(kind) { parseCombinedSfPath(coreIconPaths(kind)) }
    }
    Canvas(modifier = modifier.size(size)) {
        val s = min(this.size.width, this.size.height) / 24f
        val ox = (this.size.width - 24f * s) * 0.5f
        val oy = (this.size.height - 24f * s) * 0.5f
        withTransform({
            translate(ox, oy)
            scale(s, s, Offset.Zero)
        }) {
            drawPath(path = cachedPath, color = tint)
        }
    }
}

private data class PlatformVisualFallbackMeta(
    val iconUrl: String?,
    val brandColorHex: String?,
    val glyph: String?,
)

private val platformVisualMetaCache = java.util.concurrent.ConcurrentHashMap<String, PlatformVisualFallbackMeta>()

/** 动态平台插件图标组件（优先加载已下载插件包内的 iconUrl/本地文件，缺省按尺寸自适应品牌色 Squircle 首字徽标）。 */
@Composable
fun PlatformLogoIcon(
    sourceId: String,
    name: String,
    size: Dp = 36.dp,
    radius: Dp = 9.dp,
    iconUrl: String? = null,
    brandColorHex: String? = null,
    glyph: String? = null,
) {
    if (!iconUrl.isNullOrBlank() || !brandColorHex.isNullOrBlank() || !glyph.isNullOrBlank()) {
        val prev = platformVisualMetaCache[sourceId]
        platformVisualMetaCache[sourceId] = PlatformVisualFallbackMeta(
            iconUrl = iconUrl?.takeIf { it.isNotBlank() } ?: prev?.iconUrl,
            brandColorHex = brandColorHex?.takeIf { it.isNotBlank() } ?: prev?.brandColorHex,
            glyph = glyph?.takeIf { it.isNotBlank() } ?: prev?.glyph,
        )
    }
    val cachedMeta = platformVisualMetaCache[sourceId]
    val effectiveIconUrl = iconUrl?.takeIf { it.isNotBlank() } ?: cachedMeta?.iconUrl
    val effectiveBrandHex = brandColorHex?.takeIf { it.isNotBlank() } ?: cachedMeta?.brandColorHex
    val effectiveGlyph = glyph?.takeIf { it.isNotBlank() } ?: cachedMeta?.glyph

    var logoBmp by remember(effectiveIconUrl) { mutableStateOf<ImageBitmap?>(null) }
    LaunchedEffect(effectiveIconUrl) {
        logoBmp = if (!effectiveIconUrl.isNullOrBlank()) {
            ArtworkCache.loadBitmapAndPalette(effectiveIconUrl, "icon-$sourceId").first
        } else {
            null
        }
    }
    if (logoBmp != null) {
        Image(
            bitmap = logoBmp!!,
            contentDescription = name,
            contentScale = ContentScale.Crop,
            modifier = Modifier
                .size(size)
                .clip(RoundedCornerShape(radius)),
        )
    } else {
        val accent = remember(effectiveBrandHex) {
            runCatching {
                val hex = effectiveBrandHex?.trim()?.removePrefix("#").orEmpty()
                if (hex.length == 6) Color(("FF$hex").toLong(16)) else Color(0xFF5E9EFF)
            }.getOrDefault(Color(0xFF5E9EFF))
        }
        val glyphSp = (size.value * 0.48f).coerceIn(8f, 16f).sp
        Box(
            modifier = Modifier
                .size(size)
                .clip(IosSquircleShape(radius))
                .background(accent.copy(alpha = 0.18f)),
            contentAlignment = Alignment.Center,
        ) {
            Text(
                text = (effectiveGlyph ?: name.ifBlank { sourceId }).take(1).uppercase(),
                color = accent,
                fontSize = glyphSp,
                fontWeight = FontWeight.Bold,
            )
        }
    }
}
