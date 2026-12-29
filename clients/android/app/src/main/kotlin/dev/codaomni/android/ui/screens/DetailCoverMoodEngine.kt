// 封面色彩与视觉情绪纯本地智能分析引擎：提取主色调、点睛色、明暗分布、饱和度结构与图像质量。

package dev.codaomni.android.ui.screens

import androidx.compose.runtime.Immutable
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asAndroidBitmap
import kotlin.math.abs
import kotlin.math.max
import kotlin.math.min
import kotlin.math.pow

internal enum class DetailEntityKind {
    ARTIST,
    ALBUM,
    PLAYLIST,
}

internal enum class CoverVisualMood {
    MONOCHROME_HIGH_CONTRAST,
    MONOCHROME_SOFT,
    WARM_RETRO,
    NEON_CYBER,
    COOL_SERENE,
    VIBRANT_POP,
    DARK_DRAMATIC,
}

@Immutable
internal data class CoverMoodAnalysis(
    val dominantHue: Float,
    val dominantSat: Float,
    val dominantLight: Float,
    val accentHue: Float? = null,
    val quality: Float = 0f,
    val usable: Boolean = false,
    val shortEdge: Int = 0,
    val topLuminance: Float,
    val lowerLuminance: Float,
    val overallLuminance: Float,
    val contrastSpread: Float,
    val mood: CoverVisualMood,
    val fromArtwork: Boolean,
    val portraitTopLuminance: Float = topLuminance,
)

/** 稳定 64 位 FNV-1a 哈希：跨进程与跨设备确定性映射同一对象。 */
internal fun fnv1a64(input: String): Long {
    var hash = -3750763034362895579L
    for (byte in input.toByteArray(Charsets.UTF_8)) {
        hash = (hash xor (byte.toLong() and 0xFFL)) * 1099511628211L
    }
    return hash
}

/** 从 Compose ImageBitmap 轻量提取封面主色、点睛色、明暗与视觉情绪。 */
internal fun analyzeCoverMood(
    artwork: ImageBitmap?,
    isLight: Boolean,
): CoverMoodAnalysis {
    if (artwork == null) return missingCover(isLight)
    val bmp = runCatching { artwork.asAndroidBitmap() }.getOrNull()
        ?: return missingCover(isLight)
    val w = bmp.width.coerceAtLeast(1)
    val h = bmp.height.coerceAtLeast(1)
    val steps = 24
    val samplePixels = IntArray(steps * steps)
    var idx = 0
    for (gy in 0 until steps) {
        val py = ((gy + 0.5f) / steps * h).toInt().coerceIn(0, h - 1)
        for (gx in 0 until steps) {
            val px = ((gx + 0.5f) / steps * w).toInt().coerceIn(0, w - 1)
            samplePixels[idx++] = bmp.getPixel(px, py)
        }
    }
    return analyzeCoverPixels(samplePixels, steps, steps, isLight, min(w, h))
}

/** 纯像素网格分析入口（O(N) 轻量采样，便于单测直接注入合成封面矩阵验证）。 */
internal fun analyzeCoverPixels(
    pixels: IntArray,
    width: Int,
    height: Int,
    isLight: Boolean,
    shortEdge: Int = min(width, height),
): CoverMoodAnalysis {
    if (pixels.isEmpty() || width <= 0 || height <= 0) return missingCover(isLight)
    val samples = min(pixels.size, width * height)
    var total = 0

    var topLumSum = 0.0
    var topCount = 0
    var portraitLumSum = 0.0
    var portraitCount = 0
    var lowerLumSum = 0.0
    var lowerCount = 0
    var totalLumSum = 0.0
    var satSum = 0.0
    var highSatCount = 0
    var chromaticCount = 0
    var warmCount = 0
    var coolCount = 0

    val lumaValues = FloatArray(samples)
    val satValues = FloatArray(samples)
    // 4-bit 量化色桶：存储 [weightedR, weightedG, weightedB, weight, rawCount]
    val buckets = HashMap<Int, DoubleArray>(64)

    for (i in 0 until samples) {
        val gy = i / width
        val argb = pixels[i]
        if (argb ushr 24 < 230) continue
        val r = ((argb shr 16) and 0xFF).toDouble()
        val g = ((argb shr 8) and 0xFF).toDouble()
        val b = (argb and 0xFF).toDouble()
        val lum = ((0.2126 * r + 0.7152 * g + 0.0722 * b) / 255.0).toFloat()
        val hsl = rgbToHsl(r, g, b)
        val hue = hsl[0]
        val sat = hsl[1]

        lumaValues[total] = lum
        satValues[total++] = sat
        totalLumSum += lum
        satSum += sat
        if (sat >= 0.52f) highSatCount++
        if (sat >= 0.16f) {
            chromaticCount++
            if (hue <= 68f || hue >= 318f) warmCount++
            else if (hue in 148f..278f) coolCount++
        }

        val yRatio = gy.toFloat() / max(height - 1, 1).toFloat()
        // 状态栏和返回键只覆盖顶部，单独采样以免半幅亮度掩盖局部反差。
        if (yRatio < .24f) {
            portraitLumSum += lum
            portraitCount++
        }
        if (yRatio < 0.5f) {
            topLumSum += lum
            topCount++
        } else {
            lowerLumSum += lum
            lowerCount++
        }

        val lowerWeight = if (yRatio >= 0.48f) 1.48 else 0.86
        val key = ((r.toInt() shr 4) shl 8) or ((g.toInt() shr 4) shl 4) or (b.toInt() shr 4)
        val slot = buckets.getOrPut(key) { DoubleArray(5) }
        slot[0] += r * lowerWeight
        slot[1] += g * lowerWeight
        slot[2] += b * lowerWeight
        slot[3] += lowerWeight
        slot[4] += 1.0
    }

    if (total == 0) return missingCover(isLight)
    lumaValues.sort(0, total)
    satValues.sort(0, total)
    val p10Lum = lumaValues[(total * 0.10f).toInt().coerceIn(0, total - 1)]
    val p90Lum = lumaValues[(total * 0.90f).toInt().coerceIn(0, total - 1)]
    val contrastSpread = (p90Lum - p10Lum).coerceIn(0f, 1f)
    val p85Sat = satValues[(total * 0.85f).toInt().coerceIn(0, total - 1)]
    val meanSat = (satSum / total).toFloat().coerceIn(0f, 1f)
    val highSatRatio = (highSatCount.toFloat() / total).coerceIn(0f, 1f)
    val overallLum = (totalLumSum / total).toFloat().coerceIn(0f, 1f)
    val topLum = if (topCount > 0) (topLumSum / topCount).toFloat().coerceIn(0f, 1f) else overallLum
    val lowerLum = if (lowerCount > 0) (lowerLumSum / lowerCount).toFloat().coerceIn(0f, 1f) else overallLum
    val warmRatio = if (chromaticCount > 0) warmCount.toFloat() / chromaticCount else 0f
    val coolRatio = if (chromaticCount > 0) coolCount.toFloat() / chromaticCount else 0f

    data class ColorBucket(
        val hsl: FloatArray,
        val domScore: Double,
        val accentScore: Double,
        val count: Double,
    )

    val analyzedBuckets = buckets.toSortedMap().values.map { arr ->
        val r = arr[0] / arr[3]
        val g = arr[1] / arr[3]
        val b = arr[2] / arr[3]
        val hsl = rgbToHsl(r, g, b)
        val sat = hsl[1]
        val light = hsl[2]
        val satBoost = 0.44 + sat * 1.35
        val midBias = (1.0 - abs(light - 0.45f) * 0.72).coerceAtLeast(0.24)
        val domScore = arr[3] * satBoost * midBias
        val accentMid = (1.0 - abs(light - 0.54f) * 1.15).coerceAtLeast(0.15)
        val accentScore = arr[4].pow(0.45) * (0.08 + sat.toDouble().pow(1.6) * 3.8) * accentMid
        ColorBucket(

            hsl = hsl,
            domScore = domScore,
            accentScore = accentScore,
            count = arr[4],
        )
    }

    val dominant = analyzedBuckets.maxByOrNull { it.domScore }
        ?: return missingCover(isLight)

    // 优先寻找与主色具有色相区分度的高饱和点睛色；黑白低饱和封面保持中性。
    val domHue = dominant.hsl[0]
    val vibrantCandidate = analyzedBuckets
        .filter { it.count >= total * .03 && it.hsl[1] >= 0.28f && it.hsl[2] in 0.20f..0.82f }
        .maxByOrNull { bucket ->
            val hueGap = circularHueDistance(bucket.hsl[0], domHue)
            val separationBoost = if (hueGap >= 35f) 1.35 else 0.92
            bucket.accentScore * separationBoost
        }

    val isMonochrome = p85Sat < 0.14f && meanSat < 0.09f
    val mood = classifyVisualMood(
        isMonochrome = isMonochrome,
        contrastSpread = contrastSpread,
        overallLum = overallLum,
        meanSat = meanSat,
        p85Sat = p85Sat,
        highSatRatio = highSatRatio,
        warmRatio = warmRatio,
        coolRatio = coolRatio,
        dominantHue = domHue,
    )

    val accent = vibrantCandidate?.takeUnless { isMonochrome }
    val coverage = total.toFloat() / (width * height)
    val largest = analyzedBuckets.maxOf { it.count }.toFloat() / total
    val quality = .35f * (shortEdge / 320f).coerceIn(0f, 1f) + .25f * coverage +
        .25f * (contrastSpread / .35f).coerceAtMost(1f) + .15f * ((1f - largest) / .5f).coerceAtMost(1f)
    val usable = shortEdge >= 160 && coverage >= .90f && largest < .96f &&
        (contrastSpread >= .10f || (p85Sat >= .25f && largest <= .80f)) && quality >= .65f

    return CoverMoodAnalysis(
        dominantHue = dominant.hsl[0],
        dominantSat = dominant.hsl[1],
        dominantLight = dominant.hsl[2],
        accentHue = accent?.hsl?.get(0),
        quality = quality,
        usable = usable,
        shortEdge = shortEdge,
        topLuminance = topLum,
        lowerLuminance = lowerLum,
        overallLuminance = overallLum,
        contrastSpread = contrastSpread,
        mood = mood,
        fromArtwork = true,
        portraitTopLuminance = if (portraitCount > 0) (portraitLumSum / portraitCount).toFloat() else topLum,
    )
}

private fun classifyVisualMood(
    isMonochrome: Boolean,
    contrastSpread: Float,
    overallLum: Float,
    meanSat: Float,
    p85Sat: Float,
    highSatRatio: Float,
    warmRatio: Float,
    coolRatio: Float,
    dominantHue: Float,
): CoverVisualMood {
    if (isMonochrome) {
        return if (contrastSpread >= 0.34f) {
            CoverVisualMood.MONOCHROME_HIGH_CONTRAST
        } else {
            CoverVisualMood.MONOCHROME_SOFT
        }
    }
    if ((p85Sat >= 0.62f || highSatRatio >= 0.16f) && overallLum <= 0.44f) {
        return CoverVisualMood.NEON_CYBER
    }
    if (overallLum <= 0.21f) {
        return CoverVisualMood.DARK_DRAMATIC
    }
    if (warmRatio >= 0.56f || (dominantHue <= 58f && meanSat in 0.14f..0.62f && warmRatio >= coolRatio)) {
        return CoverVisualMood.WARM_RETRO
    }
    if (coolRatio >= 0.54f || (dominantHue in 155f..265f && meanSat <= 0.56f)) {
        return CoverVisualMood.COOL_SERENE
    }
    return CoverVisualMood.VIBRANT_POP
}

private fun missingCover(isLight: Boolean): CoverMoodAnalysis {
    val lum = if (isLight) .92f else .12f
    return CoverMoodAnalysis(
        dominantHue = 0f, dominantSat = 0f, dominantLight = lum,
        topLuminance = lum, lowerLuminance = lum, overallLuminance = lum,
        contrastSpread = 0f, mood = CoverVisualMood.MONOCHROME_SOFT, fromArtwork = false,
    )
}

/** 计算 WCAG 相对亮度对比度（1.0 ~ 21.0）。 */
internal fun computeContrastRatio(a: Color, b: Color): Float {
    fun luminance(c: Color): Float {
        fun linear(x: Float) = if (x <= .04045f) x / 12.92f else ((x + .055f) / 1.055f).pow(2.4f)
        return .2126f * linear(c.red) + .7152f * linear(c.green) + .0722f * linear(c.blue)
    }
    val la = luminance(a)
    val lb = luminance(b)
    return (max(la, lb) + .05f) / (min(la, lb) + .05f)
}

internal fun circularHueDistance(h1: Float, h2: Float): Float {
    val diff = abs(h1 - h2) % 360f
    return min(diff, 360f - diff)
}

internal fun rgbToHsl(r: Double, g: Double, b: Double): FloatArray {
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
