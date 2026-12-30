// 面向测试官的真实 Media3 + CodaPlaybackService + MediaController 隔离回归用例（纯自制 PCM fMP4 样本，无外部依赖/账号/线上音源）。
package dev.codaomni.android.playback

import android.content.ComponentName
import androidx.media3.common.PlaybackException
import androidx.media3.common.Player
import androidx.media3.session.MediaController
import androidx.media3.session.SessionToken
import androidx.test.platform.app.InstrumentationRegistry
import dev.codaomni.shared.BridgeApiClient
import dev.codaomni.shared.LocalDiagnostics
import dev.codaomni.shared.MemoryDirectStorage
import dev.codaomni.shared.PlaybackReason
import dev.codaomni.shared.PlaybackStage
import dev.codaomni.shared.REMEASURE_TAG
import dev.codaomni.shared.SEGMENT_ERROR_HEADER
import dev.codaomni.shared.SongModel
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.delay
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeout
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.ByteArrayOutputStream
import java.io.DataOutputStream
import java.io.File
import java.net.InetSocketAddress
import java.net.ServerSocket
import java.util.Locale
import java.util.concurrent.CopyOnWriteArrayList
import java.util.concurrent.TimeUnit
import kotlin.concurrent.thread

class SegmentedMedia3IsolatedTest {
    private data class Req(val method: String, val path: String)

    // 纯自制 16-bit mono LPCM (sowt) fMP4，任何 Android 设备的 Media3 + AudioTrack 均可原生零转码精确帧解码。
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

    private fun synthPcmInit(rateHz: Int): ByteArray {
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
        val sowt = box("sowt", ByteArrayOutputStream().apply {
            DataOutputStream(this).use {
                it.write(ByteArray(6)); it.writeShort(1) // data_reference_index
                it.write(ByteArray(8))
                it.writeShort(1) // mono
                it.writeShort(16) // 16-bit
                it.writeInt(0)
                it.writeInt(rateHz shl 16)
            }
        }.toByteArray())
        val stsd = fullBox("stsd", 0, 0, ByteArrayOutputStream().apply {
            DataOutputStream(this).use { it.writeInt(1); it.write(sowt) }
        }.toByteArray())
        val stts = fullBox("stts", 0, 0, ByteArray(4))
        val stsc = fullBox("stsc", 0, 0, ByteArray(4))
        val stsz = fullBox("stsz", 0, 0, ByteArray(8))
        val stco = fullBox("stco", 0, 0, ByteArray(4))
        val stbl = box("stbl", stsd + stts + stsc + stsz + stco)
        val minf = box("minf", smhd + dinf + stbl)
        val mdia = box("mdia", mdhd + hdlr + minf)
        val trak = box("trak", tkhd + mdia)
        val trex = fullBox("trex", 0, 0, ByteArrayOutputStream().apply {
            DataOutputStream(this).use {
                it.writeInt(1); it.writeInt(1); it.writeInt(1); it.writeInt(2); it.writeInt(0)
            }
        }.toByteArray())
        val mvex = box("mvex", trex)
        val moov = box("moov", mvhd + trak + mvex)
        return ftyp + moov
    }

    private fun synthPcmFragment(seqNo: Int, baseDecodeTime: Long, frames: Int): ByteArray {
        val mfhd = fullBox("mfhd", 0, 0, ByteArrayOutputStream().apply {
            DataOutputStream(this).use { it.writeInt(seqNo) }
        }.toByteArray())
        val tfhd = fullBox("tfhd", 0, 0x020018, ByteArrayOutputStream().apply {
            DataOutputStream(this).use { it.writeInt(1); it.writeInt(1); it.writeInt(2) }
        }.toByteArray())
        val tfdt = fullBox("tfdt", 1, 0, ByteArrayOutputStream().apply {
            DataOutputStream(this).use { it.writeLong(baseDecodeTime) }
        }.toByteArray())
        val trunHeaderSize = 12 + 8 // fullBox(12) + sample_count(4) + data_offset(4)
        val moofSize = 8 + mfhd.size + 8 + tfhd.size + tfdt.size + trunHeaderSize
        val dataOffset = moofSize + 8
        val trun = fullBox("trun", 0, 0x000001, ByteArrayOutputStream().apply {
            DataOutputStream(this).use { it.writeInt(frames); it.writeInt(dataOffset) }
        }.toByteArray())
        val traf = box("traf", tfhd + tfdt + trun)
        val moof = box("moof", mfhd + traf)
        val mdat = box("mdat", ByteArray(frames * 2))
        return moof + mdat
    }

    private class IsolatedBridge(
        val ticket: String,
        private val playlist: (Set<Int>) -> String,
        private val initBytes: ByteArray,
        private val segment: (String, Int) -> Pair<Int, Pair<String?, ByteArray?>>,
    ) : AutoCloseable {
        val server = ServerSocket().apply { bind(InetSocketAddress("127.0.0.1", 0)) }
        val baseUrl = "http://127.0.0.1:${server.localPort}"
        val manifestPath = "/api/proxy/stream/$ticket/index.m3u8"
        val requests = CopyOnWriteArrayList<Req>()
        val measured = java.util.Collections.synchronizedSet(linkedSetOf(0))

        private val thread = thread(isDaemon = true) {
            while (!server.isClosed) {
                val sock = runCatching { server.accept() }.getOrNull() ?: break
                thread(isDaemon = true) {
                    sock.use { s ->
                        val reader = s.getInputStream().bufferedReader()
                        val reqLine = reader.readLine() ?: return@use
                        while (true) {
                            val h = reader.readLine() ?: break
                            if (h.isEmpty()) break
                        }
                        val parts = reqLine.split(' ')
                        if (parts.size < 2) return@use
                        val method = parts[0]
                        val path = parts[1]
                        requests.add(Req(method, path))
                        val out = s.getOutputStream()
                        fun json(obj: JSONObject) {
                            val b = obj.toString().toByteArray()
                            out.write("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: ${b.size}\r\nConnection: close\r\n\r\n".toByteArray())
                            out.write(b)
                        }
                        when {
                            method == "GET" && path == "/api/health" -> json(JSONObject().put("ok", true))
                            method == "POST" && path == "/api/playback/resolve" -> json(
                                JSONObject()
                                    .put("format", "fmp4-hls")
                                    .put("mimeType", "application/x-mpegURL")
                                    .put("url", baseUrl + manifestPath)
                                    .put("proxiedUrl", manifestPath)
                                    .put("quality", "hq")
                                    .put("actualQuality", "hq")
                                    .put("qualityLabel", "HQ"),
                            )
                            method == "POST" && path == "/api/lyrics/resolve" -> json(JSONObject().put("lrc", ""))
                            method == "POST" && path == "/api/comments/list" -> json(JSONObject().put("items", JSONArray()))
                            method == "DELETE" -> out.write("HTTP/1.1 204 No Content\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".toByteArray())
                            path == manifestPath -> {
                                val data = playlist(measured.toSet()).toByteArray()
                                out.write("HTTP/1.1 200 OK\r\nContent-Type: application/x-mpegURL\r\nContent-Length: ${data.size}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n".toByteArray())
                                if (method == "GET") out.write(data)
                            }
                            path.endsWith("/init.mp4") -> {
                                out.write("HTTP/1.1 200 OK\r\nContent-Type: audio/mp4\r\nContent-Length: ${initBytes.size}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n".toByteArray())
                                if (method == "GET") out.write(initBytes)
                            }
                            path.contains("/seg/") && path.endsWith(".m4s") -> {
                                val idx = path.substringAfterLast('/').removeSuffix(".m4s").toInt()
                                val (status, detail) = segment(method, idx)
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
                            else -> out.write("HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".toByteArray())
                        }
                        out.flush()
                    }
                }
            }
        }

        override fun close() {
            runCatching { server.close() }
            thread.join(2000)
        }
    }

    @Test
    fun realMedia3ServiceVerifiesLastMsReselect502ClockShortReadAndLegacyNoMarker() = runBlocking {
        val context = InstrumentationRegistry.getInstrumentation().targetContext
        val token = SessionToken(context, ComponentName(context, CodaPlaybackService::class.java))
        val future = withContext(Dispatchers.Main) { MediaController.Builder(context, token).buildAsync() }
        val ctrl = future.get(10, TimeUnit.SECONDS)
        val init = synthPcmInit(48000)
        val tempRoot = File(context.cacheDir, "isolated-seg-test").apply { deleteRecursively(); mkdirs() }

        try {
            // 1. last_ms (2047 / 2044)
            run {
                val ticket = "1".repeat(32)
                val seg0 = synthPcmFragment(1, 0L, 49152)
                val seg1 = synthPcmFragment(2, 49152L, 49152)
                val srv = IsolatedBridge(
                    ticket = ticket,
                    playlist = { m ->
                        val d1 = if (1 in m) 49152.0 / 48000.0 else 1.020
                        String.format(
                            Locale.US,
                            "#EXTM3U\n#EXT-X-VERSION:7\n#EXT-X-PLAYLIST-TYPE:VOD\n#EXT-X-TARGETDURATION:2\n" +
                                "#EXT-X-MEDIA-SEQUENCE:0\n#EXT-X-MAP:URI=\"init.mp4\"\n$REMEASURE_TAG\n" +
                                "#EXTINF:%.9f,\nseg/0.m4s\n#EXTINF:%.9f,\nseg/1.m4s\n#EXT-X-ENDLIST\n",
                            49152.0 / 48000.0,
                            d1,
                        )
                    },
                    initBytes = init,
                    segment = { _, i -> 200 to (null to if (i == 0) seg0 else seg1) },
                )
                val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
                val bridge = BridgeApiClient(initialBaseUrl = srv.baseUrl, storage = MemoryDirectStorage(File(tempRoot, "s1")))
                val coord = PlaybackCoordinator(bridge, scope).apply { mediaController = ctrl }
                val listener = createCoordinatorPlayerListener(coord, bridge, ctrl)
                try {
                    assertTrue(bridge.checkHealth())
                    withContext(Dispatchers.Main) {
                        ctrl.addListener(listener)
                        coord.playSongList(listOf(SongModel("last_ms", "demo", "2047测试", durationMs = 2044L)), 0)
                    }
                    withTimeout(10_000) {
                        while (withContext(Dispatchers.Main) { ctrl.playbackState != Player.STATE_READY }) delay(25)
                    }
                    withContext(Dispatchers.Main) {
                        ctrl.pause()
                        coord.seekTo(2047L)
                        assertEquals(2047L, coord.positionMs)
                    }
                    withTimeout(10_000) {
                        while (withContext(Dispatchers.Main) { ctrl.duration < 2048L }) delay(25)
                    }
                    withContext(Dispatchers.Main) {
                        assertEquals(2048L, ctrl.duration)
                        ctrl.play()
                    }
                    withTimeout(10_000) {
                        while (withContext(Dispatchers.Main) { ctrl.playbackState != Player.STATE_ENDED }) delay(25)
                    }
                    assertNull(withContext(Dispatchers.Main) { ctrl.playerError })
                } finally {
                    withContext(Dispatchers.Main) { ctrl.removeListener(listener); ctrl.stop(); ctrl.clearMediaItems() }
                    scope.cancel()
                    srv.close()
                }
            }

            // 2. reselect（超出 50s 预缓冲窗口的第 43/44 片冷跳重选：HEAD seg/43 后改选 seg/44，绝不 GET seg/43）
            run {
                val ticket = "2".repeat(32)
                val partCount = 45
                val partSec = 65536.0 / 48000.0
                val srv = IsolatedBridge(
                    ticket = ticket,
                    playlist = { m ->
                        buildString {
                            append("#EXTM3U\n#EXT-X-VERSION:7\n#EXT-X-PLAYLIST-TYPE:VOD\n#EXT-X-TARGETDURATION:2\n#EXT-X-MEDIA-SEQUENCE:0\n#EXT-X-MAP:URI=\"init.mp4\"\n$REMEASURE_TAG\n")
                            for (i in 0 until partCount) {
                                val d = if (i < 43 || i in m) partSec else 1.370
                                append(String.format(Locale.US, "#EXTINF:%.9f,\nseg/%d.m4s\n", d, i))
                            }
                            append("#EXT-X-ENDLIST\n")
                        }
                    },
                    initBytes = init,
                    segment = { _, i -> 200 to (null to synthPcmFragment(i + 1, i.toLong() * 65536L, 65536)) },
                )
                val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
                val bridge = BridgeApiClient(initialBaseUrl = srv.baseUrl, storage = MemoryDirectStorage(File(tempRoot, "s2")))
                val coord = PlaybackCoordinator(bridge, scope).apply { mediaController = ctrl }
                val listener = createCoordinatorPlayerListener(coord, bridge, ctrl)
                try {
                    assertTrue(bridge.checkHealth())
                    withContext(Dispatchers.Main) {
                        ctrl.addListener(listener)
                        coord.playSongList(listOf(SongModel("reselect", "demo", "冷跳重选", durationMs = 61_449L)), 0)
                    }
                    withTimeout(10_000) {
                        while (withContext(Dispatchers.Main) { ctrl.playbackState != Player.STATE_READY }) delay(25)
                    }
                    withContext(Dispatchers.Main) {
                        ctrl.pause()
                        // 未测第 43 片时 ends[43]=60079ms，实测后左移至 60074ms -> 60076ms 必须改选第 44 片。
                        coord.seekTo(60_076L)
                    }
                    withTimeout(10_000) {
                        while (withContext(Dispatchers.Main) { ctrl.duration != 61_440L }) delay(25)
                    }
                    assertEquals(0, srv.requests.count { it.method == "GET" && it.path.endsWith("/seg/43.m4s") })
                    assertEquals(1, srv.requests.count { it.method == "HEAD" && it.path.endsWith("/seg/43.m4s") })
                    assertEquals(1, srv.requests.count { it.method == "HEAD" && it.path.endsWith("/seg/44.m4s") })
                } finally {
                    withContext(Dispatchers.Main) { ctrl.removeListener(listener); ctrl.stop(); ctrl.clearMediaItems() }
                    scope.cancel()
                    srv.close()
                }
            }

            // 3. deterministic 502 clock -> 1 request, 0 retries, IPC extras preserve Duration/ClockRejected
            run {
                val ticket = "3".repeat(32)
                val seg0 = synthPcmFragment(1, 0L, 49152)
                val srv = IsolatedBridge(
                    ticket = ticket,
                    playlist = {
                        "#EXTM3U\n#EXT-X-VERSION:7\n#EXT-X-PLAYLIST-TYPE:VOD\n#EXT-X-TARGETDURATION:2\n#EXT-X-MEDIA-SEQUENCE:0\n" +
                            "#EXT-X-MAP:URI=\"init.mp4\"\n$REMEASURE_TAG\n#EXTINF:1.024000000,\nseg/0.m4s\n#EXTINF:1.020000000,\nseg/1.m4s\n#EXT-X-ENDLIST\n"
                    },
                    initBytes = init,
                    segment = { _, i -> if (i == 0) 200 to (null to seg0) else 502 to ("clock" to null) },
                )
                val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
                val bridge = BridgeApiClient(initialBaseUrl = srv.baseUrl, storage = MemoryDirectStorage(File(tempRoot, "s3")))
                val coord = PlaybackCoordinator(bridge, scope).apply { mediaController = ctrl }
                val listener = createCoordinatorPlayerListener(coord, bridge, ctrl)
                var receivedErr: PlaybackException? = null
                val spy = object : Player.Listener {
                    override fun onPlayerError(error: PlaybackException) {
                        receivedErr = error
                    }
                }
                try {
                    assertTrue(bridge.checkHealth())
                    withContext(Dispatchers.Main) {
                        ctrl.addListener(listener)
                        ctrl.addListener(spy)
                        coord.playSongList(listOf(SongModel("clock502", "demo", "502测试")), 0)
                    }
                    withTimeout(10_000) { while (receivedErr == null) delay(25) }
                    val err = requireNotNull(receivedErr)
                    val classified = classifyPlaybackError(err)
                    assertEquals(PlaybackStage.Duration, classified.stage)
                    assertEquals(PlaybackReason.ClockRejected, classified.reason)
                    assertEquals(1, srv.requests.count { it.method == "GET" && it.path.endsWith("/seg/1.m4s") })
                    val diag = LocalDiagnostics.export()
                    assertTrue(diag.contains("stage=Duration reason=ClockRejected"))
                    assertFalse(diag.contains(ticket))
                    assertFalse(diag.contains("127.0.0.1"))
                } finally {
                    withContext(Dispatchers.Main) { ctrl.removeListener(spy); ctrl.removeListener(listener); ctrl.stop(); ctrl.clearMediaItems() }
                    scope.cancel()
                    srv.close()
                }
            }

            // 4. ShortRead -> bounded retries & Fetch/ShortRead
            run {
                val ticket = "4".repeat(32)
                val seg0 = synthPcmFragment(1, 0L, 49152)
                val seg1Full = synthPcmFragment(2, 49152L, 49152)
                val srv = IsolatedBridge(
                    ticket = ticket,
                    playlist = {
                        "#EXTM3U\n#EXT-X-VERSION:7\n#EXT-X-PLAYLIST-TYPE:VOD\n#EXT-X-TARGETDURATION:2\n#EXT-X-MEDIA-SEQUENCE:0\n" +
                            "#EXT-X-MAP:URI=\"init.mp4\"\n$REMEASURE_TAG\n#EXTINF:1.024000000,\nseg/0.m4s\n#EXTINF:1.024000000,\nseg/1.m4s\n#EXT-X-ENDLIST\n"
                    },
                    initBytes = init,
                    segment = { _, i ->
                        if (i == 0) 200 to (null to seg0)
                        else 200 to (seg1Full.size.toString() to seg1Full.copyOf(seg1Full.size - 1))
                    },
                )
                val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
                val bridge = BridgeApiClient(initialBaseUrl = srv.baseUrl, storage = MemoryDirectStorage(File(tempRoot, "s4")))
                val coord = PlaybackCoordinator(bridge, scope).apply { mediaController = ctrl }
                val listener = createCoordinatorPlayerListener(coord, bridge, ctrl)
                var receivedErr: PlaybackException? = null
                val spy = object : Player.Listener {
                    override fun onPlayerError(error: PlaybackException) {
                        receivedErr = error
                    }
                }
                try {
                    assertTrue(bridge.checkHealth())
                    withContext(Dispatchers.Main) {
                        ctrl.addListener(listener)
                        ctrl.addListener(spy)
                        coord.playSongList(listOf(SongModel("shortread", "demo", "短读测试")), 0)
                    }
                    withTimeout(10_000) { while (receivedErr == null) delay(25) }
                    val classified = classifyPlaybackError(requireNotNull(receivedErr))
                    assertEquals(PlaybackStage.Fetch, classified.stage)
                    assertEquals(PlaybackReason.ShortRead, classified.reason)
                    assertEquals(
                        1 + SegmentLoadErrorPolicy.MAX_TRANSIENT_RETRIES,
                        srv.requests.count { it.method == "GET" && it.path.endsWith("/seg/1.m4s") },
                    )
                } finally {
                    withContext(Dispatchers.Main) { ctrl.removeListener(spy); ctrl.removeListener(listener); ctrl.stop(); ctrl.clearMediaItems() }
                    scope.cancel()
                    srv.close()
                }
            }

            // 5. Legacy host without #CODA-REMEASURE:1 -> 0 extra refresh/HEAD requests on seek
            run {
                val ticket = "5".repeat(32)
                val seg0 = synthPcmFragment(1, 0L, 49152)
                val seg1 = synthPcmFragment(2, 49152L, 49152)
                val srv = IsolatedBridge(
                    ticket = ticket,
                    playlist = {
                        "#EXTM3U\n#EXT-X-VERSION:7\n#EXT-X-PLAYLIST-TYPE:VOD\n#EXT-X-TARGETDURATION:2\n#EXT-X-MEDIA-SEQUENCE:0\n" +
                            "#EXT-X-MAP:URI=\"init.mp4\"\n#EXTINF:1.024000000,\nseg/0.m4s\n#EXTINF:1.024000000,\nseg/1.m4s\n#EXT-X-ENDLIST\n"
                    },
                    initBytes = init,
                    segment = { _, i -> 200 to (null to if (i == 0) seg0 else seg1) },
                )
                val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
                val bridge = BridgeApiClient(initialBaseUrl = srv.baseUrl, storage = MemoryDirectStorage(File(tempRoot, "s5")))
                val coord = PlaybackCoordinator(bridge, scope).apply { mediaController = ctrl }
                val listener = createCoordinatorPlayerListener(coord, bridge, ctrl)
                try {
                    assertTrue(bridge.checkHealth())
                    withContext(Dispatchers.Main) {
                        ctrl.addListener(listener)
                        coord.playSongList(listOf(SongModel("legacy", "demo", "旧端无标志")), 0)
                    }
                    withTimeout(10_000) {
                        while (withContext(Dispatchers.Main) { ctrl.playbackState != Player.STATE_READY }) delay(25)
                    }
                    val manifestCountBefore = srv.requests.count { it.method == "GET" && it.path.endsWith("/index.m3u8") }
                    withContext(Dispatchers.Main) {
                        ctrl.pause()
                        coord.seekTo(500L)
                    }
                    delay(300)
                    assertEquals(manifestCountBefore, srv.requests.count { it.method == "GET" && it.path.endsWith("/index.m3u8") })
                    assertEquals(0, srv.requests.count { it.method == "HEAD" })
                } finally {
                    withContext(Dispatchers.Main) { ctrl.removeListener(listener); ctrl.stop(); ctrl.clearMediaItems() }
                    scope.cancel()
                    srv.close()
                }
            }
        } finally {
            withContext(Dispatchers.Main) {
                MediaController.releaseFuture(future)
            }
            tempRoot.deleteRecursively()
        }
    }
}
