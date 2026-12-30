// 用本机 QuickJS 插件和真实五片合成信号回归清单、定位、预热、切歌取消与清理。
package dev.codaomni.shared

import kotlinx.coroutines.delay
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
                    totalDurationSec:4.021333335, initPath:song.id+'/init.mp4', initBlob:blob(0),
                    segments:[0,1,2,3,4].map(index=>({
                      index, durationSec:index===4?0.010666667:1.002666667, ready:index===0,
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
    fun onlyQueuedFetchMayRetry() = runBlocking {
        var attempts = 0
        val result = fetchWhenAvailable(50) { started ->
            if (++attempts == 1) kotlinx.coroutines.awaitCancellation()
            started()
            JSONObject().put("ok", true)
        }
        assertTrue(result.getBoolean("ok"))
        assertEquals(2, attempts)
        val failure = runCatching {
            fetchWhenAvailable(50) { started ->
                started()
                attempts++
                kotlinx.coroutines.awaitCancellation()
            }
        }
        assertTrue(failure.isFailure)
        assertEquals(3, attempts)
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
