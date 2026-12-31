// 分段播放集成测试通用夹具：直接读取 core/native 共享 CSV 与 silent.mp4，提供回环宿主与真实 Media3 装配。
package dev.codaomni.android.playback

import android.content.Context
import android.os.Handler
import android.os.Looper
import androidx.annotation.OptIn
import androidx.media3.common.C
import androidx.media3.common.Format
import androidx.media3.common.MimeTypes
import androidx.media3.common.PlaybackException
import androidx.media3.common.util.UnstableApi
import androidx.media3.decoder.DecoderInputBuffer
import androidx.media3.exoplayer.BaseRenderer
import androidx.media3.exoplayer.DefaultLoadControl
import androidx.media3.exoplayer.ExoPlayer
import androidx.media3.exoplayer.FormatHolder
import androidx.media3.exoplayer.Renderer
import androidx.media3.exoplayer.RendererCapabilities
import androidx.media3.exoplayer.RenderersFactory
import androidx.media3.exoplayer.audio.AudioRendererEventListener
import androidx.media3.exoplayer.audio.AudioSink
import androidx.media3.exoplayer.audio.DefaultAudioSink
import androidx.media3.exoplayer.audio.ForwardingAudioSink
import androidx.media3.exoplayer.metadata.MetadataOutput
import androidx.media3.exoplayer.source.DefaultMediaSourceFactory
import androidx.media3.exoplayer.text.TextOutput
import androidx.media3.exoplayer.video.VideoRendererEventListener
import dev.codaomni.shared.SEGMENT_ERROR_HEADER
import dev.codaomni.shared.SeekPoint
import kotlinx.coroutines.CoroutineScope
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.robolectric.Shadows.shadowOf
import java.io.File
import java.net.InetSocketAddress
import java.net.ServerSocket
import java.nio.ByteBuffer
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.CopyOnWriteArrayList
import java.util.concurrent.atomic.AtomicInteger
import kotlin.concurrent.thread
import kotlin.math.roundToLong

@OptIn(UnstableApi::class)
internal object SegmentedPlaybackTestSupport {
    private val csvFile = File("../../../core/native/tests/fixtures/timeline.csv")
    private val seedBytes = File("../../../core/native/tests/fixtures/silent.mp4").readBytes()

    data class VectorCase(
        val id: String,
        val rateHz: Int,
        val parts: Int,
        val frames: Int,
        val tailFrames: Int,
        val estimateMs: Long,
        val knownAll: Boolean,
        val seekMs: Long?,
        val fault: String,
        val initialMs: Long,
        val point: SeekPoint,
        val durationMs: Long,
        val positionMs: Long,
        val state: String,
        val stage: String,
        val reason: String,
        val deltaFrames: Long?,
    ) {
        fun partFrames(index: Int): Int = if (index + 1 == parts) tailFrames else frames
    }

    data class RecordedRequest(val method: String, val path: String)

    fun loadCases(): List<VectorCase> = csvFile.readLines().drop(1).map { line ->
        val row = line.split(',')
        assertEquals(18, row.size)
        VectorCase(
            id = row[0],
            rateHz = row[1].toInt(),
            parts = row[2].toInt(),
            frames = row[3].toInt(),
            tailFrames = row[4].toInt(),
            estimateMs = row[5].toLong(),
            knownAll = when (row[6]) {
                "all" -> true
                "first" -> false
                else -> error(line)
            },
            seekMs = row[7].takeIf { it != "-" }?.toLong(),
            fault = row[8],
            initialMs = row[9].toLong(),
            point = SeekPoint(row[10].toInt(), row[11].toLong()),
            durationMs = row[12].toLong(),
            positionMs = row[13].toLong(),
            state = row[14],
            stage = row[15],
            reason = row[16],
            deltaFrames = row[17].takeIf { it != "-" }?.toLong(),
        )
    }

    fun synthInit(rateHz: Int): ByteArray {
        val init = seedBytes.copyOfRange(0, 711)
        val be = ByteBuffer.allocate(4).putInt(rateHz).array()
        for (offset in listOf(56, 272, 443, 481)) {
            System.arraycopy(be, 0, init, offset, 4)
        }
        return init
    }

    fun synthFragment(index: Int, stridePackets: Int, packets: Int): ByteArray {
        val data = seedBytes.copyOfRange(711, 711 + 108 + 19 * packets)
        val buf = ByteBuffer.wrap(data)
        buf.putInt(20, index + 1)
        buf.putLong(72, index.toLong() * stridePackets.toLong() * 4096L)
        buf.putInt(92, packets)
        buf.putInt(100, 8 + 19 * packets)
        return data
    }

    /**
     * 轻量测试音频渲染器：仅替代 Robolectric 缺失的硬件 MediaCodec，
     * 真实消费 Media3 HlsMediaSource + FragmentedMp4Extractor 解复用出的每个包并送入生产 SegmentedAudioSink。
     */
    class DemuxToSegmentedSinkRenderer(
        private val sink: AudioSink,
        private val failOutput: Boolean = false,
    ) : BaseRenderer(C.TRACK_TYPE_AUDIO) {
        private val formatHolder = FormatHolder()
        private val inputBuffer = DecoderInputBuffer(DecoderInputBuffer.BUFFER_REPLACEMENT_MODE_NORMAL)
        private var sampleRate = 48_000
        private var channels = 1
        private var configured = false
        private var inputEnded = false
        private var resetPositionUs = 0L
        private var lastPositionUs = 0L
        private var lastSampleEndUs = 0L

        override fun getName(): String = "DemuxToSegmentedSinkRenderer"

        override fun supportsFormat(format: Format): Int =
            if (MimeTypes.isAudio(format.sampleMimeType)) RendererCapabilities.create(C.FORMAT_HANDLED)
            else RendererCapabilities.create(C.FORMAT_UNSUPPORTED_TYPE)

        override fun onStreamChanged(
            formats: Array<out Format>,
            startPositionUs: Long,
            offsetUs: Long,
            mediaPeriodId: androidx.media3.exoplayer.source.MediaSource.MediaPeriodId,
        ) {
            super.onStreamChanged(formats, startPositionUs, offsetUs, mediaPeriodId)
            sink.setOutputStreamOffsetUs(offsetUs)
        }

        override fun onPositionReset(positionUs: Long, joining: Boolean) {
            sink.flush()
            resetPositionUs = positionUs.coerceAtLeast(0L)
            lastPositionUs = resetPositionUs
            lastSampleEndUs = resetPositionUs
            inputEnded = false
        }

        override fun isReady(): Boolean = isSourceReady() || lastSampleEndUs > lastPositionUs

        override fun isEnded(): Boolean = inputEnded

        override fun render(positionUs: Long, elapsedRealtimeUs: Long) {
            lastPositionUs = positionUs
            if (failOutput) {
                throw createRendererException(
                    IllegalStateException("AudioTrack init failed"),
                    null,
                    PlaybackException.ERROR_CODE_AUDIO_TRACK_INIT_FAILED,
                )
            }
            if (inputEnded) return
            repeat(64) {
                if (lastSampleEndUs > positionUs + 2_000_000L) return
                inputBuffer.clear()
                when (readSource(formatHolder, inputBuffer, 0)) {
                    C.RESULT_FORMAT_READ -> {
                        val fmt = formatHolder.format ?: return@repeat
                        sampleRate = fmt.sampleRate.takeIf { it > 0 } ?: 48_000
                        channels = fmt.channelCount.takeIf { it > 0 } ?: 1
                        configureSink()
                    }
                    C.RESULT_BUFFER_READ -> {
                        if (inputBuffer.isEndOfStream) {
                            inputEnded = true
                            return
                        }
                        if (!configured) configureSink()
                        val packetFrames = 4096L
                        val packetDurationUs = packetFrames * 1_000_000L / sampleRate.toLong()
                        lastSampleEndUs = maxOf(lastSampleEndUs, inputBuffer.timeUs + packetDurationUs)
                        val startFrames = (inputBuffer.timeUs.toDouble() * sampleRate / 1_000_000.0).roundToLong()
                        val endFrames = startFrames + packetFrames
                        val clipStart = (resetPositionUs.toDouble() * sampleRate / 1_000_000.0).roundToLong()
                        val keptFrames = (endFrames - maxOf(startFrames, clipStart)).coerceIn(0L, packetFrames)
                        if (keptFrames > 0L) {
                            val bytes = ByteBuffer.allocate((keptFrames * channels * 2L).toInt())
                            sink.handleBuffer(bytes, inputBuffer.timeUs, 1)
                        }
                    }
                    else -> return
                }
            }
        }

        private fun configureSink() {
            val pcm = Format.Builder()
                .setSampleMimeType(MimeTypes.AUDIO_RAW)
                .setSampleRate(sampleRate)
                .setChannelCount(channels)
                .setPcmEncoding(C.ENCODING_PCM_16BIT)
                .build()
            sink.configure(pcm, 0, null)
            configured = true
        }
    }

    fun capturingAudioSink(context: Context): AudioSink =
        object : ForwardingAudioSink(DefaultAudioSink.Builder(context).build()) {
            override fun configure(inputFormat: Format, specifiedBufferSize: Int, outputChannels: IntArray?) = Unit
            override fun handleBuffer(buffer: ByteBuffer, presentationTimeUs: Long, encodedAccessUnitCount: Int): Boolean {
                buffer.position(buffer.limit())
                return true
            }
        }

    data class TestPlayerHarness(
        val exoPlayer: ExoPlayer,
        val player: SegmentedForwardingPlayer,
        val sessions: SegmentedSessionRegistry,
        val activeManifest: ActiveManifestHolder,
        val sourceFactory: StreamSourceFactory,
    )

    fun buildHarness(
        context: Context,
        scope: CoroutineScope,
        sessions: SegmentedSessionRegistry = SegmentedSessionRegistry(),
        lowBuffer: Boolean = false,
        failOutput: Boolean = false,
    ): TestPlayerHarness {
        val activeManifest = ActiveManifestHolder()
        val sourceFactory = StreamSourceFactory(DefaultMediaSourceFactory(context), sessions = sessions)
        val sink = SegmentedAudioSink(capturingAudioSink(context), activeManifest, sessions)
        val renderersFactory = RenderersFactory { _: Handler, _: VideoRendererEventListener, _: AudioRendererEventListener, _: TextOutput, _: MetadataOutput ->
            arrayOf<Renderer>(DemuxToSegmentedSinkRenderer(sink, failOutput = failOutput))
        }
        val loadControl = if (lowBuffer) {
            DefaultLoadControl.Builder().setBufferDurationsMs(200, 400, 100, 100).build()
        } else {
            DefaultLoadControl.Builder().setBufferDurationsMs(15_000, 60_000, 100, 100).build()
        }
        val exoPlayer = ExoPlayer.Builder(context, renderersFactory)
            .setMediaSourceFactory(sourceFactory)
            .setLoadControl(loadControl)
            .setLooper(Looper.getMainLooper())
            .build()
        val player = SegmentedForwardingPlayer(
            exoPlayer = exoPlayer,
            activeManifest = activeManifest,
            sessions = sessions,
            createMediaSource = { item -> sourceFactory.createMediaSource(item) },
            mainScope = scope,
        )
        return TestPlayerHarness(exoPlayer, player, sessions, activeManifest, sourceFactory)
    }

    class LoopbackBridgeServer(
        val ticket: String,
        private val onPlaylist: (measured: Set<Int>) -> String,
        private val onInit: () -> ByteArray,
        private val onSegment: (method: String, index: Int, attempt: Int) -> SegmentResponse,
        private val resolvePayload: ((baseUrl: String, req: JSONObject) -> JSONObject)? = null,
        private val onSegmentRange: ((method: String, index: Int, attempt: Int, rangeHeader: String?) -> SegmentResponse)? = null,
    ) : AutoCloseable {
        sealed class SegmentResponse {
            data class Ok(val bytes: ByteArray, val truncateBytes: Int = 0) : SegmentResponse()
            data class Partial(
                val bytes: ByteArray,
                val contentRange: String?,
                val declaredLength: Int = bytes.size,
                val truncateBytes: Int = 0,
            ) : SegmentResponse()
            data class Status(val code: Int, val reason: String, val errorHeader: String? = null) : SegmentResponse()
        }

        val server = ServerSocket().apply { bind(InetSocketAddress("127.0.0.1", 0)) }
        val baseUrl = "http://127.0.0.1:${server.localPort}"
        val manifestPath = "/api/proxy/stream/$ticket/index.m3u8"
        val manifestUrl = baseUrl + manifestPath
        val requests = CopyOnWriteArrayList<RecordedRequest>()
        val deletedTickets = CopyOnWriteArrayList<String>()
        val measured: MutableSet<Int> = java.util.Collections.synchronizedSet(linkedSetOf(0))
        private val segmentAttempts = ConcurrentHashMap<Int, AtomicInteger>()

        private val worker = thread(isDaemon = true) {
            while (!server.isClosed) {
                val socket = runCatching { server.accept() }.getOrNull() ?: break
                thread(isDaemon = true) { handleSocket(socket) }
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
                val bodyBytes = if (contentLength > 0) {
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
                requests.add(RecordedRequest(method, path))
                val out = s.getOutputStream()

                fun writeJson(json: JSONObject) {
                    val data = json.toString().toByteArray()
                    out.write(
                        ("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\n" +
                            "Content-Length: ${data.size}\r\nConnection: close\r\n\r\n").toByteArray(),
                    )
                    out.write(data)
                }

                when {
                    method == "GET" && path == "/api/health" -> writeJson(JSONObject().put("ok", true))
                    method == "POST" && path == "/api/playback/resolve" -> {
                        val reqJson = runCatching { JSONObject(String(bodyBytes)) }.getOrDefault(JSONObject())
                        val payload = resolvePayload?.invoke(baseUrl, reqJson) ?: JSONObject()
                            .put("format", "fmp4-hls")
                            .put("mimeType", "application/x-mpegURL")
                            .put("url", manifestUrl)
                            .put("proxiedUrl", manifestPath)
                            .put("quality", "hq")
                            .put("actualQuality", "hq")
                            .put("qualityLabel", "HQ")
                        writeJson(payload)
                    }
                    method == "POST" && path == "/api/lyrics/resolve" -> writeJson(JSONObject().put("lrc", ""))
                    method == "POST" && path == "/api/comments/list" -> writeJson(JSONObject().put("items", JSONArray()))
                    method == "DELETE" && path.startsWith("/api/proxy/stream/") -> {
                        deletedTickets.add(path)
                        out.write("HTTP/1.1 204 No Content\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".toByteArray())
                    }
                    path.startsWith("/api/proxy/stream/") && path.endsWith("/index.m3u8") -> {
                        val data = onPlaylist(measured.toSet()).toByteArray()
                        out.write(
                            ("HTTP/1.1 200 OK\r\nContent-Type: application/x-mpegURL\r\n" +
                                "Content-Length: ${data.size}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n").toByteArray(),
                        )
                        if (method == "GET") out.write(data)
                    }
                    path.startsWith("/api/proxy/stream/") && path.endsWith("/init.mp4") -> {
                        val data = onInit()
                        out.write(
                            ("HTTP/1.1 200 OK\r\nContent-Type: audio/mp4\r\n" +
                                "Content-Length: ${data.size}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n").toByteArray(),
                        )
                        if (method == "GET") out.write(data)
                    }
                    path.startsWith("/api/proxy/stream/") && path.contains("/seg/") && path.endsWith(".m4s") -> {
                        val index = path.substringAfterLast('/').removeSuffix(".m4s").toInt()
                        val attempt = segmentAttempts.computeIfAbsent(index) { AtomicInteger() }.incrementAndGet()
                        val resp = onSegmentRange?.invoke(method, index, attempt, rangeHeader)
                            ?: onSegment(method, index, attempt)
                        when (resp) {
                            is SegmentResponse.Status -> {
                                val hdr = if (resp.errorHeader != null) "$SEGMENT_ERROR_HEADER: ${resp.errorHeader}\r\n" else ""
                                out.write(
                                    ("HTTP/1.1 ${resp.code} ${resp.reason}\r\n${hdr}Content-Length: 0\r\n" +
                                        "Cache-Control: no-store\r\nConnection: close\r\n\r\n").toByteArray(),
                                )
                            }
                            is SegmentResponse.Ok -> {
                                measured.add(index)
                                out.write(
                                    ("HTTP/1.1 200 OK\r\nContent-Type: audio/mp4\r\n" +
                                        "Content-Length: ${resp.bytes.size}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n").toByteArray(),
                                )
                                if (method == "GET") {
                                    val sendLen = (resp.bytes.size - resp.truncateBytes).coerceAtLeast(0)
                                    out.write(resp.bytes, 0, sendLen)
                                }
                            }
                            is SegmentResponse.Partial -> {
                                measured.add(index)
                                val cr = if (resp.contentRange != null) "Content-Range: ${resp.contentRange}\r\n" else ""
                                out.write(
                                    ("HTTP/1.1 206 Partial Content\r\nContent-Type: audio/mp4\r\n$cr" +
                                        "Content-Length: ${resp.declaredLength}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n").toByteArray(),
                                )
                                if (method == "GET") {
                                    val sendLen = (resp.bytes.size - resp.truncateBytes).coerceAtLeast(0)
                                    out.write(resp.bytes, 0, sendLen)
                                }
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

    fun awaitCondition(
        exoPlayers: List<ExoPlayer> = emptyList(),
        timeoutMs: Long = 10_000L,
        stepMs: Long = 25L,
        sleepMs: Long = 5L,
        diag: () -> String = { "" },
        condition: () -> Boolean,
    ) {
        val deadline = System.currentTimeMillis() + timeoutMs
        while (System.currentTimeMillis() < deadline) {
            shadowOf(Looper.getMainLooper()).idleFor(java.time.Duration.ofMillis(stepMs))
            exoPlayers.forEach { shadowOf(it.playbackLooper).idle() }
            if (condition()) return
            if (sleepMs > 0L) Thread.sleep(sleepMs)
        }
        shadowOf(Looper.getMainLooper()).idle()
        exoPlayers.forEach { shadowOf(it.playbackLooper).idle() }
        assertTrue("等待条件超时 (${timeoutMs}ms) ${diag()}", condition())
    }

    fun awaitCondition(
        exoPlayer: ExoPlayer,
        timeoutMs: Long = 10_000L,
        stepMs: Long = 25L,
        sleepMs: Long = 5L,
        diag: () -> String = { "" },
        condition: () -> Boolean,
    ) = awaitCondition(listOf(exoPlayer), timeoutMs, stepMs, sleepMs, diag, condition)

    fun assertNoTicketLeaked(ticket: String, vararg texts: String?) {
        for (text in texts) {
            val s = text ?: continue
            assertFalse("泄露票据: $s", s.contains(ticket))
            assertFalse("泄露回环地址: $s", s.contains("127.0.0.1"))
            assertFalse("泄露代理路径: $s", s.contains("/api/proxy/stream/"))
        }
    }

    fun assertExceptionChainClean(ex: Throwable?, ticket: String) {
        var cursor = ex
        while (cursor != null) {
            assertNoTicketLeaked(ticket, cursor.message)
            cursor = cursor.cause
        }
    }

    fun resetOemBridge() {
        OemPlaybackBridge.switchStream = null
        OemPlaybackBridge.onSkipNext = null
        OemPlaybackBridge.onSkipPrevious = null
        OemPlaybackBridge.currentAudioHeaders = emptyMap()
        OemPlaybackBridge.lastPlayedItem = null
        OemPlaybackBridge.currentTrackMeta = null
        OemPlaybackBridge.isTransitioningTrack = false
    }
}
