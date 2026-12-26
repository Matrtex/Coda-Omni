// 有界读取 ID3v2 歌词帧和 FLAC Vorbis 注释，不解码音频正文。
package dev.codaomni.shared

import java.io.DataInputStream
import java.io.InputStream
import java.nio.ByteBuffer
import java.nio.ByteOrder

private const val MAX_TAG = 8 * 1024 * 1024
private const val MAX_TEXT = 2 * 1024 * 1024

fun readEmbeddedLyrics(input: InputStream): String? = runCatching {
    val data = DataInputStream(input)
    val signature = ByteArray(4).also(data::readFully)
    when {
        signature.decodeToString() == "fLaC" -> readFlac(data)
        signature.decodeToString(0, 3) == "ID3" -> readId3(data, signature[3].toInt())
        else -> null
    }
}.getOrNull()?.trim('\u0000', '\uFEFF', '\r', '\n', ' ')?.ifBlank { null }

private fun DataInputStream.syncSafe(): Int {
    var value = 0
    repeat(4) {
        val byte = readUnsignedByte()
        require(byte < 128)
        value = (value shl 7) or byte
    }
    return value
}

private fun readId3(data: DataInputStream, version: Int): String? {
    if (version !in 3..4) return null
    data.readUnsignedByte()
    val flags = data.readUnsignedByte()
    var left = data.syncSafe()
    require(left <= MAX_TAG)
    if (flags and 0x40 != 0) {
        val extra = if (version == 4) data.syncSafe() - 4 else data.readInt()
        require(extra in 0..left - 4 && data.skipBytes(extra) == extra)
        left -= extra + 4
    }
    while (left >= 10) {
        val id = ByteArray(4).also(data::readFully).decodeToString()
        val length = if (version == 4) data.syncSafe() else data.readInt()
        data.readUnsignedShort()
        require(length in 1..left - 10)
        left -= length + 10
        if (id !in setOf("USLT", "TXXX", "SYLT") || length > MAX_TEXT) {
            require(data.skipBytes(length) == length)
            continue
        }
        val frame = ByteArray(length).also(data::readFully)
        val encoding = when (frame[0].toInt()) {
            0 -> Charsets.ISO_8859_1
            1 -> Charsets.UTF_16
            2 -> Charsets.UTF_16BE
            3 -> Charsets.UTF_8
            else -> continue
        }
        if (id == "SYLT") {
            if (length <= 6 || frame[4].toInt() != 2) continue
            var offset = 6
            val step = if (frame[0].toInt() in 1..2) 2 else 1
            fun string(): String {
                val begin = offset
                while (offset + step <= length && (frame[offset].toInt() != 0 ||
                        (step == 2 && frame[offset + 1].toInt() != 0))) offset += step
                val text = String(frame, begin, offset - begin, encoding)
                offset += step
                return text
            }
            string()
            return buildString {
                while (offset < length) {
                    val text = string()
                    val ms = ByteBuffer.wrap(frame, offset, 4).int
                    offset += 4
                    if (ms >= 0 && text.isNotBlank()) {
                        appendLine("[${ms / 60000}:${ms / 1000 % 60}.${(ms % 1000).toString().padStart(3, '0')}]${text.trim()}")
                    }
                }
            }
        }
        val from = if (id == "USLT") 4 else 1
        if (length <= from) continue
        val field = String(frame, from, length - from, encoding)
        val key = field.substringBefore('\u0000').uppercase()
        if (id == "TXXX" && key !in lyricKeys) continue
        field.substringAfter('\u0000', "").trimStart('\uFEFF').takeIf { it.isNotBlank() }?.let { return it }
    }
    return null
}

private val lyricKeys = setOf("LYRICS", "UNSYNCEDLYRICS", "SYNCEDLYRICS", "UNSYNCED LYRICS", "LYRIC")

private fun readFlac(data: DataInputStream): String? {
    var left = MAX_TAG
    while (left > 4) {
        val header = data.readInt()
        val length = header and 0xFFFFFF
        left -= length + 4
        require(left >= 0)
        if ((header ushr 24) and 0x7F == 4) {
            val block = ByteBuffer.wrap(ByteArray(length).also(data::readFully)).order(ByteOrder.LITTLE_ENDIAN)
            fun field(): String {
                val size = block.int
                require(size in 0..minOf(MAX_TEXT, block.remaining()))
                return ByteArray(size).also { block.get(it) }.decodeToString()
            }
            field()
            val count = block.int
            require(count in 0..block.remaining() / 4)
            repeat(count) {
                val item = field()
                if (item.substringBefore('=').uppercase() in lyricKeys && '=' in item) return item.substringAfter('=')
            }
            return null
        }
        if (header < 0) break
        require(data.skipBytes(length) == length)
    }
    return null
}
