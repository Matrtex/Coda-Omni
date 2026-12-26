// 用合成文件检查授权边界、损坏旁挂歌词回退、字符集和内嵌标签。
package dev.codaomni.android.playback

import dev.codaomni.shared.readEmbeddedLyrics
import java.nio.ByteBuffer
import java.nio.ByteOrder
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Test

class LocalLyricsTest {
    @Test
    fun directorySidecarsAndSingleFileAreIsolated() {
        val files = mapOf(
            "a.b.ttml" to """<tt><p begin="1s"><span begin="1s" end="2s">内</span></p></tt>""",
            "a.b.trans.lrc" to "[00:01]译", "a.b.roma.lrc" to "[00:01]nei",
        )
        val side = resolveLocalLyrics("a.b.flac", files::get) { error("不应读取标签") }.parse().single()
        assertEquals("内", side.words.single().text)
        assertEquals("译", side.translation)
        assertEquals("nei", side.romanization)
        var reads = 0
        val single = resolveLocalLyrics(null, { reads++; null }) { "[00:02]独立" }
        assertEquals(0, reads)
        assertEquals("独立", single.parse().single().text)
        val fallback = resolveLocalLyrics("a.mp3", { if (it == "a.lrc") "损坏" else null }) { "无时间标签" }
        assertFalse(fallback.parse().single().synced)
        val gbk = "[00:03]离线".toByteArray(charset("GBK"))
        assertEquals("[00:03]离线", decodeSidecar(gbk.inputStream()))
        assertNull(decodeSidecar(ByteArray(2 * 1024 * 1024 + 1).inputStream()))
    }

    @Test
    fun extractsId3AndFlacWithoutReadingAudioBody() {
        val text = "[00:01]标签"
        val raw = text.toByteArray()
        val uslt = byteArrayOf(3) + "eng".toByteArray() + byteArrayOf(0) + raw
        val tag = ByteBuffer.allocate(20 + uslt.size).put("ID3".toByteArray()).put(3).putShort(0)
            .putInt(10 + uslt.size).put("USLT".toByteArray()).putInt(uslt.size).putShort(0).put(uslt).array()
        assertEquals(text, readEmbeddedLyrics(tag.inputStream()))
        assertNull(readEmbeddedLyrics(tag.copyOf(18).inputStream()))
        val item = "LYRICS=$text".toByteArray()
        val flac = ByteBuffer.allocate(20 + item.size).put("fLaC".toByteArray()).putInt(0x04000000 + 12 + item.size)
            .order(ByteOrder.LITTLE_ENDIAN).putInt(0).putInt(1).putInt(item.size).put(item).array()
        assertEquals(text, readEmbeddedLyrics(flac.inputStream()))
    }
}
