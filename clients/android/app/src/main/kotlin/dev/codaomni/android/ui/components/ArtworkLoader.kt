// Android 原生异步封面加载、本地插件图标读取、防盗链 Referer 透传与对齐 core/src/color/palette.ts 的四色流光色板提取器。

package dev.codaomni.android.ui.components

import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.util.LruCache
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import java.io.File
import java.net.HttpURLConnection
import java.net.URL
import kotlin.math.abs
import kotlin.math.sqrt

data class FluidColors(
    val primary: Color,
    val secondary: Color,
    val accent: Color,
    val luminance: Float = 0.16f,
    val tertiary: Color = primary,
    val quaternary: Color = secondary,
) {
    companion object {
        fun seeded(seedText: String): FluidColors {
            var hash = -3750763034362895579L
            for (b in seedText.toByteArray(Charsets.UTF_8)) {
                hash = hash xor (b.toLong() and 0xFFL)
                hash *= 1099511628211L
            }
            val hueA = abs(hash % 360).toFloat()
            val hueB = abs((hash ushr 8) % 360).toFloat()
            val hueC = abs((hash ushr 16) % 360).toFloat()
            val hueD = abs((hash ushr 24) % 360).toFloat()
            return FluidColors(
                primary = Color.hsl(hueA, 0.58f, 0.36f),
                secondary = Color.hsl(hueB, 0.56f, 0.28f),
                tertiary = Color.hsl(hueC, 0.54f, 0.26f),
                quaternary = Color.hsl(hueD, 0.48f, 0.20f),
                accent = Color.hsl(hueA, 0.78f, 0.60f),
                luminance = 0.18f,
            )
        }
    }
}

object ArtworkCache {
    private const val BROWSER_UA =
        "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/128.0.0.0 Safari/537.36"
    private val memoryCache = LruCache<String, Bitmap>(160)

    fun getCachedBitmap(urlString: String?): Bitmap? =
        if (urlString.isNullOrBlank()) null else memoryCache.get(urlString)

    fun getCachedImageBitmap(urlString: String?): ImageBitmap? =
        getCachedBitmap(urlString)?.asImageBitmap()

    suspend fun loadBitmapAndPalette(
        urlString: String?,
        seedKey: String,
        referer: String? = null,
    ): Pair<ImageBitmap?, FluidColors> =
        withContext(Dispatchers.IO) {
            if (urlString.isNullOrBlank()) {
                return@withContext (null to FluidColors.seeded(seedKey))
            }
            memoryCache.get(urlString)?.let { cached ->
                return@withContext (cached.asImageBitmap() to extractColors(cached, seedKey))
            }
            val downloaded = runCatching {
                if (urlString.startsWith("file://", ignoreCase = true)) {
                    val file = File(urlString.removePrefix("file://"))
                    if (!file.isFile) return@runCatching null
                    return@runCatching BitmapFactory.decodeFile(file.absolutePath)
                }
                val conn = (URL(urlString).openConnection() as HttpURLConnection).apply {
                    connectTimeout = 8_000
                    readTimeout = 10_000
                    setRequestProperty("User-Agent", BROWSER_UA)
                    if (!referer.isNullOrBlank()) {
                        setRequestProperty("Referer", referer)
                    }
                }
                try {
                    if (conn.responseCode !in 200..299) return@runCatching null
                    val bytes = conn.inputStream.use { it.readBytes() }
                    BitmapFactory.decodeByteArray(bytes, 0, bytes.size)
                } finally {
                    conn.disconnect()
                }
            }.getOrNull() ?: return@withContext (null to FluidColors.seeded(seedKey))

            memoryCache.put(urlString, downloaded)
            downloaded.asImageBitmap() to extractColors(downloaded, seedKey)
        }

    /** 1:1 对齐 core/src/color/palette.ts：4-bit 桶量化 + 饱和度/中间亮度鲜活加权 + RGB 距离 >= 42 去重。 */
    private fun extractColors(bitmap: Bitmap, seedKey: String): FluidColors {
        val scaled = Bitmap.createScaledBitmap(bitmap, 28, 28, true)
        val buckets = HashMap<Int, DoubleArray>()
        var weightedLum = 0.0
        var totalLumWeight = 0.0
        for (y in 0 until 28) {
            val rowWeight = if (y >= 10) 1.3 else 0.85
            for (x in 0 until 28) {
                val px = scaled.getPixel(x, y)
                val r = ((px shr 16) and 0xFF).toDouble()
                val g = ((px shr 8) and 0xFF).toDouble()
                val b = (px and 0xFF).toDouble()
                weightedLum += (0.2126 * r + 0.7152 * g + 0.0722 * b) / 255.0 * rowWeight
                totalLumWeight += rowWeight
                val key = (((r.toInt() shr 4) shl 8) or ((g.toInt() shr 4) shl 4) or (b.toInt() shr 4))
                val arr = buckets.getOrPut(key) { DoubleArray(4) }
                arr[0] += r
                arr[1] += g
                arr[2] += b
                arr[3] += 1.0
            }
        }
        val avgLum = if (totalLumWeight > 0.0) (weightedLum / totalLumWeight).toFloat().coerceIn(0f, 1f) else 0.16f

        data class Cand(val r: Double, val g: Double, val b: Double, val score: Double)
        val cands = buckets.values.map { arr ->
            val r = arr[0] / arr[3]
            val g = arr[1] / arr[3]
            val b = arr[2] / arr[3]
            val hsl = rgbToHsl(r, g, b)
            val vibrancy = (0.35 + hsl[1] * 1.45) * (1.0 - abs(hsl[2] - 0.45))
            Cand(r, g, b, arr[3] * maxOf(0.15, vibrancy))
        }.sortedByDescending { it.score }

        val picked = ArrayList<Cand>(4)
        for (c in cands) {
            if (picked.size >= 4) break
            val tooClose = picked.any { p ->
                val dr = p.r - c.r
                val dg = p.g - c.g
                val db = p.b - c.b
                sqrt(dr * dr + dg * dg + db * db) < 42.0
            }
            if (!tooClose) picked.add(c)
        }
        if (picked.isEmpty()) return FluidColors.seeded(seedKey).copy(luminance = avgLum)
        while (picked.size < 4) {
            val base = rgbToHsl(picked[0].r, picked[0].g, picked[0].b)
            val shifted = hslToRgb((base[0] + 0.09 * picked.size) % 1.0, base[1].coerceIn(0.28, 0.75), 0.30)
            picked.add(Cand(shifted[0], shifted[1], shifted[2], 1.0))
        }

        fun tune(c: Cand, targetL: Double, minSat: Double = 0.30): Color {
            val hsl = rgbToHsl(c.r, c.g, c.b)
            val s = if (hsl[1] < 0.08) hsl[1] else maxOf(hsl[1] * 1.22, minSat).coerceIn(0.18, 0.84)
            val l = (hsl[2] * 0.55 + targetL * 0.45).coerceIn(0.16, 0.54)
            val rgb = hslToRgb(hsl[0], s, l)
            return Color((rgb[0] / 255.0).toFloat(), (rgb[1] / 255.0).toFloat(), (rgb[2] / 255.0).toFloat(), 1f)
        }

        val accentHsl = rgbToHsl(picked[0].r, picked[0].g, picked[0].b)
        val accentRgb = hslToRgb(accentHsl[0], maxOf(accentHsl[1], 0.58).coerceIn(0.58, 0.90), accentHsl[2].coerceIn(0.52, 0.66))
        return FluidColors(
            primary = tune(picked[0], 0.38, 0.36),
            secondary = tune(picked[1], 0.32, 0.34),
            tertiary = tune(picked[2], 0.28, 0.32),
            quaternary = tune(picked[3], 0.22, 0.24),
            accent = Color((accentRgb[0] / 255.0).toFloat(), (accentRgb[1] / 255.0).toFloat(), (accentRgb[2] / 255.0).toFloat(), 1f),
            luminance = avgLum,
        )
    }

    private fun rgbToHsl(r: Double, g: Double, b: Double): DoubleArray {
        val rn = r / 255.0
        val gn = g / 255.0
        val bn = b / 255.0
        val max = maxOf(rn, gn, bn)
        val min = minOf(rn, gn, bn)
        val l = (max + min) / 2.0
        if (max == min) return doubleArrayOf(0.0, 0.0, l)
        val d = max - min
        val s = if (l > 0.5) d / (2.0 - max - min) else d / (max + min)
        val h = when (max) {
            rn -> ((gn - bn) / d + (if (gn < bn) 6.0 else 0.0)) / 6.0
            gn -> ((bn - rn) / d + 2.0) / 6.0
            else -> ((rn - gn) / d + 4.0) / 6.0
        }
        return doubleArrayOf(h, s, l)
    }

    private fun hslToRgb(h: Double, s: Double, l: Double): DoubleArray {
        if (s == 0.0) return doubleArrayOf(l * 255.0, l * 255.0, l * 255.0)
        fun hue2rgb(p: Double, q: Double, tIn: Double): Double {
            var t = tIn
            if (t < 0.0) t += 1.0
            if (t > 1.0) t -= 1.0
            return when {
                t < 1.0 / 6.0 -> p + (q - p) * 6.0 * t
                t < 1.0 / 2.0 -> q
                t < 2.0 / 3.0 -> p + (q - p) * (2.0 / 3.0 - t) * 6.0
                else -> p
            }
        }
        val q = if (l < 0.5) l * (1.0 + s) else l + s - l * s
        val p = 2.0 * l - q
        return doubleArrayOf(
            hue2rgb(p, q, h + 1.0 / 3.0) * 255.0,
            hue2rgb(p, q, h) * 255.0,
            hue2rgb(p, q, h - 1.0 / 3.0) * 255.0,
        )
    }
}

/** 同步首帧命中内存缓存的封面加载器：返回详情页或切 Tab 时零灰块闪烁。 */
@Composable
fun rememberCachedArtwork(urlString: String?, seedKey: String, referer: String? = null): ImageBitmap? {
    var bmp by remember(urlString) { mutableStateOf(ArtworkCache.getCachedImageBitmap(urlString)) }
    LaunchedEffect(urlString, referer) {
        if (bmp == null && !urlString.isNullOrBlank()) {
            bmp = ArtworkCache.loadBitmapAndPalette(urlString, seedKey, referer).first
        }
    }
    return bmp
}
