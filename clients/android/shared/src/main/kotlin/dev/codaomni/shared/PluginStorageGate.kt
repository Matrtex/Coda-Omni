// 同一插件目录的引擎共享互斥锁与宿主，防止 Activity 重建或目录刷新越过安装事务。
package dev.codaomni.shared

import kotlinx.coroutines.sync.Mutex
import org.json.JSONObject
import java.lang.ref.WeakReference
import java.util.concurrent.ConcurrentHashMap

internal class PluginStorageGate private constructor(val unavailable: Boolean = false) {
    val mutex = Mutex()
    val hosts = linkedMapOf<String, QuickJsPluginHost>()
    val pendingQr = mutableMapOf<String, QuickJsPluginHost>()
    val authInspectCache = ConcurrentHashMap<String, JSONObject>()
    val playbackCache = PlaybackCache()
    @Volatile private var failed = unavailable

    fun blocked(storage: DirectStorage): Boolean =
        failed || runCatching { PluginInstallJournal.pending(storage) }.getOrDefault(true)

    fun requireReady(storage: DirectStorage) {
        check(!blocked(storage)) { "本地插件待恢复，请刷新重试" }
    }

    fun recoverLocked(storage: DirectStorage): Boolean {
        if (unavailable) return false
        failed = runCatching { PluginInstallJournal.recover(storage) }.isFailure
        return !failed
    }

    fun startup(storage: DirectStorage) {
        // 另一个引擎可能正在换包，不能把进行中的意图当作崩溃遗留。
        if (!mutex.tryLock()) return
        try {
            if (recoverLocked(storage)) runCatching {
                val root = PluginInstallJournal.root(storage).absoluteFile.checkedNode(true)
                NativeWorkspace.sweep(root)
                LegacyNativeWorkspace.startup(storage, root)
            }
        } finally {
            mutex.unlock()
        }
    }

    companion object {
        private val gates = mutableMapOf<String, WeakReference<PluginStorageGate>>()

        @Synchronized
        fun forStorage(storage: DirectStorage): PluginStorageGate {
            val path = runCatching { PluginInstallJournal.root(storage).canonicalPath }
                .getOrElse { return PluginStorageGate(unavailable = true) }
            gates[path]?.get()?.let { return it }
            gates.entries.removeAll { it.value.get() == null }
            return PluginStorageGate().also { gates[path] = WeakReference(it) }
        }
    }
}
