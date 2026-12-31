// 隔离目录验证旧格式迁移，不碰活动文件、链接、未知插件与未识别文件。
package dev.codaomni.shared

import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File
import java.nio.channels.FileChannel
import java.nio.file.Files
import java.nio.file.StandardOpenOption
import kotlin.io.path.createTempDirectory

class LegacyNativeWorkspaceTest {
    @Test
    fun migrateOnlyIdleOwnedStreams() {
        val root = createTempDirectory().toFile().canonicalFile
        val ids = setOf("demo-name")
        val old = File(root, ".native-demo-name-12345")
        val init = File(old, "first/init.mp4")
        val other = File(root, ".native-unknown-12345")
        val odd = File(old, "unknown.txt")
        val outside = File(root, "outside")
        val link = File(old, "link")
        val future = System.currentTimeMillis() + 100000
        try {
            init.parentFile!!.mkdirs()
            init.writeText("a")
            other.mkdir()
            outside.mkdir()
            File(outside, "init.mp4").writeText("keep")
            odd.writeText("keep")
            LegacyNativeWorkspace.sweep(root, ids, future) { true }
            assertTrue(init.exists() && odd.exists() && other.exists())
            odd.delete()
            LegacyNativeWorkspace.sweep(root, ids, future) { false }
            assertTrue(init.exists())
            LegacyNativeWorkspace.sweep(root, ids, 1) { true }
            assertTrue(init.exists())
            FileChannel.open(init.toPath(), StandardOpenOption.WRITE).use {
                it.lock().use {
                    LegacyNativeWorkspace.sweep(root, ids, future) { true }
                    assertTrue(init.exists())
                }
            }
            if (System.getProperty("os.name").orEmpty().startsWith("Windows")) {
                val builder = ProcessBuilder("powershell.exe", "-NoProfile", "-NonInteractive", "-Command",
                    "New-Item -ItemType Junction -Path \$env:FIX_LINK -Target \$env:FIX_TARGET -ErrorAction Stop | Out-Null")
                builder.environment().putAll(mapOf("FIX_LINK" to link.path, "FIX_TARGET" to outside.path))
                assertTrue(builder.start().waitFor() == 0)
            } else Files.createSymbolicLink(link.toPath(), outside.toPath())
            LegacyNativeWorkspace.sweep(root, ids, future) { true }
            assertTrue(init.exists() && File(outside, "init.mp4").exists())
            Files.delete(link.toPath())
            LegacyNativeWorkspace.sweep(root, ids, future) { true }
            assertTrue(!old.exists() && other.exists() && File(outside, "init.mp4").exists())
        } finally {
            Files.deleteIfExists(link.toPath())
            root.deleteRecursively()
        }
    }
}
