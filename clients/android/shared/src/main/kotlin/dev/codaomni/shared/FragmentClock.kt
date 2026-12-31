// 从单音轨明文 fMP4 的采样表核对解码时长，跳过媒体负载，限制表大小和循环次数。
package dev.codaomni.shared

import java.io.File
import java.nio.ByteBuffer
import java.nio.channels.FileChannel
import java.nio.file.LinkOption
import java.nio.file.StandardOpenOption
import kotlin.math.abs

internal class FragmentClockException(
    message: String,
) : IllegalArgumentException(message)

private fun ByteBuffer.word(pos: Int) = getInt(pos).toLong() and 0xffffffffL
private fun ByteBuffer.tag(pos: Int) = String(ByteArray(4) { get(pos + it) }, Charsets.US_ASCII)

private fun ByteBuffer.one(kind: String): ByteBuffer {
    var hit: ByteBuffer? = null
    var pos = 0
    while (pos < limit()) {
        val size = word(pos).toInt()
        require(size in 8..(limit() - pos))
        if (tag(pos + 4) == kind) {
            require(hit == null)
            val view = duplicate()
            view.position(pos + 8)
            view.limit(pos + size)
            hit = view.slice()
        }
        pos += size
    }
    return requireNotNull(hit)
}

private fun File.boxes(kind: String): Pair<ByteBuffer, Long> {
    FileChannel.open(checkedNode().toPath(), StandardOpenOption.READ, LinkOption.NOFOLLOW_LINKS).use { channel ->
        fun read(n: Int): ByteBuffer {
            val buffer = ByteBuffer.allocate(n)
            while (buffer.hasRemaining()) require(channel.read(buffer) > 0)
            buffer.flip()
            return buffer
        }
        var pos = 0L
        var data: Long? = null
        var body: ByteBuffer? = null
        val length = channel.size()
        repeat(128) {
            if (pos == length) return requireNotNull(body) to (data ?: 0L)
            channel.position(pos)
            val head = read(8)
            val size = head.word(0)
            require(size in 8..(length - pos))
            when (head.tag(4)) {
                kind -> {
                    require(size <= 2 * 1024 * 1024 && body == null)
                    body = read(size.toInt() - 8)
                }
                "mdat" -> {
                    require(data == null)
                    data = size - 8
                }
            }
            pos += size
        }
        error("分片盒数超限")
    }
}

private fun ByteArray.boxes(kind: String): Pair<ByteBuffer, Long> {
    var pos = 0
    var data: Long? = null
    var body: ByteBuffer? = null
    val length = size
    val view = ByteBuffer.wrap(this)
    repeat(128) {
        if (pos == length) return requireNotNull(body) to (data ?: 0L)
        require(length - pos >= 8)
        val size = view.word(pos)
        require(size in 8L..(length - pos).toLong())
        val sizeInt = size.toInt()
        when (view.tag(pos + 4)) {
            kind -> {
                require(sizeInt <= 2 * 1024 * 1024 && body == null)
                val slice = view.duplicate()
                slice.position(pos + 8)
                slice.limit(pos + sizeInt)
                body = slice.slice()
            }
            "mdat" -> {
                require(data == null)
                data = size - 8
            }
        }
        pos += sizeInt
    }
    error("分片盒数超限")
}

data class InitAudioInfo(
    val sampleRateHz: Int,
    val codecTag: String,
    val defaultSampleDuration: Long,
)

internal class FragmentClock private constructor(
    private val track: Long,
    val scale: Long,
    private val ticks: Long,
    private val size: Long,
) {
    companion object {
        fun tolerance(scale: Long): Double = 0.005 + 0.5 / scale.toDouble()

        private fun parseMoov(moov: ByteBuffer): FragmentClock {
            fun header(b: ByteBuffer) = b.word(when (b.get(0).toInt()) {
                0 -> 12
                1 -> 20
                else -> error("未知时间版本")
            })
            val trak = moov.one("trak")
            val mdia = trak.one("mdia")
            require(mdia.one("hdlr").tag(8) == "soun")
            val scale = header(mdia.one("mdhd"))
            val track = header(trak.one("tkhd"))
            val trex = moov.one("mvex").one("trex")
            require(scale > 0 && track > 0 && trex.word(4) == track)
            return FragmentClock(track, scale, trex.word(12), trex.word(16))
        }

        private fun parseCodecTag(moov: ByteBuffer): String {
            val stsd = moov.one("trak").one("mdia").one("minf").one("stbl").one("stsd")
            require(stsd.limit() >= 16 && stsd.word(4) >= 1L)
            val entrySize = stsd.word(8)
            require(entrySize in 8L..(stsd.limit() - 8).toLong())
            return stsd.tag(12)
        }

        fun read(init: File): FragmentClock? = runCatching {
            parseMoov(init.boxes("moov").first)
        }.getOrNull()

        fun readSampleRate(initBytes: ByteArray): Int? = runCatching {
            val scale = parseMoov(initBytes.boxes("moov").first).scale
            scale.takeIf { it in 1L..Int.MAX_VALUE.toLong() }?.toInt()
        }.getOrNull()

        fun readAudioInfo(initBytes: ByteArray): InitAudioInfo? = runCatching {
            val moov = initBytes.boxes("moov").first
            val clock = parseMoov(moov)
            val rate = clock.scale.takeIf { it in 1L..Int.MAX_VALUE.toLong() }?.toInt() ?: return null
            val codecTag = parseCodecTag(moov)
            InitAudioInfo(sampleRateHz = rate, codecTag = codecTag, defaultSampleDuration = clock.ticks)
        }.getOrNull()
    }

    fun measure(file: File, estimate: Double): Double = try {
        require(estimate.isFinite() && estimate > 0.0)
        val (moof, bytes) = file.boxes("moof")
        val traf = moof.one("traf")
        val h = traf.one("tfhd")
        val flags = h.getInt(0)
        require(h.word(4) == track && flags and 0x02003b.inv() == 0)
        var pos = 8 + 8 * (flags and 1) + 4 * ((flags shr 1) and 1)
        fun get(mask: Int, default: Long): Long {
            if (flags and mask == 0) return default
            pos += 4
            return h.word(pos - 4)
        }
        val duration = get(8, ticks)
        val length = get(16, size)
        get(32, 0)
        require(pos == h.limit())
        val run = traf.one("trun")
        val f = run.getInt(0)
        val count = run.getInt(4)
        require(f and 0x01000f05.inv() == 0 && count in 1..131072)
        var p = 8 + 4 * (f and 5).countOneBits()
        val step = 4 * (f and 0xf00).countOneBits()
        require(p + step.toLong() * count.toLong() == run.limit().toLong())
        var frames = 0L
        var total = 0L
        repeat(count) {
            val dt = if (f and 256 != 0) run.word(p) else duration
            val n = if (f and 512 != 0) run.word(p + 4 * ((f shr 8) and 1)) else length
            require(dt > 0 && n > 0)
            frames = Math.addExact(frames, dt)
            total = Math.addExact(total, n)
            p += step
        }
        val time = frames.toDouble() / scale
        require(total == bytes && time > 0.0 && time <= MAX_SEGMENT_SECONDS && abs(time - estimate) <= tolerance(scale))
        time
    } catch (e: FragmentClockException) {
        throw e
    } catch (_: Exception) {
        throw FragmentClockException("分片时钟校验失败")
    }
}

fun readInitSampleRate(initBytes: ByteArray): Int? = FragmentClock.readSampleRate(initBytes)

fun readInitAudioInfo(initBytes: ByteArray): InitAudioInfo? = FragmentClock.readAudioInfo(initBytes)
