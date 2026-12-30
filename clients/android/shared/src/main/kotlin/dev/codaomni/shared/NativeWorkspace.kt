// 工作区必须有宿主创建的独占标记，重启只回收标记一致且没有活跃锁的目录。
package dev.codaomni.shared

import java.io.File
import java.nio.channels.FileChannel
import java.nio.file.Files
import java.nio.file.LinkOption
import java.nio.file.StandardOpenOption
import java.util.UUID

internal object NativeWorkspace {
    private val owned = mutableMapOf<File, FileChannel>()
    private val inFlight = mutableMapOf<File, Int>()
    private val retiring = mutableSetOf<File>()
    private val pattern = Regex("\\.native-[0-9a-f]{32}")

    private fun marker(dir: File) = File(dir, ".coda-owner")
    private fun valid(dir: File, channel: FileChannel): Boolean {
        if (!pattern.matches(dir.name)) return false
        val file = marker(dir.checkedNode(true)).checkedNode()
        val expected = dir.name.toByteArray()
        if (file.length() != expected.size.toLong() || channel.size() != file.length()) return false
        val bytes = java.nio.ByteBuffer.allocate(expected.size)
        return channel.read(bytes, 0) == expected.size && expected.contentEquals(bytes.array())
    }

    @Synchronized
    fun sweep(root: File) {
        root.checkedNode(true)
        root.listFiles()?.filter { pattern.matches(it.name) && it !in owned }?.forEach { dir ->
            runCatching {
                val path = marker(dir.checkedNode(true)).checkedNode().toPath()
                FileChannel.open(path, StandardOpenOption.READ, StandardOpenOption.WRITE, LinkOption.NOFOLLOW_LINKS).use { channel ->
                    val lock = channel.tryLock() ?: return@use
                    lock.use { if (valid(dir, channel)) removeNativeTree(dir) }
                }
            }
        }
    }

    @Synchronized
    fun create(root: File): File {
        sweep(root)
        val name = ".native-" + UUID.randomUUID().toString().replace("-", "")
        val dir = Files.createDirectory(File(root, name).toPath()).toFile().checkedNode(true)
        val channel = FileChannel.open(marker(dir).toPath(), StandardOpenOption.CREATE_NEW, StandardOpenOption.READ, StandardOpenOption.WRITE)
        try {
            check(channel.tryLock() != null)
            channel.write(java.nio.ByteBuffer.wrap(name.toByteArray()))
            owned[dir] = channel
            return dir
        } catch (e: Exception) {
            channel.close()
            throw e
        }
    }

    @Synchronized
    fun retain(dir: File) {
        check(dir in owned && dir !in retiring)
        inFlight[dir] = (inFlight[dir] ?: 0) + 1
    }

    @Synchronized
    fun finish(dir: File) {
        val count = requireNotNull(inFlight[dir])
        if (count > 1) inFlight[dir] = count - 1 else {
            inFlight.remove(dir)
            if (retiring.remove(dir)) runCatching { release(dir) }
        }
    }

    @Synchronized
    fun release(dir: File) {
        if (dir in inFlight) {
            retiring.add(dir)
            return
        }
        val channel = owned.remove(dir) ?: return
        channel.use { if (valid(dir, it)) removeNativeTree(dir) }
    }
}
