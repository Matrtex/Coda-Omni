// 离线非静音多频信号合成（LPCM/AAC-LC/含 elst 编辑表）与 Goertzel 频谱内容核验工具。
package dev.codaomni.android.playback

import android.media.MediaCodec
import android.media.MediaCodecInfo
import android.media.MediaFormat
import org.junit.Assert.assertTrue
import java.io.ByteArrayOutputStream
import java.io.DataOutputStream
import java.nio.ByteBuffer
import java.util.concurrent.CopyOnWriteArrayList
import kotlin.math.PI
import kotlin.math.cos
import kotlin.math.sin
import kotlin.math.sqrt

internal object SegmentedSignalSupport {
    data class PcmChunk(
        val manifestUrl: String?,
        val sampleRateHz: Int,
        val channels: Int,
        val frameCount: Int,
        val presentationTimeUs: Long,
        val elapsedNs: Long,
        val rms: Double,
        val dominantHz: Double,
    )

    data class PosEvent(val manifestUrl: String?, val positionUs: Long, val elapsedNs: Long)

    data class SinkEvent(val manifestUrl: String?, val event: String, val elapsedNs: Long)

    class RecordingAudioSinkObserver(
        private val candidateFreqsHz: DoubleArray = doubleArrayOf(440.0, 880.0, 1320.0, 1760.0),
        private val minWindowSamples: Int = 256,
    ) : AudioSinkObserver {
        val pcmChunks = CopyOnWriteArrayList<PcmChunk>()
        val positions = CopyOnWriteArrayList<PosEvent>()
        val lifecycle = CopyOnWriteArrayList<SinkEvent>()
        private val accumLock = Any()
        private var accUrl: String? = null
        private var accRate: Int = 0
        private var accChannels: Int = 0
        private var accFirstPtsUs: Long = 0L
        private var accBuf = ShortArray(minWindowSamples.coerceAtLeast(256) * 2)
        private var accLen = 0

        private fun flushAccumLocked(elapsedNs: Long) {
            if (accLen == 0) return
            val arr = accBuf.copyOf(accLen)
            val rms = computeRms(arr)
            val dom = if (rms > 150.0 && arr.size >= 64 && accRate > 0) {
                dominantFrequencyHz(arr, accRate, candidateFreqsHz)
            } else {
                0.0
            }
            pcmChunks.add(
                PcmChunk(
                    manifestUrl = accUrl,
                    sampleRateHz = accRate,
                    channels = accChannels,
                    frameCount = arr.size,
                    presentationTimeUs = accFirstPtsUs,
                    elapsedNs = elapsedNs,
                    rms = rms,
                    dominantHz = dom,
                ),
            )
            accLen = 0
        }

        override fun onPcmWritten(
            manifestUrl: String?,
            buffer: ByteBuffer,
            offset: Int,
            length: Int,
            sampleRateHz: Int,
            channels: Int,
            presentationTimeUs: Long,
            elapsedNs: Long,
        ) {
            val stride = 2 * channels.coerceAtLeast(1)
            if (sampleRateHz <= 0 || channels <= 0 || length < stride) return
            val frameCount = length / stride
            synchronized(accumLock) {
                if (accLen > 0 && (accUrl != manifestUrl || accRate != sampleRateHz || accChannels != channels)) {
                    flushAccumLocked(elapsedNs)
                }
                if (accLen == 0) {
                    accUrl = manifestUrl
                    accRate = sampleRateHz
                    accChannels = channels
                    accFirstPtsUs = presentationTimeUs
                }
                if (accLen + frameCount > accBuf.size) {
                    accBuf = accBuf.copyOf(maxOf(accBuf.size * 2, accLen + frameCount))
                }
                for (i in 0 until frameCount) {
                    val base = offset + i * stride
                    val lo = buffer.get(base).toInt() and 0xff
                    val hi = buffer.get(base + 1).toInt()
                    accBuf[accLen++] = ((hi shl 8) or lo).toShort()
                }
                if (accLen >= minWindowSamples) {
                    flushAccumLocked(elapsedNs)
                }
            }
        }

        override fun onPositionSample(manifestUrl: String?, positionUs: Long, elapsedNs: Long) {
            positions.add(PosEvent(manifestUrl, positionUs, elapsedNs))
        }

        override fun onLifecycle(manifestUrl: String?, event: String, elapsedNs: Long) {
            if (event == "FLUSH" || event == "RESET" || event == "PAUSE" || event == "QUIESCE_PAUSE") {
                synchronized(accumLock) { flushAccumLocked(elapsedNs) }
            }
            lifecycle.add(SinkEvent(manifestUrl, event, elapsedNs))
        }
    }

    fun pcm16LeMonoSamples(bytes: ByteArray, channels: Int): ShortArray {
        val stride = 2 * channels.coerceAtLeast(1)
        val count = bytes.size / stride
        val out = ShortArray(count)
        for (i in 0 until count) {
            val base = i * stride
            val lo = bytes[base].toInt() and 0xff
            val hi = bytes[base + 1].toInt()
            out[i] = ((hi shl 8) or lo).toShort()
        }
        return out
    }

    fun computeRms(samples: ShortArray): Double {
        if (samples.isEmpty()) return 0.0
        var sumSq = 0.0
        for (s in samples) {
            val v = s.toDouble()
            sumSq += v * v
        }
        return sqrt(sumSq / samples.size.toDouble())
    }

    fun goertzelPower(samples: ShortArray, sampleRateHz: Int, targetHz: Double): Double {
        if (samples.isEmpty() || sampleRateHz <= 0) return 0.0
        val omega = 2.0 * PI * targetHz / sampleRateHz.toDouble()
        val coeff = 2.0 * cos(omega)
        var sPrev = 0.0
        var sPrev2 = 0.0
        for (sample in samples) {
            val s = sample.toDouble() + coeff * sPrev - sPrev2
            sPrev2 = sPrev
            sPrev = s
        }
        return sPrev2 * sPrev2 + sPrev * sPrev - coeff * sPrev * sPrev2
    }

    fun dominantFrequencyHz(samples: ShortArray, sampleRateHz: Int, candidatesHz: DoubleArray): Double {
        var bestHz = 0.0
        var bestPower = -1.0
        for (hz in candidatesHz) {
            val p = goertzelPower(samples, sampleRateHz, hz)
            if (p > bestPower) {
                bestPower = p
                bestHz = hz
            }
        }
        return bestHz
    }

    private fun box(type: String, payload: ByteArray): ByteArray {
        val out = ByteArrayOutputStream(8 + payload.size)
        DataOutputStream(out).use {
            it.writeInt(8 + payload.size)
            it.writeBytes(type)
            it.write(payload)
        }
        return out.toByteArray()
    }

    private fun fullBox(type: String, version: Int, flags: Int, payload: ByteArray): ByteArray {
        val out = ByteArrayOutputStream(12 + payload.size)
        DataOutputStream(out).use {
            it.writeInt(12 + payload.size)
            it.writeBytes(type)
            it.writeInt((version shl 24) or (flags and 0x00ffffff))
            it.write(payload)
        }
        return out.toByteArray()
    }

    fun synthTonePcmFragment(
        seqNo: Int,
        baseDecodeTime: Long,
        frames: Int,
        rateHz: Int,
        freqHz: Double,
        amplitude: Double = 12_000.0,
    ): ByteArray {
        val mfhd = fullBox("mfhd", 0, 0, ByteArrayOutputStream().apply {
            DataOutputStream(this).use { it.writeInt(seqNo) }
        }.toByteArray())
        val tfhd = fullBox("tfhd", 0, 0x020018, ByteArrayOutputStream().apply {
            DataOutputStream(this).use { it.writeInt(1); it.writeInt(1); it.writeInt(2) }
        }.toByteArray())
        val tfdt = fullBox("tfdt", 1, 0, ByteArrayOutputStream().apply {
            DataOutputStream(this).use { it.writeLong(baseDecodeTime) }
        }.toByteArray())
        val trunHeaderSize = 12 + 8
        val moofSize = 8 + mfhd.size + 8 + tfhd.size + tfdt.size + trunHeaderSize
        val trun = fullBox("trun", 0, 0x000001, ByteArrayOutputStream().apply {
            DataOutputStream(this).use { it.writeInt(frames); it.writeInt(moofSize + 8) }
        }.toByteArray())
        val moof = box("moof", mfhd + box("traf", tfhd + tfdt + trun))
        val pcm = ByteArray(frames * 2)
        for (i in 0 until frames) {
            val sampleIdx = baseDecodeTime + i.toLong()
            val v = (sin(2.0 * PI * freqHz * sampleIdx.toDouble() / rateHz.toDouble()) * amplitude).toInt().toShort()
            pcm[i * 2] = (v.toInt() and 0xff).toByte()
            pcm[i * 2 + 1] = ((v.toInt() ushr 8) and 0xff).toByte()
        }
        return moof + box("mdat", pcm)
    }

    private fun buildInitContainerWithOptionalElst(
        rateHz: Int,
        sampleEntry: ByteArray,
        defaultSampleDuration: Int,
        defaultSampleSize: Int,
        elstMediaTime: Int? = null,
        elstSegmentDuration: Int = 0,
    ): ByteArray {
        val ftyp = box("ftyp", byteArrayOf(
            'i'.code.toByte(), 's'.code.toByte(), 'o'.code.toByte(), '5'.code.toByte(),
            0, 0, 0, 1,
            'i'.code.toByte(), 's'.code.toByte(), 'o'.code.toByte(), '5'.code.toByte(),
            'm'.code.toByte(), 'p'.code.toByte(), '4'.code.toByte(), '1'.code.toByte(),
        ))
        val mvhd = fullBox("mvhd", 0, 0, ByteArrayOutputStream().apply {
            DataOutputStream(this).use {
                it.writeInt(0); it.writeInt(0); it.writeInt(rateHz); it.writeInt(0)
                it.writeInt(0x00010000); it.writeShort(0x0100); it.write(ByteArray(10))
                intArrayOf(0x00010000, 0, 0, 0, 0x00010000, 0, 0, 0, 0x40000000).forEach(it::writeInt)
                it.write(ByteArray(24)); it.writeInt(2)
            }
        }.toByteArray())
        val tkhd = fullBox("tkhd", 0, 3, ByteArrayOutputStream().apply {
            DataOutputStream(this).use {
                it.writeInt(0); it.writeInt(0); it.writeInt(1); it.writeInt(0); it.writeInt(0)
                it.write(ByteArray(8)); it.writeShort(0); it.writeShort(0); it.writeShort(0x0100); it.writeShort(0)
                intArrayOf(0x00010000, 0, 0, 0, 0x00010000, 0, 0, 0, 0x40000000).forEach(it::writeInt)
                it.writeInt(0); it.writeInt(0)
            }
        }.toByteArray())
        val edts = if (elstMediaTime != null) {
            val elst = fullBox("elst", 0, 0, ByteArrayOutputStream().apply {
                DataOutputStream(this).use {
                    it.writeInt(1)
                    it.writeInt(elstSegmentDuration)
                    it.writeInt(elstMediaTime)
                    it.writeShort(1)
                    it.writeShort(0)
                }
            }.toByteArray())
            box("edts", elst)
        } else {
            ByteArray(0)
        }
        val mdhd = fullBox("mdhd", 0, 0, ByteArrayOutputStream().apply {
            DataOutputStream(this).use {
                it.writeInt(0); it.writeInt(0); it.writeInt(rateHz); it.writeInt(0); it.writeShort(0x55c4); it.writeShort(0)
            }
        }.toByteArray())
        val hdlr = fullBox("hdlr", 0, 0, ByteArrayOutputStream().apply {
            DataOutputStream(this).use {
                it.writeInt(0); it.writeBytes("soun"); it.write(ByteArray(12)); it.writeByte(0)
            }
        }.toByteArray())
        val smhd = fullBox("smhd", 0, 0, ByteArray(4))
        val url = fullBox("url ", 0, 1, ByteArray(0))
        val dref = fullBox("dref", 0, 0, ByteArrayOutputStream().apply {
            DataOutputStream(this).use { it.writeInt(1); it.write(url) }
        }.toByteArray())
        val dinf = box("dinf", dref)
        val stsd = fullBox("stsd", 0, 0, ByteArrayOutputStream().apply {
            DataOutputStream(this).use { it.writeInt(1); it.write(sampleEntry) }
        }.toByteArray())
        val stbl = box(
            "stbl",
            stsd + fullBox("stts", 0, 0, ByteArray(4)) + fullBox("stsc", 0, 0, ByteArray(4)) +
                fullBox("stsz", 0, 0, ByteArray(8)) + fullBox("stco", 0, 0, ByteArray(4)),
        )
        val minf = box("minf", smhd + dinf + stbl)
        val mdia = box("mdia", mdhd + hdlr + minf)
        val trak = box("trak", tkhd + edts + mdia)
        val trex = fullBox("trex", 0, 0, ByteArrayOutputStream().apply {
            DataOutputStream(this).use {
                it.writeInt(1); it.writeInt(1); it.writeInt(defaultSampleDuration); it.writeInt(defaultSampleSize); it.writeInt(0)
            }
        }.toByteArray())
        val moov = box("moov", mvhd + trak + box("mvex", trex))
        return ftyp + moov
    }

    private fun buildEsdsBox(asc: ByteArray): ByteArray {
        val decSpecInfo = byteArrayOf(0x05, asc.size.toByte()) + asc
        val decConfigBody = ByteArrayOutputStream().apply {
            DataOutputStream(this).use {
                it.writeByte(0x40)
                it.writeByte(0x15)
                it.writeByte(0x00); it.writeShort(0x1800)
                it.writeInt(96_000); it.writeInt(96_000)
                it.write(decSpecInfo)
            }
        }.toByteArray()
        val decConfig = byteArrayOf(0x04, decConfigBody.size.toByte()) + decConfigBody
        val slConfig = byteArrayOf(0x06, 0x01, 0x02)
        val esBody = byteArrayOf(0x00, 0x01, 0x00) + decConfig + slConfig
        val esDesc = byteArrayOf(0x03, esBody.size.toByte()) + esBody
        return fullBox("esds", 0, 0, esDesc)
    }

    private fun buildAacFragment(
        seqNo: Int,
        baseDecodeTime: Long,
        framesPerAu: Int,
        aus: List<ByteArray>,
    ): ByteArray {
        val mfhd = fullBox("mfhd", 0, 0, ByteArrayOutputStream().apply {
            DataOutputStream(this).use { it.writeInt(seqNo) }
        }.toByteArray())
        val tfhd = fullBox("tfhd", 0, 0x020008, ByteArrayOutputStream().apply {
            DataOutputStream(this).use { it.writeInt(1); it.writeInt(framesPerAu) }
        }.toByteArray())
        val tfdt = fullBox("tfdt", 1, 0, ByteArrayOutputStream().apply {
            DataOutputStream(this).use { it.writeLong(baseDecodeTime) }
        }.toByteArray())
        val trunSize = 12 + 8 + aus.size * 4
        val moofSize = 8 + mfhd.size + 8 + tfhd.size + tfdt.size + trunSize
        val trun = fullBox("trun", 0, 0x000201, ByteArrayOutputStream().apply {
            DataOutputStream(this).use {
                it.writeInt(aus.size)
                it.writeInt(moofSize + 8)
                aus.forEach { au -> it.writeInt(au.size) }
            }
        }.toByteArray())
        val mdatPayload = ByteArrayOutputStream().apply { aus.forEach(::write) }.toByteArray()
        return box("moof", mfhd + box("traf", tfhd + tfdt + trun)) + box("mdat", mdatPayload)
    }

    // 按分片独立编码不同频率的 AAC-LC（每片各自起编码器保证片间无跨频拖尾），可选写入 ISO BMFF edts/elst 编辑表。
    fun synthMultiFreqAacFmp4(
        rateHz: Int = 48_000,
        segmentFreqsHz: List<Double>,
        auPerPart: Int = 64,
        elstMediaTime: Int? = null,
    ): SegmentedMedia3TestSupport.CompressedAacStream {
        val framesPerAu = 1024
        val framesPerSegment = auPerPart * framesPerAu
        var sharedAsc: ByteArray? = null
        val segments = segmentFreqsHz.mapIndexed { partIdx, freqHz ->
            val (asc, aus) = encodeSingleFreqAac(rateHz, freqHz, auPerPart)
            if (sharedAsc == null) sharedAsc = asc
            buildAacFragment(
                seqNo = partIdx + 1,
                baseDecodeTime = partIdx.toLong() * framesPerSegment.toLong(),
                framesPerAu = framesPerAu,
                aus = aus,
            )
        }
        val asc = sharedAsc ?: byteArrayOf(0x11, 0x88.toByte())
        val esds = buildEsdsBox(asc)
        val mp4a = box("mp4a", ByteArrayOutputStream().apply {
            DataOutputStream(this).use {
                it.write(ByteArray(6)); it.writeShort(1)
                it.write(ByteArray(8))
                it.writeShort(1); it.writeShort(16)
                it.writeInt(0); it.writeInt(rateHz shl 16)
                it.write(esds)
            }
        }.toByteArray())
        val initBytes = buildInitContainerWithOptionalElst(
            rateHz = rateHz,
            sampleEntry = mp4a,
            defaultSampleDuration = framesPerAu,
            defaultSampleSize = 0,
            elstMediaTime = elstMediaTime,
            elstSegmentDuration = 0,
        )
        return SegmentedMedia3TestSupport.CompressedAacStream(initBytes, segments, framesPerSegment, rateHz)
    }

    private fun encodeSingleFreqAac(
        rateHz: Int,
        freqHz: Double,
        auCount: Int,
    ): Pair<ByteArray, List<ByteArray>> {
        val framesPerAu = 1024
        val warmupAus = 2
        val needed = auCount + warmupAus
        val format = MediaFormat.createAudioFormat(MediaFormat.MIMETYPE_AUDIO_AAC, rateHz, 1).apply {
            setInteger(MediaFormat.KEY_AAC_PROFILE, MediaCodecInfo.CodecProfileLevel.AACObjectLC)
            setInteger(MediaFormat.KEY_BIT_RATE, 96_000)
            setInteger(MediaFormat.KEY_MAX_INPUT_SIZE, 16_384)
        }
        val codec = MediaCodec.createEncoderByType(MediaFormat.MIMETYPE_AUDIO_AAC)
        var csd0: ByteArray? = null
        val aus = ArrayList<ByteArray>(needed + 4)
        try {
            codec.configure(format, null, null, MediaCodec.CONFIGURE_FLAG_ENCODE)
            codec.start()
            val info = MediaCodec.BufferInfo()
            var submitted = 0
            val feedTotal = needed + 4
            var eosSent = false
            var outputDone = false
            var sampleCursor = 0L
            while (!outputDone && aus.size < needed) {
                if (!eosSent) {
                    val inIdx = codec.dequeueInputBuffer(5_000L)
                    if (inIdx >= 0) {
                        val buf = codec.getInputBuffer(inIdx)!!
                        buf.clear()
                        if (submitted < feedTotal) {
                            val pcm = ByteArray(framesPerAu * 2)
                            for (i in 0 until framesPerAu) {
                                val v = (sin(2.0 * PI * freqHz * sampleCursor / rateHz) * 12_000.0).toInt().toShort()
                                pcm[i * 2] = (v.toInt() and 0xff).toByte()
                                pcm[i * 2 + 1] = ((v.toInt() ushr 8) and 0xff).toByte()
                                sampleCursor++
                            }
                            buf.put(pcm)
                            val ptsUs = submitted.toLong() * framesPerAu * 1_000_000L / rateHz
                            codec.queueInputBuffer(inIdx, 0, pcm.size, ptsUs, 0)
                            submitted++
                        } else {
                            codec.queueInputBuffer(inIdx, 0, 0, 0L, MediaCodec.BUFFER_FLAG_END_OF_STREAM)
                            eosSent = true
                        }
                    }
                }
                val outIdx = codec.dequeueOutputBuffer(info, 5_000L)
                when {
                    outIdx == MediaCodec.INFO_OUTPUT_FORMAT_CHANGED -> {
                        codec.outputFormat.getByteBuffer("csd-0")?.let { csdBuf ->
                            csd0 = ByteArray(csdBuf.remaining()).also { csdBuf.duplicate().get(it) }
                        }
                    }
                    outIdx >= 0 -> {
                        val outBuf = codec.getOutputBuffer(outIdx)!!
                        if (info.size > 0) {
                            val bytes = ByteArray(info.size)
                            outBuf.position(info.offset)
                            outBuf.get(bytes)
                            if (info.flags and MediaCodec.BUFFER_FLAG_CODEC_CONFIG != 0) {
                                if (csd0 == null) csd0 = bytes
                            } else if (aus.size < needed) {
                                aus.add(bytes)
                            }
                        }
                        if (info.flags and MediaCodec.BUFFER_FLAG_END_OF_STREAM != 0) outputDone = true
                        codec.releaseOutputBuffer(outIdx, false)
                    }
                }
            }
        } finally {
            runCatching { codec.stop() }
            runCatching { codec.release() }
        }
        assertTrue("AAC 编码器需输出足够帧: freq=$freqHz got=${aus.size}", aus.size >= needed)
        // 跳过前 2 个预热 AU，确保每片起首即满幅纯频，便于首帧频率精确判定。
        return (csd0 ?: byteArrayOf(0x11, 0x88.toByte())) to aus.subList(warmupAus, warmupAus + auCount)
    }
}
