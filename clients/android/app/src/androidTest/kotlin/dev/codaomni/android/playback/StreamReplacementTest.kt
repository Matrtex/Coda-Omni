// 通过真实 MediaSession 和静音 WAV 验证换流失败隔离、暂停进度及系统切歌入口。
package dev.codaomni.android.playback

import android.content.ComponentName
import android.net.Uri
import androidx.media3.common.Player
import androidx.media3.session.MediaController
import androidx.media3.session.SessionToken
import androidx.test.platform.app.InstrumentationRegistry
import dev.codaomni.shared.SongModel
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeout
import org.junit.Assert.*
import org.junit.Test
import java.io.File
import java.io.RandomAccessFile
import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.util.concurrent.TimeUnit

class StreamReplacementTest {
    private fun silence(file: File, seconds: Int) {
        val length = seconds * 16000
        val header = ByteBuffer.allocate(44).order(ByteOrder.LITTLE_ENDIAN)
            .put("RIFF".toByteArray()).putInt(36 + length).put("WAVEfmt ".toByteArray())
            .putInt(16).putShort(1).putShort(1).putInt(8000).putInt(16000)
            .putShort(2).putShort(16).put("data".toByteArray()).putInt(length)
        RandomAccessFile(file, "rw").use {
            it.write(header.array())
            it.setLength(length + 44L)
        }
    }

    @Test
    fun invalidStreamKeepsOriginalAndValidReplacementRetainsPausedPosition() = runBlocking {
        val context = InstrumentationRegistry.getInstrumentation().targetContext
        val token = SessionToken(context, ComponentName(context, CodaPlaybackService::class.java))
        val future = withContext(Dispatchers.Main) { MediaController.Builder(context, token).buildAsync() }
        val ctrl = future.get(10, TimeUnit.SECONDS)
        val files = listOf("first.wav", "broken.wav", "second.wav").map { File(context.cacheDir, it) }
        try {
            silence(files[0], 100)
            files[1].writeText("invalid")
            silence(files[2], 110)
            withContext(Dispatchers.Main) {
                val song = SongModel("test", title = "换流测试")
                fun item(index: Int) = buildMediaItem(song, Uri.fromFile(files[index]), null)
                ctrl.setMediaItem(item(0), 80_000)
                ctrl.prepare()
                withTimeout(10_000) { while (ctrl.playbackState != Player.STATE_READY) delay(50) }
                val switch = requireNotNull(OemPlaybackBridge.switchStream)
                assertFalse(switch(item(1), emptyMap()) { true })
                assertNull(ctrl.playerError)
                assertEquals(100_000L, ctrl.duration)
                assertTrue(switch(item(2), emptyMap()) { true })
                withTimeout(5_000) { while (ctrl.duration != 110_000L) delay(50) }
                assertFalse(ctrl.playWhenReady)
                assertEquals(80_000L, ctrl.currentPosition)
                var skips = 0
                OemPlaybackBridge.hasQueue = true
                OemPlaybackBridge.onSkipNext = { skips++ }
                OemPlaybackBridge.onSkipPrevious = { skips-- }
                ctrl.seekToNextMediaItem()
                withTimeout(3_000) { while (skips != 1) delay(25) }
                ctrl.seekToPreviousMediaItem()
                withTimeout(3_000) { while (skips != 0) delay(25) }
            }
        } finally {
            withContext(Dispatchers.Main) {
                OemPlaybackBridge.hasQueue = false
                OemPlaybackBridge.onSkipNext = null
                OemPlaybackBridge.onSkipPrevious = null
                ctrl.stop()
                ctrl.clearMediaItems()
                MediaController.releaseFuture(future)
            }
            files.forEach { it.delete() }
        }
    }
}
