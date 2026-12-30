// 用本机 QuickJS 插件和真实五片合成信号回归清单、定位、预热、切歌取消与清理。
package dev.codaomni.shared

import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.ByteArrayOutputStream
import java.io.File
import java.net.URL
import java.util.Base64
import java.util.zip.ZipEntry
import java.util.zip.ZipOutputStream
import kotlin.io.path.createTempDirectory

class SegmentedPlaybackTest {
    private val audio = File("../../../core/test/fixtures/segments.mp4").readBytes()
    private val bounds = listOf(0, 729, 6932, 13242, 19565, 25970, 26257)
    private fun part(i: Int) = audio.copyOfRange(bounds[i], bounds[i + 1])

    private fun plugin(): ByteArray {
        val data = JSONArray((0..5).map { Base64.getEncoder().encodeToString(part(it)) })
        val manifest = """{"coda":1,"id":"stream-test","version":"1.0.0","main":"main.js","sources":[{"id":"demo","name":"分段"}]}"""
        val js = """
            module.exports.activate = function(coda) {
              const parts = $data;
              const blob = i => coda.media.publishAudio(coda.codec.base64.decode(parts[i]), {mimeType:'audio/mp4'});
              let closed = 0, warm = '', order = [];
              coda.sources.register({ id:'demo', capabilities:{'playback.audio@1': {
                async getAudioSource(song) {
                  order = [];
                  return await coda.media.publishSegmentedStream({
                    ok:true, streamId:song.id, format:'fmp4-hls', mimeType:'audio/mp4',
                    totalDurationSec:4.012666667, initPath:song.id+'/init.mp4', initBlob:blob(0),
                    segments:[0,1,2,3,4].map(index=>({
                      index, durationSec:index===0?1.002666667:index===4?0.01:1.00, ready:index===0,
                      ...(index===0?{path:song.id+'/seg_0.m4s',blob:blob(1)}:{})
                    }))
                  },'core');
                },
                async stream_fetch_segment({index,streamId}) {
                  order.push(index);
                  if (index===1) await new Promise(done=>setTimeout(done,streamId==='cancel'?5000:450));
                  return {ok:true,path:streamId+'/seg_'+index+'.m4s',blob:blob(index+1)};
                },
                stream_close() {closed++;return {ok:true};},
                prefetchTrack(req) { warm=req.song.id;return true; },
                status() { return {order,closed,warm}; }
              }}});
            };
        """.trimIndent()
        val output = ByteArrayOutputStream()
        ZipOutputStream(output).use { zip ->
            for ((name, content) in mapOf("plugin.json" to manifest, "main.js" to js)) {
                zip.putNextEntry(ZipEntry(name))
                zip.write(content.toByteArray())
                zip.closeEntry()
            }
        }
        return output.toByteArray()
    }

    @Test
    fun accumulatedRoundingIsCorrectedInIndexOrder() {
        val file = File.createTempFile("estimate", ".mp4")
        try {
            file.writeBytes(part(0))
            val clock = requireNotNull(FragmentClock.read(file))
            val durations = doubleArrayOf(1.024, 1.02, 1.02, 1.02, 1.02, 1.02, 0.26)
            assertEquals(6.384, durations.sum(), 1e-9)
            for (i in listOf(6, 3, 1, 5, 4, 2)) {
                // 只构造计时盒与等长明文占位，样本时长来自 trun。
                val frames = if (i == 6) 12336 else 49152
                val data = java.nio.ByteBuffer.allocate(76)
                fun box(size: Int, tag: String) { data.putInt(size).put(tag.toByteArray()) }
                box(64, "moof")
                box(56, "traf")
                box(24, "tfhd")
                data.putInt(0x020018).putInt(1).putInt(0).putInt(4)
                box(24, "trun")
                data.putInt(0x101).putInt(1).putInt(72).putInt(frames)
                box(12, "mdat")
                data.putInt(0)
                file.writeBytes(data.array())
                durations[i] = clock.measure(file, durations[i])
            }
            assertEquals(6.401, durations.sum(), 1e-9)
        } finally {
            file.delete()
        }
    }

    @Test
    fun damagedSampleTablesCannotCorrectTimeline() {
        val file = File.createTempFile("clock", ".mp4")
        try {
            file.writeBytes(part(0))
            val clock = requireNotNull(FragmentClock.read(file))
            file.writeBytes(part(1))
            assertEquals(48128.0 / 48000, clock.measure(file, 1.0), 1e-9)
            assertTrue(runCatching { clock.measure(file, 1.02) }.isFailure)
            file.writeBytes(part(1).copyOf(part(1).size - 1))
            assertTrue(runCatching { clock.measure(file, 1.0) }.isFailure)
            file.writeBytes(part(1).apply { fill(0, 48, 52) })
            assertTrue(runCatching { clock.measure(file, 1.0) }.isFailure)
        } finally {
            file.delete()
        }
    }

    @Test
    fun onlyQueuedFetchMayRetryAndWaitIsBoundedAndCancellable() = runBlocking {
        var attempts = 0
        val result = fetchWhenAvailable(timeoutMs = 50, maxWaitMs = 200, retryDelayMs = 10) { started ->
            if (++attempts == 1) kotlinx.coroutines.awaitCancellation()
            started()
            JSONObject().put("ok", true)
        }
        assertTrue(result.getBoolean("ok"))
        assertEquals(2, attempts)

        val failure = runCatching {
            fetchWhenAvailable(timeoutMs = 50, maxWaitMs = 200, retryDelayMs = 10) { started ->
                started()
                attempts++
                kotlinx.coroutines.awaitCancellation()
            }
        }
        assertTrue(failure.exceptionOrNull() is SegmentFailureException)
        assertEquals(SegmentError.TIMEOUT, (failure.exceptionOrNull() as SegmentFailureException).error)
        assertEquals(3, attempts)

        // 锁持续阻塞且从未 started 时，必须在总上限内退出，不能无限循环。
        var blockedAttempts = 0
        val startedNs = System.nanoTime()
        val capped = runCatching {
            fetchWhenAvailable(timeoutMs = 30, maxWaitMs = 90, retryDelayMs = 10) {
                blockedAttempts++
                kotlinx.coroutines.awaitCancellation()
            }
        }
        val elapsedMs = (System.nanoTime() - startedNs) / 1_000_000L
        assertTrue(capped.exceptionOrNull() is SegmentFailureException)
        assertEquals(SegmentError.TIMEOUT, (capped.exceptionOrNull() as SegmentFailureException).error)
        assertTrue("总等待应命中上限而非单次立即失败: attempts=$blockedAttempts", blockedAttempts >= 2)
        assertTrue("总等待应受上限约束: elapsedMs=$elapsedMs", elapsedMs < 1_000L)

        // 外部取消必须立刻传播 CancellationException。
        var cancelledProp = false
        val job = launch {
            try {
                fetchWhenAvailable(timeoutMs = 5_000, maxWaitMs = 10_000, retryDelayMs = 10) {
                    kotlinx.coroutines.awaitCancellation()
                }
            } catch (e: CancellationException) {
                cancelledProp = true
                throw e
            }
        }
        delay(30)
        job.cancel()
        job.join()
        assertTrue(cancelledProp)
    }

    @Test
    fun realLoopbackAndCancellation() = runBlocking {
        val dir = createTempDirectory("segments-").toFile()
        val client = BridgeApiClient(storage = MemoryDirectStorage(dir))
        val engine = client.pluginEngine
        engine.installPluginZipBytes(plugin())
        val host = requireNotNull(engine.findHostForSource("demo")).second
        suspend fun status() = host.invoke("demo", "playback.audio@1", "status") as JSONObject
        suspend fun open(id: String): String {
            val song = SongModel(id, "demo", "分段测试")
            val resolved = requireNotNull(client.resolveAudioFull(song))
            assertEquals(resolved.unavailableMessage, "application/x-mpegURL", resolved.mimeType)
            return resolved.url
        }
        try {
            client.prefetchTrack(SongModel("next", "demo", "下一首"))
            assertEquals("next", status().getString("warm"))
            val url = open("first")
            val root = url.substringBeforeLast('/')
            val text = URL(url).readText()
            assertTrue(text.contains("#EXT-X-MAP:URI=\"init.mp4\""))
            assertEquals(5, text.lines().count { it.startsWith("#EXTINF:") })
            assertArrayEquals(part(0), URL("$root/init.mp4").readBytes())
            assertArrayEquals(part(1), URL("$root/seg/0.m4s").readBytes())
            assertArrayEquals(part(4), URL("$root/seg/3.m4s").readBytes())
            assertTrue(status().getJSONArray("order").toString().startsWith("[1,3"))
            assertArrayEquals(part(5), URL("$root/seg/4.m4s").readBytes())
            assertArrayEquals(part(3), URL("$root/seg/2.m4s").readBytes())
            val updatedManifest = URL(url).readText()
            assertTrue(updatedManifest.contains(REMEASURE_TAG))
            val corrected = updatedManifest.lines().filter { it.startsWith("#EXTINF:") }
                .map { it.substringAfter(':').substringBefore(',').toDouble() }
            assertEquals(4.021333333, corrected.sum(), 1e-8)
            val candidate = open("candidate")
            assertTrue(URL(url).readText().contains("#EXTM3U"))
            assertTrue(URL(candidate).readText().contains("#EXTM3U"))
            client.releaseStream(candidate)
            assertTrue(URL(url).readText().contains("#EXTM3U"))
            client.releaseStream(url)
            withTimeout(2000) { while (status().getInt("closed") < 2) delay(20) }
            val next = open("cancel")
            delay(100)
            client.releaseStream(next)
            withTimeout(2000) { while (status().getInt("closed") < 3) delay(20) }
            assertTrue(dir.walk().none { it.extension == "m4a" })
            val logoutStream = open("cancel")
            delay(100)
            withTimeout(2000) { engine.logout("demo") }
            assertTrue(!localStreamRegistered(logoutStream))
            assertTrue(runCatching { URL(logoutStream).readText() }.isFailure)
        } finally {
            host.close()
            dir.deleteRecursively()
        }
    }
}
