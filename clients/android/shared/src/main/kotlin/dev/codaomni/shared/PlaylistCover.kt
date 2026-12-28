// Android 共享歌单自选封面（coverImage）模型与协议校验：严格 Base64、魔数与尺寸核对、128 KiB 单图与 4 MiB 总量限制。
package dev.codaomni.shared

import org.json.JSONObject
import java.util.Base64
import java.util.Locale

data class PlaylistCoverImage(
    val mimeType: String,
    val width: Int,
    val height: Int,
    val dataBase64: String,
)

object PlaylistCoverValidator {
    const val MAX_DIMENSION = 512
    const val MAX_BYTES = 128 * 1024
    const val TOTAL_MAX_BYTES = 4 * 1024 * 1024

    private val ALLOWED_MIMES = setOf("image/jpeg", "image/png", "image/webp")
    private val BASE64_REGEX = Regex("^[A-Za-z0-9+/]+={0,2}$")

    fun decodeBase64Strict(raw: String): ByteArray {
        require(raw.isNotEmpty() && raw.length % 4 == 0 && BASE64_REGEX.matches(raw)) {
            "歌单封面 dataBase64 编码非法"
        }
        val pad = when {
            raw.endsWith("==") -> 2
            raw.endsWith("=") -> 1
            else -> 0
        }
        val est = (raw.length / 4) * 3 - pad
        require(est in 1..MAX_BYTES) { "单张歌单封面体积超出限制（最大 128 KiB）" }
        val bytes = try {
            Base64.getDecoder().decode(raw)
        } catch (_: IllegalArgumentException) {
            throw IllegalArgumentException("歌单封面 Base64 解码失败")
        }
        require(bytes.size == est && bytes.size <= MAX_BYTES) { "歌单封面 Base64 字节长度不一致" }
        return bytes
    }

    private fun u8(b: ByteArray, i: Int): Int = b[i].toInt() and 0xFF
    private fun u16BE(b: ByteArray, i: Int): Int = (u8(b, i) shl 8) or u8(b, i + 1)
    private fun u32BE(b: ByteArray, i: Int): Int =
        (u8(b, i) shl 24) or (u8(b, i + 1) shl 16) or (u8(b, i + 2) shl 8) or u8(b, i + 3)
    private fun u16LE(b: ByteArray, i: Int): Int = u8(b, i) or (u8(b, i + 1) shl 8)
    private fun u24LE(b: ByteArray, i: Int): Int = u8(b, i) or (u8(b, i + 1) shl 8) or (u8(b, i + 2) shl 16)

    fun probeImageDimensions(bytes: ByteArray, mimeType: String): Pair<Int, Int>? = when (mimeType) {
        "image/png" -> {
            if (bytes.size < 24 ||
                u8(bytes, 0) != 0x89 || u8(bytes, 1) != 0x50 || u8(bytes, 2) != 0x4E || u8(bytes, 3) != 0x47 ||
                u8(bytes, 4) != 0x0D || u8(bytes, 5) != 0x0A || u8(bytes, 6) != 0x1A || u8(bytes, 7) != 0x0A ||
                u8(bytes, 12) != 0x49 || u8(bytes, 13) != 0x48 || u8(bytes, 14) != 0x44 || u8(bytes, 15) != 0x52
            ) null else {
                val w = u32BE(bytes, 16)
                val h = u32BE(bytes, 20)
                if (w > 0 && h > 0) w to h else null
            }
        }
        "image/jpeg" -> {
            if (bytes.size < 4 || u8(bytes, 0) != 0xFF || u8(bytes, 1) != 0xD8) {
                null
            } else {
                var i = 2
                var found: Pair<Int, Int>? = null
                while (i + 3 < bytes.size) {
                    if (u8(bytes, i) != 0xFF) break
                    while (i < bytes.size && u8(bytes, i) == 0xFF) i++
                    if (i >= bytes.size) break
                    val marker = u8(bytes, i++)
                    if (marker == 0xD9 || marker == 0xDA) break
                    if (marker == 0x01 || marker in 0xD0..0xD7) continue
                    if (i + 2 > bytes.size) break
                    val segLen = u16BE(bytes, i)
                    if (segLen < 2 || i + segLen > bytes.size) break
                    if (marker in 0xC0..0xC3 || marker in 0xC5..0xC7 || marker in 0xC9..0xCB || marker in 0xCD..0xCF) {
                        if (segLen >= 7) {
                            val h = u16BE(bytes, i + 3)
                            val w = u16BE(bytes, i + 5)
                            if (w > 0 && h > 0) found = w to h
                        }
                        break
                    }
                    i += segLen
                }
                found
            }
        }
        "image/webp" -> {
            if (bytes.size < 30 ||
                u8(bytes, 0) != 0x52 || u8(bytes, 1) != 0x49 || u8(bytes, 2) != 0x46 || u8(bytes, 3) != 0x46 ||
                u8(bytes, 8) != 0x57 || u8(bytes, 9) != 0x45 || u8(bytes, 10) != 0x42 || u8(bytes, 11) != 0x50
            ) null else {
                val chunk = String(bytes, 12, 4, Charsets.US_ASCII)
                when {
                    chunk == "VP8X" && bytes.size >= 30 -> (u24LE(bytes, 24) + 1) to (u24LE(bytes, 27) + 1)
                    chunk == "VP8 " && bytes.size >= 30 && u8(bytes, 23) == 0x9D && u8(bytes, 24) == 0x01 && u8(bytes, 25) == 0x2A ->
                        (u16LE(bytes, 26) and 0x3FFF) to (u16LE(bytes, 28) and 0x3FFF)
                    chunk == "VP8L" && bytes.size >= 25 && u8(bytes, 20) == 0x2F -> {
                        val b0 = u8(bytes, 21)
                        val b1 = u8(bytes, 22)
                        val b2 = u8(bytes, 23)
                        val b3 = u8(bytes, 24)
                        (1 + (((b1 and 0x3F) shl 8) or b0)) to (1 + (((b3 and 0x0F) shl 10) or (b2 shl 2) or ((b1 and 0xC0) ushr 6)))
                    }
                    else -> null
                }
            }
        }
        else -> null
    }

    fun validate(cover: PlaylistCoverImage): Pair<PlaylistCoverImage, Int> {
        val mime = cover.mimeType.trim().lowercase(Locale.US)
        require(mime in ALLOWED_MIMES) { "不支持的歌单封面类型: ${cover.mimeType}" }
        require(cover.width in 1..MAX_DIMENSION && cover.height in 1..MAX_DIMENSION) {
            "歌单封面尺寸超出 1–512 像素限制"
        }
        val bytes = decodeBase64Strict(cover.dataBase64)
        val (pw, ph) = probeImageDimensions(bytes, mime)
            ?: throw IllegalArgumentException("歌单封面图片数据损坏或与声明的 mimeType 不符")
        require(pw == cover.width && ph == cover.height) {
            "歌单封面声明尺寸 (${cover.width}x${cover.height}) 与实际尺寸 (${pw}x${ph}) 不符"
        }
        return cover.copy(mimeType = mime) to bytes.size
    }

    fun validateJson(raw: Any?): Pair<PlaylistCoverImage, Int> {
        require(raw is JSONObject) { "歌单 coverImage 必须为对象" }
        val norm = JSONObject()
        raw.keys().forEach { k ->
            val camel = k.replaceFirstChar { it.lowercase(Locale.US) }
            if (!norm.has(camel)) norm.put(camel, raw.get(k))
        }
        norm.keys().forEach { k ->
            require(k == "mimeType" || k == "width" || k == "height" || k == "dataBase64") {
                "歌单 coverImage 包含非法额外字段: $k"
            }
        }
        val mime = norm.opt("mimeType") as? String ?: error("歌单封面缺少 mimeType")
        val wObj = norm.opt("width")
        val hObj = norm.opt("height")
        require((wObj is Int || wObj is Long) && (hObj is Int || hObj is Long)) {
            "歌单封面 width/height 必须为整数"
        }
        val b64 = norm.opt("dataBase64") as? String ?: error("歌单封面缺少 dataBase64")
        return validate(
            PlaylistCoverImage(
                mimeType = mime,
                width = (wObj as Number).toInt(),
                height = (hObj as Number).toInt(),
                dataBase64 = b64,
            ),
        )
    }

    fun toJson(cover: PlaylistCoverImage): JSONObject = JSONObject()
        .put("mimeType", cover.mimeType)
        .put("width", cover.width)
        .put("height", cover.height)
        .put("dataBase64", cover.dataBase64)
}
