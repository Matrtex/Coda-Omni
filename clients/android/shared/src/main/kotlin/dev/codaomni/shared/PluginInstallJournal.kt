// Android 插件安装预写日志，目录和索引均恢复后才能解除隔离。

package dev.codaomni.shared

import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import java.io.FileOutputStream
import java.util.UUID

internal class PluginInstallHooks(
    val stop: suspend (String) -> Unit = {},
    val boot: suspend (List<InstalledLocalPlugin>) -> Unit = {},
)

internal object PluginInstallJournal {
    const val INDEX = "coda_local_plugins_index_v1"
    private const val INTENT = ".install-intent.json"

    fun root(storage: DirectStorage): File {
        val dir = storage.getPluginsDir() ?: File(System.getProperty("java.io.tmpdir"), "coda-omni-plugins")
        check((dir.isDirectory || dir.mkdirs()) && dir.canRead() && dir.canExecute()) { "插件目录不可访问" }
        return dir
    }

    fun pending(storage: DirectStorage) = File(root(storage), INTENT).exists()

    // 未移除意图即未提交。旧目录已回位时仅需重写索引，允许恢复中再次中断。
    fun recover(storage: DirectStorage) {
        val dir = root(storage)
        val marker = File(dir, INTENT)
        if (!marker.exists()) return
        val data = JSONObject(marker.readText())
        val id = data.getString("id")
        check(id.matches(Regex("[a-zA-Z0-9_-][a-zA-Z0-9._-]{0,63}")))
        val nonce = UUID.fromString(data.getString("nonce"))
        val target = File(dir, id)
        val backup = File(dir, ".backup-$id-$nonce")
        val hadOld = data.get("hadOld") as Boolean
        val index = data.get("index") as String
        val rows = JSONArray(index)
        var indexed = false
        for (i in 0 until rows.length()) {
            val row = rows.getJSONObject(i)
            check(row.getString("id").isNotBlank() && row.getString("dirPath").isNotBlank())
            if (row.getString("id") == id) indexed = true
        }
        check(hadOld || !indexed) { "旧版索引与目录记录冲突，保留恢复副本" }
        if (backup.exists()) check(hadOld && backup.isDirectory) { "旧版目录异常，保留恢复记录" }
        if (backup.exists() || !hadOld) {
            check(!target.exists() || target.deleteRecursively()) { "新插件目录仍被占用" }
            if (backup.exists()) check(backup.renameTo(target)) { "旧版目录待恢复" }
        } else {
            check(target.isDirectory) { "旧版目录丢失，保留恢复记录" }
        }
        storage.commitPluginIndex(index)
        check(marker.delete()) { "插件恢复记录仍被占用" }
    }

    suspend fun install(
        storage: DirectStorage,
        hooks: PluginInstallHooks,
        staging: File,
        records: List<InstalledLocalPlugin>,
        existing: List<InstalledLocalPlugin>,
    ) {
        val id = records.first().id
        val dir = root(storage)
        val marker = File(dir, INTENT)
        check(!marker.exists()) { "上次插件安装仍需恢复" }
        val target = File(dir, id)
        val nonce = UUID.randomUUID()
        val backup = File(dir, ".backup-$id-$nonce")
        val tmp = File(dir, ".intent-$nonce")
        val old = existing.filter { it.id == id }
        val data = JSONObject().put("id", id).put("nonce", nonce.toString())
            .put("hadOld", target.exists()).put("index", storage.getString(INDEX) ?: "[]")
        FileOutputStream(tmp).use {
            it.write(data.toString().toByteArray())
            it.fd.sync()
        }
        check(tmp.renameTo(marker)) { "无法写入安装恢复记录" }
        try {
            hooks.stop(id)
            check(!target.exists() || target.renameTo(backup)) { "插件目录正被占用" }
            check(staging.renameTo(target)) { "原子替换新插件目录失败" }
            PluginZipInstaller.saveInstalledPlugins(storage, existing.filterNot { it.id == id } + records)
            hooks.boot(records)
            check(marker.delete()) { "无法提交插件安装" }
        } catch (failure: Throwable) {
            withContext(NonCancellable) {
                try {
                    hooks.stop(id)
                    recover(storage)
                    hooks.boot(old)
                } catch (rollback: Throwable) {
                    rollback.addSuppressed(failure)
                    throw IllegalStateException("旧插件恢复失败，请刷新重试", rollback)
                }
            }
            throw failure
        }
        runCatching { backup.deleteRecursively() }
        old.filter { prev -> records.none { it.sourceId == prev.sourceId } }
            .forEach { runCatching { PluginZipInstaller.clearSourceState(storage, it) } }
    }
}
