// 手机插件安装的写表、激活和跨 JVM 中断恢复回归。

package dev.codaomni.shared

import kotlinx.coroutines.runBlocking
import org.junit.Assert.*
import org.junit.Test
import java.io.ByteArrayOutputStream
import java.io.File
import java.net.URLClassLoader
import java.nio.file.Files
import java.util.concurrent.TimeUnit
import java.util.zip.ZipEntry
import java.util.zip.ZipOutputStream

class PluginInstallRecoveryTest {
    private class DiskStorage(val root: File) : DirectStorage {
        var fail = false
        override fun getString(key: String) = File(root, key).takeIf { it.isFile }?.readText()
        override fun putString(key: String, value: String) {
            File(root, key).writeText(value)
            if (fail && key == PluginInstallJournal.INDEX) {
                fail = false
                error("写表失败")
            }
        }
        override fun remove(key: String) { File(root, key).delete() }
        override fun getPluginsDir() = File(root, "plugins").apply { mkdirs() }
    }

    companion object {
        private fun broken(): ByteArray {
            val buffer = ByteArrayOutputStream()
            ZipOutputStream(buffer).use { zip ->
                zip.putNextEntry(ZipEntry("plugin.json"))
                zip.write("""{"id":"duo","version":"2.0.0","sources":[{"id":"alpha"}]}""".toByteArray())
                zip.putNextEntry(ZipEntry("main.js"))
                zip.write("throw new Error('boot failed')".toByteArray())
            }
            return buffer.toByteArray()
        }

        @JvmStatic
        fun main(args: Array<String>) {
            runBlocking {
                val store = DiskStorage(File(args.single()))
                PluginZipInstaller.installFromZipBytes(store, broken(), hooks = PluginInstallHooks(
                    boot = { Runtime.getRuntime().halt(77) },
                ))
            }
        }
    }

    private suspend fun verify(engine: LocalPluginEngine) {
        assertEquals("1.0.0", engine.listInstalledPlugins().single().version)
        assertEquals(setOf("alpha:7", "beta:7"), engine.searchSongs("x").map { it.songKey }.toSet())
        assertFalse(PluginInstallJournal.pending(engine.storage))
    }

    @Test
    fun failedIndexAndActivationRestoreBothOldHosts() = runBlocking<Unit> {
        val store = DiskStorage(Files.createTempDirectory("coda-rollback").toFile())
        try {
            val engine = LocalPluginEngine(store)
            engine.installPluginZipBytes(dualPackage())
            store.fail = true
            val failed = runCatching { engine.installPluginZipBytes(broken()) }.exceptionOrNull()
            assertEquals("写表失败", failed?.message)
            verify(engine)
            val bootError = runCatching { engine.installPluginZipBytes(broken()) }.exceptionOrNull()
            assertTrue(bootError.toString(), bootError?.message.orEmpty().contains("boot failed"))
            verify(engine)
        } finally {
            store.root.deleteRecursively()
        }
    }

    @Test
    fun abruptProcessExitAfterIndexWriteIsRecoveredBeforeLoading() = runBlocking<Unit> {
        val store = DiskStorage(Files.createTempDirectory("coda-restart").toFile())
        try {
            PluginZipInstaller.installFromZipBytes(store, dualPackage())
            val cp = generateSequence(PluginInstallRecoveryTest::class.java.classLoader) { it.parent }
                .filterIsInstance<URLClassLoader>().flatMap { it.urLs.asSequence() }
                .filter { it.protocol == "file" }.joinToString(File.pathSeparator) { File(it.toURI()).path }
                .ifBlank { System.getProperty("java.class.path") }
            val proc = ProcessBuilder(
                File(System.getProperty("java.home"), "bin/java").path, "-cp", cp,
                PluginInstallRecoveryTest::class.java.name, store.root.absolutePath,
            ).redirectErrorStream(true).start()
            if (!proc.waitFor(25, TimeUnit.SECONDS)) proc.destroyForcibly()
            assertEquals(proc.inputStream.bufferedReader().readText(), 77, proc.exitValue())
            assertTrue(PluginInstallJournal.pending(store))
            assertTrue(store.getString(PluginInstallJournal.INDEX)!!.contains("2.0.0"))
            verify(LocalPluginEngine(DiskStorage(store.root)))
        } finally {
            store.root.deleteRecursively()
        }
    }
}
