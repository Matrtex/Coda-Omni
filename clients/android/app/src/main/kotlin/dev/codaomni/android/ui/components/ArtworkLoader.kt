// Android 原生异步封面加载、内存缓存与四色流光色板提取器（零三方图片框架）。

package dev.codaomni.android.ui.components

import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.util.LruCache
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import java.net.HttpURLConnection
import java.net.URL
import kotlin.math.abs

data class FluidColors(
    val primary: Color,
    val secondary: Color,
    val accent: Color,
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
            return FluidColors(
                primary = Color.hsl(hueA, 0.48f, 0.28f),
                secondary = Color.hsl(hueB, 0.44f, 0.16f),
                accent = Color.hsl(hueA, 0.78f, 0.60f),
            )
        }
    }
}

object ArtworkCache {
    private val memoryCache = LruCache<String, Bitmap>(48)

    fun getCachedBitmap(urlString: String?): Bitmap? =
        if (urlString.isNullOrBlank()) null else memoryCache.get(urlString)

    suspend fun loadBitmapAndPalette(urlString: String?, seedKey: String): Pair<ImageBitmap?, FluidColors> =
        withContext(Dispatchers.IO) {
            if (urlString.isNullOrBlank()) {
                return@withContext (null to FluidColors.seeded(seedKey))
            }
            memoryCache.get(urlString)?.let { cached ->
                return@withContext (cached.asImageBitmap() to extractColors(cached, seedKey))
            }
            val downloaded = runCatching {
                val conn = (URL(urlString).openConnection() as HttpURLConnection).apply {
                    connectTimeout = 8_000
                    readTimeout = 10_000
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

    private fun extractColors(bitmap: Bitmap, seedKey: String): FluidColors {
        val scaled = Bitmap.createScaledBitmap(bitmap, 16, 16, true)
        val buckets = HashMap<Int, DoubleArray>()
        for (y in 0 until 16) {
            for (x in 0 until 16) {
                val px = scaled.getPixel(x, y)
                val r = ((px shr 16) and 0xFF) / 255.0
                val g = ((px shr 8) and 0xFF) / 255.0
                val b = (px and 0xFF) / 255.0
                val maxC = maxOf(r, g, b)
                val minC = minOf(r, g, b)
                val lum = (maxC + minC) / 2.0
                if (lum < 0.08 || lum > 0.94) continue
                val sat = maxC - minC
                val key = (((r * 5).toInt()) shl 8) or (((g * 5).toInt()) shl 4) or (b * 5).toInt()
                val w = 1.0 + sat * 2.5
                val arr = buckets.getOrPut(key) { DoubleArray(4) }
                arr[0] += r * w
                arr[1] += g * w
                arr[2] += b * w
                arr[3] += w
            }
        }
        val sorted = buckets.values.sortedByDescending { it[3] }
        val top1 = sorted.firstOrNull() ?: return FluidColors.seeded(seedKey)
        val top2 = sorted.getOrNull(1) ?: top1
        fun toColor(b: DoubleArray, scale: Double): Color {
            val w = maxOf(b[3], 0.001)
            return Color(
                red = minOf(1.0, (b[0] / w) * scale).toFloat(),
                green = minOf(1.0, (b[1] / w) * scale).toFloat(),
                blue = minOf(1.0, (b[2] / w) * scale).toFloat(),
            )
        }
        return FluidColors(
            primary = toColor(top1, 0.58),
            secondary = toColor(top2, 0.36),
            accent = toColor(top1, 1.05),
        )
    }
}
