// 用合成响应验证 Media3 首播、未播放、半包、重播命中、坏包回源与访问隔离。
package dev.codaomni.android

import android.net.Uri
import androidx.annotation.OptIn
import androidx.media3.common.util.UnstableApi
import androidx.media3.datasource.ByteArrayDataSource
import androidx.media3.datasource.DataSource
import androidx.media3.datasource.DataSpec
import androidx.test.platform.app.InstrumentationRegistry
import dev.codaomni.android.playback.PlayedAudioCache
import dev.codaomni.android.playback.PlayedAudioSource
import dev.codaomni.android.storage.cacheId
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File
import java.util.UUID

@OptIn(UnstableApi::class)
class PlayedAudioSourceTest {
    @Test
    fun completePlayedStreamsOnlyAndCorruptionFallsBackToOrigin() {
        val context = InstrumentationRegistry.getInstrumentation().targetContext
        val cache = PlayedAudioCache
        cache.initialize(context)
        val key = cacheId(UUID.randomUUID().toString())
        val payload = ByteArray(640) { it.toByte() }
        val uri = Uri.parse("https://example.invalid/audio?temporary=secret")
        var opens = 0
        fun fetch(size: Int, played: Boolean, identity: String = key) {
            val token = checkNotNull(cache.register(identity, uri.toString()))
            val source = ByteArrayDataSource(payload)
            val response = object : DataSource by source {
                override fun open(dataSpec: DataSpec): Long {
                    opens++
                    return source.open(dataSpec)
                }
                override fun getResponseHeaders() = mapOf("Content-Length" to listOf(payload.size.toString()))
            }
            val stream = PlayedAudioSource(response)
            try {
                stream.open(DataSpec.Builder().setUri(uri).setKey(token).build())
                if (played) cache.played(token)
                val buffer = ByteArray(size)
                assertEquals(size, stream.read(buffer, 0, size))
                assertTrue(buffer.contentEquals(payload.copyOf(size)))
            } finally {
                stream.close()
            }
        }

        val other = cacheId(key, "other")
        try {
            fetch(640, false)
            assertNull(cache.disk.open(key))
            fetch(100, true)
            assertNull(cache.disk.open(key))
            fetch(640, true)
            fetch(640, true)
            assertEquals(3, opens)
            val file = File(context.cacheDir, "played").listFiles()!!.single { it.nameWithoutExtension == key }
            file.writeBytes(ByteArray(payload.size))
            fetch(640, true)
            assertEquals(4, opens)
            fetch(640, true, other)
            assertEquals(5, opens)
        } finally {
            cache.cancel()
            cache.disk.discard(key)
            cache.disk.discard(other)
        }
    }
}
