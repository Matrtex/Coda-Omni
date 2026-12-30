// 仅私有服务进程加载插件，主进程只跨 Binder 传送有界 JSON，音频留在插件独立工作区。
package dev.codaomni.shared

import android.app.Service
import android.content.Intent
import android.os.Binder
import android.os.IBinder
import android.os.Parcel
import android.os.Process
import com.sun.jna.Memory
import com.sun.jna.Native
import com.sun.jna.NativeLibrary
import org.json.JSONObject
import java.io.File
import java.nio.file.Files
import java.nio.file.LinkOption
import java.util.concurrent.ConcurrentHashMap

internal const val CALL = IBinder.FIRST_CALL_TRANSACTION
internal const val ABORT = CALL + 1
internal const val MAX_RPC = 480 * 1024

internal class NativeAbi(file: File) : AutoCloseable {
    private val lib = NativeLibrary.getInstance(file.absolutePath)
    private val invoke = lib.getFunction("coda_plugin_call")
    private val free = lib.getFunction("coda_plugin_buffer_free")

    init {
        check(lib.getFunction("coda_plugin_abi_version").invokeInt(emptyArray()) == 1)
    }

    @Synchronized
    fun call(work: File, method: String, request: String): String {
        require(request.encodeToByteArray(throwOnInvalidSequence = true).size in 1..MAX_RPC)
        if (method.isEmpty()) {
            val info = JSONObject(call(work, "info", "{}"))
            val methods = info.optJSONArray("methods")
            require(!info.has("methods") || methods != null)
            if (methods != null) {
                val declared = (0 until methods.length()).map { methods.get(it) }
                require(declared.containsAll(listOf("stream_open", "stream_fetch_segment", "stream_close")))
            } else {
                require((info.opt("ok") == false && info.opt("code") == "unsupported_op" && info.opt("message") is String) || info.opt("ok") == true)
            }
            return """{"ok":true}"""
        }
        val width = Native.POINTER_SIZE.toLong()
        return Memory(3 * width).use { out ->
            out.clear()
            fun z(value: String) = (value + '\u0000').toByteArray()
            val rc = invoke.invokeInt(arrayOf(z(method), z(request), z(work.absolutePath), out))
            val pointer = out.getPointer(0) ?: error("空回执")
            try {
                fun size(offset: Long) = if (width == 8L) out.getLong(offset) else out.getInt(offset).toLong()
                val length = rpcLength(size(width), size(2 * width))
                val raw = pointer.getByteArray(0, length).rpcText()
                validateReply(method, rc, JSONObject(raw))
                raw
            } finally {
                free.invokeVoid(arrayOf(out))
            }
        }
    }

    override fun close() = lib.close()
}

internal class NativeAddonService : Service() {
    private val running = ConcurrentHashMap<String, String>()
    private val active = ConcurrentHashMap.newKeySet<String>()
    private val modules = mutableMapOf<Pair<String, String>, NativeAbi>()

    @Synchronized
    private fun load(module: NativeModule): NativeAbi = modules.getOrPut(module.library.path to module.sha) {
        require(modules.size < 16)
        val stage = File.createTempFile("plugin-", ".so", codeCacheDir)
        try {
            val library = module.library.checkedNode()
            require(library.length() in 1..PluginZipInstaller.MAX_SINGLE_FILE_BYTES)
            stage.outputStream().use { out ->
                check(stage.setReadOnly())
                Files.newInputStream(library.toPath(), LinkOption.NOFOLLOW_LINKS).use { it.copyTo(out) }
            }
            NativeModule(stage, module.sha, module.work).verify()
            NativeAbi(stage)
        } finally {
            stage.delete()
        }
    }

    private val binder = object : Binder() {
        override fun onTransact(code: Int, data: Parcel, reply: Parcel?, flags: Int): Boolean {
            if (code != CALL && code != ABORT) return super.onTransact(code, data, reply, flags)
            require(getCallingUid() == Process.myUid() && getCallingPid() != Process.myPid())
            val token = requireNotNull(data.readString())
            if (code == ABORT) {
                // 同步原生调用无法由协程中断，只有该调用仍卡住时才回收专用进程。
                val owner = running[token]
                if (owner != null && active.none { it != owner }) Process.killProcess(Process.myPid())
                return true
            }
            try {
                val result = runCatching {
                    val root = File(filesDir.canonicalFile, "coda-plugins").checkedNode(true)
                    val lib = File(requireNotNull(data.readString()))
                    val sha = requireNotNull(data.readString())
                    val work = File(requireNotNull(data.readString())).checkedNode(true)
                    require(work.parentFile == root && work.name.startsWith(".native-"))
                    require(lib.toPath().startsWith(root.toPath()) && lib.name.endsWith(".so"))
                    val method = requireNotNull(data.readString())
                    val json = requireNotNull(data.createByteArray()).rpcText()
                    require(method.isEmpty() || method.matches(Regex("[A-Za-z0-9_.-]{1,128}")))
                    check(running.putIfAbsent(token, work.path) == null)
                    val raw = load(NativeModule(lib, sha, work)).call(work, method, json)
                    if (method == "stream_open" && JSONObject(raw).opt("ok") == true) active.add(work.path)
                    if (method == "stream_close") active.remove(work.path)
                    raw.toByteArray()
                }
                reply?.writeByteArray(result.getOrNull())
            } finally {
                running.remove(token)
            }
            return true
        }
    }

    override fun onBind(intent: Intent): IBinder = binder
}
