// Android 与 Wear OS 共享核心单元测试：覆盖音质格式化、LRC 解析与片头过滤、二分定位与队列状态机。

package dev.codaomni.shared

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Test

class SharedCoreTests {
    @Test
    fun testFormatDurationAndQuality() {
        assertEquals("0:00", MusicFormatters.formatDuration(0L))
        assertEquals("3:15", MusicFormatters.formatDuration(195_000L))
        assertEquals("1:01:01", MusicFormatters.formatDuration(3_661_000L))
        assertEquals("无损 · 999 kbps", MusicFormatters.formatQualityLabel("lossless", 999_000.0))
        assertEquals("Hi-Res", MusicFormatters.formatQualityLabel("hires"))
    }

    @Test
    fun testLyricParsingAndOffsetCursor() {
        val raw = """
            [00:00.00]作词：测试作词
            [00:01.00]作曲：测试作曲
            [00:05.00]第一句歌词
            [00:10.50]第二句歌词
            [00:16.00]第三句歌词
        """.trimIndent()
        val trans = "[00:05.10]Line One\n[00:10.45]Line Two"

        val parsed = LyricParser.parseLrc(raw, trans, filterMetadata = true)
        assertEquals(3, parsed.size)
        assertEquals("第一句歌词", parsed[0].text)
        assertEquals("Line One", parsed[0].translation)
        assertEquals(-1, LyricParser.findActiveIndex(parsed, 4_000L))
        assertEquals(1, LyricParser.findActiveIndex(parsed, 11_000L))
        assertEquals(1, LyricParser.findActiveIndex(parsed, 10_000L, offsetMs = 600L))
    }

    @Test
    fun testQueueControllerModes() {
        val queue = QueueController()
        val songs = listOf(
            SongModel(id = "1", title = "Song A"),
            SongModel(id = "2", title = "Song B"),
            SongModel(id = "3", title = "Song C"),
        )
        queue.setQueue(songs, 0)
        assertEquals("1", queue.currentSong?.id)

        queue.loopMode = LoopMode.REPEAT_ONE
        assertEquals("1", queue.moveNext(manual = false)?.id)
        assertEquals("2", queue.moveNext(manual = true)?.id)

        queue.loopMode = LoopMode.SEQUENCE
        assertEquals("3", queue.moveNext(manual = true)?.id)
        assertNull(queue.moveNext(manual = true))

        queue.loopMode = LoopMode.REPEAT_ALL
        assertEquals("1", queue.moveNext(manual = true)?.id)
        assertNotNull(queue.movePrevious())
        assertEquals("3", queue.currentSong?.id)
    }
}
