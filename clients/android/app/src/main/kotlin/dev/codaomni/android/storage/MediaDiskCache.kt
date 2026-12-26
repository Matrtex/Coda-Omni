// 应用私有媒体缓存：仅发布校验完整的临时文件，按最近访问时间和字节预算淘汰。
package dev.codaomni.android.storage

import java.io.File
import java.io.FileInputStream
import java.security.MessageDigest

private fun ByteArray.hex() = buildString(size * 2) {
    for (byte in this@hex) {
        val n = byte.toInt() and 255
        append("0123456789abcdef"[n ushr 4])
        append("0123456789abcdef"[n and 15])
    }
}

internal fun cacheId(vararg parts: String): String {
    val digest = MessageDigest.getInstance("SHA-256")
    parts.forEach {
        digest.update("${it.length}:".toByteArray())
        digest.update(it.toByteArray())
    }
    return digest.digest().hex()
}

internal class MediaDiskCache(private val root: File, private var budget: Long) {
    private val name = Regex("[0-9a-f]{64}\\.[0-9a-f]{64}")
    private var initialized = false
    private var stamp = 0L
    private var generation = 0L

    private fun files() = root.listFiles().orEmpty().filter { it.isFile && name.matches(it.name) }

    private fun initialize() {
        if (initialized) return
        root.mkdirs()
        root.listFiles().orEmpty().filter { it.extension == "part" }.forEach { it.delete() }
        initialized = true
        trim()
    }

    @Synchronized
    fun resize(bytes: Long): Long {
        budget = bytes.coerceAtLeast(0L)
        initialize()
        return trim()
    }

    @Synchronized
    fun clear() {
        generation++
        files().forEach { it.delete() }
        root.listFiles().orEmpty().filter { it.extension == "part" }.forEach { it.delete() }
    }

    @Synchronized
    fun usage(): Long {
        initialize()
        return files().sumOf { it.length() }
    }

    private fun trim(): Long {
        val entries = files().sortedBy { it.lastModified() }
        var used = entries.sumOf { it.length() }
        for (file in entries) {
            if (used <= budget) break
            val length = file.length()
            if (file.delete()) used -= length
        }
        return used
    }

    @Synchronized
    private fun touch(file: File) {
        stamp = maxOf(System.currentTimeMillis(), stamp + 1)
        file.setLastModified(stamp)
    }

    @Synchronized
    fun discard(key: String) {
        files().filter { it.nameWithoutExtension == key }.forEach { it.delete() }
    }

    // 校验与读取使用同一文件描述符，清理、并发淘汰不会把半包交给播放器。
    fun open(key: String): FileInputStream? {
        val file = synchronized(this) {
            initialize()
            files().firstOrNull { it.nameWithoutExtension == key }
        } ?: return null
        val input = runCatching { file.inputStream() }.getOrNull() ?: return null
        return try {
            val digest = MessageDigest.getInstance("SHA-256")
            val buffer = ByteArray(65536)
            while (true) {
                val count = input.read(buffer)
                if (count < 0) break
                digest.update(buffer, 0, count)
            }
            check(input.channel.size() > 0 && digest.digest().hex() == file.extension)
            input.channel.position(0)
            touch(file)
            input
        } catch (_: Exception) {
            runCatching { input.close() }
            file.delete()
            null
        }
    }

    @Synchronized
    fun begin(key: String, expected: Long, maxBytes: Long = budget): Entry? {
        initialize()
        val limit = minOf(budget, maxBytes)
        if (!Regex("[0-9a-f]{64}").matches(key) || expected > limit || limit <= 0) return null
        root.mkdirs()
        return Entry(File.createTempFile("media", ".part", root), key, generation, expected, limit)
    }

    inner class Entry internal constructor(
        val file: File,
        private val key: String,
        private val epoch: Long,
        private val expected: Long,
        private val limit: Long,
    ) {
        private val digest = MessageDigest.getInstance("SHA-256")
        private val output = file.outputStream().buffered(65536)
        private var count = 0L

        fun append(bytes: ByteArray, offset: Int, size: Int) {
            check(count + size <= limit)
            output.write(bytes, offset, size)
            digest.update(bytes, offset, size)
            count += size
        }

        fun seal(): Boolean {
            output.close()
            return count > 0 && count == file.length() && (expected < 0 || expected == count)
        }

        fun publish(): Boolean {
            if (!seal()) {
                abort()
                return false
            }
            val target = File(root, key + "." + digest.digest().hex())
            synchronized(this@MediaDiskCache) {
                if (epoch != generation || count > budget || !file.renameTo(target)) {
                    abort()
                    return false
                }
                files().filter { it.nameWithoutExtension == key && it != target }.forEach { it.delete() }
                touch(target)
                trim()
                return true
            }
        }

        fun abort() {
            runCatching { output.close() }
            file.delete()
        }
    }
}
