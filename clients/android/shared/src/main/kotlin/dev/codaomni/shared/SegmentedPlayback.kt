// 本机分段点播代理只接收当前沙盒提交的临时文件，统一片时钟、清单标记与 502 错误分类。
package dev.codaomni.shared

import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.TimeoutCancellationException
import kotlinx.coroutines.cancel
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.delay
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.withTimeout
import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import java.io.OutputStream
import java.net.InetAddress
import java.net.ServerSocket
import java.net.Socket
import java.util.UUID
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.Semaphore
import java.util.concurrent.atomic.AtomicBoolean
import kotlin.math.abs

internal val streamTicket = Regex("/api/proxy/stream/[a-f0-9]{32}/index\\.m3u8")
private val live = ConcurrentHashMap<String, SegmentedPlayback>()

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
    private lateinit var timeline: SegmentTimeline
    private var clock: FragmentClock? = null
    @Volatile private var accessed = System.nanoTime()

    private fun take(row: JSONObject, index: Int?): File {
        val key = if (index == null) "initPath" else "path"
        val name = if (index == null) "init.mp4" else "seg_$index.m4s"
        if (row.opt(key) != "$id/$name") throw SegmentFailureException(SegmentError.FETCH)
        val file = try {
            native?.let {
                require(!row.has("blob") && !row.has("initBlob"))
                it.owner.part(id, index, row)
            } ?: store.takePart(row.getJSONObject(if (index == null) "initBlob" else "blob").getString("url"))
        } catch (_: Exception) {
            throw SegmentFailureException(SegmentError.FETCH)
        }
        fun discardUnowned() {
            if (native == null) runCatching { file.delete() }
        }
        val length = file.length()
        if (length !in 1L..64L * 1024L * 1024L ||
            (index != null && row.has("bytes") && runCatching { row.exactInteger("bytes") }.getOrNull() != length)) {
            discardUnowned()
            throw SegmentFailureException(SegmentError.FETCH)
        }
        val measured = if (index != null) {
            clock?.let { c ->
                val estimate = synchronized(timeline) { timeline.partSeconds(index) }
                    ?: run {
                        discardUnowned()
                        throw SegmentFailureException(SegmentError.CLOCK)
                    }
                try {
                    c.measure(file, estimate)
                } catch (_: FragmentClockException) {
                    discardUnowned()
                    throw SegmentFailureException(SegmentError.CLOCK)
                }
            }
        } else null
        synchronized(files) {
            if (closed.get() || bytes + length > 512L * 1024 * 1024) {
                discardUnowned()
                throw SegmentFailureException(SegmentError.FETCH)
            }
            if (native == null) files.add(file)
            bytes += length
        }
        if (index != null && measured != null) {
            synchronized(timeline) {
                timeline.replacePart(index, measured)
            }
        }
        return file
    }

    private fun playlist(): ByteArray = synchronized(timeline) {
        timeline.toHlsPlaylist().toByteArray()
    }

    fun publish(): JSONObject {
        try {
            require(validModuleId(module) && streamName.matches(id))
            descriptor.validateStreamMetadata()
            require(descriptor.get("ok") == true && descriptor.getString("format") == "fmp4-hls")
            require(descriptor.getString("mimeType") == "audio/mp4" && segments.length() in 1..MAX_SEGMENTS)
            if (!descriptor.has("initBlob")) native = host.native.claim(module, id)
            require(native?.trial != true || descriptor.opt("isTrial") == true)
            init = take(descriptor, null)
            clock = FragmentClock.read(init)
            var sum = 0.0
            val initialDurations = DoubleArray(segments.length())
            val rows = Array(segments.length()) { i ->
                val row = segments.getJSONObject(i)
                require(row.exactInteger("index") == i.toLong())
                val t = (row.get("durationSec") as Number).toDouble()
                require(t.isFinite() && t > 0.0 && t <= MAX_SEGMENT_SECONDS)
                val done = row.get("ready") as Boolean
                if (!done) require(i > 0 && !row.has("path"))
                sum += t
                initialDurations[i] = t
                row
            }
            val duration = (descriptor.get("totalDurationSec") as Number).toDouble()
            require(duration.isFinite() && duration > 0.0 && abs(duration - sum) <= 0.001)
            timeline = requireNotNull(SegmentTimeline.fromSeconds(initialDurations, clock != null))
            ready = List(rows.size) { i ->
                val row = rows[i]
                CompletableDeferred<File>().also {
                    if (row.get("ready") as Boolean) it.complete(take(row, i))
                    else pending.add(i)
                }
            }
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
                if (result.opt("ok") != true) throw SegmentFailureException(SegmentError.FETCH)
                ready[index].complete(take(result, index))
            } catch (e: SegmentFailureException) {
                ready[index].completeExceptionally(e)
            } catch (_: TimeoutCancellationException) {
                ready[index].completeExceptionally(SegmentFailureException(SegmentError.TIMEOUT))
            } catch (e: PluginNativeException) {
                ready[index].completeExceptionally(SegmentFailureException(SegmentError.fromNativeCode(e.code)))
            } catch (e: CancellationException) {
                ready[index].completeExceptionally(e)
                throw e
            } catch (_: Exception) {
                ready[index].completeExceptionally(SegmentFailureException(SegmentError.FETCH))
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

    private fun writeError(output: OutputStream, status: Int, text: String, error: SegmentError? = null) {
        val header = if (error != null) "$SEGMENT_ERROR_HEADER: ${error.headerValue}\r\n" else ""
        output.write(
            ("HTTP/1.1 $status $text\r\n${header}Content-Length: 0\r\n" +
                "Cache-Control: no-store\r\nConnection: close\r\n\r\n").toByteArray()
        )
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
        var rangeHeader: String? = null
        var count = 0
        while (true) {
            val h = line()
            if (h.isEmpty()) break
            require(++count <= 64 && !h.startsWith("Origin:", true))
            if (h.startsWith("Host:", true)) {
                require(!hostValid && h.substringAfter(':').trim() == "127.0.0.1:" + server.localPort)
                hostValid = true
            } else if (h.startsWith("Range:", true)) {
                require(rangeHeader == null)
                rangeHeader = h.substringAfter(':').trim()
            }
        }
        require(hostValid)
        if (closed.get()) {
            writeError(output, 410, "Gone")
            return
        }
        val path = request[1].removePrefix(prefix)
        val file = when (path) {
            "index.m3u8" -> null
            "init.mp4" -> init
            else -> {
                val i = Regex("seg/([0-9]+)\\.m4s").matchEntire(path)?.groupValues?.get(1)?.toIntOrNull()
                if (i == null) {
                    writeError(output, 404, "Not Found")
                    return
                }
                val part = ready.getOrNull(i)
                if (part == null) {
                    writeError(output, 404, "Not Found")
                    return
                }
                synchronized(pending) {
                    if (i in pending && !urgent.contains(i)) urgent.addFirst(i)
                }
                try {
                    part.await()
                } catch (e: SegmentFailureException) {
                    writeError(output, 502, "Bad Gateway", e.error)
                    return
                } catch (e: CancellationException) {
                    writeError(output, 410, "Gone")
                    throw e
                } catch (_: Exception) {
                    writeError(output, 502, "Bad Gateway", SegmentError.FETCH)
                    return
                }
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
        val rangeStart = if (file != null && request[0] == "GET" && rangeHeader != null) {
            val match = Regex("bytes=([0-9]+)-").matchEntire(rangeHeader)
            val start = match?.groupValues?.get(1)?.toLongOrNull()
            if (start == null || start !in 0L until size) {
                writeError(output, 416, "Range Not Satisfiable")
                return
            }
            start
        } else null
        if (rangeStart != null) {
            val len = size - rangeStart
            output.write(("HTTP/1.1 206 Partial Content\r\nContent-Type: $type\r\n" +
                "Content-Range: bytes $rangeStart-${size - 1}/$size\r\nContent-Length: $len\r\n" +
                "Cache-Control: no-store\r\nConnection: close\r\n\r\n").toByteArray())
            java.nio.channels.FileChannel.open(
                requireNotNull(file).toPath(),
                java.nio.file.StandardOpenOption.READ,
                java.nio.file.LinkOption.NOFOLLOW_LINKS,
            ).use { channel ->
                channel.position(rangeStart)
                java.nio.channels.Channels.newInputStream(channel).copyTo(output)
            }
        } else {
            output.write(("HTTP/1.1 200 OK\r\nContent-Type: $type\r\nContent-Length: $size\r\n" +
                "Cache-Control: no-store\r\nConnection: close\r\n\r\n").toByteArray())
            if (request[0] == "GET") {
                if (file == null) output.write(manifest) else {
                    java.nio.file.Files.newInputStream(file.toPath(), java.nio.file.LinkOption.NOFOLLOW_LINKS)
                        .use { it.copyTo(output) }
                }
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

internal const val DEFAULT_QUEUE_WAIT_CAP_MS = 30_000L

// 仅重排尚未进入宿主的请求，已发给插件的调用超时后不能自动重放；锁等待可取消且受总上限约束。
internal suspend fun fetchWhenAvailable(
    timeoutMs: Long = 15_000L,
    maxWaitMs: Long = minOf(timeoutMs * 3L, DEFAULT_QUEUE_WAIT_CAP_MS).coerceAtLeast(timeoutMs),
    retryDelayMs: Long = 30L,
    request: suspend (() -> Unit) -> JSONObject,
): JSONObject {
    require(timeoutMs > 0L && maxWaitMs > 0L && retryDelayMs >= 0L)
    val deadlineNs = System.nanoTime() + maxWaitMs * 1_000_000L
    while (true) {
        currentCoroutineContext().ensureActive()
        val remainingMs = (deadlineNs - System.nanoTime()) / 1_000_000L
        if (remainingMs <= 0L) throw SegmentFailureException(SegmentError.TIMEOUT)
        var started = false
        try {
            return withTimeout(minOf(timeoutMs, remainingMs)) { request { started = true } }
        } catch (_: TimeoutCancellationException) {
            if (started) throw SegmentFailureException(SegmentError.TIMEOUT)
            currentCoroutineContext().ensureActive()
            val leftAfterMs = (deadlineNs - System.nanoTime()) / 1_000_000L
            if (leftAfterMs <= 0L) throw SegmentFailureException(SegmentError.TIMEOUT)
            delay(minOf(retryDelayMs, leftAfterMs))
        }
    }
}
