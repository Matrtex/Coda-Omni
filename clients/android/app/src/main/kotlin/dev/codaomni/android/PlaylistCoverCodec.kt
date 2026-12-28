// Android 端歌单自选封面解码与重编码器：边界防 OOM 解码、1:1 居中裁剪缩放（<=512px）、去元数据 JPEG 压缩与渲染缓存。
package dev.codaomni.android

import android.graphics.Bitmap
import android.graphics.BitmapFactory
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import dev.codaomni.shared.PlaylistCoverImage
import dev.codaomni.shared.PlaylistCoverValidator
import java.io.ByteArrayOutputStream
import java.io.InputStream
import java.util.Base64
import java.util.LinkedHashMap

internal object PlaylistCoverCodec {
    private const val MAX_INPUT_BYTES = 16 * 1024 * 1024
    private const val MAX_INPUT_EDGE = 8192
    private const val MAX_INPUT_PIXELS = 16L * 1024 * 1024
    private val JPEG_QUALITIES = intArrayOf(88, 80, 72, 62, 52, 42)
    private val CANDIDATE_SIDES = intArrayOf(PlaylistCoverValidator.MAX_DIMENSION, 384, 256, 192)

    private val bitmapCache = object : LinkedHashMap<String, ImageBitmap>(32, 0.75f, true) {
        override fun removeEldestEntry(eldest: MutableMap.MutableEntry<String, ImageBitmap>?): Boolean = size > 32
    }

    fun processLocalCoverStream(input: InputStream): PlaylistCoverImage {
        val baos = ByteArrayOutputStream()
        val buf = ByteArray(8192)
        while (true) {
            val n = input.read(buf)
            if (n < 0) break
            require(baos.size() + n <= MAX_INPUT_BYTES) { "所选图片文件超过 16 MiB 上限" }
            baos.write(buf, 0, n)
        }
        return processLocalCoverBytes(baos.toByteArray())
    }

    private fun hasSupportedImageHeader(b: ByteArray): Boolean {
        if (b.size < 12) return false
        val b0 = b[0].toInt() and 0xFF
        val b1 = b[1].toInt() and 0xFF
        val b2 = b[2].toInt() and 0xFF
        val b3 = b[3].toInt() and 0xFF
        if (b0 == 0x89 && b1 == 0x50 && b2 == 0x4E && b3 == 0x47 &&
            b[4].toInt() == 0x0D && b[5].toInt() == 0x0A && b[6].toInt() == 0x1A && b[7].toInt() == 0x0A
        ) return true
        if (b0 == 0xFF && b1 == 0xD8 && b2 == 0xFF) return true
        if (b0 == 0x52 && b1 == 0x49 && b2 == 0x46 && b3 == 0x46 &&
            b[8].toInt() == 0x57 && b[9].toInt() == 0x45 && b[10].toInt() == 0x42 && b[11].toInt() == 0x50
        ) return true
        if (b0 == 0x42 && b1 == 0x4D) return true
        if (b0 == 0x47 && b1 == 0x49 && b2 == 0x46 && b3 == 0x38) return true
        if (b[4].toInt() == 0x66 && b[5].toInt() == 0x74 && b[6].toInt() == 0x79 && b[7].toInt() == 0x70) return true
        return false
    }

    fun processLocalCoverBytes(rawBytes: ByteArray): PlaylistCoverImage {
        require(rawBytes.isNotEmpty()) { "所选图片文件为空" }
        require(rawBytes.size <= MAX_INPUT_BYTES) { "所选图片文件超过 16 MiB 上限" }
        require(hasSupportedImageHeader(rawBytes)) { "图片格式不受支持或文件已损坏" }

        val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
        BitmapFactory.decodeByteArray(rawBytes, 0, rawBytes.size, bounds)
        val rawW = bounds.outWidth
        val rawH = bounds.outHeight
        require(rawW > 0 && rawH > 0) { "图片格式不受支持或文件已损坏" }
        require(maxOf(rawW, rawH) <= MAX_INPUT_EDGE && rawW.toLong() * rawH.toLong() <= MAX_INPUT_PIXELS) {
            "图片尺寸超出安全解码上限"
        }

        var sample = 1
        while (minOf(rawW / (sample * 2), rawH / (sample * 2)) >= PlaylistCoverValidator.MAX_DIMENSION) {
            sample *= 2
        }
        val decodeOpts = BitmapFactory.Options().apply {
            inSampleSize = sample
            inPreferredConfig = Bitmap.Config.ARGB_8888
        }
        val decoded = BitmapFactory.decodeByteArray(rawBytes, 0, rawBytes.size, decodeOpts)
            ?: throw IllegalArgumentException("无法解码所选图片，文件可能已损坏")
        try {
            val w = decoded.width
            val h = decoded.height
            val cropSide = minOf(w, h)
            require(cropSide > 0) { "图片尺寸无效" }
            val cropped = if (w == h) {
                decoded
            } else {
                Bitmap.createBitmap(decoded, (w - cropSide) / 2, (h - cropSide) / 2, cropSide, cropSide)
            }
            try {
                val seen = HashSet<Int>()
                for (limit in CANDIDATE_SIDES) {
                    val side = minOf(cropSide, limit)
                    if (side < 1 || !seen.add(side)) continue
                    val target = if (side == cropped.width) {
                        cropped
                    } else {
                        Bitmap.createScaledBitmap(cropped, side, side, true)
                    }
                    try {
                        for (q in JPEG_QUALITIES) {
                            val out = ByteArrayOutputStream()
                            val ok = target.compress(Bitmap.CompressFormat.JPEG, q, out)
                            if (!ok) continue
                            val encoded = out.toByteArray()
                            if (encoded.size <= PlaylistCoverValidator.MAX_BYTES) {
                                val cover = PlaylistCoverImage(
                                    mimeType = "image/jpeg",
                                    width = target.width,
                                    height = target.height,
                                    dataBase64 = Base64.getEncoder().encodeToString(encoded),
                                )
                                return PlaylistCoverValidator.validate(cover).first
                            }
                        }
                    } finally {
                        if (target !== cropped) target.recycle()
                    }
                }
                throw IllegalArgumentException("封面压缩后仍超过 128 KiB 限制，请换用更简洁的图片")
            } finally {
                if (cropped !== decoded) cropped.recycle()
            }
        } finally {
            decoded.recycle()
        }
    }

    fun decodeForDisplay(cover: PlaylistCoverImage?): ImageBitmap? {
        if (cover == null) return null
        val key = "${cover.mimeType}:${cover.dataBase64.hashCode()}:${cover.dataBase64.length}"
        synchronized(bitmapCache) {
            bitmapCache[key]?.let { return it }
        }
        return runCatching {
            val bytes = PlaylistCoverValidator.decodeBase64Strict(cover.dataBase64)
            val bmp = BitmapFactory.decodeByteArray(bytes, 0, bytes.size) ?: return null
            val img = bmp.asImageBitmap()
            synchronized(bitmapCache) { bitmapCache[key] = img }
            img
        }.getOrNull()
    }
}
