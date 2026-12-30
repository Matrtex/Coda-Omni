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
    private val duoSha = DirectHttp.sha256Hex(dualPackage())
    private val catalog = """{"plugins":[{"id":"duo","version":"2.0.0","url":"/duo","sha256":"$duoSha"}]}"""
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
                    when (path) {
                        "/redir-private" -> {
                            output.write("HTTP/1.1 302 Found\r\nLocation: http://192.168.1.10/evil.codaplugin\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".toByteArray())
                            return@use
                        }
                        "/redir-file" -> {
                            output.write("HTTP/1.1 302 Found\r\nLocation: file:///etc/passwd\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".toByteArray())
                            return@use
                        }
                        "/redir-userinfo" -> {
                            output.write("HTTP/1.1 302 Found\r\nLocation: https://user:pass@example.com/a.codaplugin\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".toByteArray())
                            return@use
                        }
                        "/redir-loop" -> {
                            output.write("HTTP/1.1 302 Found\r\nLocation: /redir-loop\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".toByteArray())
                            return@use
                        }
                        "/redir-mapped" -> {
                            output.write("HTTP/1.1 302 Found\r\nLocation: https://[::ffff:192.168.1.1]/evil.codaplugin\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".toByteArray())
                            return@use
                        }
                        "/redir-mapped-hex" -> {
                            output.write("HTTP/1.1 302 Found\r\nLocation: https://[::ffff:7f00:1]/evil.codaplugin\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".toByteArray())
                            return@use
                        }
                    }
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
    fun missingAndroidVariantMustNotSelectBase() {
        reply = catalog
        assertEquals("$base/duo", engine.setBootstrapConfig(base).items.single().url)
        reply = """{"plugins":[{"id":"duo","url":"/duo","sha256":"$duoSha",
            "variants":{"desktop":{"url":"other","sha256":"$duoSha"}}}]}"""
        val result = engine.setBootstrapConfig(base)
        assertTrue(result.items.none { it.url == "$base/duo" })
        assertTrue(engine.fetchBootstrap().items.isEmpty())
    }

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
            reply = """{"items":[{"full_name":"demo/hub"}],"plugins":[{"id":"duo","url":"/duo","sha256":"$duoSha"}]}"""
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
        reply = """{"plugins":[{"id":"duo","version":"1.0.0","url":"/duo","sha256":"$duoSha"}]}"""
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

    @Test
    fun catalogRejectsFileSchemeMissingShaTamperedCacheAndQueryMirrors() = runBlocking<Unit> {
        // 1. 禁止对含 query / userinfo / fragment 的地址派生第三方镜像。
        assertTrue(
            CommunityPluginDiscovery.deriveFallbackDownloadUrls(
                "https://cdn.jsdelivr.net/gh/demo/pack@main/dist/a.codaplugin?token=secret",
            ).isEmpty(),
        )
        assertTrue(
            CommunityPluginDiscovery.deriveFallbackDownloadUrls(
                "https://user:pass@raw.githubusercontent.com/demo/pack/main/dist/a.codaplugin",
            ).isEmpty(),
        )
        assertTrue(
            CommunityPluginDiscovery.deriveFallbackDownloadUrls(
                "https://raw.githubusercontent.com/demo/pack/main/dist/a.codaplugin#frag",
            ).isEmpty(),
        )

        // 2. 禁止 catalog 使用 file://、公网明文 http:// 或缺失/畸形 SHA-256。
        assertEquals("", PluginZipInstaller.resolveRelativeUrl("https://cdn.example.test/catalog.json", "file:///etc/passwd"))
        reply = """{"plugins":[{"id":"evil","version":"1.0.0","url":"file:///etc/passwd","sha256":"$duoSha"}]}"""
        assertNotNull(runCatching { PluginZipInstaller.fetchHubCatalog(storage, "$base/catalog.json") }.exceptionOrNull())

        reply = """{"plugins":[{"id":"no-sha","version":"1.0.0","url":"/duo"}]}"""
        assertNotNull(runCatching { PluginZipInstaller.fetchHubCatalog(storage, "$base/catalog.json") }.exceptionOrNull())

        assertNotNull(
            runCatching { PluginZipInstaller.installFromUrl(storage, "$base/duo", null) }.exceptionOrNull(),
        )
        assertNotNull(
            runCatching { PluginZipInstaller.installFromUrl(storage, "$base/duo", "not-a-sha") }.exceptionOrNull(),
        )

        // 3. 篡改缓存中的 file:// 或缺失 SHA 条目时，读缓存必须 fail-closed 拒绝，不能绕过校验。
        val poisoned = """{"fetchedAt":${System.currentTimeMillis()},"catalogName":"坏缓存","plugins":[{"id":"evil","url":"file:///tmp/evil.codaplugin","sha256":"$duoSha"}]}"""
        storage.putString("coda_community_catalog_cache_v2", poisoned)
        val noShaCache = """{"fetchedAt":${System.currentTimeMillis()},"catalogName":"无摘要缓存","plugins":[{"id":"evil","url":"https://cdn.jsdelivr.net/gh/demo/pack@main/dist/a.codaplugin","sha256":""}]}"""
        assertFalse(CommunityPluginDiscovery.isSafeCatalogUrl("file:///tmp/evil.codaplugin", allowLoopback = true))
        assertFalse(CommunityPluginDiscovery.isSafeCatalogUrl("http://cdn.example.test/a.codaplugin", allowLoopback = false))
        assertFalse(CommunityPluginDiscovery.isSafeCatalogUrl("https://192.168.1.10/a.codaplugin", allowLoopback = false))
        storage.putString("coda_community_catalog_cache_v2", noShaCache)
        val key = "coda.discovery.api.url"
        val old = System.setProperty(key, "http://127.0.0.1:1/unreachable")
        try {
            val res = CommunityPluginDiscovery.discover(storage, forceRefresh = false)
            assertTrue(res.items.isEmpty())
            assertNotNull(res.error)
        } finally {
            if (old == null) System.clearProperty(key) else System.setProperty(key, old)
        }

        // 4. 点分与十六进制 IPv4-mapped IPv6（含 30x 跳转）均必须 fail-closed 拦截。
        for (mapped in listOf(
            "https://[::ffff:127.0.0.1]/a.codaplugin",
            "https://[::ffff:192.168.1.1]/a.codaplugin",
            "https://[::ffff:7f00:1]/a.codaplugin",
            "https://[::ffff:c0a8:101]/a.codaplugin",
            "https://[::ffff:10.0.0.1]/a.codaplugin",
            "https://[::ffff:169.254.169.254]/latest",
        )) {
            assertFalse("应拦截 mapped IPv6: $mapped", CommunityPluginDiscovery.isSafeCatalogUrl(mapped, allowLoopback = true))
        }
        assertTrue(CommunityPluginDiscovery.isSafeCatalogUrl("https://cdn.jsdelivr.net/gh/demo/pack@main/dist/catalog.json", allowLoopback = false))

        // 5. 30x 重定向跳往私网、mapped IPv6、file://、含凭据地址或超限循环时，目录拉取与包下载均必须 fail-closed 阻断。
        for (path in listOf("/redir-private", "/redir-mapped", "/redir-mapped-hex", "/redir-file", "/redir-userinfo", "/redir-loop")) {
            val catErr = runCatching { PluginZipInstaller.fetchHubCatalog(storage, "$base$path") }.exceptionOrNull()
            assertNotNull("fetchHubCatalog 应阻断 $path", catErr)
            val dlErr = runCatching { PluginZipInstaller.installFromUrl(storage, "$base$path", duoSha) }.exceptionOrNull()
            assertNotNull("installFromUrl 应阻断 $path", dlErr)
        }
    }
}
