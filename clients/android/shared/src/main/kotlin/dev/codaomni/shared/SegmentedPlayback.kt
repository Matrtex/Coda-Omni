// 本机分段点播代理只接收当前沙盒提交的临时文件，单个预读协程优先响应定位请求。
package dev.codaomni.shared

import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.delay
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.withTimeout
import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import java.net.InetAddress
import java.net.ServerSocket
import java.net.Socket
import java.util.UUID
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.Semaphore
import java.util.concurrent.atomic.AtomicBoolean
import kotlin.math.abs
import kotlin.math.ceil

internal val streamTicket = Regex("/api/proxy/stream/[a-f0-9]{32}/index\\.m3u8")
private val live = ConcurrentHashMap<String, SegmentedPlayback>()

fun localStreamRevision(url: String): Int? = live[url]?.revision

internal fun localStreamRegistered(url: String, source: String? = null): Boolean =
    live[url]?.let { source == null || it.source == source } == true

fun releaseLocalStream(url: String) = live.remove(url)?.close() != null

internal class SegmentedPlayback(
    private val host: QuickJsPluginHost,
    private val store: PluginMediaStore,
    val source: String,
    private val module: String,
    private val descriptor: JSONObject,
) {
    val id = descriptor.get("streamId") as String
    private val segments = descriptor.getJSONArray("segments")
    private val files = mutableSetOf<File>()
    private var native: PluginNativeBridge.Stream? = null
    private var bytes = 0L
    private val closed = AtomicBoolean()
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.IO)
    private val pending = LinkedHashSet<Int>()
    private val urgent = ArrayDeque<Int>()
    private val slots = Semaphore(6)
    private val sockets = ConcurrentHashMap.newKeySet<Socket>()
    private val prefix = "/api/proxy/stream/" + UUID.randomUUID().toString().replace("-", "") + "/"
    private val server = ServerSocket()
    private var url = ""
    private lateinit var ready: List<CompletableDeferred<File>>
    private lateinit var init: File
    private lateinit var durations: DoubleArray
    private var clock: FragmentClock? = null
    @Volatile var revision = 0
        private set
    @Volatile private var accessed = System.nanoTime()

    private fun take(row: JSONObject, index: Int?): File {
        val key = if (index == null) "initPath" else "path"
        val name = if (index == null) "init.mp4" else "seg_$index.m4s"
        require(row.get(key) == "$id/$name")
        val file = native?.let {
            require(!row.has("blob") && !row.has("initBlob"))
            it.owner.part(id, index, row)
        } ?: store.takePart(row.getJSONObject(if (index == null) "initBlob" else "blob").getString("url"))
        synchronized(files) {
            if (closed.get() || (index != null && row.has("bytes") && runCatching { row.exactInteger("bytes") }.getOrNull() != file.length()) ||
                bytes + file.length() > 512L * 1024 * 1024) {
                if (native == null) file.delete()
                error("分段流已关闭或超出配额")
            }
            if (native == null) files.add(file)
            bytes += file.length()
        }
        if (index != null) clock?.let {
            val measured = it.measure(file, durations[index])
            synchronized(durations) {
                if (abs(measured - durations[index]) > 1e-9) revision++
                durations[index] = measured
            }
        }
        return file
    }

    private fun playlist() = synchronized(durations) {
        buildString {
            append("#EXTM3U\n#EXT-X-VERSION:7\n#EXT-X-PLAYLIST-TYPE:VOD\n")
            append("#EXT-X-TARGETDURATION:" + ceil(durations.max()).toInt() + "\n#EXT-X-MEDIA-SEQUENCE:0\n")
            append("#EXT-X-MAP:URI=\"init.mp4\"\n")
            durations.forEachIndexed { i, t ->
                append("#EXTINF:${java.math.BigDecimal.valueOf(t).toPlainString()},\nseg/$i.m4s\n")
            }
            append("#EXT-X-ENDLIST\n")
        }.toByteArray()
    }

    fun publish(): JSONObject {
        try {
            require(validModuleId(module) && streamName.matches(id))
            descriptor.validateStreamMetadata()
            require(descriptor.get("ok") == true && descriptor.getString("format") == "fmp4-hls")
            require(descriptor.getString("mimeType") == "audio/mp4" && segments.length() in 1..4096)
            if (!descriptor.has("initBlob")) native = host.native.claim(module, id)
            require(native?.trial != true || descriptor.opt("isTrial") == true)
            init = take(descriptor, null)
            var sum = 0.0
            durations = DoubleArray(segments.length())
            clock = FragmentClock.read(init)
            ready = List(segments.length()) { i ->
                val row = segments.getJSONObject(i)
                require(row.exactInteger("index") == i.toLong())
                val t = (row.get("durationSec") as Number).toDouble()
                require(t > 0 && t <= 600)
                sum += t
                durations[i] = t
                CompletableDeferred<File>().also {
                    if (row.get("ready") as Boolean) it.complete(take(row, i))
                    else {
                        require(i > 0 && !row.has("path"))
                        pending.add(i)
                    }
                }
            }
            val duration = (descriptor.get("totalDurationSec") as Number).toDouble()
            require(duration > 0 && abs(duration - sum) <= 0.001)
            server.bind(java.net.InetSocketAddress(InetAddress.getByName("127.0.0.1"), 0), 6)
            url = "http://127.0.0.1:" + server.localPort + prefix + "index.m3u8"
            live[url] = this
            scope.launch { accept() }
            scope.launch { fetch() }
            scope.launch {
                while (isActive) {
                    val left = 300_000L - (System.nanoTime() - accessed) / 1_000_000L
                    if (left <= 0) break
                    delay(left)
                }
                close()
            }
            return JSONObject().put("url", url).also { out ->
                listOf("format", "mimeType", "totalDurationSec", "quality", "actualQuality", "codec",
                    "bitrateKbps", "sampleRateHz", "bitDepth", "isTrial").forEach {
                    if (descriptor.has(it)) out.put(it, descriptor.get(it))
                }
            }
        } catch (e: Exception) {
            close()
            throw e
        }
    }

    private suspend fun call(method: String, index: Int? = null, started: (() -> Unit)? = null): JSONObject {
        native?.let {
            if (index != null) return it.fetch(index, started)
            it.close()
            return JSONObject().put("ok", true)
        }
        val req = JSONObject().put("streamId", id).put("index", index).put("moduleId", module)
        return host.invoke(source, "playback.audio@1", method, JSONArray().put(req), started) as JSONObject
    }

    private suspend fun fetch() {
        while (!closed.get()) {
            val index = synchronized(pending) {
                val i = urgent.removeFirstOrNull() ?: pending.firstOrNull() ?: return
                pending.remove(i)
                i
            }
            try {
                val result = fetchWhenAvailable { started -> call("stream_fetch_segment", index, started) }
                check(result.get("ok") == true)
                ready[index].complete(take(result, index))
            } catch (e: Exception) {
                ready[index].completeExceptionally(e)
            }
        }
    }

    private fun accept() {
        try {
            while (!closed.get()) {
                val socket = server.accept()
                if (!slots.tryAcquire()) {
                    socket.close()
                    continue
                }
                sockets.add(socket)
                if (closed.get()) socket.close()
                scope.launch {
                    try {
                        socket.use { runCatching { serve(it) } }
                    } finally {
                        sockets.remove(socket)
                        slots.release()
                    }
                }
            }
        } catch (_: java.io.IOException) {
            close()
        }
    }

    private suspend fun serve(socket: Socket) {
        socket.soTimeout = 3000
        val input = socket.getInputStream()
        val output = socket.getOutputStream()
        fun line() = buildString {
            while (length < 4096) {
                val ch = input.read()
                require(ch >= 0)
                if (ch == 10) return@buildString
                if (ch != 13) append(ch.toChar())
            }
            error("请求头过长")
        }
        val request = line().split(' ')
        require(request.size == 3 && request[0] in listOf("GET", "HEAD") && request[1].startsWith(prefix))
        var hostValid = false
        var count = 0
        while (true) {
            val h = line()
            if (h.isEmpty()) break
            require(++count <= 64 && !h.startsWith("Origin:", true))
            if (h.startsWith("Host:", true)) {
                require(!hostValid && h.substringAfter(':').trim() == "127.0.0.1:" + server.localPort)
                hostValid = true
            }
        }
        require(hostValid)
        val path = request[1].removePrefix(prefix)
        val file = when (path) {
            "index.m3u8" -> null
            "init.mp4" -> init
            else -> {
                val i = Regex("seg/([0-9]+)\\.m4s").matchEntire(path)?.groupValues?.get(1)?.toInt() ?: return
                val part = ready.getOrNull(i) ?: return
                synchronized(pending) {
                    if (i in pending && !urgent.contains(i)) urgent.addFirst(i)
                }
                part.await()
            }
        }
        accessed = System.nanoTime()
        val type = if (file == null) "application/x-mpegURL" else "audio/mp4"
        if (file != null) {
            native?.owner?.stream(id)?.checkedNode(true)
            require(file.checkedNode().length() in 1..64L * 1024 * 1024)
        }
        val manifest = if (file == null) playlist() else null
        val size = file?.length() ?: requireNotNull(manifest).size.toLong()
        output.write(("HTTP/1.1 200 OK\r\nContent-Type: $type\r\nContent-Length: $size\r\n" +
            "Cache-Control: no-store\r\nConnection: close\r\n\r\n").toByteArray())
        if (request[0] == "GET") {
            if (file == null) output.write(manifest) else {
                java.nio.file.Files.newInputStream(file.toPath(), java.nio.file.LinkOption.NOFOLLOW_LINKS)
                    .use { it.copyTo(output) }
            }
        }
    }

    fun close() {
        if (!closed.compareAndSet(false, true)) return
        live.remove(url, this)
        store.forget(this)
        scope.cancel()
        runCatching { server.close() }
        sockets.forEach { runCatching { it.close() } }
        CoroutineScope(Dispatchers.IO).launch {
            scope.coroutineContext[kotlinx.coroutines.Job]?.join()
            synchronized(files) {
                files.forEach { it.delete() }
                files.clear()
            }
            if (native != null) runCatching { native?.close() }
            else if (descriptor.has("initBlob")) runCatching { withTimeout(2000L) { call("stream_close") } }
        }
    }
}

// 仅重排尚未进入宿主的请求，已发给插件的调用超时后不能自动重放。
internal suspend fun fetchWhenAvailable(
    timeoutMs: Long = 15_000L,
    request: suspend (() -> Unit) -> JSONObject,
): JSONObject {
    while (true) {
        var started = false
        try {
            return withTimeout(timeoutMs) { request { started = true } }
        } catch (e: kotlinx.coroutines.TimeoutCancellationException) {
            if (started) throw e
            delay(30)
        }
    }
}
