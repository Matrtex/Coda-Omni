// 本机 HTTP 与 QuickJS 联测请求意图、同源降档、试听探测和解析缓存。
package dev.codaomni.shared

import kotlin.concurrent.thread
import kotlinx.coroutines.runBlocking
import org.json.JSONObject
import org.junit.Assert.*
import org.junit.Test
import java.io.File
import java.net.InetAddress
import java.net.ServerSocket
import java.util.concurrent.LinkedBlockingQueue
import kotlin.io.path.createTempDirectory

class AudioResolutionTest {
    private class Endpoint(reply: (String, Map<String, String>, String) -> String) : AutoCloseable {
        private val server = ServerSocket(0, 8, InetAddress.getByName("127.0.0.1"))
        val address = "http://127.0.0.1:${server.localPort}"
        private val listener = thread(isDaemon = true) {
            while (!server.isClosed) {
                val socket = runCatching { server.accept() }.getOrNull() ?: break
                socket.use {
                    val input = it.getInputStream().bufferedReader(Charsets.ISO_8859_1)
                    val path = input.readLine().split(" ")[1]
                    val headers = generateSequence { input.readLine() }.takeWhile { line -> line.isNotBlank() }
                        .associate { line -> line.substringBefore(':').lowercase() to line.substringAfter(':').trim() }
                    val body = ByteArray(headers["content-length"]?.toInt() ?: 0) { input.read().toByte() }
                    val response = reply(path, headers, body.toString(Charsets.UTF_8))
                    it.getOutputStream().write(response.toByteArray())
                }
            }
        }

        override fun close() {
            server.close()
            listener.join(1000)
        }
    }

    @Test
    fun rangeAndFullResponsesUseRealMimeAndTotalSize() = runBlocking {
        val server = Endpoint { path, headers, _ ->
            val authorized = headers["range"] == "bytes=0-1" && headers["x-source"] == "one"
            val full = path == "/200"
            val type = if (path == "/bad") "text/html" else "audio/flac; charset=binary"
            val total = when (path) {
                "/song" -> "9000000"
                "/unknown" -> "*"
                else -> "420000"
            }
            val status = if (!authorized) 403 else if (full) 200 else 206
            val length = if (full) "Content-Length: 420000" else "Content-Length: 2\r\nContent-Range: bytes 0-1/$total"
            "HTTP/1.1 $status Test\r\nConnection: close\r\nContent-Type: $type\r\n$length\r\n\r\n"
        }
        try {
            val model = ResolvedAudioModel(server.address, "无损", mapOf("X-Source" to "one"))
            suspend fun check(path: String) = validateResolvedAudioStream(model.copy(url = model.url + path), 240_000)
            for (path in listOf("/200", "/206")) {
                val stream = check(path)!!
                assertTrue(stream.isTrial)
                assertEquals("试听", stream.qualityLabel)
                assertEquals("audio/flac", stream.mimeType)
            }
            assertFalse(check("/song")!!.isTrial)
            assertFalse(check("/unknown")!!.isTrial)
            assertNull(check("/bad"))
            assertNull(validateResolvedAudioStream(model.copy(headers = emptyMap()), 240_000))
        } finally {
            server.close()
        }
    }

    @Test
    fun bridgeIntentAndOriginalSongFieldsRoundTrip() = runBlocking {
        val received = LinkedBlockingQueue<JSONObject>()
        val server = Endpoint { path, _, payload ->
            val response = if (path == "/api/health") """{"ok":true}""" else {
                received.add(JSONObject(payload))
                """{"sourceId":"mock","audio":{"url":"mock:ok","quality":"HQ","headers":{"X-Source":"mock"}}}"""
            }
            "HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Length: ${response.length}\r\n\r\n$response"
        }
        try {
            val bridge = BridgeApiClient(server.address)
            assertTrue(bridge.checkHealth())
            for (id in listOf(12, "0012")) {
                val data = JSONObject("""{"title":"song","extra":{"x":1},"data":{"token":"local"},"cid":9}""").put("id", id)
                val song = parsePluginSong(data, "mock")
                for (auto in listOf(true, false)) {
                    val result = bridge.resolveAudioFull(song, if (auto) "" else "HQ", auto)!!
                    assertEquals("mock", result.headers["X-Source"])
                    val body = received.remove()
                    assertEquals(auto, body.getBoolean("preferHighestAvailable"))
                    assertEquals(auto, body.getBoolean("allowQualityDowngrade"))
                    assertFalse(body.getBoolean("allowCrossSourceFallback"))
                    assertEquals(!auto, body.has("quality"))
                    val raw = body.getJSONObject("song")
                    assertEquals(id, raw.get("id"))
                    assertEquals("mock", raw.getString("sourceId"))
                    assertEquals(1, raw.getJSONObject("extra").getInt("x"))
                    assertEquals("local", raw.getJSONObject("data").getString("token"))
                }
            }
        } finally {
            server.close()
        }
    }

    @Test
    fun quickJsRetriesOnlyEligibleTiersAndCachesFullResults() = runBlocking {
        val dir = createTempDirectory("coda-tiers").toFile()
        val storage = MemoryDirectStorage(dir)
        val bridge = BridgeApiClient(storage = storage)
        val song = SongModel("1", "mock", "测试")
        File(dir, "plugin.json").writeText("""{"sources":[{"id":"mock","profile":{"qualities":[
            {"id":"standard","bitrateKbps":128},{"id":"HQ","bitrateKbps":320},{"id":"hidden","available":false},
            {"id":"flac","bitrateKbps":1400,"requiresVip":true},{"id":"effect"}]}}]}""")
        File(dir, "main.js").writeText("""
            module.exports.activate = coda => {
              const tried = [];
              let reads = 0;
              function page(entity, offset) {
                return { items: [{id: offset, sourceId:'mock', title: 'track', data:{source: entity.id}},
                  {id: offset, sourceId:'other', title: 'wrong source'}],
                  hasMore: offset < 2, nextOffset: offset + 1 };
              }
              coda.sources.register({ id: 'mock', capabilities: {
                'catalog@1': { getPlaylistTracksPage: page, getAlbumTracksPage: page, getArtistSongs: page,
                  getArtistAlbums() { return {items:[{id:"album", name:"demo"}]}; } },
                'playback.audio@1': {
                getTrackQualities() { return [{id:'HQ', label:'第' + (++reads) + '次'}, 'standard']; },
                getAudioSource(song, tier) {
                  tried.push(tier);
                  if (tier === 'effect') throw { code:'vip_required', message:'denied' };
                  if (tier === 'HQ') return { url:'mock:preview', isPreview:true };
                  return { url:'mock:' + tried.join(','), quality:tier };
                }
              }}});
            };
        """.trimIndent())
        storage.putString("coda_local_plugins_index_v1", org.json.JSONArray().put(
            JSONObject().put("id", "mock").put("dirPath", dir.absolutePath).put("name", "模拟")
        ).toString())
        try {
            fun reader(kind: DetailKind) = DetailReader(bridge, DetailTarget("mock", "a", "artist", kind))
            assertEquals("album", reader(DetailKind.ARTIST_ALBUMS).read(0).albums.single().id)
            for (kind in listOf(DetailKind.ARTIST_SONGS, DetailKind.PLAYLIST, DetailKind.ALBUM)) {
                val pages = reader(kind)
                val tracks = mutableListOf<SongModel>()
                var offset = 0
                while (true) {
                    val page = pages.read(offset)
                    tracks.addAll(page.songs)
                    offset = page.next ?: break
                }
                assertEquals(listOf("0", "1", "2"), tracks.map { it.id })
                assertTrue(tracks.all { it.sourceId == "mock" && JSONObject(it.extraJson!!).getString("source") == "a" })
            }
            val full = bridge.resolveAudioFull(song, "effect")!!
            assertEquals("mock:effect,HQ,standard", full.url)
            assertEquals(full, bridge.resolveAudioFull(song, "effect"))
            assertTrue(bridge.resolveAudioFull(song, "HQ", false)!!.isTrial)
            assertEquals("vip_required", bridge.resolveAudioFull(song, "effect", false)!!.unavailableReason)
            repeat(2) { assertEquals("第1次", bridge.fetchTrackQualities(song).qualities.first().label) }
            // 登出会销毁整个沙盒，计数器从头开始。换用新标签验证确实重新读取了目录。
            bridge.pluginEngine.logout("mock")
            assertEquals(null, bridge.pluginEngine.playbackCache.catalog(song))
            File(dir, "main.js").apply { writeText(readText().replace("第", "新")) }
            assertEquals("新1次", bridge.fetchTrackQualities(song).qualities.first().label)
            assertEquals("source_not_installed", bridge.resolveAudioFull(song.copy(sourceId = "other"))!!.unavailableReason)
        } finally {
            bridge.pluginEngine.setPluginMode("mock", "disabled")
            dir.deleteRecursively()
        }
    }
}
