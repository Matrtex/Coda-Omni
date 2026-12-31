// 将协议示例直接交给 QuickJS，复用桌面端测试动态库与五段音频，另测取消、错绑与路径越界。
package dev.codaomni.shared

import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitCancellation
import kotlinx.coroutines.delay
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeout
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.*
import org.junit.Assume.assumeTrue
import org.junit.Test
import java.io.ByteArrayOutputStream
import java.io.File
import java.net.URL
import java.nio.file.Files
import java.util.zip.ZipEntry
import java.util.zip.ZipOutputStream
import kotlin.io.path.createTempDirectory

class NativeSegmentTest {
    private val audio = File("../../../core/test/fixtures/segments.mp4").readBytes()

    @Test
    fun nativeStageAcceptsDataDirAliasButVerifiesCopiedBytes() {
        val root = createTempDirectory("native-stage-").toFile().canonicalFile
        try {
            val cache = File(root, "code_cache").apply { mkdir() }
            val alias = File(root, ".")
            val stage = createNativeStage(alias, File(alias, cache.name))
            assertEquals(cache, stage.parentFile)
            val bytes = byteArrayOf(1, 2, 3)
            stage.writeBytes(bytes)
            val module = NativeModule(stage, DirectHttp.sha256Hex(bytes), root)
            module.verify()
            stage.writeBytes(byteArrayOf(1, 2, 4))
            assertThrows(IllegalArgumentException::class.java) { module.verify() }
        } finally { root.deleteRecursively() }
    }

    @Test
    fun nativeStageRejectsOutsideOrLinkedCacheBeforeWriting() {
        val root = createTempDirectory("native-stage-").toFile().canonicalFile
        val outside = createTempDirectory("outside-").toFile().canonicalFile
        val cache = File(root, "code_cache")
        try {
            assertThrows(IllegalArgumentException::class.java) { createNativeStage(root, outside) }
            if (runCatching { Files.createSymbolicLink(cache.toPath(), outside.toPath()) }.isFailure) {
                assertEquals(0, ProcessBuilder("cmd.exe", "/c", "mklink", "/J", cache.path, outside.path).start().waitFor())
            }
            assertThrows(IllegalArgumentException::class.java) { createNativeStage(root, cache) }
            assertTrue(outside.listFiles()!!.isEmpty())
        } finally {
            Files.deleteIfExists(cache.toPath())
            root.deleteRecursively()
            outside.deleteRecursively()
        }
    }

    private suspend fun install(storage: DirectStorage, library: ByteArray): InstalledLocalPlugin {
        val manifest = """{"coda":1,"id":"native-test","version":"1.0.0","main":"main.js",
            "sources":[{"id":"demo"}],"permissions":["native-addon"],
            "nativeAddons":{"aarch64-linux-android":{"path":"native/libdemo.so","sha256":"${DirectHttp.sha256Hex(library)}"}}}"""
        val snippet = File("../../../docs/PLUGIN_PROTOCOL.md").readText().substringAfter("### 6.1")
            .substringAfter("```js").substringBefore("```")
        val script = """
            module.exports.activate = function(coda) {
              coda.sources.register({id:'demo',capabilities:{'playback.audio@1':{
                async prefetchTrack() { return await coda.native.isAvailable("core"); },
                async getAudioSource(song,quality) {
                  function resolveExistingAudio() { return {url:'fallback'}; }
                  $snippet
                }
              }}});
            };
        """.trimIndent()
        val data = ByteArrayOutputStream()
        ZipOutputStream(data).use { zip ->
            for ((name, bytes) in mapOf("plugin.json" to manifest.toByteArray(), "main.js" to script.toByteArray(),
                "native/libdemo.so" to library)) {
                zip.putNextEntry(ZipEntry(name))
                zip.write(bytes)
                zip.closeEntry()
            }
        }
        val bytes = data.toByteArray()
        return PluginZipInstaller.installFromZipBytes(storage, bytes, DirectHttp.sha256Hex(bytes))
    }

    private suspend fun open(host: QuickJsPluginHost): JSONObject = host.invoke("demo", "playback.audio@1",
        "getAudioSource", JSONArray().put(JSONObject().put("id", "track").put("sourceId", "demo")).put("hq")) as JSONObject

    @Test
    fun realNativeAbiAndDocumentedScript() = runBlocking {
        assumeTrue(runCatching { ProcessBuilder("rustc", "--version").start().waitFor() == 0 }.getOrDefault(false))
        val dir = createTempDirectory("native-abi-").toFile()
        try {
            fun stub(name: String) = File("../../../server/bridge-rs/tests/$name.rs").readText()
                .substringAfter("= r##\"").substringBefore("\"##;")
            File(dir, "stub.rs").writeText(stub("playback_resolve_stall_test") + "\n" + stub("support/segments"))
            File(dir, "segments.mp4").writeBytes(audio)
            val proc = ProcessBuilder("rustc", "--crate-type=cdylib", "--edition=2021", "stub.rs", "-o", "stub.so")
                .directory(dir).redirectErrorStream(true).start()
            assertEquals(proc.inputStream.bufferedReader().readText(), 0, proc.waitFor())
            val store = MemoryDirectStorage(dir)
            val record = install(store, File(dir, "stub.so").readBytes())
            val plugin = PluginZipInstaller.loadInstalledPlugins(store).single()
            assertEquals(record.nativeFingerprint, plugin.nativeFingerprint)
            val channel = object : NativeTransport {
                override val targets = listOf("aarch64-linux-android")
                lateinit var root: File
                var abi: NativeAbi? = null
                override suspend fun send(module: NativeModule, method: String, params: JSONObject) = withContext(Dispatchers.IO) {
                    root = module.work
                    val lib = abi ?: NativeAbi(module.library).also { abi = it }
                    JSONObject(lib.call(root, method, params.toString()))
                }
                override fun close() { abi?.close() }
            }
            val host = QuickJsPluginHost(plugin, store, native = PluginNativeBridge(plugin, store, channel))
            try {
                val receipt = open(host)
                assertEquals("test", receipt.getString("actualQuality"))
                assertEquals("hq", receipt.getString("quality"))
                val url = receipt.getString("url")
                val root = url.substringBeforeLast('/')
                assertTrue(URL(url).readText().contains("#EXT-X-MAP"))
                assertArrayEquals(audio.copyOfRange(0, 729), URL("$root/init.mp4").readBytes())
                assertArrayEquals(audio.copyOfRange(729, 6932), URL("$root/seg/0.m4s").readBytes())
                val subdir = File(channel.root, "test_stream")
                assertFalse(File(subdir, "seg_1.m4s").exists())
                assertArrayEquals(audio.copyOfRange(19565, 25970), URL("$root/seg/3.m4s").readBytes())
                assertTrue(File(subdir, "order").readText().startsWith("13"))
                assertTrue(releaseLocalStream(url))
                withTimeout(3000) { while (channel.root.exists()) delay(10) }
            } finally {
                host.close()
            }
            assertFalse(channel.root.exists())
        } finally { dir.deleteRecursively() }
    }

    @Test
    fun abortBeforeCallDuringCallAndAfterLateSuccess() {
        val requests = NativeRequests()
        var kills = 0
        fun abort() = requests.abort("candidate") { kills++ }
        requests.reserve("candidate")
        abort()
        assertFalse(requests.begin("candidate"))
        assertEquals(0, kills)
        requests.reserve("candidate")
        assertTrue(requests.begin("candidate"))
        abort()
        assertEquals(1, kills)
        requests.opened("candidate", "work")
        requests.finish("candidate")
        abort()
        assertEquals(2, kills)
        requests.closed("work")
        requests.reserve("next")
        assertTrue(requests.begin("next"))
        abort()
        assertEquals(2, kills)
    }

    @Test
    fun stalledCandidateNeverBlocksCurrentAndLateSuccessIsClosed() = runBlocking<Unit> {
        val dir = createTempDirectory("native-stall-").toFile()
        val store = MemoryDirectStorage(dir)
        val plugin = install(store, "fixture".toByteArray())
        val started = CompletableDeferred<Unit>()
        val done = CompletableDeferred<Unit>()
        val lateClosed = CompletableDeferred<Unit>()
        val channel = object : NativeTransport {
            override val targets = listOf("aarch64-linux-android")
            override suspend fun send(module: NativeModule, method: String, params: JSONObject): JSONObject {
                if (method == "stream_open") {
                    if (params.getString("quality") == "late") {
                        started.complete(Unit)
                        withContext(kotlinx.coroutines.NonCancellable) { done.await() }
                    }
                    return JSONObject().put("ok", true).put("streamId", params.getString("quality"))
                }
                if (method == "stream_close" && params.getString("streamId") == "late") lateClosed.complete(Unit)
                return JSONObject().put("ok", true)
            }
            override fun close() = Unit
        }
        val bridge = PluginNativeBridge(plugin, store, channel)
        suspend fun openStream(name: String) = bridge.dispatch("native_call",
            JSONObject("""{"moduleId":"core","method":"stream_open","params":{"song":{},"quality":"$name"}}"""), null)
        try {
            openStream("old")
            val current = bridge.claim("core", "old")
            val candidate = async { runCatching { openStream("late") } }
            withTimeout(2000) { started.await() }
            try {
                assertTrue(withTimeout(500) { current.fetch(1) }.getBoolean("ok"))
                val queued = JSONObject("""{"moduleId":"core","method":"control","timeoutMs":25}""")
                val error = runCatching { bridge.dispatch("native_call", queued, null) }.exceptionOrNull()
                assertEquals("native-queue-timeout", (error as PluginNativeException).code)
            } finally {
                candidate.cancel()
                done.complete(Unit)
            }
            candidate.join()
            withTimeout(2000) { lateClosed.await() }
            assertTrue(current.fetch(2).getBoolean("ok"))
            val retry = JSONObject("""{"moduleId":"core","method":"control"}""")
            assertTrue((bridge.dispatch("native_call", retry, null) as JSONObject).getBoolean("ok"))
            assertEquals(false, bridge.dispatch("native_is_available", retry, null))
            for (id in listOf(1, "..", "a/b", "a".repeat(97))) {
                val request = JSONObject("""{"moduleId":"core","method":"stream_close"}""")
                    .put("params", JSONObject().put("streamId", id))
                assertTrue(runCatching { bridge.dispatch("native_call", request, null) }.isFailure)
            }
        } finally {
            done.complete(Unit)
            bridge.close()
            dir.deleteRecursively()
        }
    }

    @Test
    fun verifyBindingAndCancelPendingFetch() = runBlocking {
        val dir = createTempDirectory("native-claim-").toFile()
        try {
            val store = MemoryDirectStorage(dir)
            val plugin = install(store, "fixture".toByteArray())
            val channel = object : NativeTransport {
                override val targets = listOf("aarch64-linux-android")
                val started = CompletableDeferred<Unit>()
                val closed = CompletableDeferred<Unit>()
                override suspend fun send(module: NativeModule, method: String, params: JSONObject): JSONObject {
                    when (method) {
                        "info" -> return JSONObject("""{"methods":["stream_open","stream_fetch_segment","stream_close"]}""")
                        "stream_open" -> {
                            val folder = module.stream("demo").apply { mkdir() }
                            File(folder, "init.mp4").writeBytes(audio.copyOfRange(0, 729))
                            File(folder, "seg_0.m4s").writeBytes(audio.copyOfRange(729, 6932))
                            return JSONObject("""{"ok":true,"streamId":"demo","mimeType":"audio/mp4","format":"fmp4-hls",
                              "totalDurationSec":2,"initPath":"demo/init.mp4","segments":[
                              {"index":0,"ready":true,"durationSec":1,"path":"demo/seg_0.m4s"},
                              {"index":1,"ready":false,"durationSec":1}]}""")
                        }
                        "stream_fetch_segment" -> { started.complete(Unit); awaitCancellation() }
                        "stream_close" -> closed.complete(Unit)
                    }
                    return JSONObject().put("ok", true)
                }
                override fun close() = Unit
            }
            val bridge = PluginNativeBridge(plugin, store, channel)
            val host = QuickJsPluginHost(plugin, store, native = bridge)
            try {
                assertTrue(runCatching { bridge.claim("core", "demo") }.isFailure)
                val url = open(host).getString("url")
                withTimeout(2000) { channel.started.await() }
                assertEquals(false, withTimeout(1500) { host.invoke("demo", "playback.audio@1", "prefetchTrack") })
                assertFalse(channel.closed.isCompleted)
                assertTrue(runCatching { bridge.claim("wrong", "demo") }.isFailure)
                assertTrue(runCatching { bridge.claim("core", "demo") }.isFailure)
                assertTrue(releaseLocalStream(url))
                withTimeout(2000) { channel.closed.await() }
            } finally { host.close() }
            assertTrue(runCatching { NativeModule.resolve(plugin.copy(nativeFingerprint = ""), dir, channel.targets) }.isFailure)
            assertTrue(runCatching { NativeModule.resolve(plugin, dir, listOf("android-x86")) }.isFailure)
            val module = NativeModule.resolve(plugin, dir, channel.targets)
            assertTrue(runCatching { module.stream("../demo") }.isFailure)
            module.stream("abc").mkdir()
            assertTrue(runCatching { module.part("abc", null, JSONObject().put("initPath", "abc/../main.js")) }.isFailure)
            val link = File(module.work, "link")
            val target = File(dir, "outside").apply { mkdir() }
            File(target, "init.mp4").writeBytes(audio)
            if (runCatching { Files.createSymbolicLink(link.toPath(), target.toPath()) }.isFailure) {
                assertEquals(0, ProcessBuilder("cmd.exe", "/c", "mklink", "/J", link.path, target.path).start().waitFor())
            }
            try {
                assertTrue(runCatching { module.part("link", null, JSONObject().put("initPath","link/init.mp4")) }.isFailure)
            } finally { Files.deleteIfExists(link.toPath()) }
            val entry = File(plugin.dirPath, plugin.entry)
            val script = entry.readBytes()
            entry.appendText(" ")
            assertTrue(runCatching { NativeModule.resolve(plugin, dir, channel.targets) }.isFailure)
            entry.writeBytes(script)
            module.library.writeText("modified")
            assertTrue(runCatching { NativeModule.resolve(plugin, dir, channel.targets) }.isFailure)
            val invalid = QuickJsPluginHost(plugin, store, native = PluginNativeBridge(plugin, store, channel))
            try { assertEquals("fallback", open(invalid).getString("url")) } finally { invalid.close() }
        } finally { dir.deleteRecursively() }
    }
}
