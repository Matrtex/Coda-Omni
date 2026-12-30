// 每个 QuickJS 宿主仅绑定本包当前架构的一个原生模块，发布票据必须来自同一个打开操作。
package dev.codaomni.shared

import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Job
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withTimeout
import org.json.JSONObject
import java.io.File
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.atomic.AtomicBoolean

internal class PluginNativeException(val code: String, override val message: String) : RuntimeException(message)

internal class PluginNativeBridge(
    private val plugin: InstalledLocalPlugin,
    private val storage: DirectStorage,
    private val transport: NativeTransport? = storage.nativeServiceContext()?.let(::NativeServiceClient),
) {
    private val slot = Mutex()
    private var module: NativeModule? = null
    private val streams = ConcurrentHashMap<String, Stream>()
    private var closed = false

    inner class Stream(val ref: String, val id: String, val owner: NativeModule) {
        val claimed = AtomicBoolean()
        suspend fun fetch(index: Int): JSONObject = slot.withLock {
            check(streams[id] === this && !closed)
            owner.work.checkedNode(true)
            owner.verify()
            requireNotNull(transport).send(owner, "stream_fetch_segment", JSONObject().put("streamId", id).put("index", index))
        }

        suspend fun close() = slot.withLock { dispose() }

        suspend fun dispose() {
            if (!streams.remove(id, this)) return
            try {
                withTimeout(2000) {
                    owner.work.checkedNode(true)
                    owner.verify()
                    transport?.send(owner, "stream_close", JSONObject().put("streamId", id))
                }
            } finally {
                runCatching { removeNativeTree(owner.stream(id)) }
            }
        }
    }

    fun claim(ref: String, id: String): Stream {
        val stream = requireNotNull(streams[id]) { "分段流未由当前插件打开" }
        require(stream.ref == ref && stream.claimed.compareAndSet(false, true)) { "模块不匹配或重复发布" }
        return stream
    }

    suspend fun close() = slot.withLock {
        closed = true
        streams.values.toList().forEach { runCatching { it.dispose() } }
        transport?.close()
        module?.let { runCatching { removeNativeTree(it.work) } }
        module = null
    }

    suspend fun dispatch(op: String, args: JSONObject, signal: Job?): Any? {
        if (op != "native_is_available" && op != "native_call") return handleAsyncOp(plugin, op, args)
        val probe = op == "native_is_available"
        val ref = args.opt("moduleId") as? String ?: ""
        val method = if (probe) "" else args.getString("method")
        val params = args.optJSONObject("params") ?: JSONObject()
        listOf("inputPath", "outputPath", "workDir", "work_dir").forEach { params.remove(it) }
        suspend fun invoke(): Any = slot.withLock {
            check(!closed)
            require(ref.toByteArray().size in 1..128 && ref.none { it in "/\\:" || it.isISOControl() })
            val channel = requireNotNull(transport)
            val binding = module?.also { it.verify() } ?: NativeModule.resolve(plugin, requireNotNull(storage.getPluginsDir()), channel.targets)
                .also { module = it }
            binding.work.checkedNode(true)
            if (probe) {
                channel.send(binding, "", JSONObject())
                return@withLock true
            }
            require(method.matches(Regex("[A-Za-z0-9_.-]{1,128}")))
            if (method == "stream_close") {
                val old = streams[params.getString("streamId")]
                if (old != null) {
                    require(old.ref == ref)
                    old.dispose()
                }
                return@withLock JSONObject().put("ok", true)
            }
            if (method == "stream_fetch_segment") {
                require(streams[params.getString("streamId")]?.ref == ref)
            }
            if (method == "stream_open") {
                streams.values.toList().forEach { runCatching { it.dispose() } }
                kotlinx.coroutines.currentCoroutineContext().ensureActive()
            }
            val result = channel.send(binding, method, params)
            if (method == "stream_open" && result.optBoolean("ok")) {
                val id = result.getString("streamId")
                require(streamName.matches(id))
                streams[id] = Stream(ref, id, binding)
            }
            result
        }
        return try {
            val timeout = args.optLong("timeoutMs", 15000).coerceIn(1L, 60000L)
            withTimeout(timeout) {
                if (signal == null) invoke() else {
                    val pending = coroutineContext[Job]
                    val listener = signal.invokeOnCompletion { if (signal.isCancelled) pending?.cancel() }
                    try { invoke() } finally { listener.dispose() }
                }
            }
        } catch (e: Exception) {
            if (signal?.isCancelled == true) throw CancellationException("原生请求已取消")
            kotlinx.coroutines.currentCoroutineContext().ensureActive()
            if (probe) false else throw PluginNativeException("native-unsupported", "原生模块不可用或调用失败")
        }
    }

    companion object {
        fun handleAsyncOp(plugin: InstalledLocalPlugin, op: String, p: JSONObject): Any? = when (op) {
            "native_info" -> JSONObject.NULL
            "native_invoke", "native_invoke_blob" -> {
                val manifest = readManifest(plugin)
                val perms = manifest?.optJSONArray("permissions")
                val hasPerm = perms != null && (0 until perms.length()).any {
                    perms.optString(it).equals("native-addon", ignoreCase = false)
                }
                if (!hasPerm) {
                    throw PluginNativeException("permission-denied", "插件未声明 native-addon 权限")
                }
                val method = p.optString("method").trim()
                if (method.isEmpty()) {
                    throw PluginNativeException("invalid-arg", "缺少原生扩展方法名")
                }
                throw PluginNativeException("native-unsupported", "当前端仅支持 coda.native.call 接口")
            }
            else -> null
        }

        private fun readManifest(plugin: InstalledLocalPlugin): JSONObject? {
            val file = File(plugin.dirPath, "plugin.json")
            if (!file.isFile) return null
            return runCatching { JSONObject(file.readText(Charsets.UTF_8)) }.getOrNull()
        }
    }
}
