// 全部请求只发往测试回环，覆盖同源白名单、重定向、旧票据和原生回执边界。
package dev.codaomni.shared

import java.net.ServerSocket
import kotlin.concurrent.thread
import org.json.JSONObject
import org.junit.Assert.*
import org.junit.Test
import java.net.InetSocketAddress
import java.util.concurrent.atomic.AtomicInteger
import kotlin.io.path.createTempDirectory

class StreamAccessTest {
    private val path = "/api/proxy/stream/" + "a".repeat(32) + "/index.m3u8"

    @Test
    fun manifestAndEveryResourceAreBoundToTrustedTicket() {
        val server = ServerSocket().apply { bind(InetSocketAddress("127.0.0.1", 0)) }
        val endpoint = "http://127.0.0.1:" + server.localPort
        val url = endpoint + path
        val base = url.substringBeforeLast('/') + "/"
        fun parse(proxy: String, remote: Boolean = true) = parseAudioResponse(
            JSONObject().put("format", "fmp4-hls").put("url", url).put("proxiedUrl", proxy)
                .put("headers", JSONObject().put("X-Test", "fixture")),
            "demo", "demo", "", false, if (remote) endpoint else null,
        )
        assertTrue(parse(url, false).unavailable)
        for (bad in listOf(url, "//invalid.test", "$path?x", "$path#x", path.replace("index", "../index"))) {
            assertTrue(parse(bad).unavailable)
        }
        val model = parse(path)
        assertEquals(url, model.url)
        assertTrue(model.headers.isEmpty())
        val ordinary = parseAudioResponse(JSONObject().put("url", "https://example.invalid/song.m3u8")
            .put("headers", JSONObject().put("X-Test", "fixture")), "demo", "demo", "", false)
        assertEquals("fixture", ordinary.headers["X-Test"])
        var current = true
        assertTrue(registerRemoteManifest(url) { current })
        val calls = AtomicInteger()
        val leaked = AtomicInteger()
        val peer = thread(isDaemon = true) {
            while (!server.isClosed) {
                val socket = runCatching { server.accept() }.getOrNull() ?: break
                socket.use {
                    calls.incrementAndGet()
                    val reader = it.getInputStream().bufferedReader()
                    while (true) {
                        val line = reader.readLine() ?: break
                        if (line.isEmpty()) break
                        if (line.startsWith("X-Test:", true)) leaked.incrementAndGet()
                    }
                    it.getOutputStream().write(("HTTP/1.1 302 Found\r\nLocation: $endpoint/outside\r\n" +
                        "Content-Length: 0\r\nConnection: close\r\n\r\n").toByteArray())
                }
            }
        }
        try {
            for (target in listOf(url, base + "init.mp4", base + "seg/1.m4s")) {
                assertTrue(streamResourceAllowed(url, target))
                assertTrue(runCatching { openStreamResource(url, target, 0) }.isFailure)
            }
            assertEquals(3, calls.get())
            for (bad in listOf("file:///tmp/test", "data:a", base + "seg/1.m4s?x", base + "../init.mp4",
                base + "seg/4096.m4s", base + "archive.mp4", url.replace("aaaa", "bbbb"), base.replace("127.0.0.1", "localhost") + "init.mp4")) {
                assertFalse(streamResourceAllowed(url, bad))
            }
            current = false
            assertFalse(streamResourceAllowed(url, url))
        } finally {
            forgetRemoteManifest(url)
            server.close()
            peer.join(2000)
            assertEquals(0, leaked.get())
        }
    }

    @Test
    fun rejectAmbiguousNumbersMalformedTextAndUnboundedRpc() {
        for (key in listOf("sampleRateHz", "bitDepth", "bitrateKbps", "isTrial")) {
            assertTrue(runCatching { JSONObject().put(key, "1").validateStreamMetadata() }.isFailure)
        }
        assertTrue(runCatching { JSONObject().put("index", 0.4).exactInteger("index") }.isFailure)
        assertTrue(runCatching { byteArrayOf(-1).rpcText() }.isFailure)
        assertTrue(runCatching { ByteArray(MAX_RPC + 1).rpcText() }.isFailure)
        for ((len, cap) in listOf(0 to 1, 5 to 4, 1 to MAX_RPC + 1)) {
            assertTrue(runCatching { rpcLength(len.toLong(), cap.toLong()) }.isFailure)
        }
        for (ref in listOf(".", "..", " ", "a:b", "a/b", "字".repeat(43))) assertFalse(validModuleId(ref))
        val failure = JSONObject("""{"ok":false,"code":"unsupported_op","message":"skip"}""")
        validateReply("stream_open", 1, failure)
        assertTrue(runCatching { validateReply("stream_open", 0, failure) }.isFailure)
        assertTrue(runCatching { validateReply("stream_close", 1, JSONObject().put("ok", true)) }.isFailure)
    }

    @Test
    fun restartReapsOnlyMarkedIdleWorkspaces() {
        val root = createTempDirectory("workspace-").toFile().canonicalFile
        val active = NativeWorkspace.create(root)
        val stale = root.resolve(".native-" + "f".repeat(32)).apply { mkdir() }
        stale.resolve(".coda-owner").writeText(stale.name)
        val other = root.resolve(".native-" + "b".repeat(32)).apply { mkdir() }
        other.resolve(".coda-owner").writeText("unowned")
        val busy = root.resolve(".native-" + "a".repeat(32)).apply { mkdir() }
        val file = busy.resolve(".coda-owner").apply { writeText(busy.name) }
        java.io.RandomAccessFile(file, "rw").use {
            it.channel.lock().use {
                NativeWorkspace.sweep(root)
                assertTrue(busy.exists())
            }
        }
        val next = NativeWorkspace.create(root)
        assertFalse(busy.exists())
        try {
            NativeWorkspace.retain(active)
            NativeWorkspace.release(active)
            assertTrue(active.exists())
            NativeWorkspace.finish(active)
            assertFalse(active.exists())
            assertTrue(other.exists())
            assertFalse(stale.exists())
        } finally {
            NativeWorkspace.release(active)
            NativeWorkspace.release(next)
            assertFalse(active.exists())
            root.deleteRecursively()
        }
    }
}
