// 使用回环 HTTP 服务验证目录缓存、下载、Bridge 导入错误和过期更新保护。
package dev.codaomni.shared

import java.net.ServerSocket
import kotlin.concurrent.thread
import kotlinx.coroutines.runBlocking
import org.junit.After
import org.junit.Assert.*
import org.junit.Test
import java.net.InetSocketAddress

class CatalogAlignmentTest {
    private val server = ServerSocket().apply { bind(InetSocketAddress("127.0.0.1", 0)) }
    private val base = "http://127.0.0.1:${server.localPort}"
    private val storage = MemoryDirectStorage()
    private val engine = LocalPluginEngine(storage)
    private val catalog = """{"plugins":[{"id":"duo","version":"2.0.0","url":"/duo"}]}"""
    @Volatile private var reply = "{}"

    private val serverThread = thread(isDaemon = true) {
            while (!server.isClosed) {
                val socket = runCatching { server.accept() }.getOrNull() ?: break
                socket.use {
                    val reader = it.getInputStream().bufferedReader()
                    val path = reader.readLine()?.split(" ")?.get(1) ?: return@use
                    var length = 0
                    while (true) {
                        val line = reader.readLine()?.ifEmpty { null } ?: break
                        if (line.startsWith("content-length:", true)) length = line.substringAfter(':').trim().toInt()
                    }
                    val request = CharArray(length).also { chars -> if (length > 0) reader.read(chars) }.concatToString()
                    val bytes = when (path) {
                        "/api/health" -> """{"ok":true}""".toByteArray()
                        "/duo" -> dualPackage()
                        "/api/lx-sources" -> if (request.contains("filename")) reply.toByteArray() else "{}".toByteArray()
                        else -> reply.toByteArray()
                    }
                    val output = it.getOutputStream()
                    output.write("HTTP/1.1 200 OK\r\nContent-Length: ${bytes.size}\r\nConnection: close\r\n\r\n".toByteArray())
                    output.write(bytes)
                }
            }
        }

    private fun stopServer() {
        server.close()
        serverThread.join(2_000)
    }

    @After
    fun close() = stopServer()

    @Test
    fun customCatalogUsesLastGoodDataOnlyOnFailure() = runBlocking {
        engine.installPluginZipBytes(dualPackage())
        val bad = engine.setBootstrapConfig(base)
        assertNotNull(bad.error)
        assertFalse(bad.stale)
        assertEquals(0L, bad.fetchedAt)
        reply = catalog
        val full = engine.fetchBootstrap(true)
        assertTrue(full.items.single().updateAvailable)
        reply = "not json"
        val fallback = engine.fetchBootstrap(true)
        assertTrue(fallback.stale)
        assertEquals(full.fetchedAt, fallback.fetchedAt)
        assertFalse(fallback.items.single().updateAvailable)
        assertTrue(engine.fetchBootstrap().stale)
        reply = """{"plugins":[]}"""
        val empty = engine.fetchBootstrap(true)
        assertFalse(empty.stale)
        assertNull(empty.error)
        assertTrue(empty.items.isEmpty())
        assertTrue(empty.fetchedAt >= full.fetchedAt)
        stopServer()
        val offline = engine.fetchBootstrap(true)
        assertTrue(offline.stale)
        assertTrue(offline.feedback.contains("缓存"))
        assertEquals(empty.fetchedAt, offline.fetchedAt)
    }

    @Test
    fun communityResponseDistinguishesInvalidOfflineEmptyAndItems() {
        val key = "coda.discovery.api.url"
        val old = System.setProperty(key, base)
        try {
            fun discover() = CommunityPluginDiscovery.discover(storage, true) { _, _ ->
                PluginZipInstaller.fetchHubCatalog(storage, "$base/catalog.json")
            }
            assertNotNull(discover().error)
            reply = """{"items":[{"full_name":"demo/hub"}],"plugins":[{"id":"duo","url":"/duo"}]}"""
            val success = discover()
            assertEquals("duo", success.items.single().id)
            reply = """{"items":[{}]}"""
            assertTrue(discover().stale)
            reply = """{"items":[]}"""
            val empty = discover()
            assertTrue(empty.items.isEmpty())
            assertNull(empty.error)
            stopServer()
            assertTrue(discover().stale)
        } finally {
            if (old == null) System.clearProperty(key) else System.setProperty(key, old)
        }
    }

    @Test
    fun progressCountsPackagesAndRetriesFailuresOnly() = runBlocking {
        reply = catalog
        val entry = engine.setBootstrapConfig(base).items.single()
        val failed = entry.copy(id = "other", url = "$base/missing")
        val states = mutableListOf<PackageProgress>()
        val client = BridgeApiClient(storage = storage)
        val result = client.downloadPackages(listOf(entry, entry, failed)) { states.add(it) }
        assertEquals(2, result.total)
        assertEquals(1, result.completed)
        assertEquals(listOf(failed), result.failures)
        assertNull(states.first().fraction)
        assertTrue(states.any { it.fraction == 1f })
        assertEquals(1, client.downloadPackages(result.failures) {}.total)
        assertEquals(1, client.listPlugins().size)
    }

    @Test
    fun bridgeImportChecksActualRegistrationAndRemoteCache() = runBlocking {
        val client = BridgeApiClient(base)
        assertTrue(client.checkHealth())
        reply = """{"source":{"id":"lx-1","lastError":"SyntaxError"}}"""
        assertTrue(client.importLxScript("bad").message.contains("语法"))
        reply = """{"source":{"id":"lx-1","supportedPlatforms":[]}}"""
        assertFalse(client.importLxScript("missing").ok)
        reply = """{"source":{"id":"lx-1","supportedPlatforms":["alpha"]}}"""
        assertTrue(client.importLxScript("sample").ok)
        reply = """{"availablePlatforms":[{"id":"duo","url":"/duo","installed":true,"updateAvailable":true}]}"""
        assertTrue(client.fetchBootstrap(true).items.single().updateAvailable)
        reply = """{"availablePlatforms":[],"error":"offline"}"""
        val stale = client.fetchBootstrap(true)
        assertTrue(stale.stale)
        assertFalse(stale.items.single().updateAvailable)
        stopServer()
        assertTrue(client.importLxScript("sample").message.contains("不可达"))
    }
}
