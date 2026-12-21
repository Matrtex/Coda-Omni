// Android 原生统一 Coda-Omni 定制双色光学矢量图标（24×24 网格）、官方平台真实 Logo 与径向水光波纹主题切换层。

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
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.codaomni.android.R
import kotlin.math.PI
import kotlin.math.cos
import kotlin.math.hypot
import kotlin.math.max
import kotlin.math.min
import kotlin.math.pow
import kotlin.math.sin

enum class CodaIconKind {
    Home,
    Search,
    NowPlaying,
    Liked,
    Report,
    AllPlatforms,
    Library,
    Platforms,
    LocalMusic,
    DesktopLyrics,
    Settings,
    ThemeLight,
    ThemeDark,
}

/** 纯原生 Jetpack Compose Canvas 极简单色几何矢量图标（零冗余装饰，与 core/src/design/icons.ts 全端 1:1 对齐）。 */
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
        val sw = (if (active) 2.0f else 1.85f) * s
        val stroke = Stroke(width = sw, cap = StrokeCap.Round, join = StrokeJoin.Round)

        fun pt(x: Float, y: Float) = Offset(ox + x * s, oy + y * s)
        fun sz(w: Float, h: Float) = Size(w * s, h * s)

        when (kind) {
            CodaIconKind.Home -> {
                val house = Path().apply {
                    moveTo(ox + 12f * s, oy + 3.6f * s)
                    lineTo(ox + 3.8f * s, oy + 11.2f * s)
                    lineTo(ox + 5.6f * s, oy + 11.2f * s)
                    lineTo(ox + 5.6f * s, oy + 19.6f * s)
                    lineTo(ox + 10.0f * s, oy + 19.6f * s)
                    lineTo(ox + 10.0f * s, oy + 14.2f * s)
                    lineTo(ox + 14.0f * s, oy + 14.2f * s)
                    lineTo(ox + 14.0f * s, oy + 19.6f * s)
                    lineTo(ox + 18.4f * s, oy + 19.6f * s)
                    lineTo(ox + 18.4f * s, oy + 11.2f * s)
                    lineTo(ox + 20.2f * s, oy + 11.2f * s)
                    close()
                }
                drawPath(house, color = tint)
            }

            CodaIconKind.Search -> {
                drawCircle(tint, radius = 6.3f * s, center = pt(10.8f, 10.8f), style = stroke)
                drawLine(tint, pt(15.5f, 15.5f), pt(19.8f, 19.8f), strokeWidth = sw, cap = StrokeCap.Round)
            }

            CodaIconKind.NowPlaying -> {
                drawRoundRect(tint, topLeft = pt(5.4f, 9.6f), size = sz(2.8f, 9.6f), cornerRadius = CornerRadius(1.4f * s))
                drawRoundRect(tint, topLeft = pt(10.6f, 5.2f), size = sz(2.8f, 14.0f), cornerRadius = CornerRadius(1.4f * s))
                drawRoundRect(tint, topLeft = pt(15.8f, 8.0f), size = sz(2.8f, 11.2f), cornerRadius = CornerRadius(1.4f * s))
            }

            CodaIconKind.Liked -> {
                val heart = Path().apply {
                    moveTo(ox + 12f * s, oy + 20.2f * s)
                    cubicTo(ox + 12f * s, oy + 20.2f * s, ox + 4.0f * s, oy + 15.1f * s, ox + 4.0f * s, oy + 9.4f * s)
                    cubicTo(ox + 4.0f * s, oy + 6.4f * s, ox + 6.3f * s, oy + 4.2f * s, ox + 9.1f * s, oy + 4.2f * s)
                    cubicTo(ox + 10.7f * s, oy + 4.2f * s, ox + 12f * s, oy + 5.3f * s, ox + 12f * s, oy + 5.3f * s)
                    cubicTo(ox + 12f * s, oy + 5.3f * s, ox + 13.3f * s, oy + 4.2f * s, ox + 14.9f * s, oy + 4.2f * s)
                    cubicTo(ox + 17.7f * s, oy + 4.2f * s, ox + 20.0f * s, oy + 6.4f * s, ox + 20.0f * s, oy + 9.4f * s)
                    cubicTo(ox + 20.0f * s, oy + 15.1f * s, ox + 12f * s, oy + 20.2f * s, ox + 12f * s, oy + 20.2f * s)
                    close()
                }
                drawPath(heart, color = tint)
            }

            CodaIconKind.Report -> {
                drawCircle(tint, radius = 8.0f * s, center = pt(12f, 12f), style = stroke)
                drawLine(tint, pt(12f, 7.6f), pt(12f, 12f), strokeWidth = sw, cap = StrokeCap.Round)
                drawLine(tint, pt(12f, 12f), pt(15.2f, 14.0f), strokeWidth = sw, cap = StrokeCap.Round)
            }

            CodaIconKind.AllPlatforms -> {
                listOf(4.0f to 4.2f, 13.4f to 4.2f, 4.0f to 13.4f, 13.4f to 13.4f).forEach { (x, y) ->
                    drawRoundRect(tint, topLeft = pt(x, y), size = sz(6.6f, 6.6f), cornerRadius = CornerRadius(1.6f * s))
                }
            }

            CodaIconKind.Library -> {
                drawRoundRect(tint, topLeft = pt(4.4f, 4.4f), size = sz(15.2f, 15.2f), cornerRadius = CornerRadius(2.6f * s), style = stroke)
                drawLine(tint, pt(8.4f, 9.6f), pt(15.6f, 9.6f), strokeWidth = sw, cap = StrokeCap.Round)
                drawLine(tint, pt(8.4f, 13.4f), pt(13.6f, 13.4f), strokeWidth = sw, cap = StrokeCap.Round)
            }

            CodaIconKind.Platforms -> {
                drawCircle(tint, radius = 3.7f * s, center = pt(12f, 7.9f))
                val shoulder = Path().apply {
                    moveTo(ox + 5.0f * s, oy + 19.6f * s)
                    cubicTo(ox + 5.6f * s, oy + 15.4f * s, ox + 8.6f * s, oy + 13.6f * s, ox + 12f * s, oy + 13.6f * s)
                    cubicTo(ox + 15.4f * s, oy + 13.6f * s, ox + 18.4f * s, oy + 15.4f * s, ox + 19.0f * s, oy + 19.6f * s)
                    close()
                }
                drawPath(shoulder, color = tint)
            }

            CodaIconKind.LocalMusic -> {
                drawCircle(tint, radius = 8.0f * s, center = pt(12f, 12f), style = stroke)
                drawLine(tint, pt(12f, 7.6f), pt(12f, 14.8f), strokeWidth = sw, cap = StrokeCap.Round)
                drawLine(tint, pt(9.0f, 12.2f), pt(12f, 15.2f), strokeWidth = sw, cap = StrokeCap.Round)
                drawLine(tint, pt(15.0f, 12.2f), pt(12f, 15.2f), strokeWidth = sw, cap = StrokeCap.Round)
            }

            CodaIconKind.DesktopLyrics -> {
                drawRoundRect(tint, topLeft = pt(3.6f, 5.2f), size = sz(16.8f, 12.2f), cornerRadius = CornerRadius(2.4f * s), style = stroke)
                drawLine(tint, pt(8.0f, 10.0f), pt(16.0f, 10.0f), strokeWidth = sw, cap = StrokeCap.Round)
                drawLine(tint, pt(8.0f, 13.2f), pt(13.2f, 13.2f), strokeWidth = sw, cap = StrokeCap.Round)
            }

            CodaIconKind.Settings -> {
                drawCircle(tint, radius = 3.1f * s, center = pt(12f, 12f), style = stroke)
                drawCircle(tint, radius = 6.3f * s, center = pt(12f, 12f), style = stroke)
                for (i in 0 until 6) {
                    val angle = i * (PI / 3.0)
                    val x1 = 12f + (cos(angle) * 6.4).toFloat()
                    val y1 = 12f + (sin(angle) * 6.4).toFloat()
                    val x2 = 12f + (cos(angle) * 8.9).toFloat()
                    val y2 = 12f + (sin(angle) * 8.9).toFloat()
                    drawLine(tint, pt(x1, y1), pt(x2, y2), strokeWidth = sw * 1.15f, cap = StrokeCap.Round)
                }
            }

            CodaIconKind.ThemeLight -> {
                drawCircle(tint, radius = 4.0f * s, center = pt(12f, 12f))
                val rays = listOf(
                    (12f to 3.4f) to (12f to 5.2f),
                    (12f to 18.8f) to (12f to 20.6f),
                    (3.4f to 12f) to (5.2f to 12f),
                    (18.8f to 12f) to (20.6f to 12f),
                    (5.9f to 5.9f) to (7.2f to 7.2f),
                    (16.8f to 16.8f) to (18.1f to 18.1f),
                    (18.1f to 5.9f) to (16.8f to 7.2f),
                    (7.2f to 16.8f) to (5.9f to 18.1f),
                )
                rays.forEach { (a, b) ->
                    drawLine(tint, pt(a.first, a.second), pt(b.first, b.second), strokeWidth = sw, cap = StrokeCap.Round)
                }
            }

            CodaIconKind.ThemeDark -> {
                drawArc(tint, 20f, 232f, false, topLeft = pt(4.8f, 4.8f), size = sz(14.8f, 14.8f), style = stroke)
                val innerArc = Path().apply {
                    moveTo(ox + 9.4f * s, oy + 4.8f * s)
                    quadraticTo(ox + 9.2f * s, oy + 14.6f * s, ox + 19.2f * s, oy + 14.6f * s)
                }
                drawPath(innerArc, color = tint, style = stroke)
            }
        }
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
        "bilibili" -> R.drawable.platform_bilibili
        "kugou" -> R.drawable.platform_kugou
        "itunes" -> R.drawable.platform_itunes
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
