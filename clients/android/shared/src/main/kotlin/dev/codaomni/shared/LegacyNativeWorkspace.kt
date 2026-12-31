// 旧临时目录没有锁标记，只迁移已安装原生插件上次开机前留下的可识别分片。
package dev.codaomni.shared

import org.json.JSONArray
import java.io.File
import java.nio.channels.FileChannel
import java.nio.file.Files
import java.nio.file.LinkOption
import java.nio.file.StandardOpenOption

internal object LegacyNativeWorkspace {
    private val legacy = Regex("\\.native-([a-zA-Z0-9_-][a-zA-Z0-9._-]{0,63})-([0-9]{1,20})")
    private val segment = Regex("seg_(0|[1-9][0-9]{0,3})\\.m4s")

    fun startup(storage: DirectStorage, root: File) {
        val uptime = android.os.SystemClock.elapsedRealtime()
        if (uptime <= 0L) return
        val rows = JSONArray(storage.getString(PluginInstallJournal.INDEX) ?: "[]")
        val ids = buildSet {
            for (i in 0 until rows.length()) {
                val row = rows.getJSONObject(i)
                val id = row.getString("id")
                if (id.matches(Regex("[a-zA-Z0-9_-][a-zA-Z0-9._-]{0,63}")) &&
                    row.optString("nativeFingerprint").matches(Regex("[0-9a-f]{128}")) &&
                    File(row.getString("dirPath")).absoluteFile == File(root, id) &&
                    runCatching { File(root, id).checkedNode(true) }.isSuccess) add(id)
            }
        }
        sweep(root, ids, System.currentTimeMillis() - maxOf(86_400_000L, uptime + 300_000)) {
            android.system.Os.lstat(it.path).st_nlink == 1L
        }
    }

    @Synchronized
    fun sweep(root: File, ids: Set<String>, before: Long, singleLink: (File) -> Boolean) {
        root.checkedNode(true).listFiles()?.forEach { dir ->
            val match = legacy.matchEntire(dir.name) ?: return@forEach
            if (match.groupValues[1] !in ids || match.groupValues[2].toULongOrNull()?.toString() != match.groupValues[2]) return@forEach
            runCatching { reclaim(dir, before, singleLink) }
        }
    }

    private fun reclaim(dir: File, before: Long, singleLink: (File) -> Boolean) {
        fun old(file: File, folder: Boolean) {
            file.parentFile!!.checkedNode(true)
            require(file.checkedNode(folder).lastModified() in 1 until before)
            if (!folder) require(singleLink(file))
        }
        old(dir, true)
        val channels = mutableMapOf<File, FileChannel>()
        try {
            val folders = requireNotNull(dir.listFiles())
            for (sub in folders) {
                require(streamName.matches(sub.name))
                old(sub, true)
                val files = requireNotNull(sub.listFiles())
                require(files.any { it.name == "init.mp4" })
                for (file in files) {
                    old(file, false)
                    require(channels.size < 4097)
                    if (file.name != "init.mp4") {
                        require(requireNotNull(segment.matchEntire(file.name)).groupValues[1].toInt() < 4096)
                    }
                    val channel = FileChannel.open(file.toPath(), StandardOpenOption.READ,
                        StandardOpenOption.WRITE, LinkOption.NOFOLLOW_LINKS)
                    channels[file] = channel
                    requireNotNull(channel.tryLock())
                }
            }
            old(dir, true)
            // 不递归删除，新增文件会阻止删除其所在目录。
            for (file in channels.keys) {
                old(file, false)
                Files.delete(file.toPath())
            }
            for (sub in folders) Files.delete(sub.checkedNode(true).toPath())
            Files.delete(dir.checkedNode(true).toPath())
        } finally {
            channels.values.forEach { runCatching { it.close() } }
        }
    }
}
