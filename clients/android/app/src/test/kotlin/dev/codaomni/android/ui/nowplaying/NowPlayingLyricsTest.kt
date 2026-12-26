// 核对混排歌词字符簇、停顿和偏移重定位。
package dev.codaomni.android.ui.nowplaying

import dev.codaomni.shared.LyricParser
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class NowPlayingLyricsTest {
    @Test
    fun mixedScriptsAndEmojiAreNeverSplit() {
        val text = "中文 English 👩‍💻 😀 e\u0301".repeat(20)
        val chunks = lyricBoundaries(text).map { (start, end) -> text.substring(start, end) }
        assertEquals(text, chunks.joinToString(""))
        assertEquals(20, chunks.count { it == "👩‍💻" })
        assertEquals(20, chunks.count { it == "e\u0301" })
    }

    @Test
    fun cursorHoldsDuringPauseAndReanchorsOnSeekOrOffset() {
        val lines = LyricParser.parseLrc("[1000,3000](1000,500,0)甲(2000,1000,0)abc")
        fun cursor(ms: Long, offset: Long = 0) =
            computeLineCharCursor(lines.single(), LyricParser.findCursor(lines, ms, offset), ms, offset)
        assertEquals(1f, cursor(1800))
        assertEquals(2.5f, cursor(2500))
        assertEquals(0.5f, cursor(2000, -750))
        assertEquals(0f, cursor(0))
        val positions = (1000L..3100L step 5L).map { cursor(it) }
        assertTrue(positions.zipWithNext().all { (a, b) -> a <= b })
    }
}
