// 真机或独立模拟器上的本地插件加载、原生路径和静音 PCM 解码冒烟测试。
package dev.codaomni.android

import android.net.Uri
import androidx.media3.common.MediaItem
import androidx.media3.common.PlaybackException
import androidx.media3.common.Player
import androidx.media3.exoplayer.ExoPlayer
import androidx.test.platform.app.InstrumentationRegistry
import dev.codaomni.shared.LocalPluginEngine
import dev.codaomni.shared.MemoryDirectStorage
import dev.codaomni.shared.searchSongs
import java.io.ByteArrayOutputStream
import java.io.File
import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import java.util.zip.ZipEntry
import java.util.zip.ZipOutputStream
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class NativeCompatibilityTest {
    private val instrumentation = InstrumentationRegistry.getInstrumentation()
    private val context = instrumentation.targetContext

    @Test
    fun nativeLibrariesAndOfflinePlugin() = runBlocking {
        System.loadLibrary("androidx.graphics.path")
        val storage = MemoryDirectStorage(File(context.cacheDir, "compat-${System.nanoTime()}").apply { mkdirs() })
        val engine = LocalPluginEngine(storage)
        val manifest = """{"id":"compat","version":"1.0.0","sources":[{"id":"sample","name":"Sample"}]}"""
        val code = """
            module.exports.activate = function(coda) {
              coda.sources.register({id:'sample', capabilities:{
                'search@1':{searchSongs(kw){return {items:[{id:1,title:kw,artists:'test'}]};}}
              }});
            };
        """.trimIndent()
        val bytes = ByteArrayOutputStream()
        ZipOutputStream(bytes).use { zip ->
            for ((name, body) in mapOf("plugin.json" to manifest, "main.js" to code)) {
                zip.putNextEntry(ZipEntry(name))
                zip.write(body.toByteArray())
                zip.closeEntry()
            }
        }
        try {
            engine.installPluginZipBytes(bytes.toByteArray())
            assertEquals("offline", engine.searchSongs("offline", "sample").single().title)
        } finally {
            engine.uninstallPlugin("compat")
            storage.getPluginsDir().deleteRecursively()
        }
    }

    @Test
    fun media3PlaysLocalSilenceToEnd() {
        val data = ByteBuffer.allocate(44 + 8000).order(ByteOrder.LITTLE_ENDIAN)
        data.put("RIFF".toByteArray()).putInt(data.capacity() - 8).put("WAVEfmt ".toByteArray()).putInt(16)
        data.putShort(1).putShort(1).putInt(8000).putInt(16000).putShort(2).putShort(16)
        data.put("data".toByteArray()).putInt(8000)
        val file = File.createTempFile("silence", ".wav", context.cacheDir)
        file.writeBytes(data.array())
        val done = CountDownLatch(1)
        var error: PlaybackException? = null
        lateinit var player: ExoPlayer
        instrumentation.runOnMainSync {
            player = ExoPlayer.Builder(context).build()
            player.addListener(object : Player.Listener {
                override fun onPlaybackStateChanged(state: Int) {
                    if (state == Player.STATE_ENDED) done.countDown()
                }

                override fun onPlayerError(e: PlaybackException) {
                    error = e
                    done.countDown()
                }
            })
            player.setMediaItem(MediaItem.fromUri(Uri.fromFile(file)))
            player.prepare()
            player.play()
        }
        try {
            assertTrue("播放超时", done.await(20, TimeUnit.SECONDS))
            assertNull(error)
        } finally {
            instrumentation.runOnMainSync { player.release() }
            file.delete()
        }
    }
}
