// Android 端插件强制更新安全回归测试：验证缺失 SHA-256 fail-closed、双向严格版本相等、Zip Bomb 上限与远程失败明细保留。

package dev.codaomni.shared

import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.ByteArrayOutputStream
import java.io.File
import java.net.InetAddress
import java.net.ServerSocket
import java.nio.file.Files
import java.util.zip.Deflater
import java.util.zip.ZipEntry
import java.util.zip.ZipOutputStream
import kotlin.concurrent.thread

class PluginForceUpdateSecurityTest {
    private class TempStorage(private val root: File) : DirectStorage {
        private val map = linkedMapOf<String, String>()
        override fun getString(key: String): String? = map[key]
        override fun putString(key: String, value: String) { map[key] = value }
        override fun remove(key: String) { map.remove(key) }
        override fun getPluginsDir(): File = File(root, "plugins").apply { mkdirs() }
    }

    private fun buildZip(files: List<Pair<String, ByteArray>>): ByteArray {
        val out = ByteArrayOutputStream()
        ZipOutputStream(out).use { zos ->
            zos.setLevel(Deflater.BEST_COMPRESSION)
            for ((name, data) in files) {
                zos.putNextEntry(ZipEntry(name))
                zos.write(data)
                zos.closeEntry()
            }
        }
        return out.toByteArray()
    }

    private fun pluginZip(id: String, version: String, extraFiles: List<Pair<String, ByteArray>> = emptyList()): Pair<ByteArray, String> {
        val manifest = """{"coda":1,"id":"$id","name":"测试插件","version":"$version","main":"main.js","sources":[{"id":"$id","name":"测试插件"}]}"""
        val files = buildList {
            add("plugin.json" to manifest.toByteArray(Charsets.UTF_8))
            add("main.js" to "module.exports={};".toByteArray(Charsets.UTF_8))
            addAll(extraFiles)
        }
        val bytes = buildZip(files)
        return bytes to DirectHttp.sha256Hex(bytes)
    }

    @Test
    fun missingShaAndVersionMismatchFailClosedAndPreserveInstalledVersion() = runBlocking<Unit> {
        val root = Files.createTempDirectory("coda-android-force-sec").toFile()
        try {
            val storage = TempStorage(root)
            val (v1, sha1) = pluginZip("demo-plug", "1.0.0")
            val installed = PluginZipInstaller.installFromZipBytes(
                storage, v1, expectedSha256 = sha1, expectedId = "demo-plug", expectedVersion = "1.0.0", requireSha256 = true,
            )
            assertEquals("1.0.0", installed.version)

            val (v2, sha2) = pluginZip("demo-plug", "1.2.0")
            // 1. 缺失 SHA-256 必须 fail-closed 拒装
            val missingShaErr = runCatching {
                PluginZipInstaller.installFromZipBytes(
                    storage, v2, expectedSha256 = null, expectedId = "demo-plug", expectedVersion = "1.2.0",
                    requireSha256 = true, requireUpgrade = true,
                )
            }.exceptionOrNull()
            assertTrue("缺失 SHA-256 必须拒装", missingShaErr?.message?.contains("SHA-256") == true)

            // 2. 包内版本 (1.5.0) 高于目录声明版本 (1.2.0) 必须拒装
            val (vHigher, shaHigher) = pluginZip("demo-plug", "1.5.0")
            val higherErr = runCatching {
                PluginZipInstaller.installFromZipBytes(
                    storage, vHigher, expectedSha256 = shaHigher, expectedId = "demo-plug", expectedVersion = "1.2.0",
                    requireSha256 = true, requireUpgrade = true,
                )
            }.exceptionOrNull()
            assertTrue("包版本高于目录版本必须拒装", higherErr?.message?.contains("不一致") == true)

            // 3. 强更目标版本未高于本机版本 (1.0.0 == 1.0.0) 必须拒装
            val sameErr = runCatching {
                PluginZipInstaller.installFromZipBytes(
                    storage, v1, expectedSha256 = sha1, expectedId = "demo-plug", expectedVersion = "1.0.0",
                    requireSha256 = true, requireUpgrade = true,
                )
            }.exceptionOrNull()
            assertTrue("未高于本机版本必须拒装", sameErr?.message?.contains("未高于") == true)

            // 旧版 v1.0.0 完好保留
            assertEquals("1.0.0", PluginZipInstaller.loadInstalledPlugins(storage).single().version)

            // 4. 合法 SHA-256 + 精确版本 + 严格高于本机版本正常升级
            val upgraded = PluginZipInstaller.installFromZipBytes(
                storage, v2, expectedSha256 = sha2, expectedId = "demo-plug", expectedVersion = "1.2.0",
                requireSha256 = true, requireUpgrade = true,
            )
            assertEquals("1.2.0", upgraded.version)
        } finally {
            root.deleteRecursively()
        }
    }

    @Test
    fun zipBombFileCountSingleFileAndTotalSizeLimitsAreEnforcedFailClosed() = runBlocking<Unit> {
        val root = Files.createTempDirectory("coda-android-zipbomb").toFile()
        try {
            val storage = TempStorage(root)
            // 1. 文件数量超限（513 > 512）
            val manyFiles = (1..513).map { idx -> "f/item_$idx.txt" to "x".toByteArray() }
            val (tooManyZip, tooManySha) = pluginZip("bomb-count", "1.0.0", manyFiles)
            val countErr = runCatching {
                PluginZipInstaller.installFromZipBytes(storage, tooManyZip, expectedSha256 = tooManySha, requireSha256 = true)
            }.exceptionOrNull()
            assertTrue("超过 512 条目必须拦截", countErr?.message?.contains("512") == true)

            // 1b. 目录与文件混合边界：总条目 = 512 允许，513 拒绝（含目录项立即计数，防空目录炸弹绕过）
            fun buildMixedZip(id: String, dirCount: Int, extraFileCount: Int): Pair<ByteArray, String> {
                val out = ByteArrayOutputStream()
                ZipOutputStream(out).use { zos ->
                    zos.putNextEntry(ZipEntry("plugin.json"))
                    zos.write("""{"coda":1,"id":"$id","name":"边界测试","version":"1.0.0","main":"main.js","sources":[{"id":"$id","name":"边界测试"}]}""".toByteArray())
                    zos.closeEntry()
                    zos.putNextEntry(ZipEntry("main.js"))
                    zos.write("module.exports={};".toByteArray())
                    zos.closeEntry()
                    for (i in 1..dirCount) {
                        zos.putNextEntry(ZipEntry("d_$i/"))
                        zos.closeEntry()
                    }
                    for (i in 1..extraFileCount) {
                        zos.putNextEntry(ZipEntry("f/item_$i.txt"))
                        zos.write("x".toByteArray())
                        zos.closeEntry()
                    }
                }
                val bytes = out.toByteArray()
                return bytes to DirectHttp.sha256Hex(bytes)
            }
            val (exact512Zip, exact512Sha) = buildMixedZip("mixed-512", dirCount = 255, extraFileCount = 255)
            val ok512 = PluginZipInstaller.installFromZipBytes(storage, exact512Zip, expectedSha256 = exact512Sha, requireSha256 = true)
            assertEquals("mixed-512", ok512.id)
            val (over513Zip, over513Sha) = buildMixedZip("mixed-513", dirCount = 256, extraFileCount = 255)
            val dirsErr = runCatching {
                PluginZipInstaller.installFromZipBytes(storage, over513Zip, expectedSha256 = over513Sha, requireSha256 = true)
            }.exceptionOrNull()
            assertTrue("目录与文件合计 513 项必须拦截", dirsErr?.message?.contains("512") == true)

            // 2. 单文件解压超 16 MiB（17 MiB 零字节 Deflate 压缩体极小）
            val single17M = ByteArray(17 * 1024 * 1024)
            val (bigSingleZip, bigSingleSha) = pluginZip("bomb-single", "1.0.0", listOf("assets/big.bin" to single17M))
            val singleErr = runCatching {
                PluginZipInstaller.installFromZipBytes(storage, bigSingleZip, expectedSha256 = bigSingleSha, requireSha256 = true)
            }.exceptionOrNull()
            assertTrue("单文件超 16 MiB 必须拦截", singleErr?.message?.contains("16 MiB") == true)

            // 3. 总解压体积超 64 MiB（5 × 14 MiB = 70 MiB）
            val chunk14M = ByteArray(14 * 1024 * 1024)
            val fiveChunks = (1..5).map { idx -> "assets/part_$idx.bin" to chunk14M }
            val (bigTotalZip, bigTotalSha) = pluginZip("bomb-total", "1.0.0", fiveChunks)
            val totalErr = runCatching {
                PluginZipInstaller.installFromZipBytes(storage, bigTotalZip, expectedSha256 = bigTotalSha, requireSha256 = true)
            }.exceptionOrNull()
            assertTrue("总解压体积超 64 MiB 必须拦截", totalErr?.message?.contains("64 MiB") == true)

            // 4. 越界路径必须抛错拒绝
            val (travZip, travSha) = pluginZip("bomb-path", "1.0.0", listOf("../escape.js" to "boom".toByteArray()))
            val pathErr = runCatching {
                PluginZipInstaller.installFromZipBytes(storage, travZip, expectedSha256 = travSha, requireSha256 = true)
            }.exceptionOrNull()
            assertTrue("路径穿越必须拦截", pathErr?.message?.contains("路径") == true)
        } finally {
            root.deleteRecursively()
        }
    }

    @Test
    fun remoteBridgeUpdateStatusPreservesPerPluginFailureDetails() = runBlocking {
        val root = Files.createTempDirectory("coda-android-remote-status").toFile()
        val server = ServerSocket(0, 10, InetAddress.getByName("127.0.0.1"))
        val payload = """{"state":"failed","blocking":true,"revision":7,"message":"插件更新失败（测试源）","failedCount":1,"updatedIds":[],"items":[{"id":"alpha","name":"测试源","currentVersion":"1.0.0","targetVersion":"1.2.0","minVersion":"1.1.0","required":true,"forceUpdate":true,"status":"failed","error":"插件包 SHA-256 校验失败","attempts":2}]}"""
        val worker = thread(isDaemon = true) {
            repeat(2) {
                val sock = runCatching { server.accept() }.getOrNull() ?: return@repeat
                sock.use {
                    val reader = it.getInputStream().bufferedReader()
                    val first = reader.readLine().orEmpty()
                    while (true) {
                        val line = reader.readLine() ?: break
                        if (line.isEmpty()) break
                    }
                    val body = if (first.contains("/api/health")) """{"ok":true}""" else payload
                    val bytes = body.toByteArray(Charsets.UTF_8)
                    val resp = "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: ${bytes.size}\r\nConnection: close\r\n\r\n"
                    it.getOutputStream().write(resp.toByteArray(Charsets.UTF_8))
                    it.getOutputStream().write(bytes)
                    it.getOutputStream().flush()
                }
            }
        }
        try {
            val storage = TempStorage(root)
            val client = BridgeApiClient("http://127.0.0.1:${server.localPort}", storage)
            assertTrue(client.checkHealth())
            val status = client.fetchPluginUpdateStatus()
            assertEquals("failed", status?.state)
            assertEquals(1, status?.failedItems?.size)
            assertEquals("alpha", status?.failedItems?.first()?.id)
            assertEquals("插件包 SHA-256 校验失败", status?.failedItems?.first()?.error)
            assertEquals(2, status?.failedItems?.first()?.attempts)
        } finally {
            server.close()
            worker.join(1_000)
            root.deleteRecursively()
        }
    }
}
