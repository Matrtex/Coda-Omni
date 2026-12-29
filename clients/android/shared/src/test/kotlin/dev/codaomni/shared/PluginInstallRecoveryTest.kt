// 手机插件安装的写表、激活和跨 JVM 中断恢复回归。

package dev.codaomni.shared

import java.net.ServerSocket
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.async
import kotlinx.coroutines.runBlocking
import java.net.InetSocketAddress
import java.util.concurrent.CountDownLatch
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
        var beforeCommit: (() -> Unit)? = null
        override fun commitPluginIndex(value: String) {
            beforeCommit?.invoke()
            check(!File(root, "block-index").exists()) { "索引存储不可写" }
            super.commitPluginIndex(value)
        }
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
                val store = DiskStorage(File(args.first()))
                if (args.size > 1) {
                    val bridge = BridgeApiClient(args[1], store)
                    check(bridge.pluginEngine.recoveryRequired && bridge.checkHealth())
                    check(bridge.pluginEngine.listInstalledPlugins().isEmpty())
                    check(bridge.pluginEngine.createQrLogin("alpha", "blocked") == null)
                    check(!bridge.pluginEngine.retryPluginRecovery())
                    check(PluginInstallJournal.pending(store))
                    return@runBlocking
                }
                PluginZipInstaller.installFromZipBytes(store, broken(), hooks = PluginInstallHooks(
                    boot = { Runtime.getRuntime().halt(77) },
                ))
            }
        }
    }

    private fun child(store: DiskStorage, exit: Int, vararg args: String) {
        val cp = generateSequence(PluginInstallRecoveryTest::class.java.classLoader) { it.parent }
            .filterIsInstance<URLClassLoader>().flatMap { it.urLs.asSequence() }
            .filter { it.protocol == "file" }.joinToString(File.pathSeparator) { File(it.toURI()).path }
            .ifBlank { System.getProperty("java.class.path") }
        val proc = ProcessBuilder(
            File(System.getProperty("java.home"), "bin/java").path, "-cp", cp,
            PluginInstallRecoveryTest::class.java.name, store.root.absolutePath, *args,
        ).redirectErrorStream(true).start()
        if (!proc.waitFor(25, TimeUnit.SECONDS)) proc.destroyForcibly()
        assertEquals(proc.inputStream.bufferedReader().readText(), exit, proc.exitValue())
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

    private val newOrder = listOf(PluginRepoEntryModel(
        id = "duo", name = "duo", version = "1.0.0", description = "", url = "", order = 1,
    ))

    @Test
    fun twoFailedStartsKeepRemoteAvailableAndIsolateQrAndIndexUntilRetry() = runBlocking<Unit> {
        val store = DiskStorage(Files.createTempDirectory("coda-isolated").toFile())
        val server = ServerSocket().apply { bind(InetSocketAddress("127.0.0.1", 0)) }
        val replies = async(Dispatchers.IO) {
            repeat(2) {
                server.accept().use { socket ->
                    socket.soTimeout = 5000
                    val input = socket.getInputStream().bufferedReader()
                    check(input.readLine().startsWith("GET /api/health "))
                    while (!input.readLine().isNullOrBlank()) Unit
                    val response = "HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Length: 11\r\n\r\n" + """{"ok":true}"""
                    socket.getOutputStream().write(response.toByteArray())
                }
            }
        }
        try {
            val engine = LocalPluginEngine(store)
            engine.installPluginZipBytes(dualPackage())
            assertNotNull(engine.createQrLogin("alpha", "first"))
            val index = store.getString(PluginInstallJournal.INDEX)
            val lock = File(store.root, "block-index").apply { createNewFile() }
            val error = runCatching { engine.installPluginZipBytes(broken()) }.exceptionOrNull()
            assertTrue(error?.message.orEmpty().contains("恢复失败"))
            assertNull(engine.createQrLogin("alpha", "blocked"))
            assertNull(engine.pollQrLogin("alpha", "first"))
            repeat(2) {
                val next = DiskStorage(store.root)
                child(next, 0, "http://127.0.0.1:" + server.localPort)
                assertFalse(PluginZipInstaller.syncInstalledOrders(next, newOrder))
                assertTrue(PluginInstallJournal.pending(next))
                assertTrue(File(next.getPluginsDir(), "duo/main.js").isFile)
                assertEquals(index, next.getString(PluginInstallJournal.INDEX))
            }
            replies.await()
            assertTrue(lock.delete())
            assertTrue(engine.retryPluginRecovery())
            verify(engine)
            assertNotNull(engine.createQrLogin("alpha", "ready"))
            engine.cancelQrLogin("alpha", "ready")
            assertTrue(PluginZipInstaller.syncInstalledOrders(store, newOrder))
        } finally {
            server.close()
            store.root.deleteRecursively()
        }
    }

    @Test
    fun catalogRefreshAndNewEngineCannotStealAnActiveSwap() = runBlocking<Unit> {
        val store = DiskStorage(Files.createTempDirectory("coda-swap").toFile())
        val written = CountDownLatch(1)
        val release = CountDownLatch(1)
        try {
            val engine = LocalPluginEngine(store)
            engine.installPluginZipBytes(dualPackage())
            store.beforeCommit = {
                written.countDown()
                check(release.await(10, TimeUnit.SECONDS))
            }
            val install = async(Dispatchers.IO) { engine.installPluginZipBytes(dualPackage()) }
            assertTrue(written.await(10, TimeUnit.SECONDS))
            val second = DiskStorage(store.root)
            val next = LocalPluginEngine(second)
            assertFalse(PluginZipInstaller.syncInstalledOrders(second, newOrder))
            assertTrue(PluginInstallJournal.pending(store))
            val qr = async(start = kotlinx.coroutines.CoroutineStart.UNDISPATCHED) { next.createQrLogin("alpha", "after") }
            assertFalse(qr.isCompleted)
            release.countDown()
            install.await()
            assertEquals("after", qr.await()?.key)
            next.cancelQrLogin("alpha", "after")
            verify(next)
            assertTrue(PluginZipInstaller.syncInstalledOrders(second, newOrder))
            assertEquals(1, engine.listInstalledPlugins().single().order)
        } finally {
            release.countDown()
            store.root.deleteRecursively()
        }
    }

    @Test
    fun abruptProcessExitAfterIndexWriteIsRecoveredBeforeLoading() = runBlocking<Unit> {
        val store = DiskStorage(Files.createTempDirectory("coda-restart").toFile())
        try {
            PluginZipInstaller.installFromZipBytes(store, dualPackage())
            child(store, 77)
            assertTrue(PluginInstallJournal.pending(store))
            assertTrue(store.getString(PluginInstallJournal.INDEX)!!.contains("2.0.0"))
            verify(LocalPluginEngine(DiskStorage(store.root)))
        } finally {
            store.root.deleteRecursively()
        }
    }
}
