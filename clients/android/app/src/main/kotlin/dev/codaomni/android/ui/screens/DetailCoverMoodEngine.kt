// 封面色彩与视觉情绪纯本地智能分析引擎：提取主色调、点睛色、明暗分布、饱和度结构与语种长度特征。

package dev.codaomni.android.ui.screens

import androidx.compose.runtime.Immutable
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asAndroidBitmap
import androidx.compose.ui.graphics.lerp
import dev.codaomni.android.ui.components.AdaptiveContrast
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

internal enum class TitleScript {
    LATIN,
    CJK,
    MIXED,
    OTHER,
}

internal enum class TitleLanguage { CHINESE, LATIN, JAPANESE, KOREAN, MIXED, OTHER }

@Immutable
internal data class TitleTextProfile(
    val normalized: String,
    val script: TitleScript,
    val visualLength: Float,
    val wordCount: Int,
    val words: List<String>,
    val hasSlashOrSymbol: Boolean,
    val badgeFriendly: Boolean,
    val dualLineFriendly: Boolean,
    val verticalCjkFriendly: Boolean,
    val language: TitleLanguage = TitleLanguage.OTHER,
)

@Immutable
internal data class CoverMoodAnalysis(
    val dominantColor: Color,
    val dominantHue: Float,
    val dominantSat: Float,
    val dominantLight: Float,
    val accentColor: Color,
    val accentHue: Float,
    val accentSat: Float,
    val topLuminance: Float,
    val lowerLuminance: Float,
    val overallLuminance: Float,
    val contrastSpread: Float,
    val meanSaturation: Float,
    val p85Saturation: Float,
    val highSatRatio: Float,
    val warmRatio: Float,
    val coolRatio: Float,
    val mood: CoverVisualMood,
    val fromArtwork: Boolean,
    val portraitTopLuminance: Float = topLuminance,
)

/** 黑白高反差与赛博场景下精选的克制编辑点睛色库（涵盖 Nirvana 琥珀金、电光青、品红霓虹、朱砂红、酸柠绿、钴蓝）。 */
private val CURATED_MONO_ACCENTS = listOf(
    Color(0xFFF4C14B),
    Color(0xFF39E6FF),
    Color(0xFFFF4D6D),
    Color(0xFFFF7A45),
    Color(0xFFC8F34A),
    Color(0xFF6BA6FF),
    Color(0xFFE6A8FF),
    Color(0xFFFFD166),
)

/** 稳定 64 位 FNV-1a 哈希：跨进程与跨设备确定性映射同一对象。 */
internal fun fnv1a64(input: String): Long {
    var hash = -3750763034362895579L
    for (byte in input.toByteArray(Charsets.UTF_8)) {
        hash = (hash xor (byte.toLong() and 0xFFL)) * 1099511628211L
    }
    return hash
}

internal fun positiveIndex(hash: Long, size: Int): Int {
    if (size <= 1) return 0
    val masked = hash and Long.MAX_VALUE
    return (masked % size.toLong()).toInt()
}

/** 分析标题语种、视觉宽度、词数与构图适配能力。 */
internal fun analyzeTitleText(title: String): TitleTextProfile {
    val trimmed = title.trim().replace(Regex("\\s+"), " ")
    if (trimmed.isEmpty()) {
        return TitleTextProfile(
            normalized = "",
            script = TitleScript.OTHER,
            visualLength = 0f,
            wordCount = 0,
            words = emptyList(),
            hasSlashOrSymbol = false,
            badgeFriendly = false,
            dualLineFriendly = false,
            verticalCjkFriendly = false,
        )
    }

    var latinCount = 0
    var cjkCount = 0
    var kana = false
    var hangul = false
    var visualLength = 0f
    var hasSymbol = false

    for (ch in trimmed) {
        when {
            Character.UnicodeScript.of(ch.code) == Character.UnicodeScript.LATIN -> {
                latinCount++
                visualLength += 1.0f
            }
            ch.isCjkGlyph() -> {
                cjkCount++
                if (ch.code in 0x3040..0x30FF) kana = true
                if (ch.code in 0xAC00..0xD7AF) hangul = true
                visualLength += 1.75f
            }
            ch.isDigit() -> {
                visualLength += 1.0f
            }
            ch == '/' || ch == '&' || ch == '+' || ch == '!' || ch == '-' -> {
                hasSymbol = true
                visualLength += 0.85f
            }
            ch.isWhitespace() -> visualLength += 0.5f
            else -> visualLength += 1.0f
        }
    }

    val script = when {
        cjkCount > 0 && latinCount > 0 -> TitleScript.MIXED
        cjkCount > 0 -> TitleScript.CJK
        latinCount > 0 -> TitleScript.LATIN
        else -> TitleScript.OTHER
    }

    val words = trimmed.split(' ').filter { it.isNotBlank() }
    val badgeFriendly = when (script) {
        TitleScript.LATIN -> trimmed.length in 7..26 && words.size in 2..4
        TitleScript.CJK -> cjkCount in 4..10
        TitleScript.MIXED -> visualLength in 8f..24f
        TitleScript.OTHER -> false
    }
    val dualLineFriendly = when (script) {
        TitleScript.LATIN -> words.size in 2..4 && trimmed.length <= 28
        TitleScript.CJK -> cjkCount in 4..10
        TitleScript.MIXED -> words.size >= 2 && visualLength <= 26f
        TitleScript.OTHER -> words.size >= 2
    }
    val verticalCjkFriendly = script == TitleScript.CJK && cjkCount in 2..6 && trimmed.length <= 7

    return TitleTextProfile(
        normalized = trimmed,
        script = script,
        visualLength = visualLength,
        wordCount = words.size,
        words = words,
        hasSlashOrSymbol = hasSymbol,
        badgeFriendly = badgeFriendly,
        dualLineFriendly = dualLineFriendly,
        verticalCjkFriendly = verticalCjkFriendly,
        language = when {
            script == TitleScript.MIXED || (kana && hangul) -> TitleLanguage.MIXED
            kana -> TitleLanguage.JAPANESE
            hangul -> TitleLanguage.KOREAN
            script == TitleScript.CJK -> TitleLanguage.CHINESE
            script == TitleScript.LATIN -> TitleLanguage.LATIN
            else -> TitleLanguage.OTHER
        },
    )
}

internal fun Char.isCjkGlyph(): Boolean {
    val code = this.code
    return code in 0x4E00..0x9FFF ||
        code in 0x3400..0x4DBF ||
        code in 0x3040..0x30FF ||
        code in 0xAC00..0xD7AF
}

/** 从 Compose ImageBitmap 轻量提取封面主色、点睛色、明暗与视觉情绪。 */
internal fun analyzeCoverMood(
    artwork: ImageBitmap?,
    seedKey: String,
    isLight: Boolean,
): CoverMoodAnalysis {
    if (artwork == null) return seededCoverMood(seedKey, isLight)
    val bmp = runCatching { artwork.asAndroidBitmap() }.getOrNull()
        ?: return seededCoverMood(seedKey, isLight)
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
    return analyzeCoverPixels(samplePixels, steps, steps, seedKey, isLight)
}

/** 纯像素网格分析入口（O(N) 轻量采样，便于单测直接注入合成封面矩阵验证）。 */
internal fun analyzeCoverPixels(
    pixels: IntArray,
    width: Int,
    height: Int,
    seedKey: String,
    isLight: Boolean,
): CoverMoodAnalysis {
    if (pixels.isEmpty() || width <= 0 || height <= 0) return seededCoverMood(seedKey, isLight)
    val total = min(pixels.size, width * height)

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

    val lumaValues = FloatArray(total)
    val satValues = FloatArray(total)
    // 4-bit 量化色桶：存储 [weightedR, weightedG, weightedB, weight, rawCount]
    val buckets = HashMap<Int, DoubleArray>(64)

    for (i in 0 until total) {
        val gy = i / width
        val argb = pixels[i]
        val r = ((argb shr 16) and 0xFF).toDouble()
        val g = ((argb shr 8) and 0xFF).toDouble()
        val b = (argb and 0xFF).toDouble()
        val lum = ((0.2126 * r + 0.7152 * g + 0.0722 * b) / 255.0).toFloat()
        val hsl = rgbToHsl(r, g, b)
        val hue = hsl[0]
        val sat = hsl[1]

        lumaValues[i] = lum
        satValues[i] = sat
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

    lumaValues.sort()
    satValues.sort()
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
        val color: Color,
        val hsl: FloatArray,
        val domScore: Double,
        val accentScore: Double,
        val count: Double,
    )

    val analyzedBuckets = buckets.values.map { arr ->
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
            color = Color(r.toInt().coerceIn(0, 255), g.toInt().coerceIn(0, 255), b.toInt().coerceIn(0, 255)),
            hsl = hsl,
            domScore = domScore,
            accentScore = accentScore,
            count = arr[4],
        )
    }

    val dominant = analyzedBuckets.maxByOrNull { it.domScore }
        ?: return seededCoverMood(seedKey, isLight)

    // 优先寻找与主色具有色相区分度的高饱和点睛色；黑白低饱和封面回落到确定性精选点睛色。
    val domHue = dominant.hsl[0]
    val vibrantCandidate = analyzedBuckets
        .filter { it.hsl[1] >= 0.28f && it.hsl[2] in 0.20f..0.82f }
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

    val seedHash = fnv1a64(seedKey)
    val rawAccent = when {
        isMonochrome -> CURATED_MONO_ACCENTS[positiveIndex(seedHash, CURATED_MONO_ACCENTS.size)]
        vibrantCandidate != null -> {
            Color.hsl(
                hue = vibrantCandidate.hsl[0],
                saturation = vibrantCandidate.hsl[1].coerceIn(0.62f, 0.92f),
                lightness = vibrantCandidate.hsl[2].coerceIn(0.46f, 0.68f),
            )
        }
        else -> {
            val compHue = (domHue + 162f) % 360f
            Color.hsl(compHue, 0.72f, 0.58f)
        }
    }
    val accentHsl = rgbToHsl(rawAccent.red * 255.0, rawAccent.green * 255.0, rawAccent.blue * 255.0)

    return CoverMoodAnalysis(
        dominantColor = dominant.color,
        dominantHue = dominant.hsl[0],
        dominantSat = dominant.hsl[1],
        dominantLight = dominant.hsl[2],
        accentColor = rawAccent,
        accentHue = accentHsl[0],
        accentSat = accentHsl[1],
        topLuminance = topLum,
        lowerLuminance = lowerLum,
        overallLuminance = overallLum,
        contrastSpread = contrastSpread,
        meanSaturation = meanSat,
        p85Saturation = p85Sat,
        highSatRatio = highSatRatio,
        warmRatio = warmRatio,
        coolRatio = coolRatio,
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

internal fun seededCoverMood(seedKey: String, isLight: Boolean): CoverMoodAnalysis {
    val hash = fnv1a64(seedKey)
    val hue = (positiveIndex(hash, 360)).toFloat()
    val moods = CoverVisualMood.entries
    val mood = moods[positiveIndex(hash ushr 12, moods.size)]
    val sat = when (mood) {
        CoverVisualMood.MONOCHROME_HIGH_CONTRAST, CoverVisualMood.MONOCHROME_SOFT -> 0.04f
        CoverVisualMood.NEON_CYBER -> 0.72f
        CoverVisualMood.WARM_RETRO -> 0.38f
        CoverVisualMood.COOL_SERENE -> 0.32f
        CoverVisualMood.VIBRANT_POP -> 0.52f
        CoverVisualMood.DARK_DRAMATIC -> 0.24f
    }
    val light = when {
        mood == CoverVisualMood.DARK_DRAMATIC -> 0.16f
        mood == CoverVisualMood.MONOCHROME_HIGH_CONTRAST -> if (isLight) 0.34f else 0.18f
        else -> if (isLight) 0.44f else 0.24f
    }
    val domColor = Color.hsl(hue, sat, light)
    val accentColor = if (sat < 0.10f) {
        CURATED_MONO_ACCENTS[positiveIndex(hash ushr 5, CURATED_MONO_ACCENTS.size)]
    } else {
        Color.hsl((hue + 158f) % 360f, 0.78f, 0.60f)
    }
    val accentHsl = rgbToHsl(accentColor.red * 255.0, accentColor.green * 255.0, accentColor.blue * 255.0)
    val lum = AdaptiveContrast.computeRelativeLuminance(domColor)
    return CoverMoodAnalysis(
        dominantColor = domColor,
        dominantHue = hue,
        dominantSat = sat,
        dominantLight = light,
        accentColor = accentColor,
        accentHue = accentHsl[0],
        accentSat = accentHsl[1],
        topLuminance = lum,
        lowerLuminance = lum,
        overallLuminance = lum,
        contrastSpread = if (mood == CoverVisualMood.MONOCHROME_HIGH_CONTRAST) 0.56f else 0.30f,
        meanSaturation = sat,
        p85Saturation = sat,
        highSatRatio = if (mood == CoverVisualMood.NEON_CYBER) 0.28f else 0.04f,
        warmRatio = if (mood == CoverVisualMood.WARM_RETRO) 0.72f else 0.25f,
        coolRatio = if (mood == CoverVisualMood.COOL_SERENE) 0.72f else 0.25f,
        mood = mood,
        fromArtwork = false,
    )
}

/** 计算 WCAG 相对亮度对比度（1.0 ~ 21.0）。 */
internal fun computeContrastRatio(a: Color, b: Color): Float {
    val la = AdaptiveContrast.computeRelativeLuminance(a)
    val lb = AdaptiveContrast.computeRelativeLuminance(b)
    val lighter = max(la, lb)
    val darker = min(la, lb)
    return (lighter + 0.05f) / (darker + 0.05f)
}

/** 微调点缀色明度以确保在画布背景上具备清晰对比度，同时保持鲜明色相。 */
internal fun tuneAccentForBackdrop(
    accent: Color,
    backdrop: Color,
    minContrast: Float = 3.4f,
): Color {
    if (computeContrastRatio(accent, backdrop) >= minContrast) return accent
    val hsl = rgbToHsl(accent.red * 255.0, accent.green * 255.0, accent.blue * 255.0)
    val backdropLum = AdaptiveContrast.computeRelativeLuminance(backdrop)
    val stepLight = if (backdropLum < 0.45f) {
        Color.hsl(hsl[0], hsl[1].coerceIn(0.68f, 0.94f), 0.66f)
    } else {
        Color.hsl(hsl[0], hsl[1].coerceIn(0.70f, 0.92f), 0.34f)
    }
    if (computeContrastRatio(stepLight, backdrop) >= minContrast) return stepLight
    return lerp(stepLight, if (backdropLum < 0.45f) Color.White else Color(0xFF101218), 0.32f)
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
