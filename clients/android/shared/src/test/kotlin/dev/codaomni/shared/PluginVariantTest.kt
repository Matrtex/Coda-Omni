// 回环目录与自制包覆盖双架构选择、受信升级、同版修复及失败保留。
package dev.codaomni.shared

import kotlinx.coroutines.runBlocking
import org.json.JSONObject
import org.junit.Assert.*
import org.junit.Test
import java.io.ByteArrayOutputStream
import java.net.InetSocketAddress
import java.net.ServerSocket
import java.util.concurrent.ConcurrentHashMap
import java.util.zip.ZipEntry
import java.util.zip.ZipOutputStream
import kotlin.concurrent.thread
import kotlin.io.path.createTempDirectory

class PluginVariantTest {
    private fun pack(version: String, target: String? = null): ByteArray {
        val library = "fixture-$target".toByteArray()
        val addon = if (target == null) "" else ""","permissions":["native-addon"],
            "nativeAddons":{"$target":{"path":"lib.so","sha256":"${DirectHttp.sha256Hex(library)}"}}"""
        val manifest = """{"coda":1,"id":"demo","name":"demo","version":"$version","main":"main.js","sources":[{"id":"demo"}]$addon}"""
        val data = ByteArrayOutputStream()
        ZipOutputStream(data).use { zip ->
            fun add(name: String, bytes: ByteArray) {
                zip.putNextEntry(ZipEntry(name))
                zip.write(bytes)
                zip.closeEntry()
            }
            add("plugin.json", manifest.toByteArray())
            add("main.js", "module.exports.activate=c=>c.sources.register({id:'demo',capabilities:{}})".toByteArray())
            if (target != null) add("lib.so", library)
        }
        return data.toByteArray()
    }

    @Test
    fun installRepairAndUpgrade() = runBlocking<Unit> {
        for (abi in listOf("arm64-v8a", "x86_64")) {
            val dir = createTempDirectory().toFile()
            val store = object : DirectStorage by MemoryDirectStorage(dir) {
                override fun nativeAbi() = abi
            }
            val engine = LocalPluginEngine(store)
            val files = ConcurrentHashMap<String, ByteArray>()
            val server = ServerSocket().apply { bind(InetSocketAddress("127.0.0.1", 0)) }
            val base = "http://127.0.0.1:${server.localPort}"
            val worker = thread(isDaemon = true) {
                while (!server.isClosed) {
                    val conn = runCatching { server.accept() }.getOrNull() ?: break
                    conn.use {
                        val path = readHttpRequest(it.getInputStream())!!.second
                        writeHttpResponse(it, "application/octet-stream", files.getValue(path))
                    }
                }
            }
            fun catalog(v: String, native: Boolean = true, bad: Boolean = false, fake: Boolean = false) {
                fun sha(path: String) = DirectHttp.sha256Hex(files.getValue(path))
                files["/base"] = pack(v)
                files["/arm64-v8a"] = pack(v, "aarch64-linux-android")
                files["/x86_64"] = pack(v, "x86_64-linux-android")
                if (fake) files["/$abi"] = files.getValue("/base")
                val variants = if (!native) "" else ""","variants":{
                    "aarch64-linux-android":{"url":"arm64-v8a","sha256":"${sha("/arm64-v8a")}"},
                    "other":{"targetTriple":"x86_64-linux-android","downloadUrl":"x86_64","sha256":"${sha("/x86_64")}"}}"""
                if (bad) files["/$abi"] = files.getValue("/base")
                files["/catalog.json"] = """{"plugins":[{"id":"demo","version":"$v","url":"base",
                    "sha256":"${sha("/base")}"$variants}]}""".toByteArray()
            }
            try {
                catalog("1.0.0", native = false)
                assertEquals("$base/base", engine.setBootstrapConfig("$base/catalog.json").items.single().url)
                suspend fun download(force: Boolean = false) = engine.downloadBootstrapPlatforms(listOf("demo"), force).second
                assertEquals(emptyList<String>(), download())
                assertTrue(engine.listInstalledPlugins().single().nativeFingerprint.isEmpty())
                catalog("1.0.0")
                assertTrue(engine.fetchBootstrap(true).items.single().updateAvailable)
                val cached = engine.fetchBootstrap().items.single()
                assertTrue(cached.updateAvailable)
                assertEquals("$base/$abi", cached.url)
                assertEquals(DirectHttp.sha256Hex(files.getValue("/$abi")), cached.sha256)
                assertEquals(emptyList<String>(), download())
                assertFalse(engine.fetchBootstrap().items.single().updateAvailable)
                val repaired = engine.listInstalledPlugins().single()
                assertEquals(128, repaired.nativeFingerprint.length)
                for (fake in listOf(false, true)) {
                    catalog("2.0.0", bad = !fake, fake = fake)
                    engine.fetchBootstrap(true)
                    assertTrue(download().isNotEmpty())
                    assertEquals(repaired, engine.listInstalledPlugins().single())
                }
                catalog("2.0.0")
                engine.fetchBootstrap(true)
                assertEquals(emptyList<String>(), download())
                catalog("1.0.0")
                engine.fetchBootstrap(true)
                assertTrue(download(true).isNotEmpty())
                assertEquals("2.0.0", engine.listInstalledPlugins().single().version)
                assertTrue(engine.uninstallPlugin("demo"))
                val fresh = engine.fetchBootstrap(true).items.single()
                assertFalse(fresh.installed)
                val progress = BridgeApiClient(storage = store).downloadPackages(listOf(fresh)) {}
                assertTrue(progress.failures.isEmpty())
                assertEquals(128, engine.listInstalledPlugins().single().nativeFingerprint.length)
            } finally {
                engine.uninstallPlugin("demo")
                server.close()
                worker.join(2000)
                dir.deleteRecursively()
            }
        }
    }

    @Test
    fun invalidDigestAndUnsafeTargetNeverUseBase() {
        val sha = "a".repeat(64)
        val row = JSONObject("""{"url":"base","sha256":"$sha","variants":{"android-arm64":{"url":"p","sha256":"bad"}}}""")
        assertTrue(runCatching { row.catalogPackage("https://example.test/catalog", "arm64-v8a") }.isFailure)
        assertNull(row.catalogPackage("https://example.test/catalog", "x86_64"))
        row.getJSONObject("variants").getJSONObject("android-arm64").put("sha256", sha).put("url", "file:///bad")
        val selected = row.catalogPackage("https://example.test/catalog", "arm64-v8a")
        assertFalse(CommunityPluginDiscovery.isSafeCatalogUrl(requireNotNull(selected).url))
        assertNull(row.selectPackage("https://example.test/catalog", "arm64-v8a", false))
    }
}
