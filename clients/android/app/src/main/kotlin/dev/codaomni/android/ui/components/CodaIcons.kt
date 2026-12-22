// Android 原生统一 iOS 风格纯色实心 + 细微银盐颗粒噪点矢量图标（24×24 网格）、官方平台真实 Logo 与径向水光波纹层。

package dev.codaomni.android.ui.components

import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.RoundRect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.PathFillType
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.clipPath
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.codaomni.android.R
import kotlin.math.PI
import kotlin.math.abs
import kotlin.math.cos
import kotlin.math.hypot
import kotlin.math.max
import kotlin.math.min
import kotlin.math.pow
import kotlin.math.sin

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

private fun DrawScope.drawSolidWithFilmGrain(
    silhouette: Path,
    tint: Color,
    active: Boolean,
) {
    drawPath(silhouette, color = tint)
    val relLum = 0.299f * tint.red + 0.587f * tint.green + 0.114f * tint.blue
    val strength = if (active) 0.21f else 0.17f
    clipPath(silhouette) {
        val cols = 12
        val rows = 12
        val cw = size.width / cols
        val ch = size.height / rows
        var state = if (relLum >= 0.52f) 0x3C9A61B7u else 0x62E41F8Du
        for (r in 0 until rows) {
            for (c in 0 until cols) {
                state = state xor (state shl 13)
                state = state xor (state shr 17)
                state = state xor (state shl 5)
                val a = (state and 0xFFu).toInt()
                val b = ((state shr 8) and 0xFFu).toInt()
                val centered = (((a + b) shr 1) - 128) / 128f
                val alpha = abs(centered) * strength
                if (alpha < 0.025f) continue
                val speck = if (centered >= 0f) Color.White.copy(alpha = alpha * 0.85f) else Color.Black.copy(alpha = alpha * 0.90f)
                drawRect(speck, topLeft = Offset(c * cw, r * ch), size = Size(cw, ch))
            }
        }
    }
}

/** 纯原生 Jetpack Compose Canvas iOS 纯色实心 + 银盐颗粒噪点矢量图标（与 core/src/design/icons.ts 全端 1:1 对齐）。 */
@Composable
fun CodaIcon(
    kind: CodaIconKind,
    tint: Color,
    size: Dp = 20.dp,
    active: Boolean = false,
    modifier: Modifier = Modifier,
) {
    Canvas(modifier = modifier.size(size)) {
        val s = min(this.size.width, this.size.height) / 24f
        val ox = (this.size.width - 24f * s) * 0.5f
        val oy = (this.size.height - 24f * s) * 0.5f

        fun x(v: Float) = ox + v * s
        fun y(v: Float) = oy + v * s
        fun rr(l: Float, t: Float, r: Float, b: Float, rad: Float) =
            RoundRect(x(l), y(t), x(r), y(b), CornerRadius(rad * s))
        fun oval(cx: Float, cy: Float, rad: Float) =
            Rect(x(cx - rad), y(cy - rad), x(cx + rad), y(cy + rad))

        val path = Path().apply {
            fillType = PathFillType.EvenOdd
            when (kind) {
                CodaIconKind.Home -> {
                    moveTo(x(12f), y(3.6f))
                    lineTo(x(3.8f), y(11.3f))
                    lineTo(x(5.6f), y(11.3f))
                    lineTo(x(5.6f), y(19.8f))
                    lineTo(x(9.8f), y(19.8f))
                    lineTo(x(9.8f), y(14.0f))
                    lineTo(x(14.2f), y(14.0f))
                    lineTo(x(14.2f), y(19.8f))
                    lineTo(x(18.4f), y(19.8f))
                    lineTo(x(18.4f), y(11.3f))
                    lineTo(x(20.2f), y(11.3f))
                    close()
                }

                CodaIconKind.Search -> {
                    addOval(oval(10.4f, 10.4f, 6.9f))
                    addOval(oval(10.4f, 10.4f, 4.3f))
                    moveTo(x(16.0f), y(14.1f))
                    lineTo(x(20.4f), y(18.5f))
                    lineTo(x(18.5f), y(20.4f))
                    lineTo(x(14.1f), y(16.0f))
                    close()
                }

                CodaIconKind.Explore -> {
                    addOval(oval(12f, 12f, 8.5f))
                    moveTo(x(15.6f), y(8.4f))
                    lineTo(x(13.7f), y(13.7f))
                    lineTo(x(8.4f), y(15.6f))
                    lineTo(x(10.3f), y(10.3f))
                    close()
                }

                CodaIconKind.NowPlaying -> {
                    addRoundRect(rr(5.3f, 9.6f, 8.3f, 19.4f, 1.5f))
                    addRoundRect(rr(10.5f, 5.2f, 13.5f, 19.4f, 1.5f))
                    addRoundRect(rr(15.7f, 8.0f, 18.7f, 19.4f, 1.5f))
                }

                CodaIconKind.Liked -> {
                    moveTo(x(12f), y(20.3f))
                    cubicTo(x(12f), y(20.3f), x(3.8f), y(15.1f), x(3.8f), y(9.3f))
                    cubicTo(x(3.8f), y(6.2f), x(6.2f), y(4.0f), x(9.0f), y(4.0f))
                    cubicTo(x(10.7f), y(4.0f), x(12f), y(5.1f), x(12f), y(5.1f))
                    cubicTo(x(12f), y(5.1f), x(13.3f), y(4.0f), x(15.0f), y(4.0f))
                    cubicTo(x(17.8f), y(4.0f), x(20.2f), y(6.2f), x(20.2f), y(9.3f))
                    cubicTo(x(20.2f), y(15.1f), x(12f), y(20.3f), x(12f), y(20.3f))
                    close()
                }

                CodaIconKind.Report -> {
                    addOval(oval(12f, 12f, 8.5f))
                    addRoundRect(rr(11.0f, 6.6f, 13.0f, 13.0f, 1.0f))
                    moveTo(x(11.6f), y(11.2f))
                    lineTo(x(16.1f), y(13.6f))
                    lineTo(x(15.1f), y(15.2f))
                    lineTo(x(11.0f), y(12.8f))
                    close()
                }

                CodaIconKind.AllPlatforms -> {
                    addRoundRect(rr(3.8f, 3.8f, 10.8f, 10.8f, 1.8f))
                    addRoundRect(rr(13.2f, 3.8f, 20.2f, 10.8f, 1.8f))
                    addRoundRect(rr(3.8f, 13.2f, 10.8f, 20.2f, 1.8f))
                    addRoundRect(rr(13.2f, 13.2f, 20.2f, 20.2f, 1.8f))
                }

                CodaIconKind.Library -> {
                    addRoundRect(rr(3.8f, 3.8f, 20.2f, 20.2f, 2.8f))
                    addRoundRect(rr(7.8f, 8.6f, 16.2f, 10.6f, 1.0f))
                    addRoundRect(rr(7.8f, 12.8f, 13.8f, 14.8f, 1.0f))
                }

                CodaIconKind.CoverFlow -> {
                    addRoundRect(rr(7.2f, 4.8f, 16.8f, 19.2f, 2.0f))
                    addRoundRect(rr(3.0f, 6.8f, 5.6f, 17.2f, 1.3f))
                    addRoundRect(rr(18.4f, 6.8f, 21.0f, 17.2f, 1.3f))
                }

                CodaIconKind.Platforms -> {
                    addOval(oval(12f, 7.8f, 3.8f))
                    moveTo(x(4.8f), y(19.6f))
                    cubicTo(x(5.3f), y(15.5f), x(8.3f), y(13.5f), x(12f), y(13.5f))
                    cubicTo(x(15.7f), y(13.5f), x(18.7f), y(15.5f), x(19.2f), y(19.6f))
                    lineTo(x(18.2f), y(20.4f))
                    lineTo(x(5.8f), y(20.4f))
                    close()
                }

                CodaIconKind.LocalMusic -> {
                    addOval(oval(12f, 12f, 8.5f))
                    addRoundRect(rr(11.0f, 6.6f, 13.0f, 14.8f, 1.0f))
                    moveTo(x(7.8f), y(11.6f))
                    lineTo(x(9.2f), y(10.4f))
                    lineTo(x(12.0f), y(13.3f))
                    lineTo(x(14.8f), y(10.4f))
                    lineTo(x(16.2f), y(11.6f))
                    lineTo(x(12.0f), y(16.2f))
                    close()
                }

                CodaIconKind.DesktopLyrics -> {
                    addRoundRect(rr(3.2f, 4.6f, 20.8f, 17.6f, 2.8f))
                    moveTo(x(5.3f), y(16.8f))
                    lineTo(x(10.8f), y(16.8f))
                    lineTo(x(5.6f), y(20.6f))
                    close()
                    addRoundRect(rr(8.0f, 8.9f, 16.0f, 10.7f, 0.9f))
                    addRoundRect(rr(8.0f, 12.1f, 13.0f, 13.9f, 0.9f))
                }

                CodaIconKind.Settings -> {
                    addOval(oval(12f, 12f, 6.8f))
                    for (i in 0 until 8) {
                        val a = i * (PI / 4.0)
                        val cx = 12f + (cos(a) * 7.5).toFloat()
                        val cy = 12f + (sin(a) * 7.5).toFloat()
                        addOval(oval(cx, cy, 2.15f))
                    }
                    addOval(oval(12f, 12f, 3.2f))
                }

                CodaIconKind.ThemeLight -> {
                    addOval(oval(12f, 12f, 4.2f))
                    for (i in 0 until 8) {
                        val a = i * (PI / 4.0)
                        val cx = 12f + (cos(a) * 7.8).toFloat()
                        val cy = 12f + (sin(a) * 7.8).toFloat()
                        addOval(oval(cx, cy, 1.35f))
                    }
                }

                CodaIconKind.ThemeDark -> {
                    addOval(oval(12f, 12f, 7.6f))
                    addOval(oval(15.6f, 8.4f, 6.2f))
                }
            }
        }
        drawSolidWithFilmGrain(path, tint, active)
    }
}

/** 官方真实音乐平台图标组件（加载 res/drawable/platform_*.png）。 */
@Composable
fun PlatformLogoIcon(
    sourceId: String,
    name: String,
    size: Dp = 36.dp,
    radius: Dp = 9.dp,
) {
    val resId = when (sourceId.lowercase()) {
        "netease" -> R.drawable.platform_netease
        "qqmusic" -> R.drawable.platform_qqmusic
        "kugou" -> R.drawable.platform_kugou
        "kuwo" -> R.drawable.platform_kuwo
        "qishui" -> R.drawable.platform_qishui
        "itunes" -> R.drawable.platform_itunes
        "bilibili" -> R.drawable.platform_bilibili
        else -> null
    }
    if (resId != null) {
        Image(
            painter = painterResource(id = resId),
            contentDescription = name,
            contentScale = ContentScale.Crop,
            modifier = Modifier
                .size(size)
                .clip(RoundedCornerShape(radius)),
        )
    } else {
        Box(
            modifier = Modifier
                .size(size)
                .clip(IosSquircleShape(radius))
                .background(Color(0x248E929B)),
            contentAlignment = Alignment.Center,
        ) {
            Text(
                text = (name.ifBlank { sourceId }).take(1).uppercase(),
                color = Color(0xFFD1D5DB),
                fontSize = 15.sp,
                fontWeight = FontWeight.Bold,
            )
        }
    }
}

/** Android 原生高性能径向水光波纹主题切换层（LeiBox / Byunie 风格，纯 Compose Canvas，零 WebView）。 */
@Composable
fun ThemeWaveRippleOverlay(
    triggerId: Int,
    origin: Offset,
    toLight: Boolean,
) {
    if (triggerId <= 0) return
    val progress = remember { Animatable(1f) }

    LaunchedEffect(triggerId) {
        progress.snapTo(0f)
        progress.animateTo(1f, animationSpec = tween(durationMillis = 720, easing = LinearEasing))
    }

    val k = progress.value
    if (k >= 0.999f) return

    Canvas(modifier = Modifier.fillMaxSize()) {
        val c = if (origin == Offset.Unspecified) Offset(size.width * 0.85f, 64f) else origin
        val maxR = max(
            max(hypot(c.x, c.y), hypot(size.width - c.x, c.y)),
            max(hypot(c.x, size.height - c.y), hypot(size.width - c.x, size.height - c.y)),
        ) + 90f
        val ease = 1f - (1f - k).pow(2.4f)
        val r = max(2f, maxR * ease)
        val outerR = r + 48f
        val fade = (1f - k).pow(0.72f) * min(1f, k * 14f + 0.35f)

        val stops = if (toLight) {
            arrayOf(
                max(0f, (r - 104f) / outerR) to Color.Transparent,
                max(0f, (r - 36f) / outerR) to Color(0xFF60C6FF).copy(alpha = 0.18f * fade),
                min(0.99f, r / outerR) to Color.White.copy(alpha = 0.78f * fade),
                min(0.996f, (r + 16f) / outerR) to Color(0xFF86AEFF).copy(alpha = 0.25f * fade),
                1f to Color.Transparent,
            )
        } else {
            arrayOf(
                max(0f, (r - 104f) / outerR) to Color.Transparent,
                max(0f, (r - 36f) / outerR) to Color(0xFF7C60EC).copy(alpha = 0.22f * fade),
                max(0f, (r - 8f) / outerR) to Color(0xFFEE5698).copy(alpha = 0.52f * fade),
                min(0.99f, r / outerR) to Color(0xFFF8F0FF).copy(alpha = 0.74f * fade),
                min(0.996f, (r + 16f) / outerR) to Color(0xFF6888FF).copy(alpha = 0.28f * fade),
                1f to Color.Transparent,
            )
        }

        drawRect(
            brush = Brush.radialGradient(
                colorStops = stops,
                center = c,
                radius = outerR,
            ),
        )
        fun buildOrganicRing(radius: Float, phase: Float): Path {
            val path = Path()
            val steps = 84
            val swell = min(32f, radius * 0.08f + 10f) * fade
            for (i in 0..steps) {
                val a = (i.toDouble() / steps.toDouble()) * PI * 2.0
                val harm = 0.46 * sin(2.0 * a + phase * 2.8) +
                    0.30 * sin(3.0 * a - phase * 3.5 + 1.6) +
                    0.24 * sin(5.0 * a + phase * 4.4 + 0.8)
                val rr = max(2f, radius + (swell * harm).toFloat())
                val px = c.x + (cos(a) * rr).toFloat()
                val py = c.y + (sin(a) * rr).toFloat()
                if (i == 0) path.moveTo(px, py) else path.lineTo(px, py)
            }
            path.close()
            return path
        }

        drawPath(
            path = buildOrganicRing(r, k * 2.2f),
            color = Color.White.copy(alpha = 0.84f * fade),
            style = Stroke(width = 2.2.dp.toPx()),
        )
        if (r > 24f) {
            val echoCol = if (toLight) Color(0xFF90D6FF) else Color(0xFFF47AB4)
            drawPath(
                path = buildOrganicRing(r - 16f, k * 2.2f - 0.25f),
                color = echoCol.copy(alpha = 0.40f * fade),
                style = Stroke(width = 1.3.dp.toPx()),
            )
        }
    }
}
