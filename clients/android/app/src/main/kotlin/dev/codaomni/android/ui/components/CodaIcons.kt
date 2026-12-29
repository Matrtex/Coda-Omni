// 巡展 24 × 24 导航线稿和来自外部插件的动态平台图标。
package dev.codaomni.android.ui.components

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.size
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.vector.PathParser
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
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

private fun coreIconPath(kind: CodaIconKind): String = when (kind) {
    CodaIconKind.Home -> "M3 11Q3 9 5 7.5L10.5 3.5Q12 2.4 13.5 3.5L19 7.5Q21 9 21 11V16Q21 21 16 21H8Q3 21 3 16Z M9 16H15"
    CodaIconKind.Search -> "M17.5 10.5A7 7 0 1 1 3.5 10.5A7 7 0 1 1 17.5 10.5 M15.8 15.8L21 21"
    CodaIconKind.Explore -> "M21.5 12A9.5 9.5 0 1 1 2.5 12A9.5 9.5 0 1 1 21.5 12M16 8L13.6 13.6 8 16 10.4 10.4Z"
    CodaIconKind.NowPlaying -> "M3 8V16M9 3V21M15 6V18M21 9V15"
    CodaIconKind.Liked -> "M12 20.7C10 19.1 2 14.1 2 8.5C2 3.1 8.1 1.2 12 6.4C15.9 1.2 22 3.1 22 8.5C22 14.1 14 19.1 12 20.7Z"
    CodaIconKind.Report -> "M21.3 12A9.3 9.3 0 1 1 2.7 12A9.3 9.3 0 1 1 21.3 12M12 6.5V12L16.2 14.7"
    CodaIconKind.AllPlatforms -> "M4.7 3Q3 3 3 4.7V8.6Q3 10 4.7 10H8.4Q10 10 10 8.6V4.7Q10 3 8.4 3Z M15.7 3Q14 3 14 4.7V8.6Q14 10 15.7 10H19.4Q21 10 21 8.6V4.7Q21 3 19.4 3Z M4.7 14Q3 14 3 15.7V19.6Q3 21 4.7 21H8.4Q10 21 10 19.6V15.7Q10 14 8.4 14Z M15.7 14Q14 14 14 15.7V19.6Q14 21 15.7 21H19.4Q21 21 21 19.6V15.7Q21 14 19.4 14Z"
    CodaIconKind.Library -> "M3.3 8V16M8.25 6.4V17.6M13 7Q13 4 16 4H18Q21 4 21 7V17Q21 20 18 20H16Q13 20 13 17Z"
    CodaIconKind.CoverFlow -> "M21.5 12A9.5 9.5 0 1 1 2.5 12A9.5 9.5 0 1 1 21.5 12M14.3 12A2.3 2.3 0 1 1 9.7 12A2.3 2.3 0 1 1 14.3 12M6.5 11.2Q7.1 7.6 10.8 6.5"
    CodaIconKind.Platforms -> "M15.9 7.3A3.9 3.9 0 1 1 8.1 7.3A3.9 3.9 0 1 1 15.9 7.3 M4 20Q4.4 13.9 12 13.9Q19.6 13.9 20 20Q12 21 4 20Z"
    CodaIconKind.LocalMusic -> "M2 7Q2 4 5 4H8L11 7H19Q22 7 22 10V17Q22 20 19 20H5Q2 20 2 17Z M2.5 10H21.5"
    CodaIconKind.DesktopLyrics -> "M6.5 3.8H17.5C20.9 3.8 22 5 22 8.1V13C22 16 20.5 17.4 17.4 17.4H11L6.7 21V17.4Q2 17.4 2 13V8Q2 3.8 6.5 3.8Z M7 8.8H17M7 12.9H13.2"
    CodaIconKind.Settings -> "M3 6H13M18 6H21M3 12H6M11 12H21M3 18H13M18 18H21M18 6A2.5 2.5 0 1 1 13 6A2.5 2.5 0 1 1 18 6 M11 12A2.5 2.5 0 1 1 6 12A2.5 2.5 0 1 1 11 12 M18 18A2.5 2.5 0 1 1 13 18A2.5 2.5 0 1 1 18 18"
    CodaIconKind.ThemeLight -> "M16.5 12A4.5 4.5 0 1 1 7.5 12A4.5 4.5 0 1 1 16.5 12M12 1V4M12 20V23M1 12H4M20 12H23M4.25 4.25L6.2 6.2M17.8 17.8L19.75 19.75M4.25 19.75L6.2 17.8M17.8 6.2L19.75 4.25"
    CodaIconKind.ThemeDark -> "M20.8 15.4A9.3 9.3 0 0 1 8.6 3.2A9.4 9.4 0 1 0 20.8 15.4Z"
}

internal enum class FolioGlyph(val data: String) {
    Sync("M3.3 10.3C4.2 4.8 9 2.1 13.6 3.35Q18.3 4.5 20 9M20 4.2V9.2H15M20.7 13.7C19.8 19.2 15 21.9 10.4 20.65Q5.7 19.5 4 15M4 19.8V14.8H9"),
    Quality("M2.5 10V14M6.3 7V17M10.1 3V21M13.9 8V16M17.7 5V19M21.5 10V14"),
    Sort("M4 4H15M4 10H12M4 16H9M18 5V20M14.5 16.5L18 20 21.5 16.5"),
    Delete("M3.5 6H20.5M9 5.8V4Q9 2.8 10.5 2.8H13.5Q15 2.8 15 4V5.8M5.5 6.5L6.4 19Q6.5 21 8.7 21H15.3Q17.5 21 17.6 19L18.5 6.5M10 10V16.8M14 10V16.8"),
    Logout("M12 3H6Q3.5 3 3.5 5.5V18.5Q3.5 21 6 21H12M9 12H21M16.5 7.5L21 12 16.5 16.5"),
    Signal("M4 17Q-.2 12 4 7M20 17Q24.2 12 20 7M7.5 14.5Q5.5 12 7.5 9.5M16.5 14.5Q18.5 12 16.5 9.5M12 10A2 2 0 1 1 11.99 10Z"),
    Check("M4.3 12L9.2 17 20 6.5"),
    Shuffle("M3 6.5H5Q7.5 6.5 9.5 9M14.6 14.9Q16.6 17.5 18 17.5H21M18.1 14.6L21 17.5 18.1 20.4M3 17.5H5C10.2 17.5 13.8 6.5 18 6.5H21M18.1 3.6L21 6.5 18.1 9.4"),
    Download("M12 3V15M7.5 10.5L12 15 16.5 10.5M4 16V19Q4 21 6 21H18Q20 21 20 19V16"),
}

@Composable
internal fun FolioIcon(glyph: FolioGlyph, tint: Color, size: Dp = 19.dp) =
    FolioPath(glyph.data, tint, Modifier.size(size))

@Composable
fun CodaIcon(
    kind: CodaIconKind,
    tint: Color,
    size: Dp = 20.dp,
    @Suppress("UNUSED_PARAMETER") active: Boolean = false,
    modifier: Modifier = Modifier,
) {
    FolioPath(coreIconPath(kind), tint, modifier.size(size))
}

@Composable
private fun FolioPath(data: String, tint: Color, modifier: Modifier) {
    val cachedPath = remember(data) { PathParser().parsePathString(data).toPath() }
    Canvas(modifier) {
        val s = min(this.size.width, this.size.height) / 24f
        val ox = (this.size.width - 24f * s) * 0.5f
        val oy = (this.size.height - 24f * s) * 0.5f
        withTransform({
            translate(ox, oy)
            scale(s, s, Offset.Zero)
        }) {
            drawPath(cachedPath, tint, style = Stroke(1.98f, cap = StrokeCap.Round, join = StrokeJoin.Round))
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

    val logoBmp = rememberCachedArtwork(effectiveIconUrl, "icon-$sourceId", size.value.toInt())
    if (logoBmp != null) {
        Image(
            bitmap = logoBmp,
            contentDescription = name,
            contentScale = ContentScale.Crop,
            modifier = Modifier
                .size(size)
                .clip(IosSquircleShape(radius)),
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
