// 直接读取 core/native 共享 23 组 CSV 与合成 ALAC 种子，验证 shared 宿主层、片时钟、错误分类与异常脱敏，不在测试体手写播放器定位循环。
package dev.codaomni.shared

import kotlinx.coroutines.runBlocking
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.ByteArrayOutputStream
import java.io.File
import java.net.InetSocketAddress
import java.net.ServerSocket
import java.nio.ByteBuffer
import java.util.zip.ZipEntry
import java.util.zip.ZipOutputStream
import kotlin.concurrent.thread
import kotlin.io.path.createTempDirectory

class SegmentContractTest {
    private val csvFile = File("../../../core/native/tests/fixtures/timeline.csv")
    private val seedBytes = File("../../../core/native/tests/fixtures/silent.mp4").readBytes()

    private data class VectorCase(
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

    private fun loadCases(): List<VectorCase> = csvFile.readLines().drop(1).map { line ->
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

    private fun synthInit(rateHz: Int): ByteArray {
        val init = seedBytes.copyOfRange(0, 711)
        val be = ByteBuffer.allocate(4).putInt(rateHz).array()
        for (offset in listOf(56, 272, 443, 481)) {
            System.arraycopy(be, 0, init, offset, 4)
        }
        return init
    }

    private fun synthFragment(index: Int, stridePackets: Int, packets: Int): ByteArray {
        val data = seedBytes.copyOfRange(711, 711 + 108 + 19 * packets)
        val buf = ByteBuffer.wrap(data)
        buf.putInt(20, index + 1)
        buf.putLong(72, index.toLong() * stridePackets.toLong() * 4096L)
        buf.putInt(92, packets)
        buf.putInt(100, 8 + 19 * packets)
        return data
    }

    private fun synthSingleSampleFragment(frames: Int): ByteArray {
        val buf = ByteBuffer.allocate(76)
        for (field in intArrayOf(
            64, 0x6d6f6f66, 56, 0x74726166,
            24, 0x74666864, 0x020018, 1, 0, 4,
            24, 0x7472756e, 0x101, 1, 72, frames,
            12, 0x6d646174, 0,
        )) {
            buf.putInt(field)
        }
        return buf.array()
    }

    private suspend fun installFixturePlugin(storage: DirectStorage): InstalledLocalPlugin {
        val lib = "fixture-lib".toByteArray()
        val manifest = """{"coda":1,"id":"contract-test","version":"1.0.0","main":"main.js",
            "sources":[{"id":"demo"}],"permissions":["native-addon"],
            "nativeAddons":{"aarch64-linux-android":{"path":"native/libdemo.so","sha256":"${DirectHttp.sha256Hex(lib)}"}}}"""
        val script = """
            module.exports.activate = function(coda) {
              coda.sources.register({id:'demo',capabilities:{'playback.audio@1':{
                async getAudioSource(song, quality) {
                  const d = await coda.native.call('core', 'stream_open', { song, quality });
                  return await coda.media.publishSegmentedStream(d, 'core');
                }
              }}});
            };
        """.trimIndent()
        val out = ByteArrayOutputStream()
        ZipOutputStream(out).use { zip ->
            for ((name, bytes) in mapOf(
                "plugin.json" to manifest.toByteArray(),
                "main.js" to script.toByteArray(),
                "native/libdemo.so" to lib,
            )) {
                zip.putNextEntry(ZipEntry(name))
                zip.write(bytes)
                zip.closeEntry()
            }
        }
        val bytes = out.toByteArray()
        return PluginZipInstaller.installFromZipBytes(storage, bytes, DirectHttp.sha256Hex(bytes))
    }

    private fun assertSanitizedExceptionChain(ex: Throwable, secretTicket: String) {
        var cursor: Throwable? = ex
        while (cursor != null) {
            val msg = cursor.message.orEmpty()
            assertFalse("异常消息泄露票据: $msg", msg.contains(secretTicket))
            assertFalse("异常消息泄露回环地址: $msg", msg.contains("127.0.0.1"))
            assertFalse("异常消息泄露代理路径: $msg", msg.contains("/api/proxy/stream/"))
            cursor = cursor.cause
        }
    }

    @Test
    fun pureContractBoundariesToleranceAndInitSampleRate() {
        val dir = createTempDirectory("clock-bounds-").toFile().canonicalFile
        try {
            for ((rate, passExtra, failExtra) in listOf(Triple(48000, 240, 241), Triple(44100, 221, 222))) {
                val initBytes = synthInit(rate)
                assertEquals(rate, readInitSampleRate(initBytes))
                val init = File(dir, "init_$rate.mp4").apply { writeBytes(initBytes) }
                val clock = requireNotNull(FragmentClock.read(init))
                assertEquals(rate.toLong(), clock.scale)
                val okFile = File(dir, "ok_$rate.m4s").apply { writeBytes(synthSingleSampleFragment(rate + passExtra)) }
                assertEquals((rate + passExtra).toDouble() / rate, clock.measure(okFile, 1.0), 1e-9)
                val badFile = File(dir, "bad_$rate.m4s").apply { writeBytes(synthSingleSampleFragment(rate + failExtra)) }
                val badEx = runCatching { clock.measure(badFile, 1.0) }.exceptionOrNull()
                assertTrue(badEx is FragmentClockException)
                assertNull(badEx?.cause)
                val shortFile = File(dir, "short_$rate.m4s").apply { writeBytes(okFile.readBytes().copyOf(okFile.length().toInt() - 1)) }
                assertTrue(runCatching { clock.measure(shortFile, 1.0) }.exceptionOrNull() is FragmentClockException)
                assertTrue(runCatching { clock.measure(okFile, Double.NaN) }.exceptionOrNull() is FragmentClockException)
            }
            assertNull(readInitSampleRate(ByteArray(0)))
            assertNull(readInitSampleRate(byteArrayOf(1, 2, 3, 4)))
        } finally {
            dir.deleteRecursively()
        }

        assertNull(SegmentTimeline.fromNanos(longArrayOf(), true))
        assertNull(SegmentTimeline.fromNanos(longArrayOf(0L), true))
        assertNull(SegmentTimeline.fromNanos(LongArray(MAX_SEGMENTS + 1) { 1_000_000_000L }, true))
        val single = requireNotNull(SegmentTimeline.fromNanos(longArrayOf(1_000_000_000L), true))
        val two = requireNotNull(SegmentTimeline.fromNanos(longArrayOf(1_000_000_000L, 1_000_000_000L), true))
        assertEquals(TimelineIssue.InvalidManifest, single.refresh(two))
        assertEquals(TimelineVerifyResult.Err(TimelineIssue.Incomplete), single.verify(0, false, 48000, 2, 96000, 2048))
        assertTrue(single.verify(0, true, 48000, 2, 96001, 2048) is TimelineVerifyResult.Err)
        assertEquals(
            TimelineVerifyResult.Err(TimelineIssue.FrameMismatch(-1)),
            single.verify(0, true, 48000, 2, 95998, 2048),
        )
        assertEquals(TimelineIssue.EarlyEnd, TimelineEnd.Estimated.afterDrain(false, 1000, 2501))
        assertNull(TimelineEnd.Estimated.afterDrain(false, 1000, 2500))
        assertEquals(TimelineIssue.Empty, TimelineEnd.Measured.afterDrain(false, 0, 2500))
        val four = requireNotNull(SegmentTimeline.fromNanos(LongArray(4) { 1_002_666_667L }, true))
        assertEquals(SeekPoint(3, 0), four.locate(3008, 48000))
        assertEquals(SeekPoint(3, 48128), four.locate(Long.MAX_VALUE / 2_000_000L, 48000))
    }

    @Test
    fun hostPublishesRemeasurePlaylistsAndClassifiesFaultsForAll23SharedCsvVectors() = runBlocking {
        val cases = loadCases()
        assertEquals(23, cases.size)
        val dir = createTempDirectory("android-host-csv-23-").toFile().canonicalFile
        val storage = MemoryDirectStorage(dir)
        val plugin = installFixturePlugin(storage)

        try {
            for (case in cases) {
                val stride = case.frames / 4096
                val channel = object : NativeTransport {
                    override val targets = listOf("aarch64-linux-android")
                    override suspend fun send(module: NativeModule, method: String, params: JSONObject): JSONObject {
                        return when (method) {
                            "stream_open" -> {
                                val id = "csv_${case.id}"
                                val folder = module.stream(id).apply { mkdirs() }
                                File(folder, "init.mp4").writeBytes(
                                    if (case.fault == "Init") ByteArray(0) else synthInit(case.rateHz),
                                )
                                val segs = JSONArray()
                                var totalSec = 0.0
                                for (i in 0 until case.parts) {
                                    val ready = case.knownAll || i == 0
                                    val dur = if (ready) {
                                        case.partFrames(i).toDouble() / case.rateHz.toDouble()
                                    } else {
                                        case.estimateMs.toDouble() / 1000.0
                                    }
                                    totalSec += dur
                                    val row = JSONObject()
                                        .put("index", i)
                                        .put("durationSec", dur)
                                        .put("ready", ready)
                                    if (ready) {
                                        val bytes = synthFragment(i, stride, case.partFrames(i) / 4096)
                                        File(folder, "seg_$i.m4s").writeBytes(bytes)
                                        row.put("path", "$id/seg_$i.m4s")
                                    }
                                    segs.put(row)
                                }
                                JSONObject()
                                    .put("ok", true)
                                    .put("streamId", id)
                                    .put("format", "fmp4-hls")
                                    .put("mimeType", "audio/mp4")
                                    .put("totalDurationSec", totalSec)
                                    .put("initPath", "$id/init.mp4")
                                    .put("segments", segs)
                            }
                            "stream_fetch_segment" -> {
                                val id = params.getString("streamId")
                                val idx = params.getInt("index")
                                val folder = module.stream(id)
                                val isLast = idx + 1 == case.parts
                                if (isLast) {
                                    when (case.fault) {
                                        "Missing" -> return JSONObject()
                                            .put("ok", false)
                                            .put("code", "fetch_failed")
                                            .put("message", "missing part")
                                        "Timeout" -> throw PluginNativeException("native-timeout", "timed out")
                                        "Clock" -> {
                                            val bad = synthFragment(idx, stride, case.partFrames(idx) / 4096 - 1)
                                            File(folder, "seg_$idx.m4s").writeBytes(bad)
                                            return JSONObject().put("ok", true).put("path", "$id/seg_$idx.m4s").put("bytes", bad.size)
                                        }
                                        "ShortRead" -> {
                                            val full = synthFragment(idx, stride, case.partFrames(idx) / 4096)
                                            val cut = full.copyOf(full.size - 1)
                                            File(folder, "seg_$idx.m4s").writeBytes(cut)
                                            return JSONObject().put("ok", true).put("path", "$id/seg_$idx.m4s").put("bytes", cut.size)
                                        }
                                    }
                                }
                                val data = synthFragment(idx, stride, case.partFrames(idx) / 4096)
                                File(folder, "seg_$idx.m4s").writeBytes(data)
                                JSONObject().put("ok", true).put("path", "$id/seg_$idx.m4s").put("bytes", data.size)
                            }
                            else -> JSONObject().put("ok", true)
                        }
                    }

                    override fun close() = Unit
                }

                val host = QuickJsPluginHost(plugin, storage, native = PluginNativeBridge(plugin, storage, channel))
                var streamUrl: String? = null
                try {
                    val song = JSONObject().put("id", case.id).put("sourceId", "demo")
                    if (case.fault == "Init") {
                        val failed = host.invoke("demo", "playback.audio@1", "getAudioSource", JSONArray().put(song).put("hq")) as JSONObject
                        assertTrue(case.id, failed.optBoolean("unavailable"))
                        assertTrue(case.id, failed.optString("url").isEmpty())
                        continue
                    }
                    val receipt = host.invoke("demo", "playback.audio@1", "getAudioSource", JSONArray().put(song).put("hq")) as JSONObject
                    val url = receipt.getString("url")
                    streamUrl = url
                    val ticket = url.substringAfter("/api/proxy/stream/").substringBefore('/')
                    val manifestText = readStreamManifest(url)
                    assertTrue(case.id, manifestText.contains(REMEASURE_TAG))
                    val parsed = requireNotNull(SegmentTimeline.parseHlsPlaylist(manifestText))
                    assertEquals(case.id, case.parts, parsed.count)

                    val last = case.parts - 1
                    when (case.fault) {
                        "Missing", "Timeout", "Clock" -> {
                            val ex = runCatching { probeStreamSegment(url, last) }.exceptionOrNull() as? StreamResourceException
                            assertNotNull(case.id, ex)
                            assertEquals(case.id, case.stage, ex!!.stage.name)
                            assertEquals(case.id, case.reason, ex.reason.name)
                            assertFalse(case.id, ex.retryable)
                            assertNull(case.id, ex.cause)
                            assertSanitizedExceptionChain(ex, ticket)
                        }
                        "ShortRead" -> {
                            // 盘上坏片在宿主侧即被 FragmentClock 拦截返回确定性 502 clock；HTTP 传输短读在 app 层回归验证。
                            val ex = runCatching { probeStreamSegment(url, last) }.exceptionOrNull() as? StreamResourceException
                            assertNotNull(case.id, ex)
                            assertEquals(PlaybackStage.Duration, ex!!.stage)
                            assertEquals(PlaybackReason.ClockRejected, ex.reason)
                            assertFalse(ex.retryable)
                            assertSanitizedExceptionChain(ex, ticket)
                        }
                        else -> {
                            probeStreamSegment(url, last)
                            val afterProbe = requireNotNull(SegmentTimeline.parseHlsPlaylist(readStreamManifest(url)))
                            assertEquals(
                                case.id,
                                case.partFrames(last).toDouble() / case.rateHz.toDouble(),
                                requireNotNull(afterProbe.partSeconds(last)),
                                1e-8,
                            )
                        }
                    }
                } finally {
                    streamUrl?.let { releaseLocalStream(it) }
                    host.close()
                }
            }
        } finally {
            dir.deleteRecursively()
        }
    }

    @Test
    fun streamResourceClassifiesDeterministic502TransientErrorsAndSanitizesChain() {
        val server = ServerSocket().apply { bind(InetSocketAddress("127.0.0.1", 0)) }
        val ticket = "b".repeat(32)
        val base = "http://127.0.0.1:${server.localPort}/api/proxy/stream/$ticket/"
        val manifest = "${base}index.m3u8"
        assertTrue(registerRemoteManifest(manifest) { true })
        val peer = thread(isDaemon = true) {
            while (!server.isClosed) {
                val socket = runCatching { server.accept() }.getOrNull() ?: break
                socket.use {
                    val req = it.getInputStream().bufferedReader().readLine() ?: return@use
                    val response = when {
                        req.contains("init.mp4") -> "HTTP/1.1 200 OK\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                        req.contains("seg/0.m4s") -> "HTTP/1.1 502 Bad Gateway\r\n$SEGMENT_ERROR_HEADER: clock\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                        req.contains("seg/1.m4s") -> "HTTP/1.1 502 Bad Gateway\r\n$SEGMENT_ERROR_HEADER: timeout\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                        req.contains("seg/2.m4s") -> "HTTP/1.1 502 Bad Gateway\r\n$SEGMENT_ERROR_HEADER: fetch\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                        req.contains("seg/3.m4s") -> "HTTP/1.1 504 Gateway Timeout\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                        req.contains("index.m3u8") -> "HTTP/1.1 200 OK\r\nContent-Length: 64\r\nConnection: close\r\n\r\n#EXTM3U\n"
                        else -> "HTTP/1.1 502 Bad Gateway\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                    }
                    it.getOutputStream().write(response.toByteArray())
                }
            }
        }
        try {
            val initEx = runCatching { openStreamResource(manifest, "${base}init.mp4", 0) }.exceptionOrNull() as StreamResourceException
            assertEquals(PlaybackStage.Init, initEx.stage)
            assertEquals(PlaybackReason.InvalidLength, initEx.reason)
            assertFalse(initEx.retryable)
            assertSanitizedExceptionChain(initEx, ticket)

            val clockEx = runCatching { openStreamResource(manifest, "${base}seg/0.m4s", 0) }.exceptionOrNull() as StreamResourceException
            assertEquals(PlaybackStage.Duration, clockEx.stage)
            assertEquals(PlaybackReason.ClockRejected, clockEx.reason)
            assertFalse(clockEx.retryable)
            assertSanitizedExceptionChain(clockEx, ticket)

            val timeout502Ex = runCatching { openStreamResource(manifest, "${base}seg/1.m4s", 0) }.exceptionOrNull() as StreamResourceException
            assertEquals(PlaybackStage.Fetch, timeout502Ex.stage)
            assertEquals(PlaybackReason.Timeout, timeout502Ex.reason)
            assertFalse(timeout502Ex.retryable)
            assertSanitizedExceptionChain(timeout502Ex, ticket)

            val fetchEx = runCatching { openStreamResource(manifest, "${base}seg/2.m4s", 0) }.exceptionOrNull() as StreamResourceException
            assertEquals(PlaybackStage.Fetch, fetchEx.stage)
            assertEquals(PlaybackReason.Rejected, fetchEx.reason)
            assertFalse(fetchEx.retryable)
            assertSanitizedExceptionChain(fetchEx, ticket)

            val gatewayTimeoutEx = runCatching { openStreamResource(manifest, "${base}seg/3.m4s", 0) }.exceptionOrNull() as StreamResourceException
            assertEquals(PlaybackStage.Fetch, gatewayTimeoutEx.stage)
            assertEquals(PlaybackReason.Timeout, gatewayTimeoutEx.reason)
            assertTrue(gatewayTimeoutEx.retryable)
            assertSanitizedExceptionChain(gatewayTimeoutEx, ticket)

            val untagged502Ex = runCatching { openStreamResource(manifest, "${base}seg/4.m4s", 0) }.exceptionOrNull() as StreamResourceException
            assertEquals(PlaybackStage.Fetch, untagged502Ex.stage)
            assertEquals(PlaybackReason.Rejected, untagged502Ex.reason)
            assertFalse(untagged502Ex.retryable)
            assertSanitizedExceptionChain(untagged502Ex, ticket)

            val shortManifestEx = runCatching { readStreamManifest(manifest) }.exceptionOrNull() as StreamResourceException
            assertEquals(PlaybackStage.Fetch, shortManifestEx.stage)
            assertEquals(PlaybackReason.ShortRead, shortManifestEx.reason)
            assertTrue(shortManifestEx.retryable)
            assertSanitizedExceptionChain(shortManifestEx, ticket)
        } finally {
            forgetRemoteManifest(manifest)
            server.close()
            peer.join(2000)
        }
    }
}
