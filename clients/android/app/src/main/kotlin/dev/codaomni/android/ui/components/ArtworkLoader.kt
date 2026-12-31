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
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.dp
import dev.codaomni.android.storage.MediaDiskCache
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.sync.Semaphore
import kotlinx.coroutines.sync.withPermit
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

private val artworkSizes = intArrayOf(96, 160, 256, 512, 768, 1024, 1536)
private data class MemoryKey(val url: String, val referer: String, val size: Int)

object ArtworkCache {
    private const val BROWSER_UA =
        "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/128.0.0.0 Safari/537.36"
    private val memoryCache = object : LruCache<MemoryKey, Bitmap>(
        (Runtime.getRuntime().maxMemory() / 8).coerceIn(8L shl 20, 48L shl 20).toInt(),
    ) {
        override fun sizeOf(key: MemoryKey, value: Bitmap) = value.allocationByteCount
    }
    private val requests = SharedRequests<Bitmap?>(CoroutineScope(SupervisorJob() + Dispatchers.IO))
    private val visible = Semaphore(4)
    private val background = Semaphore(2)
    private const val MAX_FILE = 12L * 1024 * 1024
    private lateinit var disk: MediaDiskCache

    @Synchronized
    fun initialize(cacheDir: File) {
        if (!::disk.isInitialized) disk = MediaDiskCache(File(cacheDir, "artwork"), 96L shl 20)
    }

    fun getCachedBitmap(url: String?, referer: String? = null, size: Int = 1024): Bitmap? =
        url?.let { memoryCache.get(MemoryKey(it, referer.orEmpty(), size)) }

    fun preview(url: String?, referer: String?): Bitmap? {
        if (url.isNullOrBlank()) return null
        for (i in artworkSizes.indices.reversed()) {
            getCachedBitmap(url, referer, artworkSizes[i])?.let { return it }
        }
        return null
    }

    private fun decode(input: java.io.FileInputStream, size: Int, preview: ((Bitmap) -> Unit)?): Bitmap? = input.use {
        val options = BitmapFactory.Options().apply { inJustDecodeBounds = true }
        BitmapFactory.decodeStream(it, null, options)
        if (options.outWidth <= 0 || options.outHeight <= 0) return null
        options.inJustDecodeBounds = false
        val longest = maxOf(options.outWidth, options.outHeight)
        val sample = sampleSize(options.outWidth, options.outHeight, size)
        if (preview != null && maxOf(options.outWidth, options.outHeight) > 320) {
            options.inSampleSize = sampleSize(options.outWidth, options.outHeight, 160)
            it.channel.position(0)
            BitmapFactory.decodeStream(it, null, options)?.let(preview)
        }
        // 二次幂采样后再由解码器缩到目标档位，避免将近两倍边长的原图常驻显存。
        options.inSampleSize = sample
        if (longest / sample > size && size > 0) {
            options.inDensity = longest / sample
            options.inTargetDensity = size
            options.inScaled = true
        }
        it.channel.position(0)
        BitmapFactory.decodeStream(it, null, options)
    }

    private fun load(url: String, referer: String?, size: Int, key: String, preview: ((Bitmap) -> Unit)?): Bitmap? {
        if (url.startsWith("file://", true)) {
            return decode(File(android.net.Uri.parse(url).path ?: return null).inputStream(), size, preview)
        }
        disk.open(key)?.let {
            runCatching { decode(it, size, preview) }.getOrNull()?.let { bitmap -> return bitmap }
            disk.discard(key)
        }
        val conn = (URL(url).openConnection() as HttpURLConnection).apply {
            connectTimeout = 8_000
            readTimeout = 10_000
            useCaches = false
            setRequestProperty("User-Agent", BROWSER_UA)
            if (!referer.isNullOrBlank()) setRequestProperty("Referer", referer)
        }
        try {
            if (conn.responseCode != 200 || conn.contentLengthLong > MAX_FILE) return null
            val entry = disk.begin(key, -1, MAX_FILE) ?: return null
            try {
                conn.inputStream.use { source ->
                    val sink = object : java.io.OutputStream() {
                        override fun write(b: Int) = entry.append(byteArrayOf(b.toByte()), 0, 1)
                        override fun write(b: ByteArray, off: Int, len: Int) = entry.append(b, off, len)
                    }
                    sink.buffered().use { stripEmptyApp1(source, it) }
                }
                if (!entry.seal()) return null
                val decoded = decode(entry.file.inputStream(), size, preview) ?: return null
                if (!conn.getHeaderField("Cache-Control").orEmpty().contains("no-store", true)) entry.publish()
                return decoded
            } finally {
                entry.abort()
            }
        } finally {
            conn.disconnect()
        }
    }

    suspend fun bitmap(
        url: String?,
        referer: String?,
        size: Int,
        playback: Boolean = false,
        wall: Boolean = false,
        onPreview: ((Bitmap) -> Unit)? = null,
    ): Bitmap? {
        if (url.isNullOrBlank()) return null
        val key = MemoryKey(url, referer.orEmpty(), size)
        memoryCache.get(key)?.let { return it }
        // 只有磁盘读写才需要摘要，在共享请求的后台线程计算。
        return requests.await("$size:${url.length}:$url${key.referer}") {
            fun fetch(): Bitmap? = memoryCache.get(key) ?: load(url, referer, size, artworkKey(url, referer, size), onPreview)
                ?.also {
                    it.prepareToDraw()
                    memoryCache.put(key, it)
                }
            try {
                when {
                    playback -> fetch()
                    wall -> background.withPermit { fetch() }
                    else -> visible.withPermit { fetch() }
                }
            } catch (e: CancellationException) {
                throw e
            } catch (_: Exception) {
                null
            }
        }
    }

    suspend fun loadBitmapAndPalette(
        urlString: String?,
        seedKey: String,
        referer: String? = null,
        size: Int = 160,
        playback: Boolean = false,
        onPreview: ((Bitmap) -> Unit)? = null,
    ): Pair<ImageBitmap?, FluidColors> = withContext(Dispatchers.Default) {
        val image = bitmap(urlString, referer, size, playback, onPreview = onPreview)
        image?.asImageBitmap() to (image?.let { extractColors(it, seedKey) } ?: FluidColors.seeded(seedKey))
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
fun rememberCachedArtwork(
    urlString: String?,
    seedKey: String,
    targetDp: Int = 56,
    referer: String? = null,
    wall: Boolean = false,
): ImageBitmap? {
    val px = with(LocalDensity.current) { targetDp.dp.roundToPx() }
    val size = artworkSizes.firstOrNull { it >= px } ?: 1536
    var bmp by remember(urlString, referer, size) {
        mutableStateOf((ArtworkCache.getCachedBitmap(urlString, referer, size)
            ?: ArtworkCache.preview(urlString, referer))?.asImageBitmap())
    }
    LaunchedEffect(urlString, referer, size, seedKey) {
        ArtworkCache.bitmap(urlString, referer, size, wall = wall)?.let { bmp = it.asImageBitmap() }
    }
    return bmp
}
