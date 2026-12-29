// 歌手详情页 iOS 27 主色全屏调色板提取、自动反色适配与艺术字体歌手名渲染（参考图 3 / 6 / 7 / 8）。

package dev.codaomni.android.ui.screens

import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.Immutable
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.Shadow
import androidx.compose.ui.graphics.asAndroidBitmap
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.sp
import dev.codaomni.android.ui.components.AdaptiveContrast
import dev.codaomni.android.ui.components.AdaptiveContrastPalette
import kotlin.math.abs

internal enum class ArtisticTitleStyle {
    EDITORIAL_CONDENSED,
    KINETIC_ITALIC,
    REGAL_WIDE_SERIF,
    CJK_EDITORIAL,
}

@Immutable
internal data class ArtistTonePalette(
    val canvasTop: Color,
    val canvasBottom: Color,
    val cardFill: Color,
    val cardBorder: Color,
    val primaryButtonBg: Color,
    val primaryButtonFg: Color,
    val artisticColor: Color,
    val artisticSecondaryColor: Color,
    val portraitTopLuminance: Float,
    val canvasLuminance: Float,
    val contrast: AdaptiveContrastPalette,
)

/** 从歌手肖像实时提取主色调与配套反色方案；无头像时按歌手名生成稳定的深邃主题色调。 */
@Composable
internal fun rememberArtistTonePalette(
    avatarBmp: ImageBitmap?,
    artistKey: String,
    isLight: Boolean,
): ArtistTonePalette = remember(avatarBmp, artistKey, isLight) {
    extractArtistTonePalette(avatarBmp, artistKey, isLight)
}

internal fun extractArtistTonePalette(
    avatarBmp: ImageBitmap?,
    artistKey: String,
    isLight: Boolean,
): ArtistTonePalette {
    if (avatarBmp == null) {
        return seededArtistTone(artistKey, isLight)
    }
    val bmp = runCatching { avatarBmp.asAndroidBitmap() }.getOrNull()
        ?: return seededArtistTone(artistKey, isLight)
    val w = bmp.width.coerceAtLeast(1)
    val h = bmp.height.coerceAtLeast(1)

    var topLumSum = 0.0
    var topCount = 0
    val buckets = HashMap<Int, DoubleArray>()

    val steps = 20
    for (gy in 0 until steps) {
        val py = ((gy + 0.5f) / steps * h).toInt().coerceIn(0, h - 1)
        val inTopBand = gy < 5
        val lowerWeight = if (gy >= 10) 1.45 else 0.85
        for (gx in 0 until steps) {
            val px = ((gx + 0.5f) / steps * w).toInt().coerceIn(0, w - 1)
            val argb = bmp.getPixel(px, py)
            val r = ((argb shr 16) and 0xFF).toDouble()
            val g = ((argb shr 8) and 0xFF).toDouble()
            val b = (argb and 0xFF).toDouble()
            if (inTopBand) {
                topLumSum += (0.2126 * r + 0.7152 * g + 0.0722 * b) / 255.0
                topCount++
            }
            val key = ((r.toInt() shr 4) shl 8) or ((g.toInt() shr 4) shl 4) or (b.toInt() shr 4)
            val slot = buckets.getOrPut(key) { DoubleArray(4) }
            slot[0] += r * lowerWeight
            slot[1] += g * lowerWeight
            slot[2] += b * lowerWeight
            slot[3] += lowerWeight
        }
    }

    val topLum = if (topCount > 0) (topLumSum / topCount).toFloat().coerceIn(0f, 1f) else 0.25f

    data class Sample(val r: Double, val g: Double, val b: Double, val score: Double, val hsl: FloatArray)
    val samples = buckets.values.map { arr ->
        val r = arr[0] / arr[3]
        val g = arr[1] / arr[3]
        val b = arr[2] / arr[3]
        val hsl = rgbToHsl(r, g, b)
        val satBoost = 0.45 + hsl[1] * 1.40
        val midBias = 1.0 - abs(hsl[2] - 0.46f) * 0.75
        Sample(r, g, b, arr[3] * satBoost * midBias.coerceAtLeast(0.25), hsl)
    }.sortedByDescending { it.score }

    val primary = samples.firstOrNull() ?: return seededArtistTone(artistKey, isLight)
    val baseH = primary.hsl[0]
    val baseS = primary.hsl[1]
    val baseL = primary.hsl[2]

    // 贴合 iOS 27 歌手页氛围：低饱和黑灰人像保持深邃黑曜石（如图 7/8），有色人像呈现饱满通透主色铺底（如图 3/6）
    val canvasTop = if (baseS < 0.11f) {
        val l = baseL.coerceIn(0.08f, if (isLight) 0.76f else 0.24f)
        Color.hsl(baseH, baseS * 0.55f, l)
    } else {
        val tunedS = (baseS * 0.92f).coerceIn(0.24f, 0.64f)
        val tunedL = baseL.coerceIn(0.22f, 0.68f)
        Color.hsl(baseH, tunedS, tunedL)
    }
    val canvasBottom = lerp(canvasTop, Color(0xFF0A0C12), if (AdaptiveContrast.computeRelativeLuminance(canvasTop) > 0.52f) 0.16f else 0.34f)
    val canvasLum = AdaptiveContrast.computeRelativeLuminance(canvasTop)
    val contrast = AdaptiveContrast.resolve(canvasLum)

    // 为艺术字体挑出适配封面、且高对比度的点缀配色（例如青绿底搭配珊瑚红，海洋蓝/深灰底搭配银白亮色）
    val secondaryHue = (baseH + 165f) % 360f
    val vibrantComplementary = Color.hsl(
        hue = secondaryHue,
        saturation = if (baseS >= 0.22f) 0.74f else 0.12f,
        lightness = if (contrast.isBrightBackdrop) 0.36f else 0.64f,
    )
    val artisticPrimary = if (baseS >= 0.28f && canvasLum in 0.18f..0.60f) {
        vibrantComplementary
    } else {
        contrast.inkPrimary
    }
    val artisticSecondary = lerp(contrast.inkPrimary, canvasTop, 0.18f)

    val cardFill = if (contrast.isBrightBackdrop) {
        Color.White.copy(alpha = 0.42f)
    } else {
        Color.White.copy(alpha = 0.15f)
    }
    val cardBorder = if (contrast.isBrightBackdrop) {
        Color.Black.copy(alpha = 0.08f)
    } else {
        Color.White.copy(alpha = 0.16f)
    }
    val playBg = if (contrast.isBrightBackdrop) Color(0xF5141620) else Color(0xFAFFFFFF)
    val playFg = if (contrast.isBrightBackdrop) Color.White else Color(0xFF101218)

    return ArtistTonePalette(
        canvasTop = canvasTop,
        canvasBottom = canvasBottom,
        cardFill = cardFill,
        cardBorder = cardBorder,
        primaryButtonBg = playBg,
        primaryButtonFg = playFg,
        artisticColor = artisticPrimary,
        artisticSecondaryColor = artisticSecondary,
        portraitTopLuminance = topLum,
        canvasLuminance = canvasLum,
        contrast = contrast,
    )
}

private fun seededArtistTone(seed: String, isLight: Boolean): ArtistTonePalette {
    var hash = 2166136261L
    for (b in seed.toByteArray(Charsets.UTF_8)) {
        hash = (hash xor (b.toLong() and 0xFFL)) * 16777619L
    }
    val hue = (abs(hash) % 360).toFloat()
    val top = Color.hsl(hue, 0.34f, if (isLight) 0.42f else 0.24f)
    val bottom = Color.hsl(hue, 0.36f, if (isLight) 0.30f else 0.14f)
    val lum = AdaptiveContrast.computeRelativeLuminance(top)
    val contrast = AdaptiveContrast.resolve(lum)
    return ArtistTonePalette(
        canvasTop = top,
        canvasBottom = bottom,
        cardFill = Color.White.copy(alpha = 0.14f),
        cardBorder = Color.White.copy(alpha = 0.16f),
        primaryButtonBg = Color(0xFAFFFFFF),
        primaryButtonFg = Color(0xFF101218),
        artisticColor = contrast.inkPrimary,
        artisticSecondaryColor = lerp(contrast.inkPrimary, top, 0.20f),
        portraitTopLuminance = lum,
        canvasLuminance = lum,
        contrast = contrast,
    )
}

private fun rgbToHsl(r: Double, g: Double, b: Double): FloatArray {
    val rn = (r / 255.0).toFloat()
    val gn = (g / 255.0).toFloat()
    val bn = (b / 255.0).toFloat()
    val max = maxOf(rn, gn, bn)
    val min = minOf(rn, gn, bn)
    val l = (max + min) * 0.5f
    if (max == min) return floatArrayOf(0f, 0f, l)
    val d = max - min
    val s = if (l > 0.5f) d / (2f - max - min) else d / (max + min)
    val h = when (max) {
        rn -> ((gn - bn) / d + (if (gn < bn) 6f else 0f)) * 60f
        gn -> ((bn - rn) / d + 2f) * 60f
        else -> ((rn - gn) / d + 4f) * 60f
    }
    return floatArrayOf(h, s, l)
}

/** 判定当前歌手是否默认启用艺术字体（部分歌手自动启用，亦可手动切换）。 */
internal fun shouldEnableArtisticTitle(artistName: String): Boolean {
    val trimmed = artistName.trim()
    if (trimmed.length < 2 || trimmed.length > 22) return false
    val latinCount = trimmed.count { it in 'A'..'Z' || it in 'a'..'z' }
    if (latinCount >= 3 && latinCount >= trimmed.length / 2) return true
    val cjkCount = trimmed.count { it.code in 0x4E00..0x9FFF }
    if (cjkCount in 2..4 && (abs(trimmed.hashCode()) % 3 != 0)) return true
    return false
}

/** 按歌手名特征稳定匹配艺术字体风格（对齐图 3 窄高海报体 / 图 6 动感斜体 / 图 7-8 宽距雕塑衬线 / 中文编辑衬线）。 */
internal fun resolveArtisticStyle(artistName: String): ArtisticTitleStyle {
    val trimmed = artistName.trim()
    val hasCjk = trimmed.any { it.code in 0x4E00..0x9FFF }
    if (hasCjk) return ArtisticTitleStyle.CJK_EDITORIAL
    val words = trimmed.split(' ').filter { it.isNotBlank() }
    val hash = abs(trimmed.lowercase().hashCode())
    return when {
        words.size == 1 && trimmed.length <= 9 -> ArtisticTitleStyle.REGAL_WIDE_SERIF
        words.size == 2 && hash % 2 == 0 -> ArtisticTitleStyle.EDITORIAL_CONDENSED
        else -> ArtisticTitleStyle.KINETIC_ITALIC
    }
}

/** 歌手详情页艺术字体艺名组件：根据歌手主色调自动适配文字配色与高可读投影。 */
@Composable
internal fun ArtistHeroTitleText(
    artistName: String,
    tone: ArtistTonePalette,
    artisticEnabled: Boolean,
    modifier: Modifier = Modifier,
) {
    val shadowColor = if (tone.contrast.isBrightBackdrop) {
        Color.White.copy(alpha = 0.42f)
    } else {
        Color.Black.copy(alpha = 0.46f)
    }

    if (!artisticEnabled) {
        Text(
            text = artistName,
            style = TextStyle(
                color = tone.contrast.inkPrimary,
                fontSize = 34.sp,
                fontWeight = FontWeight.Bold,
                textAlign = TextAlign.Center,
                shadow = Shadow(color = shadowColor, offset = Offset(0f, 2.5f), blurRadius = 14f),
            ),
            maxLines = 2,
            overflow = TextOverflow.Ellipsis,
            modifier = modifier.fillMaxWidth(),
        )
        return
    }

    val style = remember(artistName) { resolveArtisticStyle(artistName) }
    when (style) {
        ArtisticTitleStyle.EDITORIAL_CONDENSED -> {
            // 对齐图 3（TAYLOR SWIFT 窄高复古海报大写艺术字 + 封面互补点缀色）
            Text(
                text = artistName.uppercase(),
                style = TextStyle(
                    brush = Brush.verticalGradient(
                        listOf(
                            lerp(tone.artisticColor, Color.White, 0.14f),
                            tone.artisticColor,
                        ),
                    ),
                    fontFamily = FontFamily.Serif,
                    fontSize = 40.sp,
                    fontWeight = FontWeight.Black,
                    letterSpacing = (-0.8).sp,
                    textAlign = TextAlign.Center,
                    shadow = Shadow(color = shadowColor, offset = Offset(0f, 3.5f), blurRadius = 14f),
                ),
                maxLines = 1,
                softWrap = false,
                overflow = TextOverflow.Ellipsis,
                modifier = modifier
                    .fillMaxWidth()
                    .graphicsLayer {
                        scaleX = 0.80f
                        scaleY = 1.20f
                    },
            )
        }
        ArtisticTitleStyle.KINETIC_ITALIC -> {
            // 对齐图 6（dua lipa 饱满斜体几何无衬线 + 紧字距）
            Text(
                text = artistName.lowercase(),
                style = TextStyle(
                    brush = Brush.verticalGradient(
                        listOf(tone.contrast.inkPrimary, tone.artisticSecondaryColor),
                    ),
                    fontFamily = FontFamily.SansSerif,
                    fontStyle = FontStyle.Italic,
                    fontSize = 42.sp,
                    fontWeight = FontWeight.Black,
                    letterSpacing = (-1.6).sp,
                    textAlign = TextAlign.Center,
                    shadow = Shadow(color = shadowColor, offset = Offset(0f, 3f), blurRadius = 16f),
                ),
                maxLines = 1,
                softWrap = false,
                overflow = TextOverflow.Ellipsis,
                modifier = modifier.fillMaxWidth(),
            )
        }
        ArtisticTitleStyle.REGAL_WIDE_SERIF -> {
            // 对齐图 7 / 8（GIVĒON 宽距雕塑大写衬线艺术字）
            Text(
                text = artistName.uppercase(),
                style = TextStyle(
                    brush = Brush.verticalGradient(
                        listOf(tone.contrast.inkPrimary, tone.artisticSecondaryColor),
                    ),
                    fontFamily = FontFamily.Serif,
                    fontSize = 40.sp,
                    fontWeight = FontWeight.Bold,
                    letterSpacing = 3.2.sp,
                    textAlign = TextAlign.Center,
                    shadow = Shadow(color = shadowColor, offset = Offset(0f, 3.5f), blurRadius = 18f),
                ),
                maxLines = 1,
                softWrap = false,
                overflow = TextOverflow.Ellipsis,
                modifier = modifier
                    .fillMaxWidth()
                    .graphicsLayer {
                        scaleX = 1.06f
                        scaleY = 0.94f
                    },
            )
        }
        ArtisticTitleStyle.CJK_EDITORIAL -> {
            // 中文艺名雕版编辑衬线体，配封面柔和光泽
            Text(
                text = artistName,
                style = TextStyle(
                    brush = Brush.verticalGradient(
                        listOf(tone.contrast.inkPrimary, lerp(tone.contrast.inkPrimary, tone.artisticColor, 0.24f)),
                    ),
                    fontFamily = FontFamily.Serif,
                    fontSize = 38.sp,
                    fontWeight = FontWeight.Bold,
                    letterSpacing = 4.5.sp,
                    textAlign = TextAlign.Center,
                    shadow = Shadow(color = shadowColor, offset = Offset(0f, 3f), blurRadius = 16f),
                ),
                maxLines = 2,
                overflow = TextOverflow.Ellipsis,
                modifier = modifier.fillMaxWidth(),
            )
        }
    }
}
