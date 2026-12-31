// 真实 Media3 隔离设备测试支撑：前台 Activity 获焦启动、离线 PCM/AAC 合成 fMP4、回环宿主与会话清理。
package dev.codaomni.android.playback

import android.content.ComponentName
import android.content.Context
import android.media.MediaCodec
import android.media.MediaCodecInfo
import android.media.MediaFormat
import android.os.Build
import androidx.activity.ComponentActivity
import androidx.lifecycle.Lifecycle
import androidx.media3.common.Player
import androidx.media3.session.MediaController
import androidx.media3.session.SessionToken
import androidx.test.core.app.ActivityScenario
import dev.codaomni.shared.BridgeApiClient
import dev.codaomni.shared.LoopMode
import dev.codaomni.shared.MemoryDirectStorage
import dev.codaomni.shared.SEGMENT_ERROR_HEADER
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.delay
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeout
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertTrue
import java.io.ByteArrayOutputStream
import java.io.DataOutputStream
import java.io.File
import java.net.InetSocketAddress
import java.net.ServerSocket
import java.util.concurrent.CopyOnWriteArrayList
import java.util.concurrent.TimeUnit
import kotlin.concurrent.thread
import kotlin.math.PI
import kotlin.math.sin

internal object SegmentedMedia3TestSupport {
    data class Req(val method: String, val path: String)

    data class CompressedAacStream(
        val initBytes: ByteArray,
        val segments: List<ByteArray>,
        val framesPerSegment: Int,
        val sampleRateHz: Int,
    )

    suspend fun launchFocusedForegroundActivity(): ActivityScenario<ComponentActivity> {
        val scenario = ActivityScenario.launch(ComponentActivity::class.java)
        try {
            scenario.onActivity { activity ->
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O_MR1) {
                    activity.setShowWhenLocked(true)
                    activity.setTurnScreenOn(true)
                }
            }
            withTimeout(10_000L) {
                while (true) {
                    var focused = false
                    scenario.onActivity { activity ->
                        focused = activity.lifecycle.currentState.isAtLeast(Lifecycle.State.RESUMED) &&
                            activity.hasWindowFocus()
                    }
                    if (focused) break
                    delay(25L)
                }
            }
            return scenario
        } catch (t: Throwable) {
            runCatching { scenario.close() }
            throw t
        }
    }

    suspend fun connectController(context: Context): Pair<MediaController, com.google.common.util.concurrent.ListenableFuture<MediaController>> {
        val token = SessionToken(context, ComponentName(context, CodaPlaybackService::class.java))
        val future = withContext(Dispatchers.Main) { MediaController.Builder(context, token).buildAsync() }
        val ctrl = future.get(10, TimeUnit.SECONDS)
        return ctrl to future
    }

    fun newSequenceCoordinator(
        bridge: BridgeApiClient,
        scope: CoroutineScope,
        ctrl: MediaController,
    ): PlaybackCoordinator = PlaybackCoordinator(bridge, scope).apply {
        mediaController = ctrl
        while (loopMode != LoopMode.SEQUENCE) cycleLoopMode()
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

    private fun buildInitContainer(
        rateHz: Int,
        sampleEntry: ByteArray,
        defaultSampleDuration: Int,
        defaultSampleSize: Int,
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
        val stbl = box("stbl", stsd + fullBox("stts", 0, 0, ByteArray(4)) + fullBox("stsc", 0, 0, ByteArray(4)) +
            fullBox("stsz", 0, 0, ByteArray(8)) + fullBox("stco", 0, 0, ByteArray(4)))
        val minf = box("minf", smhd + dinf + stbl)
        val mdia = box("mdia", mdhd + hdlr + minf)
        val trak = box("trak", tkhd + mdia)
        val trex = fullBox("trex", 0, 0, ByteArrayOutputStream().apply {
            DataOutputStream(this).use {
                it.writeInt(1); it.writeInt(1); it.writeInt(defaultSampleDuration); it.writeInt(defaultSampleSize); it.writeInt(0)
            }
        }.toByteArray())
        val moov = box("moov", mvhd + trak + box("mvex", trex))
        return ftyp + moov
    }

    fun synthPcmInit(rateHz: Int): ByteArray {
        val sowt = box("sowt", ByteArrayOutputStream().apply {
            DataOutputStream(this).use {
                it.write(ByteArray(6)); it.writeShort(1)
                it.write(ByteArray(8))
                it.writeShort(1); it.writeShort(16)
                it.writeInt(0); it.writeInt(rateHz shl 16)
            }
        }.toByteArray())
        return buildInitContainer(rateHz, sowt, defaultSampleDuration = 1, defaultSampleSize = 2)
    }

    fun synthPcmFragment(seqNo: Int, baseDecodeTime: Long, frames: Int): ByteArray {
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
        return moof + box("mdat", ByteArray(frames * 2))
    }

    // 离线使用设备内置 MediaCodec 编码 440Hz 正弦波为 AAC-LC fMP4，强制播放端经真实 MediaCodec 解码。
    fun synthCompressedAacFmp4(
        rateHz: Int = 48_000,
        partCount: Int = 2,
        auPerPart: Int = 48,
    ): CompressedAacStream {
        val totalAus = partCount * auPerPart
        val framesPerAu = 1024
        val format = MediaFormat.createAudioFormat(MediaFormat.MIMETYPE_AUDIO_AAC, rateHz, 1).apply {
            setInteger(MediaFormat.KEY_AAC_PROFILE, MediaCodecInfo.CodecProfileLevel.AACObjectLC)
            setInteger(MediaFormat.KEY_BIT_RATE, 96_000)
            setInteger(MediaFormat.KEY_MAX_INPUT_SIZE, 16_384)
        }
        val codec = MediaCodec.createEncoderByType(MediaFormat.MIMETYPE_AUDIO_AAC)
        var csd0: ByteArray? = null
        val accessUnits = ArrayList<ByteArray>(totalAus + 4)
        try {
            codec.configure(format, null, null, MediaCodec.CONFIGURE_FLAG_ENCODE)
            codec.start()
            val info = MediaCodec.BufferInfo()
            var submittedChunks = 0
            val chunksToFeed = totalAus + 4
            var eosSent = false
            var outputDone = false
            var sampleCursor = 0L
            while (!outputDone && accessUnits.size < totalAus) {
                if (!eosSent) {
                    val inIdx = codec.dequeueInputBuffer(5_000L)
                    if (inIdx >= 0) {
                        val buf = codec.getInputBuffer(inIdx)!!
                        buf.clear()
                        if (submittedChunks < chunksToFeed) {
                            val pcm = ByteArray(framesPerAu * 2)
                            for (i in 0 until framesPerAu) {
                                val v = (sin(2.0 * PI * 440.0 * sampleCursor / rateHz) * 8000.0).toInt().toShort()
                                pcm[i * 2] = (v.toInt() and 0xff).toByte()
                                pcm[i * 2 + 1] = ((v.toInt() ushr 8) and 0xff).toByte()
                                sampleCursor++
                            }
                            buf.put(pcm)
                            val ptsUs = submittedChunks.toLong() * framesPerAu * 1_000_000L / rateHz
                            codec.queueInputBuffer(inIdx, 0, pcm.size, ptsUs, 0)
                            submittedChunks++
                        } else {
                            codec.queueInputBuffer(inIdx, 0, 0, 0L, MediaCodec.BUFFER_FLAG_END_OF_STREAM)
                            eosSent = true
                        }
                    }
                }
                val outIdx = codec.dequeueOutputBuffer(info, 5_000L)
                when {
                    outIdx == MediaCodec.INFO_OUTPUT_FORMAT_CHANGED -> {
                        val csdBuf = codec.outputFormat.getByteBuffer("csd-0")
                        if (csdBuf != null) {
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
                            } else if (accessUnits.size < totalAus) {
                                accessUnits.add(bytes)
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
        assertTrue("AAC 离线编码应产出足够访问单元: got=${accessUnits.size}", accessUnits.size >= totalAus)
        val asc = csd0 ?: byteArrayOf(0x11, 0x88.toByte())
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
        val initBytes = buildInitContainer(rateHz, mp4a, defaultSampleDuration = framesPerAu, defaultSampleSize = 0)
        val framesPerSegment = auPerPart * framesPerAu
        val segments = List(partCount) { partIndex ->
            val aus = accessUnits.subList(partIndex * auPerPart, (partIndex + 1) * auPerPart)
            buildAacFragment(
                seqNo = partIndex + 1,
                baseDecodeTime = partIndex.toLong() * framesPerSegment.toLong(),
                framesPerAu = framesPerAu,
                aus = aus,
            )
        }
        return CompressedAacStream(initBytes, segments, framesPerSegment, rateHz)
    }

    private fun buildEsdsBox(asc: ByteArray): ByteArray {
        val decSpecInfo = byteArrayOf(0x05, asc.size.toByte()) + asc
        val decConfigBody = ByteArrayOutputStream().apply {
            DataOutputStream(this).use {
                it.writeByte(0x40) // MPEG-4 Audio
                it.writeByte(0x15) // AudioStream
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

    class IsolatedBridge(
        val ticket: String,
        private val playlist: (Set<Int>) -> String,
        private val initBytes: ByteArray,
        private val segment: (String, Int) -> Pair<Int, Pair<String?, ByteArray?>>,
        private val resolvePayload: ((baseUrl: String, req: JSONObject) -> JSONObject)? = null,
        private val onRequest: ((method: String, path: String) -> Unit)? = null,
        private val playlistForPath: ((path: String, measured: Set<Int>) -> String)? = null,
        private val segmentForPath: ((method: String, path: String, idx: Int) -> Pair<Int, Pair<String?, ByteArray?>>)? = null,
        private val segmentWithRange: ((method: String, path: String, idx: Int, rangeHeader: String?) -> Triple<Int, Map<String, String>, ByteArray?>)? = null,
    ) : AutoCloseable {
        val server = ServerSocket().apply { bind(InetSocketAddress("127.0.0.1", 0)) }
        val baseUrl = "http://127.0.0.1:${server.localPort}"
        val manifestPath = "/api/proxy/stream/$ticket/index.m3u8"
        val requests = CopyOnWriteArrayList<Req>()
        val deletedTickets = CopyOnWriteArrayList<String>()
        val measured: MutableSet<Int> = java.util.Collections.synchronizedSet(linkedSetOf(0))

        private val worker = thread(isDaemon = true) {
            while (!server.isClosed) {
                val sock = runCatching { server.accept() }.getOrNull() ?: break
                thread(isDaemon = true) { runCatching { handleSocket(sock) } }
            }
        }

        private fun handleSocket(sock: java.net.Socket) {
            sock.use { s ->
                val input = s.getInputStream()
                var contentLength = 0
                var rangeHeader: String? = null
                val lineBuf = StringBuilder()
                var firstLine: String? = null
                while (true) {
                    val b = input.read()
                    if (b < 0) return
                    if (b == '\n'.code) {
                        val line = lineBuf.toString().trimEnd('\r')
                        lineBuf.clear()
                        if (firstLine == null) firstLine = line
                        else if (line.isEmpty()) break
                        else if (line.startsWith("Content-Length:", ignoreCase = true)) {
                            contentLength = line.substringAfter(':').trim().toIntOrNull() ?: 0
                        } else if (line.startsWith("Range:", ignoreCase = true)) {
                            rangeHeader = line.substringAfter(':').trim()
                        }
                    } else {
                        lineBuf.append(b.toChar())
                    }
                }
                val body = if (contentLength > 0) {
                    ByteArray(contentLength).also { arr ->
                        var read = 0
                        while (read < contentLength) {
                            val n = input.read(arr, read, contentLength - read)
                            if (n < 0) break
                            read += n
                        }
                    }
                } else ByteArray(0)
                val headerLine = firstLine ?: return
                val parts = headerLine.split(' ')
                if (parts.size < 2) return
                val method = parts[0]
                val path = parts[1]
                requests.add(Req(method, path))
                onRequest?.invoke(method, path)
                val out = s.getOutputStream()
                fun json(obj: JSONObject) {
                    val b = obj.toString().toByteArray()
                    out.write("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: ${b.size}\r\nConnection: close\r\n\r\n".toByteArray())
                    out.write(b)
                }
                when {
                    method == "GET" && path == "/api/health" -> json(JSONObject().put("ok", true))
                    method == "POST" && path == "/api/playback/resolve" -> {
                        val reqJson = runCatching { JSONObject(String(body)) }.getOrDefault(JSONObject())
                        val payload = resolvePayload?.invoke(baseUrl, reqJson) ?: JSONObject()
                            .put("format", "fmp4-hls")
                            .put("mimeType", "application/x-mpegURL")
                            .put("url", baseUrl + manifestPath)
                            .put("proxiedUrl", manifestPath)
                            .put("quality", "hq")
                            .put("actualQuality", "hq")
                            .put("qualityLabel", "HQ")
                        json(payload)
                    }
                    method == "POST" && path == "/api/lyrics/resolve" -> json(JSONObject().put("lrc", ""))
                    method == "POST" && path == "/api/comments/list" -> json(JSONObject().put("items", JSONArray()))
                    method == "DELETE" && path.startsWith("/api/proxy/stream/") -> {
                        deletedTickets.add(path)
                        out.write("HTTP/1.1 204 No Content\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".toByteArray())
                    }
                    path.startsWith("/api/proxy/stream/") && path.endsWith("/index.m3u8") -> {
                        val data = (playlistForPath?.invoke(path, measured.toSet()) ?: playlist(measured.toSet())).toByteArray()
                        out.write("HTTP/1.1 200 OK\r\nContent-Type: application/x-mpegURL\r\nContent-Length: ${data.size}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n".toByteArray())
                        if (method == "GET") out.write(data)
                    }
                    path.endsWith("/init.mp4") -> {
                        out.write("HTTP/1.1 200 OK\r\nContent-Type: audio/mp4\r\nContent-Length: ${initBytes.size}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n".toByteArray())
                        if (method == "GET") out.write(initBytes)
                    }
                    path.contains("/seg/") && path.endsWith(".m4s") -> {
                        val idx = path.substringAfterLast('/').removeSuffix(".m4s").toInt()
                        if (segmentWithRange != null) {
                            val (status, extraHeaders, payload) = segmentWithRange.invoke(method, path, idx, rangeHeader)
                            if (status in setOf(200, 206)) measured.add(idx)
                            val reason = when (status) {
                                200 -> "OK"
                                206 -> "Partial Content"
                                else -> "Bad Gateway"
                            }
                            val hdrText = buildString {
                                append("HTTP/1.1 $status $reason\r\n")
                                append("Content-Type: audio/mp4\r\n")
                                if (!extraHeaders.containsKey("Content-Length")) {
                                    append("Content-Length: ${payload?.size ?: 0}\r\n")
                                }
                                extraHeaders.forEach { (k, v) -> append("$k: $v\r\n") }
                                append("Cache-Control: no-store\r\nConnection: close\r\n\r\n")
                            }
                            out.write(hdrText.toByteArray())
                            if (method == "GET" && payload != null) out.write(payload)
                        } else {
                            val (status, detail) = segmentForPath?.invoke(method, path, idx) ?: segment(method, idx)
                            if (status != 200) {
                                val hdr = detail.first?.let { "$SEGMENT_ERROR_HEADER: $it\r\n" }.orEmpty()
                                out.write("HTTP/1.1 $status Bad Gateway\r\n${hdr}Content-Length: 0\r\nConnection: close\r\n\r\n".toByteArray())
                            } else {
                                measured.add(idx)
                                val payload = requireNotNull(detail.second)
                                val declaredLen = detail.first?.toIntOrNull() ?: payload.size
                                out.write("HTTP/1.1 200 OK\r\nContent-Type: audio/mp4\r\nContent-Length: $declaredLen\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n".toByteArray())
                                if (method == "GET") out.write(payload)
                            }
                        }
                    }
                    else -> out.write("HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".toByteArray())
                }
                out.flush()
            }
        }

        fun countRequests(method: String, suffix: String): Int =
            requests.count { it.method == method && it.path.endsWith(suffix) }

        override fun close() {
            runCatching { server.close() }
            worker.join(2000)
        }
    }

    suspend fun withIsolatedForegroundPlayback(
        context: Context,
        testDirName: String,
        srv: IsolatedBridge,
        block: suspend (
            scenario: ActivityScenario<ComponentActivity>,
            ctrl: MediaController,
            bridge: BridgeApiClient,
            coord: PlaybackCoordinator,
            scope: CoroutineScope,
        ) -> Unit,
    ) {
        val tempDir = File(context.cacheDir, "isolated-$testDirName").apply { deleteRecursively(); mkdirs() }
        val scenario = launchFocusedForegroundActivity()
        val (ctrl, future) = connectController(context)
        val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
        val bridge = BridgeApiClient(initialBaseUrl = srv.baseUrl, storage = MemoryDirectStorage(tempDir))
        assertTrue(bridge.checkHealth())
        val coord = newSequenceCoordinator(bridge, scope, ctrl)
        val listener = createCoordinatorPlayerListener(coord, bridge, ctrl)
        try {
            withContext(Dispatchers.Main) { ctrl.addListener(listener) }
            block(scenario, ctrl, bridge, coord, scope)
        } finally {
            withContext(Dispatchers.Main) {
                ctrl.removeListener(listener)
                ctrl.stop()
                ctrl.clearMediaItems()
                MediaController.releaseFuture(future)
            }
            scope.cancel()
            // 不吞掉 scenario.close() 超时：先确保非销毁态 Activity 及时 finish，再严格校验 close 在 5s 内完成。
            val closeStartMs = android.os.SystemClock.elapsedRealtime()
            scenario.close()
            val closeElapsedMs = android.os.SystemClock.elapsedRealtime() - closeStartMs
            assertTrue("ActivityScenario.close() 不应阻塞超时: elapsed=${closeElapsedMs}ms", closeElapsedMs < 5_000L)
            tempDir.deleteRecursively()
        }
    }
}
