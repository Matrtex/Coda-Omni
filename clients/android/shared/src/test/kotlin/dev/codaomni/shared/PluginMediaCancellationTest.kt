// 以本机模拟请求验证切歌时释放 QuickJS 沙盒、拒绝旧请求重试，并保留登录和写入。

package dev.codaomni.shared

import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.async
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.cancelAndJoin
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeout
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotSame
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File
import java.net.HttpURLConnection
import java.net.InetAddress
import java.net.ServerSocket
import java.net.Socket
import java.net.SocketException
import java.net.URL
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicInteger
import kotlin.concurrent.thread
import kotlin.io.path.createTempDirectory

class PluginMediaCancellationTest {
    private class Fixture : AutoCloseable {
        private val dir = createTempDirectory("coda-quickjs-cancel-").toFile()
        private val server = ServerSocket(0, 12, InetAddress.getByName("127.0.0.1"))
        private val storage = MemoryDirectStorage(dir)
        val bridge by lazy { BridgeApiClient("http://127.0.0.1:${server.localPort}", storage) }
        val blocked = CompletableDeferred<Socket>()
        val retries = AtomicInteger()
        val timerStarted = CompletableDeferred<Unit>()
        val host = QuickJsPluginHost(
            InstalledLocalPlugin(
                id = "mock", name = "模拟源", shortName = "模拟", version = "1.0.0",
                description = "", entry = "main.js", sourceId = "mock", brandColor = "", glyph = "",
                iconPath = null, overseas = false, order = 0, sha256 = "", mode = "enabled",
                dirPath = dir.absolutePath, localesJson = "{}",
            ),
            object : DirectStorage by storage {
                override fun putString(key: String, value: String) {
                    storage.putString(key, value)
                    if (key == "coda_plugin_kv_mock" && value.contains("waiting")) timerStarted.complete(Unit)
                }
            },
        )

        init {
            File(dir, "main.js").writeText(
                """
                module.exports.activate = function (coda) {
                  const failures = [];
                  const fetch = (path, opts) => coda.net.fetch('http://127.0.0.1:${server.localPort}/' + path, opts);
                  async function read() {
                    try { await fetch('pending'); }
                    catch (err) {
                      failures.push(err.code);
                      try { await fetch('retry'); }
                      catch (retryError) { failures.push(retryError.code); }
                    }
                    return { url: 'mock:old' };
                  }
                  async function write() {
                    const response = await fetch('pending', { method: 'POST' });
                    coda.storage.set('saved', await response.text());
                  }
                  coda.sources.register({
                    id: 'mock',
                    capabilities: {
                      'lyrics@1': { getLyrics: read },
                      'playback.audio@1': {
                        getTrackQualities: read, resolve: read,
                        async getAudioSource(song) {
                          if (song.id === 'old') return read();
                          if (song.id === 'timer') {
                            coda.storage.set('waiting', true);
                            await new Promise(resolve => setTimeout(resolve, 12000));
                            return fetch('retry');
                          }
                          const result = await fetch('next');
                          return { url: 'mock:' + (await result.text()), failures, saved: coda.storage.get('saved', '') };
                        }
                      },
                      'comments@1': { getSongComments: read, getComments: read },
                      'coda.comments@1': { getComments: read, postComment: write },
                      'auth@1': { restoreSession: write }
                    }
                  });
                };
                """.trimIndent(),
            )
        }

        private val listener = thread(isDaemon = true) {
            while (!server.isClosed) {
                val socket = runCatching { server.accept() }.getOrNull() ?: break
                val headers = socket.getInputStream().bufferedReader()
                val path = headers.readLine()?.split(" ")?.getOrNull(1)
                var cookie = false
                while (true) {
                    val line = headers.readLine().orEmpty()
                    if (line.isBlank()) break
                    if (line.equals("Cookie: session=mock", ignoreCase = true)) cookie = true
                }
                if (path == "/api/health") {
                    respond(socket, """{"ok":true}""")
                    continue
                }
                if ((path == "/pending" || path?.startsWith("/api/") == true) && blocked.complete(socket)) continue
                if (path != "/next") retries.incrementAndGet()
                respond(socket, if (cookie) "next-with-session" else "next")
            }
        }

        fun respond(socket: Socket, text: String) {
            socket.use {
                val response = "HTTP/1.1 200 OK\r\nConnection: close\r\nSet-Cookie: session=mock\r\n" +
                    "Content-Length: ${text.length}\r\n\r\n$text"
                it.getOutputStream().write(response.toByteArray())
            }
        }

        suspend fun next(): JSONObject = withTimeout(3_000) {
            val args = JSONArray().put(JSONObject().put("id", "next"))
            host.invoke("mock", "playback.audio@1", "getAudioSource", args) as JSONObject
        }

        override fun close() {
            server.close()
            listener.join(1_000)
            dir.deleteRecursively()
        }
    }

    private suspend fun exercise(
        capability: String,
        method: String,
        writing: Boolean,
    ) = coroutineScope {
        Fixture().use { fixture ->
            try {
                val old = launch(Dispatchers.IO) {
                    val args = JSONArray().put(JSONObject().put("id", "old"))
                    fixture.host.invoke("mock", capability, method, args)
                }
                withTimeout(4_000) { fixture.blocked.await() }.use { pending ->
                    old.cancel()
                    if (writing) fixture.respond(pending, "committed")
                    val next = fixture.next()
                    withTimeout(3_000) { old.join() }
                    assertTrue(old.isCancelled)
                    if (writing) {
                        assertEquals("committed", next.getString("saved"))
                        assertEquals("mock:next-with-session", next.getString("url"))
                    } else {
                        assertEquals(method, "mock:next", next.getString("url"))
                        assertEquals(method, 0, fixture.retries.get())
                        assertEquals(method, """["cancelled","cancelled"]""", next.getJSONArray("failures").toString())
                        // 服务端没有发送响应，读到 EOF 或连接重置才说明旧连接已由宿主释放。
                        withContext(Dispatchers.IO) {
                            pending.soTimeout = 2_000
                            val end = try {
                                pending.getInputStream().read()
                            } catch (_: SocketException) {
                                -1
                            }
                            assertEquals(method, -1, end)
                        }
                    }
                }
            } finally {
                fixture.host.close()
            }
        }
    }

    @Test
    fun remoteBridgeStopsWaitingForOldMediaRequests() = runBlocking {
        val song = SongModel("old", "mock", "old")
        val reads = listOf<suspend (BridgeApiClient) -> Unit>(
            { it.resolveAudioFull(song) },
            { it.resolveLyrics(song) },
            { it.fetchTrackQualities(song) },
            { it.fetchCommentsWithTotal(song) },
        )
        for (read in reads) {
            Fixture().use { fixture ->
                assertTrue(fixture.bridge.checkHealth())
                val old = launch { read(fixture.bridge) }
                withTimeout(3_000) { fixture.blocked.await() }.use { pending ->
                    withTimeout(3_000) { old.cancelAndJoin() }
                    pending.soTimeout = 2_000
                    try {
                        // 请求体可能仍有部分字节在途。只要客户端断开，读到末尾就会退出。
                        while (pending.getInputStream().read() != -1) Unit
                    } catch (_: SocketException) {
                        // 连接重置也是有效断开，超时仍会使测试失败。
                    }
                    assertTrue(old.isCancelled)
                }
            }
        }
    }

    @Test
    fun cancelledReadsReleaseTheHostAndDoNotRetry() = runBlocking {
        for ((capability, method) in listOf(
            "lyrics@1" to "getLyrics",
            "playback.audio@1" to "getTrackQualities",
            "playback.audio@1" to "getAudioSource",
            "playback.audio@1" to "resolve",
            "comments@1" to "getSongComments",
            "comments@1" to "getComments",
            "coda.comments@1" to "getComments",
        )) exercise(capability, method, writing = false)
    }

    @Test
    fun cancelledBackoffDoesNotResumeTheOldTrack() = runBlocking {
        Fixture().use { fixture ->
            try {
                val old = launch(Dispatchers.IO) {
                    val args = JSONArray().put(JSONObject().put("id", "timer"))
                    fixture.host.invoke("mock", "playback.audio@1", "getAudioSource", args)
                }
                withTimeout(4_000) { fixture.timerStarted.await() }
                old.cancel()
                assertEquals("mock:next", fixture.next().getString("url"))
                withTimeout(3_000) { old.join() }
                assertEquals(0, fixture.retries.get())
            } finally {
                fixture.host.close()
            }
        }
    }

    @Test
    fun cancellationDoesNotBlockTheCallerOnDisconnect() = runBlocking {
        val started = CompletableDeferred<Unit>()
        val disconnecting = CompletableDeferred<Thread>()
        val release = CountDownLatch(1)
        val caller = Thread.currentThread()
        val connection = object : HttpURLConnection(URL("http://127.0.0.1/")) {
            override fun connect() = Unit
            override fun usingProxy() = false
            override fun disconnect() {
                disconnecting.complete(Thread.currentThread())
                release.await(8, TimeUnit.SECONDS)
            }
        }
        try {
            val job = launch {
                DirectHttp.awaitPluginRequest(currentCoroutineContext()[Job]) { onOpen ->
                    requireNotNull(onOpen)(connection)
                    started.complete(Unit)
                    release.await(8, TimeUnit.SECONDS)
                }
            }
            withTimeout(3_000) {
                started.await()
                job.cancelAndJoin()
                assertNotSame(caller, disconnecting.await())
            }
        } finally {
            release.countDown()
        }
    }

    @Test
    fun sessionAndCommentWritesFinishAndPreserveTheirCookies() = runBlocking {
        exercise("auth@1", "restoreSession", writing = true)
        exercise("coda.comments@1", "postComment", writing = true)
    }

    @Test
    fun oldAccountCannotPublishDelayedAudioOrCatalog() = runBlocking {
        for (catalog in listOf(false, true)) {
            Fixture().use { fixture ->
                val bridge = fixture.bridge
                assertTrue(bridge.checkHealth())
                val song = SongModel("old", "mock", "old")
                val pending = async {
                    if (catalog) bridge.fetchTrackQualities(song) else bridge.resolveAudioFull(song)
                }
                val socket = withTimeout(3_000) { fixture.blocked.await() }
                assertTrue(bridge.logoutAuth("mock"))
                fixture.respond(socket, """{"audio":{"url":"mock:stale"},"qualities":["hq","sq"]}""")
                withTimeout(3_000) { pending.join() }
                assertTrue(pending.isCancelled)
                assertEquals(null, bridge.pluginEngine.playbackCache.catalog(song))
            }
        }
    }
}
